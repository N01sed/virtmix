//! Les peripheriques presents sur la machine, via `pactl`.
//!
//! L'appli demande a PipeWire ce qui existe ici et maintenant ; l'utilisateur
//! choisit ses sorties A1..An et ses entrees IN 1..3 dedans.

use super::cmd;
use crate::config::{Device, Hardware};

/// Ce que la machine expose, releve d'un coup. Les quatre appels a `pactl` sont
/// faits ensemble : `config::resolve` les veut coherents entre eux, et les repartir
/// finissait par en oublier un.
///
/// `exclure` est le micro virtuel : il est la DESTINATION de la table, la decision
/// vient donc du domaine et non d'ici.
pub fn hardware(exclure: &str) -> Hardware {
    Hardware {
        outputs: outputs(),
        default_output: default_output(),
        inputs: inputs(exclure),
        default_input: default_input(),
    }
}

/// Dans l'ordre ou PipeWire les donne.
pub fn outputs() -> Vec<Device> {
    parse_sinks(&cmd::capture("pactl", &["list", "sinks"]))
}

/// Premier candidat pour A1 sur une machine neuve.
pub fn default_output() -> String {
    cmd::capture("pactl", &["get-default-sink"]).trim().to_string()
}

/// Ni les monitors de sink (des retours de sortie, pas des entrees), ni `exclure`
/// — le micro virtuel, que l'appelant designe.
pub fn inputs(exclure: &str) -> Vec<Device> {
    parse_devices(
        &cmd::capture("pactl", &["list", "sources"]),
        "Source #",
        |n| n.ends_with(".monitor") || n == exclure,
    )
}

/// Une propriete `cle = "valeur"` de `pactl list`. La comparaison porte sur la
/// ligne ENTIERE : le `filter.smart.target` d'un nœud Bluetooth contient lui aussi
/// le texte `bluez5.loopback`, avec la valeur inverse.
fn prop_value<'a>(line: &'a str, cle: &str) -> Option<&'a str> {
    line.strip_prefix(cle)?
        .strip_prefix(" = ")
        .map(|v| v.trim_matches('"'))
}

/// Premier candidat pour IN 1.
pub fn default_input() -> String {
    cmd::capture("pactl", &["get-default-source"]).trim().to_string()
}

/// Par `pactl` et non par le registry natif : celui-ci se remplit de facon
/// asynchrone, et une liste vide ferait passer TOUS les micros pour disparus.
pub fn sources() -> Vec<String> {
    parse_sources(&cmd::capture("pactl", &["list", "short", "sources"]))
}

/// Des deux cotes : un micro virtuel est une source, un bus est un sink, et ni
/// l'un ni l'autre ne doit etre cree par-dessus un nom deja pris.
pub fn node_exists(node_name: &str) -> bool {
    let listed = |kind: &str| cmd::capture("pactl", &["list", "short", kind]);
    has_node(&format!("{}{}", listed("sources"), listed("sinks")), node_name)
}

/// 2e champ de `pactl list short`. Comparaison exacte, pour ne pas confondre
/// `micro-virtuel` et `micro-virtuel.monitor`.
fn has_node(text: &str, node_name: &str) -> bool {
    text.lines()
        .filter_map(|l| l.split('\t').nth(1))
        .any(|n| n == node_name)
}

/// `node.name` en 2e champ. Un monitor de sink n'est pas une entree.
fn parse_sources(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.split('\t').nth(1))
        .filter(|n| !n.ends_with(".monitor"))
        .map(str::to_string)
        .collect()
}

/// Un bus, pas une sortie physique : l'envoyer en A1 reviendrait a le router sur
/// lui-meme.
fn is_bus_sink(name: &str) -> bool {
    name.starts_with("sink.")
}

fn parse_sinks(text: &str) -> Vec<Device> {
    parse_devices(text, "Sink #", is_bus_sink)
}

/// La forme LONGUE de `pactl list` : elle seule porte le libelle affiche. Un
/// peripherique sans description retombe sur son nom.
///
/// `ecarter` decide de ce qui n'a rien a faire dans la liste.
fn parse_devices(text: &str, entete: &str, ecarter: impl Fn(&str) -> bool) -> Vec<Device> {
    let mut out: Vec<Device> = Vec::new();
    let mut name: Option<String> = None;
    let mut description: Option<String> = None;
    // Le nœud interne d'un casque Bluetooth passe pour une source ordinaire. Le
    // masquer dans la rangee sans le retirer d'ici laisserait ⚙ proposer une entree
    // qui ne portera jamais rien (cf. `engine::is_plumbing`).
    let mut plumbing = false;

    // Un enregistrement se termine au suivant, ou a la fin du texte.
    let mut flush = |name: &mut Option<String>,
                     description: &mut Option<String>,
                     plumbing: &mut bool| {
        let interne = std::mem::take(plumbing);
        let Some(n) = name.take() else { return };
        let d = description.take().unwrap_or_else(|| n.clone());
        if !interne && !ecarter(&n) {
            out.push(Device {
                name: n,
                description: d,
            });
        }
    };

    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with(entete) {
            flush(&mut name, &mut description, &mut plumbing);
        } else if let Some(rest) = t.strip_prefix("Name: ") {
            name = Some(rest.trim().to_string());
        } else if let Some(rest) = t.strip_prefix("Description: ") {
            description = Some(rest.trim().to_string());
        } else if super::engine::is_plumbing(prop_value(t, "bluez5.loopback")) {
            plumbing = true;
        }
    }
    flush(&mut name, &mut description, &mut plumbing);
    out
}

#[cfg(test)]
#[path = "tests/devices.rs"]
mod tests;
