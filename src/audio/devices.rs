//! Les peripheriques presents sur la machine, via `pactl`.
//!
//! L'appli demande a PipeWire ce qui existe ici et maintenant ; l'utilisateur
//! choisit ses sorties A1..An et ses entrees IN 1..3 dedans.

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

/// Les sources qui peuvent servir d'entree IN 1..3.
///
/// Ni les monitors de sink (ce sont des retours de sortie, pas des entrees), ni le
/// micro virtuel de l'appli : il est la DESTINATION de la table, pas une de ses
/// entrees, et se proposer soi-meme n'aurait pas de sens.
pub fn inputs() -> Vec<Device> {
    parse_devices(
        &cmd::capture("pactl", &["list", "sources"]),
        "Source #",
        |n| n.ends_with(".monitor") || n == crate::config::DEFAULT_MIC,
    )
}

/// La propriete que `pactl list` ecrit sur sa propre ligne, sous la forme
/// `cle = "valeur"`. `None` si ce n'est pas cette propriete.
///
/// La comparaison porte sur la ligne ENTIERE et non sur une sous-chaine : le
/// `filter.smart.target` d'un nœud Bluetooth contient lui aussi le texte
/// `bluez5.loopback`, avec la valeur inverse.
fn prop_value<'a>(line: &'a str, cle: &str) -> Option<&'a str> {
    line.strip_prefix(cle)?
        .strip_prefix(" = ")
        .map(|v| v.trim_matches('"'))
}

/// La source par defaut du systeme — premier candidat pour IN 1.
pub fn default_input() -> String {
    cmd::capture("pactl", &["get-default-source"]).trim().to_string()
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

/// Parse `pactl list sinks` : les sinks utilisables comme sortie.
fn parse_sinks(text: &str) -> Vec<Device> {
    parse_devices(text, "Sink #", is_bus_sink)
}

/// Parse la forme LONGUE de `pactl list <sinks|sources>` : `Name:` et
/// `Description:` par enregistrement. La forme longue plutot que `short` parce
/// qu'elle seule porte le libelle affiche ; un peripherique sans description
/// retombe sur son nom.
///
/// `ecarter` decide de ce qui n'a rien a faire dans la liste : un sink cree par
/// l'appli d'un cote, un monitor ou le micro virtuel de l'autre.
fn parse_devices(text: &str, entete: &str, ecarter: impl Fn(&str) -> bool) -> Vec<Device> {
    let mut out: Vec<Device> = Vec::new();
    let mut name: Option<String> = None;
    let mut description: Option<String> = None;
    // Le nœud interne d'un casque Bluetooth se presente comme une source
    // ordinaire ; seule cette propriete le trahit. Le masquer dans la rangee sans
    // le retirer d'ici laisserait proposer, dans ⚙, une entree qui ne portera
    // jamais rien (cf. `engine::is_plumbing`).
    let mut plumbing = false;

    // Un enregistrement se termine au suivant (ou a la fin du texte).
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
