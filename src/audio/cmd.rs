//! Le seul endroit du projet ou l'on lance un outil externe.
//!
//! Regle unique : une commande audio qui echoue ne doit jamais faire tomber le
//! GUI. Le resultat est donc ignore, et une sortie illisible est traitee par le
//! parser appelant comme un etat vide.

use std::process::{Command, Stdio};

/// Lance et attend la fin. Resultat ignore.
pub fn run(prog: &str, args: &[&str]) {
    let _ = Command::new(prog).args(args).status();
}

/// Lance, attend, et renvoie stdout. Chaine vide si l'outil est introuvable ; le
/// code de sortie n'est PAS regarde (`wpctl get-volume` sur un noeud disparu sort
/// en erreur avec un stdout vide, ce qui donne deja le neutre).
pub fn capture(prog: &str, args: &[&str]) -> String {
    match Command::new(prog).args(args).output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).into_owned(),
        Err(_) => String::new(),
    }
}

/// Lance en tache de fond, flux detaches. Pour les processus qui survivent a
/// l'appel (`pw-loopback`) ou dont l'attente bloquerait le GUI (`systemctl`).
pub fn spawn_detached(prog: &str, args: &[&str]) {
    let _ = Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
