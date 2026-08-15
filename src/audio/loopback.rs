//! Creation et suppression d'un bus virtuel a la volee, via `pw-loopback`.
//!
//! Un bus = un loopback dont le sink (`sink.<slug>`) recoit les applications et
//! dont le noeud de lecture (`playback.sink.<slug>`) retombe dans la sortie
//! physique. Il vit dans son propre processus : supprimer le bus, c'est arreter ce
//! processus, et ses deux noeuds partent avec leurs liens.

use std::collections::HashMap;

use super::cmd;
use crate::config;

/// Cree un bus a la volee : un loopback dont le sink retombe dans la sortie A1.
/// Le `node.name` se deduit du libelle demande.
/// Renvoie `false` si rien n'a ete cree, pour que l'appelant puisse le DIRE.
///
/// Deux bus du meme nom donneraient deux nœuds portant le meme `node.name` :
/// PipeWire l'accepte sans rien signaler, mais tout le reste designe les nœuds par
/// ce nom — le routage, le profil, les colonnes du Bus Mapper. On aurait deux
/// tranches identiques et aucun moyen de savoir a laquelle on parle.
pub fn create_bus(display_name: &str) -> bool {
    let name = display_name.trim();
    if name.is_empty() {
        return false;
    }
    let node_name = format!("sink.{}", slugify(name));
    if node_name == "sink." || super::devices::node_exists(&node_name) {
        return false;
    }
    create_bus_as(&node_name, name);
    true
}

/// Meme chose, mais sous un `node.name` IMPOSE.
///
/// C'est par la que le profil remonte ses bus au demarrage : le nom du noeud y est
/// conserve tel quel, parce que c'est lui — et non le libelle — que le routage
/// designe. Deduire le slug du libelle rebranchait tout a cote des le premier
/// fichier retouche a la main.
pub fn create_bus_as(node_name: &str, display_name: &str) {
    let name = display_name.trim();
    if name.is_empty() || node_name.is_empty() {
        return;
    }
    let node_name = node_name.to_string();
    let a1 = config::a1();

    // La description est ENTRE GUILLEMETS, et c'est la seule chose qui rende un nom
    // de bus a deux mots possible. Ces proprietes sont un dictionnaire SPA-JSON :
    // sans guillemets, "Musique de fond" y devient trois cles, `pw-loopback` refuse
    // de demarrer, et le bouton "+ BUS" ne fait RIEN — sans un mot.
    let capture_props = format!(
        "media.class=Audio/Sink node.name={node_name} node.description={} audio.position=[FL FR]",
        quote(name)
    );
    let playback_props = format!(
        "node.name=playback.{node_name} audio.position=[FL FR] target.object={a1} stream.dont-remix=true node.passive=true"
    );

    cmd::spawn_detached(
        "pw-loopback",
        &[
            "-n",
            node_name.as_str(),
            "--capture-props",
            &capture_props,
            "--playback-props",
            &playback_props,
        ],
    );
}

/// Les bus que l'appli peut supprimer : `node.name` -> pid du processus.
///
/// **C'est aussi le garde-fou.** Les `sink.*` declares dans la conf de
/// l'utilisateur sont charges DANS le demon, dont ils prennent le pid. Seuls sont
/// retenus les sinks portes par un binaire `pw-loopback` : la suppression ne
/// pouvant tuer que ce que cette fonction renvoie, on ne peut pas arreter le demon
/// audio par ce chemin.
pub fn owned_buses() -> HashMap<String, u32> {
    parse_owned_buses(&cmd::capture("pw-dump", &[]))
}

/// Arrete le processus qui porte ce bus. Sans effet si le bus n'est pas a nous.
pub fn remove_bus(node_name: &str) {
    let Some(pid) = owned_buses().get(node_name).copied() else { return };
    cmd::run("kill", &[&pid.to_string()]);
}

/// Parse `pw-dump` : joint chaque sink a son client, ne garde que les `pw-loopback`.
fn parse_owned_buses(json: &str) -> HashMap<String, u32> {
    use serde_json::Value;

    let Ok(v) = serde_json::from_str::<Value>(json) else {
        return HashMap::new();
    };
    let Some(objects) = v.as_array() else {
        return HashMap::new();
    };
    let props = |o: &Value| o.get("info").and_then(|i| i.get("props")).cloned();
    let typed = |o: &Value, t: &str| o.get("type").and_then(Value::as_str) == Some(t);

    // Clients qui sont un processus pw-loopback : id du client -> pid.
    let mut loopbacks: HashMap<u64, u32> = HashMap::new();
    for o in objects {
        if !typed(o, "PipeWire:Interface:Client") {
            continue;
        }
        let (Some(id), Some(p)) = (o.get("id").and_then(Value::as_u64), props(o)) else {
            continue;
        };
        if p.get("application.process.binary").and_then(Value::as_str) != Some("pw-loopback") {
            continue;
        }
        if let Some(pid) = p.get("application.process.id").and_then(Value::as_u64) {
            loopbacks.insert(id, pid as u32);
        }
    }

    // Le bus, c'est le cote CAPTURE (`Audio/Sink`) : il porte le nom affiche et
    // recoit les applications. Le cote lecture appartient au meme processus et ne
    // doit pas apparaitre deux fois.
    let mut buses = HashMap::new();
    for o in objects {
        if !typed(o, "PipeWire:Interface:Node") {
            continue;
        }
        let Some(p) = props(o) else { continue };
        if p.get("media.class").and_then(Value::as_str) != Some("Audio/Sink") {
            continue;
        }
        let client = p.get("client.id").and_then(Value::as_u64);
        let name = p.get("node.name").and_then(Value::as_str);
        if let (Some(name), Some(pid)) = (name, client.and_then(|c| loopbacks.get(&c))) {
            buses.insert(name.to_string(), *pid);
        }
    }
    buses
}

/// Entoure une valeur de guillemets pour un dictionnaire SPA-JSON, en neutralisant
/// ce qui fermerait la chaine trop tot. Le nom vient d'un champ de saisie : il peut
/// contenir n'importe quoi.
fn quote(valeur: &str) -> String {
    let echappe: String = valeur
        .chars()
        .filter(|c| !c.is_control())
        .flat_map(|c| {
            let prefixe = matches!(c, '"' | '\\').then_some('\\');
            prefixe.into_iter().chain(std::iter::once(c))
        })
        .collect();
    format!("\"{echappe}\"")
}

/// Transforme un nom lisible en identifiant sur (a-z0-9-).
pub(crate) fn slugify(s: &str) -> String {
    s.chars()
        .map(|c| {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_alphanumeric() {
                c
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

#[cfg(test)]
#[path = "tests/loopback.rs"]
mod tests;
