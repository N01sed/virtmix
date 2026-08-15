//! Les peripheriques de sortie presents sur la machine, via `pactl`.
//!
//! L'appli demande a PipeWire ce qui existe ici et maintenant ; l'utilisateur
//! choisit ses sorties A1..An dedans.

use super::cmd;

/// Un sink propose comme sortie A1 / A2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// `node.name` — l'identifiant stable, celui qu'on ecrit dans la config.
    pub name: String,
    /// Libelle lisible, celui qu'on montre dans le menu deroulant.
    pub description: String,
}

/// Les sinks qui peuvent servir de sortie, dans l'ordre ou PipeWire les donne.
pub fn outputs() -> Vec<Device> {
    parse_sinks(&cmd::capture("pactl", &["list", "sinks"]))
}

/// Le sink par defaut du systeme — premier candidat pour A1 sur une machine neuve.
pub fn default_output() -> String {
    cmd::capture("pactl", &["get-default-sink"]).trim().to_string()
}

/// Les `node.name` des sources presentes (micros reels et virtuels).
/// Lu par `pactl` et non par le registry natif : celui-ci se remplit de facon
/// asynchrone, et une liste vide ferait passer TOUS les micros pour disparus.
pub fn sources() -> Vec<String> {
    parse_sources(&cmd::capture("pactl", &["list", "short", "sources"]))
}

/// Ce `node.name` existe-t-il deja, d'un cote ou de l'autre ?
///
/// Des deux cotes parce que les deux appelants creent des noeuds : un micro
/// virtuel est une source, un bus est un sink, et ni l'un ni l'autre ne doit etre
/// cree en double par-dessus quelque chose qui porte deja ce nom.
pub fn node_exists(node_name: &str) -> bool {
    let listed = |kind: &str| cmd::capture("pactl", &["list", "short", kind]);
    has_node(&format!("{}{}", listed("sources"), listed("sinks")), node_name)
}

/// Cherche un `node.name` dans `pactl list short` (2e champ). Comparaison exacte,
/// pour ne pas confondre `micro-virtuel` et `micro-virtuel.monitor`.
fn has_node(text: &str, node_name: &str) -> bool {
    text.lines()
        .filter_map(|l| l.split('\t').nth(1))
        .any(|n| n == node_name)
}

/// Parse `pactl list short sources` : `node.name` en 2e champ. Les monitors de
/// sink n'ont rien a faire ici — ce ne sont pas des entrees.
fn parse_sources(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.split('\t').nth(1))
        .filter(|n| !n.ends_with(".monitor"))
        .map(str::to_string)
        .collect()
}

/// Un sink cree par `create_bus` : c'est un bus, pas une sortie physique.
/// L'envoyer en A1 reviendrait a router un bus sur lui-meme.
fn is_bus_sink(name: &str) -> bool {
    name.starts_with("sink.")
}

/// Parse `pactl list sinks` : `Name:` et `Description:` par "Sink #N". La forme
/// longue plutot que `short` parce qu'elle seule porte le libelle affiche ; un
/// sink sans description retombe sur son nom.
fn parse_sinks(text: &str) -> Vec<Device> {
    let mut out: Vec<Device> = Vec::new();
    let mut name: Option<String> = None;
    let mut description: Option<String> = None;

    // Un enregistrement se termine au suivant (ou a la fin du texte).
    let mut flush = |name: &mut Option<String>, description: &mut Option<String>| {
        let Some(n) = name.take() else { return };
        let d = description.take().unwrap_or_else(|| n.clone());
        if !is_bus_sink(&n) {
            out.push(Device {
                name: n,
                description: d,
            });
        }
    };

    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("Sink #") {
            flush(&mut name, &mut description);
        } else if let Some(rest) = t.strip_prefix("Name: ") {
            name = Some(rest.trim().to_string());
        } else if let Some(rest) = t.strip_prefix("Description: ") {
            description = Some(rest.trim().to_string());
        }
    }
    flush(&mut name, &mut description);
    out
}

#[cfg(test)]
#[path = "tests/devices.rs"]
mod tests;
