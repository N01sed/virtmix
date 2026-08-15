//! Ou part le signal d'un strip, et comment l'envoyer quelque part.
//!
//! C'est la partie la plus subtile du projet : selon qu'un strip est un bus, un
//! micro brut ou un micro dont le gate a ete cree, le lien ne part pas du meme
//! noeud — et le point de depart n'est meme pas le meme selon la destination
//! (une sortie A1/A2, ou le micro virtuel).
//!
//! Ce module est le seul endroit qui connait cette regle. Tout le reste (les
//! callbacks de l'UI, la reconstruction des modeles) passe par `resolve` et les
//! deux fonctions d'envoi, au lieu de rejouer le branchement a la main.

use std::collections::HashSet;

use crate::audio;
use crate::fx;

/// D'ou part le signal d'un strip, et donc ou brancher ses liens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StripSource {
    /// Micro dont le filter-chain (gate) a ete cree : tout part de `fx.<micro>`,
    /// vers n'importe quelle destination. La bascule est definitive — une fois le
    /// gate cree il n'est jamais detruit, cf. `fx.rs`.
    Gated { fx_node: String },
    /// Micro sans gate : tout part du noeud brut, dont les ports `capture_*` sont
    /// des sorties.
    Mic { node: String },
    /// Bus : tout part du noeud de lecture du loopback (`playback.<bus>`), vers
    /// n'importe quelle destination.
    Bus { node: String },
}

impl StripSource {
    /// Noeud d'ou part un envoi vers une sortie A1..An.
    pub fn output_point(&self) -> String {
        match self {
            StripSource::Gated { fx_node } => fx_node.clone(),
            // Passe par `monitor_src` plutot que de reformer "playback.<bus>" ici :
            // ce nom est celui que `create_bus` donne au loopback, il ne doit exister
            // qu'a un seul endroit.
            StripSource::Mic { node } => audio::monitor_src(node, true),
            StripSource::Bus { node } => audio::monitor_src(node, false),
        }
    }

    /// Noeud d'ou part un envoi vers le micro virtuel — **le meme que pour une
    /// sortie**, y compris pour un bus.
    ///
    /// Un bus partait jusqu'ici de son noeud brut, donc de ses ports `monitor_*`.
    /// Or **les ports monitor d'un sink sont PRE-fader** : PipeWire leur applique
    /// `monitorVolumes`, un tableau distinct de `channelVolumes` que le fader ne
    /// touche pas, et qui vaut 1.0 tant que le noeud n'a pas ete cree avec
    /// `monitor.channel-volumes = true`. Le son partait donc a plein niveau vers le
    /// micro virtuel pendant que le fader affichait 28 %.
    ///
    /// Mesure sur `sink.musique`, fader a 28 % (`channelVolumes = 0.28³ = 0.0215`,
    /// `monitorVolumes = 1.0`), tonalite d'entree a −12 dBFS :
    ///
    /// | point de depart | niveau mesure |
    /// |---|---|
    /// | `sink.musique` (monitor) | **−11,2 dBFS** — le fader ne l'atteint pas |
    /// | `playback.sink.musique` | −38,8 dBFS |
    ///
    /// Le loopback, lui, lit APRES le volume : partir de la donne au micro virtuel
    /// exactement ce que la sortie A1 recoit, ce qui est la seule chose que
    /// l'utilisateur puisse prevoir. C'est aussi ce qui fait disparaitre la seule
    /// asymetrie de cette table.
    pub fn mic_point(&self) -> String {
        self.output_point()
    }

    /// Tous les noeuds depuis lesquels un envoi vers le micro virtuel peut EXISTER
    /// dans le graphe, pour lire l'etat du bouton.
    ///
    /// Deux, et seulement pour un bus. Le premier est celui d'aujourd'hui ; le
    /// second est l'ancien point de depart, que les sessions precedentes ont pu
    /// laisser en place — un utilisateur qui met a jour ne doit pas voir son bouton
    /// → MIC s'eteindre alors que le son passe toujours. `route_bus_to_mic` coupe
    /// l'ancien lien des qu'on touche au bouton.
    pub fn mic_points(&self) -> Vec<String> {
        match self {
            StripSource::Bus { node } => vec![self.mic_point(), node.clone()],
            _ => vec![self.mic_point()],
        }
    }
}

/// Resout le point de depart d'un strip (interroge le disque : le gate d'un micro
/// est considere cree si son fichier de conf existe, cf. `fx::is_created`).
pub fn resolve(node_name: &str, is_source: bool) -> StripSource {
    resolve_with(node_name, is_source, is_source && fx::is_created(node_name))
}

/// Variante sans I/O, pour les tests : `gated` dit si le filter-chain de ce micro
/// existe deja. Ignore pour un bus, qui n'a jamais de gate (ca n'a de sens que sur
/// une entree).
fn resolve_with(node_name: &str, is_source: bool, gated: bool) -> StripSource {
    match (is_source, gated) {
        (true, true) => StripSource::Gated {
            fx_node: fx::fx_node(node_name),
        },
        (true, false) => StripSource::Mic {
            node: node_name.to_string(),
        },
        (false, _) => StripSource::Bus {
            node: node_name.to_string(),
        },
    }
}

/// Envois actuellement actifs d'un strip (l'etat de ses boutons A1..An / B1..Bn).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveSends {
    /// Un booleen par emplacement de sortie, dans l'ordre de `config::outputs`.
    pub outputs: Vec<bool>,
    /// Un booleen par emplacement de micro virtuel, dans l'ordre de `config::mics`.
    pub mics: Vec<bool>,
}

impl ActiveSends {
    /// L'etat du bouton de l'emplacement `i` (eteint si l'emplacement n'existe pas).
    pub fn output(&self, i: usize) -> bool {
        self.outputs.get(i).copied().unwrap_or(false)
    }

    /// L'etat du bouton du micro virtuel `i` (eteint si l'emplacement n'existe pas).
    pub fn mic(&self, i: usize) -> bool {
        self.mics.get(i).copied().unwrap_or(false)
    }
}

/// Lit l'etat des boutons A1..An / B1..Bn d'un strip dans un instantane du graphe
/// (`audio::graph_links`). Resout le point de depart une seule fois : c'est la meme
/// reponse pour `rebuild` (construction des strips) et pour `sync` (rafraichissement),
/// qui calculaient jusqu'ici la meme chose avec deux codes differents.
pub fn active_sends(
    node_name: &str,
    is_source: bool,
    links: &HashSet<(String, String)>,
) -> ActiveSends {
    let src = resolve(node_name, is_source);
    let out = src.output_point();
    // Un emplacement libre n'est relie a rien : la paire ne peut pas exister dans
    // le graphe, le bouton reste eteint (et sera de toute facon masque).
    ActiveSends {
        outputs: audio::outputs()
            .into_iter()
            .map(|dst| links.contains(&(out.clone(), dst)))
            .collect(),
        mics: audio::mics()
            .into_iter()
            .map(|dst| src.mic_points().into_iter().any(|s| links.contains(&(s, dst.clone()))))
            .collect(),
    }
}

/// Allume / coupe l'envoi d'un strip vers une sortie (`dst` = A1 ou A2). `channel`
/// designe le canal du micro a envoyer, ignore pour un bus (deja stereo) et pour un
/// micro gate (le canal a ete choisi en amont, a la capture du filter-chain).
pub fn send_to_output(node_name: &str, is_source: bool, channel: i32, dst: &str, on: bool) {
    // Une tranche ne s'envoie jamais vers elle-meme. L'ecran l'interdit deja
    // (`output_self` masque le bouton), mais l'ecran n'est pas le seul chemin :
    // changer de sortie ou appliquer un profil passent aussi par ici, et un
    // sous-mixage choisi comme A1 s'y retrouvait debranche de sa destination pour
    // etre boucle sur lui-meme — donc muet. Le garde-fou appartient a la seule
    // fonction que TOUS les envois traversent.
    if node_name == dst {
        return;
    }
    match resolve(node_name, is_source) {
        StripSource::Gated { fx_node } => audio::route_fx_mono(&fx_node, dst, on),
        _ => audio::route_to_output(node_name, is_source, channel, dst, on),
    }
}

/// Allume / coupe l'envoi d'un strip vers un micro virtuel (`dst` = B1, B2...).
pub fn send_to_mic(node_name: &str, is_source: bool, channel: i32, dst: &str, on: bool) {
    match resolve(node_name, is_source) {
        StripSource::Gated { fx_node } => audio::route_fx_mono(&fx_node, dst, on),
        StripSource::Mic { .. } => audio::route_mic_to_mic(node_name, channel, dst, on),
        StripSource::Bus { .. } => audio::route_bus_to_mic(node_name, dst, on),
    }
}

/// Rebranche un micro apres un changement de canal.
///
/// Avec gate : seule la capture du filter-chain bouge, les destinations pointent
/// deja durablement sur `fx.<micro>`. Sans gate : chaque envoi actif est coupe puis
/// refait sur le nouveau canal — d'ou le besoin de connaitre `active`. Couper avec
/// le NOUVEAU canal est sans risque : l'extinction coupe tout lien micro <-> destination,
/// quel que soit le canal.
pub fn change_mic_channel(node_name: &str, channel: i32, active: ActiveSends) {
    if let StripSource::Gated { .. } = resolve(node_name, true) {
        fx::relink_mic_channel(node_name, channel);
        return;
    }
    for (i, dst) in audio::outputs().into_iter().enumerate() {
        if active.output(i) {
            resend_output(node_name, channel, &dst);
        }
    }
    for (i, dst) in audio::mics().into_iter().enumerate() {
        if active.mic(i) {
            audio::route_mic_to_mic(node_name, channel, &dst, false);
            audio::route_mic_to_mic(node_name, channel, &dst, true);
        }
    }
}

fn resend_output(node_name: &str, channel: i32, dst: &str) {
    audio::route_to_output(node_name, true, channel, dst, false);
    audio::route_to_output(node_name, true, channel, dst, true);
}

#[cfg(test)]
#[path = "tests/routing.rs"]
mod tests;
