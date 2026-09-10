//! Le cote GRAPHE de la chaine : relever ce qu'un micro alimente avant d'y
//! toucher, et rebrancher apres.

use crate::audio;
use crate::config::Config;

use super::chain::{capture_node, fx_node};

/// Destinations du micro brut, relevees AVANT la creation pour etre migrees apres.
pub fn snapshot_dests(node_name: &str, slots: &Config) -> Vec<String> {
    dests_of(node_name, slots)
}

/// Le pendant pour la suppression : a rebrancher sur le micro brut une fois le
/// gate parti.
pub fn snapshot_fx_dests(node_name: &str, slots: &Config) -> Vec<String> {
    dests_of(&fx_node(node_name), slots)
}

/// Les destinations de l'appli (A1..An, B1..Bn) actuellement alimentees par un
/// noeud. Un emplacement libre n'en est pas une.
fn dests_of(src_node: &str, slots: &Config) -> Vec<String> {
    let candidates: Vec<String> = slots
        .mics
        .iter()
        .chain(slots.outputs.iter())
        .filter(|d| !d.is_empty())
        .cloned()
        .collect();
    dests_among(src_node, &audio::graph_links(), &candidates)
}

/// Celles de `candidates` que `src_node` alimente reellement, dans l'ordre donne.
fn dests_among(
    src_node: &str,
    links: &std::collections::HashSet<(String, String)>,
    candidates: &[String],
) -> Vec<String> {
    candidates
        .iter()
        .filter(|dst| links.contains(&(src_node.to_string(), (*dst).clone())))
        .cloned()
        .collect()
}

/// Cable la capture et migre les destinations relevees vers `fx.<node_name>`. A
/// appeler apres le redemarrage du service, le temps qu'il recharge la conf.
pub fn finish_setup(node_name: &str, channel: i32, pan: i32, active_dests: &[String]) {
    let cap = capture_node(node_name);
    let fxn = fx_node(node_name);
    link_channel_into(node_name, channel, &cap);
    for dst in active_dests {
        audio::set_link(node_name, dst, false);
        audio::route_fx_mono(&fxn, dst, pan, true);
    }
}

/// Le pendant de `finish_setup` : sans lui, supprimer un gate rendrait le micro
/// muet partout.
pub fn finish_removal(node_name: &str, channel: i32, pan: i32, dests: &[String]) {
    for dst in dests {
        audio::route_to_output(node_name, true, channel, pan, dst, true);
    }
}

/// Ne recable que la capture : les destinations pointent deja durablement sur
/// `fx.<node_name>`.
pub fn relink_mic_channel(node_name: &str, channel: i32) {
    let cap = capture_node(node_name);
    audio::set_link(node_name, &cap, false);
    link_channel_into(node_name, channel, &cap);
}

/// Le port `channel` du micro (repli sur le premier) vers l'unique entree mono de
/// `dst_node`.
fn link_channel_into(node_name: &str, channel: i32, dst_node: &str) {
    let srcs = audio::node_ports("-o", node_name);
    let dsts = audio::node_ports("-i", dst_node);
    let src = srcs.get(channel.max(0) as usize).or_else(|| srcs.first());
    if let (Some(src), Some(dst)) = (src, dsts.first()) {
        audio::set_link(src, dst, true);
    }
}

#[cfg(test)]
#[path = "../tests/fx/graph.rs"]
mod tests;
