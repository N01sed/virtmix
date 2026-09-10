//! Ou part le signal d'un strip, et comment l'envoyer quelque part.
//!
//! Selon qu'un strip est un bus, un micro brut ou un micro dont le gate a ete cree,
//! le lien ne part pas du meme noeud. Ce module est le seul endroit qui connait
//! cette regle : tout le reste passe par `resolve` et les deux fonctions d'envoi,
//! au lieu de rejouer le branchement a la main.

use std::collections::HashSet;

use crate::audio;
use crate::config::Config;
use crate::fx;
use crate::panmix;

/// D'ou part le signal d'un strip, et donc ou brancher ses liens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StripSource {
    /// Filter-chain cree : tout part de `fx.<micro>`.
    Gated { fx_node: String },
    /// Matrice de positionnement stereo creee (bouton ST) : tout part de
    /// `pan.<micro>`, deja un vrai flux stereo. Mutuellement exclusif avec
    /// `Gated` — verifie cote UI, jamais les deux a la fois.
    Positioned { pan_node: String },
    /// Micro sans gate ni matrice : tout part du noeud brut, dont les ports
    /// `capture_*` sont des sorties.
    Mic { node: String },
    /// Bus : tout part du noeud de lecture du loopback (`playback.<bus>`).
    Bus { node: String },
}

impl StripSource {
    /// Noeud d'ou part un envoi vers une sortie A1..An.
    pub fn output_point(&self) -> String {
        match self {
            StripSource::Gated { fx_node } => fx_node.clone(),
            StripSource::Positioned { pan_node } => pan_node.clone(),
            // Par `monitor_src` : ce nom est celui que `create_bus` donne au
            // loopback, il ne doit exister qu'a un seul endroit.
            StripSource::Mic { node } => audio::monitor_src(node, true),
            StripSource::Bus { node } => audio::monitor_src(node, false),
        }
    }

    /// Le MEME point que pour une sortie, y compris pour un bus.
    ///
    /// Les ports monitor d'un sink sont PRE-fader : PipeWire leur applique
    /// `monitorVolumes`, distinct de `channelVolumes`, que le fader ne touche pas.
    /// Un bus partant de son noeud brut envoyait donc a plein niveau pendant que le
    /// fader affichait 28 %. Le loopback, lui, lit APRES le volume.
    pub fn mic_point(&self) -> String {
        self.output_point()
    }

    /// Les noeuds depuis lesquels un envoi vers le micro virtuel peut EXISTER dans
    /// le graphe, pour lire l'etat du bouton.
    ///
    /// Deux pour un bus : le point d'aujourd'hui, et l'ancien, qu'une session
    /// precedente a pu laisser en place. Sans quoi une mise a jour eteindrait le
    /// bouton alors que le son passe toujours.
    pub fn mic_points(&self) -> Vec<String> {
        match self {
            StripSource::Bus { node } => vec![self.mic_point(), node.clone()],
            _ => vec![self.mic_point()],
        }
    }
}

/// Interroge le disque : un gate/une matrice sont consideres crees si leur conf
/// existe.
pub fn resolve(node_name: &str, is_source: bool) -> StripSource {
    resolve_with(
        node_name,
        is_source,
        is_source && fx::is_created(node_name),
        is_source && panmix::is_created(node_name),
    )
}

/// Variante sans I/O, pour les tests. `gated`/`positioned` sont ignores pour un
/// bus, qui n'a ni l'un ni l'autre. Priorite a `gated` si les deux sont vrais —
/// un cas qui ne devrait jamais se produire (exclusion mutuelle cote UI), mais
/// mieux vaut une priorite explicite qu'un etat indefini.
fn resolve_with(node_name: &str, is_source: bool, gated: bool, positioned: bool) -> StripSource {
    match (is_source, gated, positioned) {
        (true, true, _) => StripSource::Gated {
            fx_node: fx::fx_node(node_name),
        },
        (true, false, true) => StripSource::Positioned {
            pan_node: panmix::pan_node(node_name),
        },
        (true, false, false) => StripSource::Mic {
            node: node_name.to_string(),
        },
        (false, ..) => StripSource::Bus {
            node: node_name.to_string(),
        },
    }
}

/// L'etat des boutons A1..An / B1..Bn d'un strip, dans l'ordre des emplacements.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveSends {
    pub outputs: Vec<bool>,
    pub mics: Vec<bool>,
}

impl ActiveSends {
    /// Eteint si l'emplacement n'existe pas.
    pub fn output(&self, i: usize) -> bool {
        self.outputs.get(i).copied().unwrap_or(false)
    }

    /// Eteint si l'emplacement n'existe pas.
    pub fn mic(&self, i: usize) -> bool {
        self.mics.get(i).copied().unwrap_or(false)
    }
}

/// Lit l'etat des boutons dans un instantane du graphe. Un seul calcul pour
/// `rebuild` et `sync`, qui posaient la meme question avec deux codes differents.
pub fn active_sends(
    node_name: &str,
    is_source: bool,
    links: &HashSet<(String, String)>,
    slots: &Config,
) -> ActiveSends {
    let src = resolve(node_name, is_source);
    let out = src.output_point();
    // Un emplacement libre n'est relie a rien : la paire ne peut pas exister.
    ActiveSends {
        outputs: slots
            .outputs
            .iter()
            .map(|dst| links.contains(&(out.clone(), dst.clone())))
            .collect(),
        mics: slots
            .mics
            .iter()
            .map(|dst| {
                src.mic_points()
                    .into_iter()
                    .any(|s| links.contains(&(s, dst.clone())))
            })
            .collect(),
    }
}

/// `channel` designe le canal du micro a envoyer, ignore pour un bus (deja
/// stereo), pour un micro gate (le canal a ete choisi a la capture du
/// filter-chain) et pour un micro positionne (`pan.<micro>` est deja un flux
/// stereo complet). `pan` : panoramique DUR sur la destination stereo (-1
/// gauche, 0 centre, 1 droite), sans objet dans ces deux derniers cas pour la
/// meme raison.
pub fn send_to_output(node_name: &str, is_source: bool, channel: i32, pan: i32, dst: &str, on: bool) {
    // Une tranche ne s'envoie jamais vers elle-meme. L'ecran l'interdit deja, mais
    // il n'est pas le seul chemin : changer de sortie et appliquer un profil passent
    // aussi par ici. Le garde-fou appartient a la seule fonction que TOUS les envois
    // traversent.
    if node_name == dst {
        return;
    }
    match resolve(node_name, is_source) {
        StripSource::Gated { fx_node } => audio::route_fx_mono(&fx_node, dst, pan, on),
        // Deja un vrai flux stereo : un lien noeud a noeud suffit, PipeWire
        // assortit lui-meme les canaux — meme raisonnement qu'un bus.
        StripSource::Positioned { pan_node } => audio::set_link(&pan_node, dst, on),
        _ => audio::route_to_output(node_name, is_source, channel, pan, dst, on),
    }
}

pub fn send_to_mic(node_name: &str, is_source: bool, channel: i32, pan: i32, dst: &str, on: bool) {
    match resolve(node_name, is_source) {
        StripSource::Gated { fx_node } => audio::route_fx_mono(&fx_node, dst, pan, on),
        StripSource::Positioned { pan_node } => audio::set_link(&pan_node, dst, on),
        StripSource::Mic { .. } => audio::route_mic_to_mic(node_name, channel, pan, dst, on),
        StripSource::Bus { .. } => audio::route_bus_to_mic(node_name, dst, on),
    }
}

/// Avec gate ou matrice de positionnement : seule la capture bouge, les
/// destinations pointent deja sur `fx.<micro>`/`pan.<micro>` et n'ont pas besoin
/// d'etre retouchees — le canal ne se choisit qu'a la capture. Sinon : chaque
/// envoi actif est coupe puis refait avec le nouveau canal (panoramique courant
/// inchange) — d'ou le besoin d'`active`.
pub fn change_mic_channel(node_name: &str, channel: i32, pan: i32, active: ActiveSends, slots: &Config) {
    match resolve(node_name, true) {
        StripSource::Gated { .. } => fx::relink_mic_channel(node_name, channel),
        StripSource::Positioned { .. } => panmix::relink_channel(node_name, channel),
        _ => resend_mic(node_name, channel, pan, &active, slots),
    }
}

/// Le pendant pour le panoramique — n'a PAS la meme prise selon la source. Un
/// micro gate n'a rien a refaire cote capture (elle ignore le panoramique), mais
/// ses envois DEPUIS `fx.<micro>` doivent l'etre : c'est la seule des deux
/// operations qui les retouche pour un micro gate. Inaccessible pour un micro
/// positionne : le bouton panoramique est masque cote UI tant que `stereo` est
/// actif (`pan.<micro>` a son propre positionnement continu, `panmix::set_positions`).
pub fn change_pan(node_name: &str, channel: i32, pan: i32, active: ActiveSends, slots: &Config) {
    if let StripSource::Gated { fx_node } = resolve(node_name, true) {
        let dests = slots.outputs.iter().enumerate().filter(|(i, _)| active.output(*i))
            .chain(slots.mics.iter().enumerate().filter(|(i, _)| active.mic(*i)));
        for (_, dst) in dests {
            audio::route_fx_mono(&fx_node, dst, pan, false);
            audio::route_fx_mono(&fx_node, dst, pan, true);
        }
        return;
    }
    resend_mic(node_name, channel, pan, &active, slots);
}

fn resend_mic(node_name: &str, channel: i32, pan: i32, active: &ActiveSends, slots: &Config) {
    for (i, dst) in slots.outputs.iter().enumerate() {
        if active.output(i) {
            resend_output(node_name, channel, pan, dst);
        }
    }
    for (i, dst) in slots.mics.iter().enumerate() {
        if active.mic(i) {
            audio::route_mic_to_mic(node_name, channel, pan, dst, false);
            audio::route_mic_to_mic(node_name, channel, pan, dst, true);
        }
    }
}

fn resend_output(node_name: &str, channel: i32, pan: i32, dst: &str) {
    audio::route_to_output(node_name, true, channel, pan, dst, false);
    audio::route_to_output(node_name, true, channel, pan, dst, true);
}

#[cfg(test)]
#[path = "tests/routing.rs"]
mod tests;
