//! Liens du graphe PipeWire, via `pw-link` : creation, suppression, et lecture de
//! l'etat courant (`graph_links`, qui alimente l'affichage des boutons A1/A2/MIC).

use std::collections::HashSet;
use std::process::Command;

use super::cmd;

/// Un nom vide veut dire "emplacement libre" : rien a relier, et surtout rien a
/// couper. Ce garde-fou dispense tous les appelants de retester.
pub fn set_link(src_node: &str, dst_node: &str, on: bool) {
    if src_node.is_empty() || dst_node.is_empty() {
        return;
    }
    if on {
        cmd::run("pw-link", &[src_node, dst_node]);
    } else {
        cmd::run("pw-link", &["-d", src_node, dst_node]);
    }
}

/// Part de `playback.<bus>`, les ports monitor d'un sink etant PRE-fader (cf.
/// `routing::StripSource::mic_point`). L'ancien lien est coupe dans les DEUX sens
/// du bouton : une session precedente a pu le laisser, et il enverrait le bus a
/// plein niveau en plus du nouveau.
pub fn route_bus_to_mic(node_name: &str, dst_node: &str, on: bool) {
    let src = post_fader_node(node_name);
    if src != node_name {
        set_link(node_name, dst_node, false);
    }
    set_link(&src, dst_node, on);
}

/// L'audio d'un bus APRES le fader : `playback.<bus>` s'il existe, le noeud sinon —
/// tout ce qui s'affiche comme un bus n'est pas un loopback. Le monitor, meme
/// pre-fader, vaut mieux que pas de son.
fn post_fader_node(node_name: &str) -> String {
    let playback = monitor_src(node_name, false);
    if node_ports("-o", &playback).is_empty() {
        node_name.to_string()
    } else {
        playback
    }
}

/// Nombre de canaux d'un micro (12 pour l'iD14 en profil pro, 2 en stereo).
pub fn source_channel_count(node_name: &str) -> i32 {
    node_ports("-o", node_name).len() as i32
}

/// Le noeud lui-meme pour un micro, `playback.<bus>` pour un bus.
pub fn monitor_src(node_name: &str, is_source: bool) -> String {
    if is_source {
        node_name.to_string()
    } else {
        format!("playback.{node_name}")
    }
}

/// `dir` = "-o" (sorties) ou "-i" (entrees).
pub(crate) fn node_ports(dir: &str, node: &str) -> Vec<String> {
    parse_node_ports(&cmd::capture("pw-link", &[dir]), node)
}

/// Le prefixe inclut le `:` pour ne pas confondre `sink.jeux` et `sink.jeux-2`.
fn parse_node_ports(text: &str, node: &str) -> Vec<String> {
    let prefix = format!("{node}:");
    text.lines()
        .map(str::trim)
        .filter(|l| l.starts_with(&prefix))
        .map(ToString::to_string)
        .collect()
}

/// `channel` = canal du micro a envoyer, ignore pour un bus.
pub fn route_to_output(node_name: &str, is_source: bool, channel: i32, pan: i32, dst_node: &str, on: bool) {
    if is_source {
        link_mic_channel(node_name, channel, pan, dst_node, on);
    } else {
        // Bus : le loopback est deja stereo, un lien noeud a noeud suffit. Pas de
        // panoramique sur un bus : il est deja stereo, "centrer" n'a pas de sens.
        set_link(&monitor_src(node_name, false), dst_node, on);
    }
}

/// Un canal precis d'un micro vers un micro virtuel, panoramique par `pan`.
pub fn route_mic_to_mic(node_name: &str, channel: i32, pan: i32, dst_node: &str, on: bool) {
    link_mic_channel(node_name, channel, pan, dst_node, on);
}

/// Extinction = coupe TOUT lien micro <-> destination, ce qui nettoie les canaux
/// residuels. Allumage = le port `channel` (repli sur le 1er), branche sur la
/// PAIRE stereo de la destination selon `pan` : centre = les deux (comportement
/// historique), gauche/droite = un seul cote — le panoramique DUR, pas de gain
/// intermediaire, juste le choix du port.
fn link_mic_channel(node_name: &str, channel: i32, pan: i32, dst_node: &str, on: bool) {
    if !on {
        set_link(node_name, dst_node, false);
        return;
    }
    let srcs = node_ports("-o", node_name);
    let dsts = node_ports("-i", dst_node);
    let src = srcs.get(channel.max(0) as usize).or_else(|| srcs.first());
    match (src, dsts.is_empty()) {
        (Some(src), false) => {
            for dst in stereo_pair(&dsts, pan) {
                set_link(src, dst, true);
            }
        }
        // Repli : lien noeud a noeud si on n'enumere pas les ports.
        _ => set_link(node_name, dst_node, true),
    }
}

/// La paire de ports SOURCE a connecter pour capter une vraie stereo, pure et
/// donc testable sans `pw-link` : `channel` (repli sur le premier port de la
/// liste) et son voisin `channel + 1` — ou `channel` en double si la source n'a
/// pas de second port. Utilisee par `panmix::link_stereo_into` pour cabler la
/// capture de la matrice de positionnement (bouton ST) ; le panoramique
/// classique (`link_mic_channel`/`stereo_pair`) ne s'en sert pas, il ne choisit
/// jamais qu'UN port source.
pub(crate) fn stereo_sources(srcs: &[String], channel: i32) -> Option<(&String, &String)> {
    let base = channel.max(0) as usize;
    let gauche = srcs.get(base).or_else(|| srcs.first())?;
    let droite = srcs.get(base + 1).unwrap_or(gauche);
    Some((gauche, droite))
}

/// Au plus les DEUX premiers ports d'une destination, filtres par le panoramique :
/// `pan` < 0 = gauche seule, > 0 = droite seule, 0 = les deux (centre, comportement
/// historique). "Centrer" ou "panoramiquer" un canal source unique se joue donc sur
/// une paire stereo, jamais sur tous les ports d'un peripherique "pro audio" qui en
/// expose davantage (AUX0..AUXn, l'iD14 en a douze). Sans cette borne, envoyer un
/// micro mono directement sur une telle sortie — un cas reel : une tranche source
/// orpheline gardait ses envois vers l'iD14 — fanait le meme canal sur tous les
/// AUX, mono et incomplet (le second n'etant jamais cable). Un seul port dispo
/// (destination deja mono) : le panoramique n'a pas de prise, on le cable quand
/// meme plutot que de le rendre muet.
fn stereo_pair(dsts: &[String], pan: i32) -> &[String] {
    let paire = &dsts[..dsts.len().min(2)];
    if paire.len() < 2 {
        return paire;
    }
    match pan {
        p if p < 0 => &paire[..1],
        p if p > 0 => &paire[1..],
        _ => paire,
    }
}

/// Pointe le VU-metre d'un micro sur le(s) canal(aux) que la tranche ENVOIE.
///
/// Le flux de mesure se connecte au nœud en `AUTOCONNECT` : PipeWire le cable sur
/// les deux premiers ports et il y reste, si bien qu'un micro sur le canal 3
/// envoyait `AUX2` pendant que son VU montrait `AUX0`.
///
/// `stereo` : les deux ports du flux de mesure recoivent chacun un canal DISTINCT
/// (`channel` et son voisin) au lieu du meme canal duplique — sans quoi le VU
/// d'une tranche en mode stereo (bouton ST) ne montrait jamais que la moitie du
/// signal, l'autre canal capte restant invisible.
///
/// Sans effet tant que le flux n'a pas ses ports : PipeWire ne les a pas encore
/// negocies, la reconstruction suivante corrigera.
pub fn meter_channel(node_name: &str, node_id: u32, channel: i32, stereo: bool) {
    let meter = super::engine::meter_node_name(node_id);
    let dsts = node_ports("-i", &meter);
    if dsts.is_empty() {
        return;
    }
    let srcs = node_ports("-o", node_name);

    if stereo {
        let Some((gauche, droite)) = stereo_sources(&srcs, channel) else { return };
        let Some(d0) = dsts.first() else { return };
        // Deja au bon endroit : refaire les liens ferait clignoter le VU a
        // chaque reconstruction.
        if links_from(gauche, &meter) + links_from(droite, &meter) == dsts.len().min(2) {
            return;
        }
        set_link(node_name, &meter, false);
        set_link(gauche, d0, true);
        if let Some(d1) = dsts.get(1) {
            set_link(droite, d1, true);
        }
        return;
    }

    let Some(src) = srcs.get(channel.max(0) as usize).or_else(|| srcs.first()) else {
        return;
    };
    let deja: Vec<String> = dsts.iter().map(|d| format!("{src} -> {d}")).collect();
    if links_from(src, &meter) == deja.len() && !deja.is_empty() {
        return;
    }
    set_link(node_name, &meter, false);
    for dst in dsts {
        set_link(src, &dst, true);
    }
}

fn links_from(src_port: &str, dst_node: &str) -> usize {
    count_links(&cmd::capture("pw-link", &["-l"]), src_port, dst_node)
}

/// `pw-link -l` liste chaque source suivie de ses destinations indentees (« |-> »).
/// On compte celles qui appartiennent au nœud demande.
fn count_links(listing: &str, src_port: &str, dst_node: &str) -> usize {
    let prefixe = format!("{dst_node}:");
    let mut dans_le_bloc = false;
    let mut n = 0;
    for line in listing.lines() {
        let t = line.trim();
        if let Some(dst) = t.strip_prefix("|-> ") {
            if dans_le_bloc && dst.trim().starts_with(&prefixe) {
                n += 1;
            }
        } else if !line.starts_with(' ') && !line.starts_with('\t') {
            dans_le_bloc = t == src_port;
        }
    }
    n
}

/// Comme `link_mic_channel` sans selection de canal : le filter-chain n'a qu'un
/// port de sortie, le canal ayant ete choisi a la capture. Le panoramique, lui,
/// reste pertinent : c'est la destination qui decide, pas la source.
pub fn route_fx_mono(fx_node: &str, dst_node: &str, pan: i32, on: bool) {
    if !on {
        set_link(fx_node, dst_node, false);
        return;
    }
    let srcs = node_ports("-o", fx_node);
    let dsts = node_ports("-i", dst_node);
    if let Some(src) = srcs.first() {
        for dst in stereo_pair(&dsts, pan) {
            set_link(src, dst, true);
        }
    }
}

/// Les paires (source, destination) reliees, qui allument les boutons A1..An et
/// B1..Bn. Nos propres flux de mesure sont ignores.
pub fn graph_links() -> HashSet<(String, String)> {
    parse_graph_links(&cmd::capture("pw-link", &["-l"]))
}

/// Entete de port au niveau 0, puis "|-> dst" pour ses sorties.
pub(crate) fn parse_graph_links(text: &str) -> HashSet<(String, String)> {
    let mut set = HashSet::new();
    let mut src: Option<String> = None;
    for line in text.lines() {
        let t = line.trim();
        if let Some(dst_port) = t.strip_prefix("|-> ") {
            if let (Some(s), Some(dst)) = (&src, node_of(dst_port)) {
                if !dst.starts_with("virtmix.meter") {
                    set.insert((s.clone(), dst));
                }
            }
        } else if t.starts_with("|<- ") {
            // Entree : sans interet ici.
        } else if !t.is_empty() {
            // Entete "<node>:<port>" : seul le noeud compte, les doublons de ports
            // sont absorbes par l'ensemble.
            src = node_of(t);
        }
    }
    set
}

/// Decoupe sur le DERNIER ':' : un `node.name` peut en contenir un, jamais un nom
/// de port.
fn node_of(port_id: &str) -> Option<String> {
    let (node, _port) = port_id.rsplit_once(':')?;
    (!node.is_empty()).then(|| node.to_string())
}

/// L'id courant d'un noeud, par son `node.name`. Les ids changent a chaque
/// (re)creation : pas de cache possible. Partage par `fx::control` et `panmix`,
/// les deux pilotant un filter-chain vivant via `pw-cli set-param`/`enum-params`.
pub(crate) fn find_node_id(name: &str) -> Option<u32> {
    let out = Command::new("pw-dump").output().ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    v.as_array()?.iter().find_map(|o| {
        if o.get("type")?.as_str()? != "PipeWire:Interface:Node" {
            return None;
        }
        let props = o.get("info")?.get("props")?;
        if props.get("node.name")?.as_str()? == name {
            o.get("id")?.as_u64().map(|x| x as u32)
        } else {
            None
        }
    })
}

#[cfg(test)]
#[path = "tests/links.rs"]
mod tests;
