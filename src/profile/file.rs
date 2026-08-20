//! Le pupitre comme FICHIER : ou il vit, comment on le relit, l'exporte et
//! l'importe.

use std::path::{Path, PathBuf};

use super::format::{parse, to_json};
use super::store::{read, store, store_saved};
use super::{merge, Profile, Snapshot};

/// Le message d'erreur est destine a l'ecran : il nomme le chemin, seule chose que
/// l'utilisateur puisse corriger.
pub(super) fn write_to(dest: &Path, json: &str) -> Result<(), String> {
    if let Some(dir) = dest.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(dest, json)
        .map_err(|e| format!("ecriture impossible ({}) : {e}", dest.display()))
}

/// Meme emplacement qu'avant l'arrivee du profil : une installation existante est
/// relue telle quelle, puis completee.
pub fn path() -> Option<PathBuf> {
    let dir = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    };
    Some(dir.join("virtmix").join("config.json"))
}

/// La seule lecture automatique du fichier ; les ecritures passent par `commit`.
pub fn init_from_disk() {
    let p = load();
    store_saved(to_json(&p));
    store(p);
}

/// Un fichier absent donne un profil vide, que `config::resolve` completera.
///
/// Un fichier ILLISIBLE est mis de cote (`config.json.invalide`) : c'est un
/// document editable a la main, et une accolade oubliee ne doit pas se solder par
/// la perte silencieuse de tout le pupitre au premier enregistrement.
pub fn load() -> Profile {
    let Some(p) = path() else {
        return Profile::default();
    };
    let Ok(text) = std::fs::read_to_string(&p) else {
        return Profile::default();
    };
    match parse(&text) {
        Some(profile) => profile,
        None => {
            let _ = std::fs::rename(&p, p.with_extension("json.invalide"));
            Profile::default()
        }
    }
}

/// Une COPIE. Ne touche ni a l'etat vivant ni a la config de demarrage : exporter
/// ne vaut pas enregistrer.
pub fn export(dest: &Path, live: &Snapshot) -> Result<(), String> {
    write_to(dest, &to_json(&merge(&read(), live)))
}

/// Ne touche a rien : c'est a l'appelant de l'adopter et de l'appliquer.
pub fn import(src: &Path) -> Result<Profile, String> {
    let text = std::fs::read_to_string(src)
        .map_err(|e| format!("lecture impossible ({}) : {e}", src.display()))?;
    parse(&text).ok_or_else(|| format!("fichier illisible : {}", src.display()))
}

/// Le champ de chemin se tape a la main, et `~/mon-profil.json` est ce que tout le
/// monde ecrit.
pub fn expand(path: &str) -> PathBuf {
    let path = path.trim();
    match path.strip_prefix("~/") {
        Some(rest) => match std::env::var_os("HOME") {
            Some(home) => PathBuf::from(home).join(rest),
            None => PathBuf::from(path),
        },
        None => PathBuf::from(path),
    }
}

// ---- format ----
