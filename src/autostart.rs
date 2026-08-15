//! Demarrer VirtMix avec la session — **si l'utilisateur le demande**.
//!
//! Un mixeur qui se lance tout seul sans qu'on l'ait decide serait une intrusion :
//! la case du menu du tray est le seul moyen d'activer ceci, et la decocher retire
//! le fichier. Rien n'est pose au premier lancement.
//!
//! Le mecanisme est celui du bureau (freedesktop) : un `.desktop` dans
//! `~/.config/autostart`, que XFCE, GNOME, KDE et les autres lisent tous. Pas de
//! service systemd — la session graphique n'est pas garantie d'exister quand
//! systemd demarre les unites utilisateur, et le tray a besoin d'elle.

use std::path::PathBuf;

/// Le nom du fichier. Le prefixe n'a pas d'importance ici (contrairement aux confs
/// PipeWire), mais il identifie ce qui est a nous.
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

/// VirtMix est-il lance avec la session ?
pub fn is_enabled() -> bool {
    path().is_some_and(|p| p.exists())
}

/// Active ou desactive le lancement automatique. Renvoie l'etat REELLEMENT obtenu :
/// si l'ecriture echoue, la case ne doit pas se cocher pour rien.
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

/// Le fichier d'entree de session.
///
/// `--tray` : demarrer RANGE. Une console qui s'ouvre en grand a chaque ouverture
/// de session serait insupportable, et l'interet du lancement automatique est
/// justement que le cablage soit en place sans qu'on ait rien a regarder.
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
