//! Le cycle de vie de la chaine sur DISQUE : ecrire sa conf, la mettre a
//! niveau, la supprimer, et relancer le service qui la charge.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::audio;

use super::plugins::{plugin_path, plugin_path_of, COMP_PLUGIN_FILE, EQ_PLUGIN_FILE, EQ_PLUGIN_LABEL};

pub fn fx_node(node_name: &str) -> String {
    format!("fx.{node_name}")
}

pub(super) fn capture_node(node_name: &str) -> String {
    format!("capture.fx.{node_name}")
}

fn conf_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join(".config/pipewire/filter-chain.conf.d")
}

fn conf_path(node_name: &str) -> PathBuf {
    conf_dir().join(format!("virtmix-gate-{}.conf", audio::slugify(node_name)))
}

/// Le filter-chain de ce micro a-t-il deja ete cree (fichier de conf present) ?
pub fn is_created(node_name: &str) -> bool {
    conf_path(node_name).exists()
}

/// Le fragment de conf du filter-chain : la CHAINE d'effets du micro.
///
/// Gate PUIS compresseur PUIS EQ : l'inverse gate/comp remonterait le bruit de fond
/// entre les phrases avant que le gate ne le coupe. L'EQ facon la tonalite APRES le
/// controle de niveau, dernier etage. Les trois sont toujours ecrits, meme
/// inutilises — chacun se neutralise par ses propres reglages, ce qui evite un
/// redemarrage du service pour en activer un.
fn build_conf(node_name: &str, gate: &Path, comp: &Path, eq: &Path) -> String {
    let gate = gate.display();
    let comp = comp.display();
    let eq = eq.display();
    format!(
        r#"context.modules = [
    {{ name = libpipewire-module-filter-chain
        args = {{
            node.description = "fx.{node_name}"
            media.name = "fx.{node_name}"
            filter.graph = {{
                nodes = [
                    {{
                        type = ladspa
                        name = gate
                        plugin = {gate}
                        label = gate
                    }}
                    {{
                        type = ladspa
                        name = comp
                        plugin = {comp}
                        label = sc4m
                    }}
                    {{
                        type = ladspa
                        name = eq
                        plugin = {eq}
                        label = {EQ_PLUGIN_LABEL}
                    }}
                ]
                links = [
                    {{ output = "gate:Output" input = "comp:Input" }}
                    {{ output = "comp:Output" input = "eq:Input" }}
                ]
                inputs = [ "gate:Input" ]
                outputs = [ "eq:Output" ]
            }}
            capture.props = {{
                node.name = "capture.fx.{node_name}"
                node.passive = true
                node.autoconnect = false
                audio.channels = 1
            }}
            playback.props = {{
                node.name = "fx.{node_name}"
                node.autoconnect = false
                audio.channels = 1
            }}
        }}
    }}
]
"#
    )
}

/// Ne touche a aucun lien existant : c'est `finish_setup`, appele apres coup, qui
/// migre le routage vers le nouveau noeud. `false` = plugin introuvable, rien
/// n'a ete ecrit.
pub fn create_and_restart(node_name: &str) -> bool {
    if is_created(node_name) && !needs_upgrade(node_name) {
        return true;
    }
    if !create_conf(node_name) {
        return false;
    }
    restart_service();
    true
}

/// Ecrit la conf d'un gate sans redemarrer : un profil importe peut en demander
/// plusieurs, et chaque relance du service coupe brievement TOUS les micros equipes.
pub fn create_conf(node_name: &str) -> bool {
    if is_created(node_name) && !needs_upgrade(node_name) {
        return false;
    }
    // Les TROIS : une conf qui pointe vers un fichier absent est un filter-chain que
    // le service refuse de charger, et le micro perdrait ses envois pour rien.
    let (Some(gate), Some(comp), Some(eq)) = (
        plugin_path(),
        plugin_path_of(COMP_PLUGIN_FILE),
        plugin_path_of(EQ_PLUGIN_FILE),
    ) else {
        return false;
    };
    let _ = std::fs::create_dir_all(conf_dir());
    std::fs::write(conf_path(node_name), build_conf(node_name, &gate, &comp, &eq)).is_ok()
}

/// Cette chaine date-t-elle d'avant le compresseur ou l'EQ ? Elle sera reecrite en
/// place : le fichier est entierement genere, il ne porte aucun choix de
/// l'utilisateur.
pub fn needs_upgrade(node_name: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(conf_path(node_name)) else {
        return false;
    };
    !text.contains("name = comp") || !text.contains("name = eq")
}

/// `enable` avant `restart`, et ce n'est pas decoratif : l'unite n'est activee par
/// defaut de facon garantie sur aucune distribution, et sans elle `fx.<micro>` ne
/// renait pas a l'ouverture de session — le micro devient muet, conf intacte et
/// bouton FX allume.
pub fn restart_service() {
    let _ = Command::new("systemctl")
        .args(["--user", "enable", "filter-chain.service"])
        .status();
    let _ = Command::new("systemctl")
        .args(["--user", "restart", "filter-chain.service"])
        .status();
}

/// Supprime pour de bon : la conf part du disque et `fx.<micro>` disparait avec
/// tous ses liens. Distinct de la desactivation, qui est un bypass instantane —
/// les deux gestes n'ont pas le meme prix.
pub fn remove_and_restart(node_name: &str) {
    let path = conf_path(node_name);
    if !path.exists() {
        return;
    }
    let _ = std::fs::remove_file(path);
    restart_service();
}

/// Les gates dont le micro n'existe plus : leur conf reste sur disque et le service
/// cree un `fx.<micro>` que plus rien n'alimente.
///
/// On ne les supprime PAS d'office : une interface USB momentanement debranchee est
/// indiscernable d'une disparue.
pub fn orphan_gates(present_sources: &[String]) -> Vec<String> {
    gate_confs()
        .into_iter()
        .map(|(_, mic)| mic)
        .filter(|mic| !present_sources.contains(mic))
        .collect()
}

/// Supprime les confs de gate listees et relance le service une seule fois.
/// Aucun rebranchement a faire : par definition, ces micros ne sont pas la.
pub fn remove_gates(node_names: &[String]) {
    let mut removed = false;
    for name in node_names {
        removed |= std::fs::remove_file(conf_path(name)).is_ok();
    }
    if removed {
        restart_service();
    }
}

/// Les confs de gate sur disque : (chemin, node.name du micro).
///
/// Le nom se relit dans le CONTENU : le nom de fichier ne porte qu'un slug, et
/// `slugify` n'est pas inversible.
fn gate_confs() -> Vec<(PathBuf, String)> {
    let Ok(entries) = std::fs::read_dir(conf_dir()) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(std::ffi::OsStr::to_str)
                .is_some_and(|n| n.starts_with("virtmix-gate-") && n.ends_with(".conf"))
        })
        .filter_map(|p| {
            let text = std::fs::read_to_string(&p).ok()?;
            Some((p, mic_of_conf(&text)?))
        })
        .collect()
}

/// Le micro d'un fragment de conf, lu sur sa ligne `node.name = "fx.<micro>"`.
fn mic_of_conf(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find_map(|l| l.strip_prefix("node.name = \"fx."))
        .and_then(|rest| rest.strip_suffix('"'))
        .map(str::to_string)
}

#[cfg(test)]
#[path = "../tests/fx/chain.rs"]
mod tests;
