//! Le micro virtuel — la sortie de l'application.
//!
//! Une source que TOUTES les applications voient comme un micro, et dans laquelle
//! VirtMix pousse ce qu'on lui envoie. C'est la seule piece que l'appli fabrique
//! elle-meme si la machine ne l'a pas.
//!
//! Deux gestes quand il manque : le creer tout de suite pour la session en cours,
//! et ecrire une conf dans `pipewire.conf.d` pour qu'il revienne sous le MEME nom —
//! les applications le memorisent. S'il existe deja, on ne touche a rien.

use std::path::PathBuf;

use super::cmd;

/// Cree ce qui manque, et retire les confs d'un micro qui n'est plus configure.
pub fn ensure_all(node_names: &[String]) {
    let actifs: Vec<&str> = node_names
        .iter()
        .map(String::as_str)
        .filter(|n| !n.is_empty())
        .collect();
    for node_name in &actifs {
        if !super::devices::node_exists(node_name) {
            write_conf(node_name);
            load_now(node_name);
        }
    }
    // Meme sans rien a creer : c'est le cas ou une ancienne conf ferait apparaitre
    // un micro de trop au demarrage suivant.
    purge_stale_confs(&actifs);
    unload_stale_modules(&actifs);
}

/// Le pendant de `purge_stale_confs`, pour la session EN COURS : renommer retirait
/// bien la conf, mais laissait le noeud vivant jusqu'au prochain redemarrage de
/// PipeWire. Il restait dans la liste des micros de toutes les applications, sous
/// un nom que plus personne n'alimente.
fn unload_stale_modules(node_names: &[&str]) {
    let listing = cmd::capture("pactl", &["list", "short", "modules"]);
    for id in stale_modules(&listing, node_names) {
        cmd::run("pactl", &["unload-module", &id]);
    }
}

/// Ceux que l'appli a le droit de decharger. Cette regle DEFAIT quelque chose chez
/// l'utilisateur, d'ou deux garde-fous : notre description est le seul titre de
/// propriete (un null-sink pose a la main ne nous regarde pas), et un micro encore
/// configure n'est jamais touche.
fn stale_modules(listing: &str, garder: &[&str]) -> Vec<String> {
    listing
        .lines()
        .filter_map(|l| {
            let mut champs = l.split('\t');
            let id = champs.next()?.trim();
            let module = champs.next()?.trim();
            let args = champs.next()?;
            (module == "module-null-sink" && args.contains(description())).then_some((id, args))
        })
        .filter_map(|(id, args)| {
            let nom = arg_value(args, "sink_name=")?;
            (!garder.contains(&nom)).then(|| id.to_string())
        })
        .collect()
}

/// Les arguments sont separes par des espaces, et un nom de noeud n'en porte pas
/// (cf. `slugify`).
fn arg_value<'a>(args: &'a str, cle: &str) -> Option<&'a str> {
    args.split_whitespace()
        .find_map(|a| a.strip_prefix(cle))
}

/// Sans quoi renommer laissait la premiere conf en place, et les deux micros
/// revenaient au demarrage suivant. Garde-fous dans `stale_confs`.
fn purge_stale_confs(node_names: &[&str]) {
    let Some(dir) = conf_dir() else { return };
    let garder: Vec<String> = node_names.iter().map(|n| conf_filename(n)).collect();
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let noms: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    for nom in stale_confs(&noms, &garder) {
        let _ = std::fs::remove_file(dir.join(nom));
    }
}

/// `60-` fixe l'ordre de chargement.
const CONF_PREFIX: &str = "60-virtmix-";

/// Notre prefixe uniquement, et jamais la conf d'un micro encore configure : c'est
/// la regle qui decide d'un `remove_file` chez l'utilisateur.
fn stale_confs<'a>(fichiers: &'a [String], garder: &[String]) -> Vec<&'a str> {
    fichiers
        .iter()
        .map(String::as_str)
        .filter(|f| f.starts_with(CONF_PREFIX) && f.ends_with(".conf") && !garder.iter().any(|g| g == f))
        .collect()
}

/// Pour la session en cours. `media.class = Audio/Source/Virtual` est ce qui fait
/// la difference entre un puits de son et un micro.
fn load_now(node_name: &str) {
    cmd::run(
        "pactl",
        &[
            "load-module",
            "module-null-sink",
            "media.class=Audio/Source/Virtual",
            &format!("sink_name={node_name}"),
            "channel_map=front-left,front-right",
            &format!("sink_properties=node.description=\"{}\"", description()),
        ],
    );
}

fn description() -> &'static str {
    "Micro Virtuel (VirtMix)"
}

fn conf_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".config/pipewire/pipewire.conf.d"))
}

fn conf_filename(node_name: &str) -> String {
    format!("{CONF_PREFIX}{}.conf", super::slugify(node_name))
}

fn conf_path(node_name: &str) -> Option<PathBuf> {
    Some(conf_dir()?.join(conf_filename(node_name)))
}

fn write_conf(node_name: &str) {
    let Some(p) = conf_path(node_name) else { return };
    let _ = p.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(p, build_conf(node_name, description()));
}

fn build_conf(node_name: &str, description: &str) -> String {
    format!(
        r#"# Micro virtuel de VirtMix — cree automatiquement, faute d'en trouver un.
# Source que les applications (Discord, OBS, navigateur...) voient comme un micro.
# NE PAS renommer "{node_name}" : les applications memorisent ce choix.
context.objects = [
    {{  factory = adapter
        args = {{
            factory.name     = support.null-audio-sink
            node.name        = "{node_name}"
            node.description = "{description}"
            media.class      = "Audio/Source/Virtual"
            audio.position   = "[ FL FR ]"
            monitor.channel-volumes = true
        }}
    }}
]
"#
    )
}

#[cfg(test)]
#[path = "tests/vmic.rs"]
mod tests;
