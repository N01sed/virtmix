//! Liens du graphe PipeWire, via `pw-link` : creation, suppression, et lecture de
//! l'etat courant (`graph_links`, qui alimente l'affichage des boutons A1/A2/MIC).

use std::collections::HashSet;

use super::cmd;

/// Relie (on) / detache (off) source vers destination, noeud a noeud.
///
/// Un nom vide veut dire "sortie non configuree" : il n'y a rien a relier, et
/// surtout rien a couper. Ce garde-fou dispense tous les appelants de retester.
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

/// Envoyer / retirer un bus vers un micro virtuel.
///
/// Part de `playback.<bus>` et non du noeud brut : les ports `monitor_*` d'un sink
/// sont PRE-fader (cf. `routing::StripSource::mic_point`). L'ancien lien, parti du
/// noeud brut, est coupe dans les DEUX sens du bouton : une session precedente a pu
/// le laisser, et il enverrait le bus a plein niveau en plus du nouveau.
pub fn route_bus_to_mic(node_name: &str, dst_node: &str, on: bool) {
    let src = post_fader_node(node_name);
    if src != node_name {
        set_link(node_name, dst_node, false);
    }
    set_link(&src, dst_node, on);
}

/// Le noeud d'un bus qui porte son audio APRES le fader : `playback.<bus>` s'il
/// existe, le noeud lui-meme sinon — tout ce qui s'affiche comme un bus n'est pas
/// un loopback (la sortie principale, une sortie materielle). Le monitor, meme
/// pre-fader, vaut mieux que pas de son.
fn post_fader_node(node_name: &str) -> String {
    let playback = monitor_src(node_name, false);
    if node_ports("-o", &playback).is_empty() {
        node_name.to_string()
    } else {
        playback
    }
}

/// Nombre de canaux d'entree d'un micro (12 pour l'iD14 en profil pro, 2 en stereo).
pub fn source_channel_count(node_name: &str) -> i32 {
    node_ports("-o", node_name).len() as i32
}

/// Noeud dont la sortie porte l'audio d'un strip vers une sortie physique : le
/// noeud lui-meme pour un micro, `playback.<bus>` pour un bus.
pub fn monitor_src(node_name: &str, is_source: bool) -> String {
    if is_source {
        node_name.to_string()
    } else {
        format!("playback.{node_name}")
    }
}

/// Ports d'un noeud dans l'ordre. `dir` = "-o" (sorties) ou "-i" (entrees).
pub(crate) fn node_ports(dir: &str, node: &str) -> Vec<String> {
    parse_node_ports(&cmd::capture("pw-link", &[dir]), node)
}

/// Retient les ports du noeud demande. Le prefixe inclut le `:` pour ne pas
/// confondre `sink.jeux` et `sink.jeux-2`.
fn parse_node_ports(text: &str, node: &str) -> Vec<String> {
    let prefix = format!("{node}:");
    text.lines()
        .map(|l| l.trim())
        .filter(|l| l.starts_with(&prefix))
        .map(|l| l.to_string())
        .collect()
}

/// Allume / coupe l'envoi d'un strip vers une sortie. Chaque sortie est
/// independante. `channel` = canal du micro a envoyer (ignore pour un bus).
pub fn route_to_output(node_name: &str, is_source: bool, channel: i32, dst_node: &str, on: bool) {
    if is_source {
        link_mic_channel(node_name, channel, dst_node, on);
    } else {
        // Bus : le loopback est deja stereo, un lien noeud a noeud suffit.
        set_link(&monitor_src(node_name, false), dst_node, on);
    }
}

/// Envoie / retire un canal precis d'un micro vers un micro virtuel, centre (L+R)
/// comme le retour casque.
pub fn route_mic_to_mic(node_name: &str, channel: i32, dst_node: &str, on: bool) {
    link_mic_channel(node_name, channel, dst_node, on);
}

/// Extinction = coupe TOUT lien micro <-> destination (nettoie les canaux
/// residuels). Allumage = prend le port `channel` (repli sur le 1er) et le double
/// sur toutes les entrees de la destination, pour l'entendre centre.
fn link_mic_channel(node_name: &str, channel: i32, dst_node: &str, on: bool) {
    if !on {
        set_link(node_name, dst_node, false);
        return;
    }
    let srcs = node_ports("-o", node_name);
    let dsts = node_ports("-i", dst_node);
    let src = srcs.get(channel.max(0) as usize).or_else(|| srcs.first());
    match (src, dsts.is_empty()) {
        (Some(src), false) => {
            for dst in dsts {
                set_link(src, &dst, true);
            }
        }
        // Repli : lien noeud a noeud si on n'enumere pas les ports.
        _ => set_link(node_name, dst_node, true),
    }
}

/// Pointe le VU-metre d'un micro sur le canal que la tranche ENVOIE.
///
/// Le flux de mesure se connecte au nœud en `AUTOCONNECT` : PipeWire le cable sur
/// les deux premiers ports, et il y reste. Un micro sur le canal 3 envoyait donc
/// `capture_AUX2` a sa destination pendant que son VU montrait toujours
/// `capture_AUX0` — on changeait de canal, le son se coupait, et le seul
/// indicateur disponible disait le contraire.
///
/// Le VU montre desormais ce que la tranche envoie : un seul canal, double sur les
/// deux entrees du flux, comme partout ailleurs pour une source.
///
/// Sans effet tant que le flux n'a pas ses ports — il vient d'etre cree, PipeWire
/// ne l'a pas encore negocie. Les liens de l'autoconnect restent alors en place et
/// la reconstruction suivante corrige.
pub fn meter_channel(node_name: &str, node_id: u32, channel: i32) {
    let meter = super::engine::meter_node_name(node_id);
    let dsts = node_ports("-i", &meter);
    if dsts.is_empty() {
        return;
    }
    let srcs = node_ports("-o", node_name);
    let Some(src) = srcs.get(channel.max(0) as usize).or_else(|| srcs.first()) else {
        return;
    };
    // Deja au bon endroit : ne rien defaire, sinon chaque reconstruction ferait
    // clignoter le VU le temps de refaire ses liens.
    let deja: Vec<String> = dsts.iter().map(|d| format!("{src} -> {d}")).collect();
    if links_from(src, &meter) == deja.len() && !deja.is_empty() {
        return;
    }
    set_link(node_name, &meter, false);
    for dst in dsts {
        set_link(src, &dst, true);
    }
}

/// Combien de liens partent de ce PORT vers ce nœud.
fn links_from(src_port: &str, dst_node: &str) -> usize {
    count_links(&cmd::capture("pw-link", &["-l"]), src_port, dst_node)
}

/// Pure : `pw-link -l` liste chaque source suivie de ses destinations indentees
/// (« |-> »). On compte celles qui appartiennent au nœud demande.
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

/// Relie / detache la sortie d'un filter-chain fx vers une destination. Comme
/// `link_mic_channel` sans selection de canal : le filter-chain n'a qu'un port de
/// sortie, le canal ayant deja ete choisi a la capture.
pub fn route_fx_mono(fx_node: &str, dst_node: &str, on: bool) {
    if !on {
        set_link(fx_node, dst_node, false);
        return;
    }
    let srcs = node_ports("-o", fx_node);
    let dsts = node_ports("-i", dst_node);
    if let Some(src) = srcs.first() {
        for dst in &dsts {
            set_link(src, dst, true);
        }
    }
}

/// Etat du graphe : les paires (noeud source, noeud destination) reliees. Sert a
/// allumer les boutons A1..An et B1..Bn. Nos propres streams de metering
/// (`virtmix.meter.*`) sont ignores.
pub fn graph_links() -> HashSet<(String, String)> {
    parse_graph_links(&cmd::capture("pw-link", &["-l"]))
}

/// Parse `pw-link -l` : entete de port au niveau 0, puis "|-> dst" pour ses sorties.
pub(crate) fn parse_graph_links(text: &str) -> HashSet<(String, String)> {
    let mut set = HashSet::new();
    let mut src: Option<String> = None; // noeud du port courant s'il porte une sortie gauche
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
            // Entete "<node>:<port>" : on ne retient que le noeud source. Le type
            // et le nombre de ports importent peu — on ne teste que l'appartenance
            // d'une paire (source, destination) a l'ensemble, les doublons sont
            // absorbes.
            src = node_of(t);
        }
    }
    set
}

/// Le noeud d'un identifiant "<node>:<port>". Decoupe sur le DERNIER ':' : un
/// node.name peut en contenir un, jamais un nom de port.
fn node_of(port_id: &str) -> Option<String> {
    let (node, _port) = port_id.rsplit_once(':')?;
    (!node.is_empty()).then(|| node.to_string())
}

#[cfg(test)]
#[path = "tests/links.rs"]
mod tests;
