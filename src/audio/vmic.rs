//! Les micros virtuels — les "bus B" de Voicemeeter.
//!
//! Des sources que TOUTES les applications voient comme un micro (Discord, OBS) et
//! dans lesquelles VirtMix pousse ce qu'on lui envoie. Sans B1, la moitie de la
//! table n'a pas de destination : c'est la seule piece que l'appli fabrique
//! elle-meme si la machine ne l'a pas.
//!
//! Deux gestes quand un micro configure manque : le creer tout de suite
//! (`pactl load-module`) pour que la session en cours serve, et ecrire une conf
//! dans `pipewire.conf.d` pour qu'il revienne au prochain demarrage sous le MEME
//! nom — les applications le memorisent. Si le noeud existe deja, on ne touche a
//! rien.

use std::path::PathBuf;

use super::cmd;

/// Cree les micros configures qui manquent, et retire les confs laissees pour un
/// micro qui n'est plus dans la config (renomme, ou vide).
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
    // Meme quand il n'y a rien a creer : c'est le cas ou une ancienne conf ferait
    // apparaitre un micro de trop au demarrage suivant.
    purge_stale_confs(&actifs);
    unload_stale_modules(&actifs);
}

/// Decharge les micros virtuels que l'appli a charges et qui ne sont plus
/// configures.
///
/// Le pendant de `purge_stale_confs`, pour la session EN COURS. Renommer B1
/// retirait bien la conf — le micro ne revenait plus au demarrage suivant — mais
/// laissait le noeud vivant jusqu'au prochain redemarrage de PipeWire. Il restait
/// alors dans la liste des micros de toutes les applications, sous un nom que plus
/// personne n'alimente : on le choisit dans Discord, on parle, et il ne se passe
/// rien. C'est exactement le defaut signale.
fn unload_stale_modules(node_names: &[&str]) {
    let listing = cmd::capture("pactl", &["list", "short", "modules"]);
    for id in stale_modules(&listing, node_names) {
        cmd::run("pactl", &["unload-module", &id]);
    }
}

/// Parmi les modules charges, ceux que l'appli a le droit de decharger. Pure, et
/// testee — comme `stale_confs`, c'est une regle qui DEFAIT quelque chose chez
/// l'utilisateur, et elle porte les memes garde-fous :
///
/// - le module doit porter NOTRE description : celle-la seule dit « ce micro
///   virtuel vient de VirtMix ». Un null-sink pose a la main par l'utilisateur, ou
///   par une autre application, ne nous regarde pas ;
/// - le nom ne doit pas etre un micro encore configure.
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

/// La valeur d'un argument `cle=valeur` dans la ligne d'arguments d'un module.
/// Les arguments sont separes par des espaces et les noms de noeud n'en portent
/// pas (cf. `slugify`).
fn arg_value<'a>(args: &'a str, cle: &str) -> Option<&'a str> {
    args.split_whitespace()
        .find_map(|a| a.strip_prefix(cle))
}

/// Retire les confs ecrites par l'appli pour un nom qui n'est plus configure.
///
/// Changer `mic` en ecrivait une seconde sans retirer la premiere : les deux micros
/// revenaient au demarrage suivant. C'est le seul endroit ou l'appli SUPPRIME un
/// fichier chez l'utilisateur, d'ou les deux garde-fous de `stale_confs`.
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

/// Prefixe des confs ecrites par l'appli. `60-` fixe l'ordre de chargement.
const CONF_PREFIX: &str = "60-virtmix-";

/// Parmi `fichiers`, ceux que l'appli a le droit de supprimer : notre prefixe
/// uniquement, et jamais la conf d'un micro encore configure. Pure, et testee —
/// c'est la regle qui decide d'un `remove_file` chez l'utilisateur.
fn stale_confs<'a>(fichiers: &'a [String], garder: &[String]) -> Vec<&'a str> {
    fichiers
        .iter()
        .map(String::as_str)
        .filter(|f| f.starts_with(CONF_PREFIX) && f.ends_with(".conf") && !garder.iter().any(|g| g == f))
        .collect()
}

/// Creation immediate, pour la session en cours. `media.class =
/// Audio/Source/Virtual` est ce qui fait la difference entre un puits de son et un
/// micro : le noeud recoit sur ses entrees et se presente comme une capture.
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
