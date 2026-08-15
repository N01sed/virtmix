//! Moteur audio facon Voicemeeter : echantillonnage, taille de buffer, redemarrage.
//! Lecture/ecriture des reglages globaux via `pw-metadata`, redemarrage des services
//! via `systemctl --user`.

use super::cmd;

/// Lit une valeur entiere de `pw-metadata -n settings`. 0 si la cle est absente.
fn read_setting(key: &str) -> i32 {
    parse_setting(&cmd::capture("pw-metadata", &["-n", "settings"]), key)
}

/// Extrait la valeur entiere d'une cle. Cle absente ou non entiere -> 0.
fn parse_setting(text: &str, key: &str) -> i32 {
    let needle = format!("key:'{key}'");
    for line in text.lines() {
        if line.contains(&needle) {
            if let Some(v) = line
                .split("value:'")
                .nth(1)
                .and_then(|r| r.split('\'').next())
            {
                return v.trim().parse().unwrap_or(0);
            }
        }
    }
    0
}

/// Valeur forcee de l'echantillonnage (0 = automatique / suit le materiel).
pub fn forced_rate() -> i32 {
    read_setting("clock.force-rate")
}

/// Valeur forcee du buffer/quantum (0 = automatique).
pub fn forced_quantum() -> i32 {
    read_setting("clock.force-quantum")
}

/// Echantillonnage effectif (la valeur forcee si !=0, sinon le taux courant).
pub fn effective_rate() -> i32 {
    let f = forced_rate();
    if f > 0 {
        f
    } else {
        read_setting("clock.rate")
    }
}

/// Taille de buffer effective (quantum forcee si !=0, sinon le quantum courant).
pub fn effective_quantum() -> i32 {
    let f = forced_quantum();
    if f > 0 {
        f
    } else {
        read_setting("clock.quantum")
    }
}

/// Force l'echantillonnage global (Hz). `0` = automatique. S'applique a chaud :
/// les noeuds renegocient leur format.
pub fn set_rate(rate: i32) {
    cmd::run(
        "pw-metadata",
        &["-n", "settings", "0", "clock.force-rate", &rate.max(0).to_string()],
    );
}

/// Force la taille de buffer globale (quantum, en frames). `0` = automatique.
pub fn set_quantum(frames: i32) {
    cmd::run(
        "pw-metadata",
        &["-n", "settings", "0", "clock.force-quantum", &frames.max(0).to_string()],
    );
}

/// Redemarrage "doux" : WirePlumber seul. Ne coupe AUCUNE application, seul le
/// routage est re-applique — l'equivalent du "Restart Audio Engine" de Voicemeeter.
pub fn restart_engine() {
    cmd::spawn_detached("systemctl", &["--user", "restart", "wireplumber.service"]);
}

/// Redemarrage COMPLET : coeur PipeWire + compat Pulse + WirePlumber. Coupe toutes
/// les applications et les bus crees. A reserver a un etat casse.
pub fn restart_full() {
    cmd::spawn_detached(
        "systemctl",
        &[
            "--user",
            "restart",
            "pipewire.service",
            "pipewire-pulse.service",
            "wireplumber.service",
        ],
    );
}

#[cfg(test)]
#[path = "tests/settings.rs"]
mod tests;
