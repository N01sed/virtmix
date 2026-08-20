//! Demarrer VirtMix avec la session — si l'utilisateur le demande.
//!
//! Un mixeur qui se lance tout seul serait une intrusion : la case du menu du tray
//! est le seul moyen de l'activer, et rien n'est pose au premier lancement.
//!
//! Un `.desktop` dans `~/.config/autostart`, que tous les bureaux lisent. Pas de
//! service systemd : la session graphique n'est pas garantie d'exister quand systemd
//! demarre les unites utilisateur, et le tray a besoin d'elle.

use std::path::PathBuf;

const FICHIER: &str = "virtmix.desktop";

fn dir() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    };
    Some(base.join("autostart"))
}

fn path() -> Option<PathBuf> {
    Some(dir()?.join(FICHIER))
}

pub fn is_enabled() -> bool {
    path().is_some_and(|p| p.exists())
}

/// Renvoie l'etat REELLEMENT obtenu : si l'ecriture echoue, la case ne doit pas se
/// cocher pour rien.
pub fn set(enabled: bool) -> bool {
    let Some(p) = path() else { return false };
    if !enabled {
        let _ = std::fs::remove_file(&p);
        return p.exists();
    }
    let Some(exe) = std::env::current_exe().ok().and_then(|e| e.to_str().map(str::to_string)) else {
        return false;
    };
    let _ = dir().map(std::fs::create_dir_all);
    std::fs::write(&p, entry(&exe)).is_ok()
}

/// `--tray` : demarrer RANGE. L'interet du lancement automatique est que le cablage
/// soit en place sans qu'on ait rien a regarder.
fn entry(exe: &str) -> String {
    format!(
        "[Desktop Entry]
Type=Application
Name=VirtMix
Comment=Table de mixage virtuelle pour PipeWire
Exec={exe} --tray
Icon=virtmix
Terminal=false
X-GNOME-Autostart-enabled=true
"
    )
}

#[cfg(test)]
#[path = "tests/autostart.rs"]
mod tests;
