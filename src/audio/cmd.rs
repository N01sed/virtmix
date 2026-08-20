//! Le seul endroit du projet ou l'on lance un outil externe.
//!
//! Regle unique : une commande audio qui echoue ne doit jamais faire tomber le GUI.
//! Le resultat est ignore, et une sortie illisible vaut etat vide pour le parser.

use std::process::{Command, Stdio};

pub fn run(prog: &str, args: &[&str]) {
    let _ = Command::new(prog).args(args).status();
}

/// Chaine vide si l'outil est introuvable. Le code de sortie n'est PAS regarde :
/// `wpctl get-volume` sur un noeud disparu sort en erreur avec un stdout vide, ce
/// qui donne deja le neutre.
pub fn capture(prog: &str, args: &[&str]) -> String {
    match Command::new(prog).args(args).output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).into_owned(),
        Err(_) => String::new(),
    }
}

/// Pour les processus qui survivent a l'appel (`pw-loopback`) ou dont l'attente
/// bloquerait le GUI (`systemctl`).
pub fn spawn_detached(prog: &str, args: &[&str]) {
    let _ = Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
