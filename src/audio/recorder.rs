//! Enregistrer une tranche dans un fichier, via `pw-record`.
//!
//! Un processus par piste, tenu par l'appelant (`App`) : demarrer, c'est spawn ;
//! arreter, c'est terminer PRECISEMENT ce processus. Pas de fichier PID ni de
//! retrouvailles au demarrage suivant, contrairement a `loopback` — un
//! enregistrement n'a de sens que dans la session qui l'a lance, il n'a pas a
//! survivre a l'appli.
//!
//! Verifie en direct avant d'ecrire ce module : `pw-record --target <noeud>
//! [-P stream.capture.sink=true] fichier.wav`, arrete par `SIGTERM`, produit un
//! `.wav` valide et complet (en-tete correct, duree exacte) — pas besoin d'ecrire
//! le format nous-memes, `pw-record` s'appuie deja sur libsndfile pour ca.

use std::path::PathBuf;
use std::process::Child;

use super::cmd;

/// Ou tout atterrit, cree au premier enregistrement.
pub fn recordings_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join("Music/VirtMix")
}

/// Le libelle de la tranche, aseptise comme un slug, plus l'horodatage de debut —
/// lisible, et jamais en collision d'un enregistrement a l'autre.
fn file_name(label: &str) -> String {
    build_file_name(label, &horodatage())
}

/// La partie pure de `file_name`, testable sans dependre de l'horloge systeme.
fn build_file_name(label: &str, horodatage: &str) -> String {
    format!("{}-{horodatage}.wav", super::slugify(label))
}

/// Un timestamp systeme plutot qu'une reimplementation du calendrier : `date` est
/// deja le bon outil pour cette question-la (cf. la doctrine du projet sur les
/// dependances — dates et fuseaux ne se reinventent pas a la main).
fn horodatage() -> String {
    let s = cmd::capture("date", &["+%Y%m%d-%H%M%S"]);
    let s = s.trim();
    if s.is_empty() {
        "inconnu".to_string()
    } else {
        s.to_string()
    }
}

/// Demarre l'enregistrement d'une tranche. `is_source` decide du point de
/// capture, EXACTEMENT comme le VU-metre (`engine::meter::spawn_meter`) : le
/// noeud lui-meme pour un micro, son monitor pour un bus ou une sortie. Ce qui
/// s'enregistre est donc ce que le VU-metre affiche deja, jamais une surprise.
///
/// `None` si le dossier ne peut pas etre cree ou si `pw-record` est introuvable —
/// l'appelant garde alors l'ecran tel quel plutot que de mentir sur un
/// enregistrement qui n'a pas commence.
pub fn start_recording(node_name: &str, is_source: bool, label: &str) -> Option<(Child, PathBuf)> {
    let dir = recordings_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(file_name(label));
    let path_str = path.to_string_lossy().into_owned();

    let mut args: Vec<&str> = vec!["--target", node_name];
    if !is_source {
        args.push("-P");
        args.push("stream.capture.sink=true");
    }
    args.push(&path_str);

    let child = cmd::spawn_tracked("pw-record", &args)?;
    Some((child, path))
}

/// `SIGTERM`, pas `Child::kill` (`SIGKILL`) : `pw-record` a besoin de l'occasion
/// de fermer proprement le fichier — sans elle, l'en-tete WAV reste a zero et le
/// fichier ne se lit nulle part, verifie en direct.
pub fn stop_recording(mut child: Child) {
    let _ = std::process::Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status();
    let _ = child.wait();
}

#[cfg(test)]
#[path = "tests/recorder.rs"]
mod tests;
