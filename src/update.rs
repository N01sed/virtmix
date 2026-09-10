//! Mettre VirtMix a jour depuis ses sources : `git pull` puis l'installeur.
//!
//! Deux difficultes decident de tout :
//!
//! 1. **Le binaire installe ne sait pas d'ou il vient** — le depot clone peut etre
//!    n'importe ou, ou avoir ete efface. L'installeur laisse donc un marqueur.
//! 2. **Compiler prend des minutes et peut echouer**, d'ou l'execution dans un
//!    TERMINAL : l'utilisateur voit la compilation, les erreurs, et la fin.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub enum Status {
    UpToDate,
    /// Le nombre est ce qui rend le message credible.
    Available(u32),
    /// Installe par apt : c'est le gestionnaire de paquets qui met a jour, et lui
    /// seul — recompiler par-dessus poserait un second binaire dans `~/.local/bin`
    /// qui masquerait ou serait masque par celui du paquet, selon le PATH.
    Packaged,
    /// Depot efface, ou copie sans `.git` : la mise a jour se fera a la main.
    NoSource,
    /// Le texte est destine a l'ecran.
    Failed(String),
}

impl Status {
    pub fn message(&self) -> String {
        match self {
            Status::UpToDate => "up to date".to_string(),
            Status::Available(1) => "1 update available".to_string(),
            Status::Available(n) => format!("{n} updates available"),
            Status::Packaged => "installed by apt — sudo apt upgrade virtmix".to_string(),
            Status::NoSource => "sources not found — update by hand".to_string(),
            Status::Failed(e) => format!("check failed: {e}"),
        }
    }

    pub fn available(&self) -> bool {
        matches!(self, Status::Available(_))
    }
}

/// Ou l'installeur note le depot d'ou VirtMix a ete compile.
fn marker() -> Option<PathBuf> {
    let dir = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    };
    Some(dir.join("virtmix").join("source"))
}

/// Vrai quand VirtMix tourne depuis un paquet du systeme.
///
/// Le prefixe suffit et ne demande aucun sous-processus : `/usr` n'appartient qu'au
/// gestionnaire de paquets. Aucune des autres facons de lancer VirtMix n'y pose
/// quoi que ce soit — l'installeur par les sources vise `~/.local/bin`, et cargo
/// `target/`. Le marqueur `source` n'est meme pas consulte : il peut survivre a une
/// installation par apt faite plus tard, et c'est alors le paquet qui fait foi.
fn packaged(exe: &Path) -> bool {
    exe.starts_with("/usr")
}

/// Le marqueur d'abord ; a defaut, le depot qui contient l'executable courant —
/// le cas du developpeur qui lance `target/debug/virtmix` sans avoir installe.
pub fn source_dir() -> Option<PathBuf> {
    let depuis_marqueur = marker()
        .and_then(|m| std::fs::read_to_string(m).ok())
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| is_repo(p));
    depuis_marqueur.or_else(|| {
        let exe = std::env::current_exe().ok()?;
        exe.ancestors().find(|d| is_repo(d)).map(Path::to_path_buf)
    })
}

/// Les deux conditions, pour ne pas confondre avec un depot quelconque qui
/// contiendrait le binaire.
fn is_repo(dir: &Path) -> bool {
    dir.join(".git").exists() && dir.join("assets/install.sh").exists()
}

/// Bloquant (reseau) : a appeler depuis un thread.
pub fn check() -> Status {
    if std::env::current_exe().is_ok_and(|exe| packaged(&exe)) {
        return Status::Packaged;
    }
    let Some(dir) = source_dir() else {
        return Status::NoSource;
    };
    if let Err(e) = git(&dir, &["fetch", "--quiet"]) {
        return Status::Failed(e);
    }
    // `@{u}` = la branche suivie ; son absence est un depot local sans distant.
    match git(&dir, &["rev-list", "--count", "HEAD..@{u}"]) {
        Ok(n) => match n.trim().parse::<u32>() {
            Ok(0) => Status::UpToDate,
            Ok(n) => Status::Available(n),
            Err(_) => Status::Failed("unreadable git output".to_string()),
        },
        Err(e) => Status::Failed(e),
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("git not found ({e})"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err.lines().next().unwrap_or("failed").trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Volontairement PAS en silence : la compilation dure, elle parle, et elle peut
/// echouer sur un depot modifie localement.
pub fn apply() -> String {
    if std::env::current_exe().is_ok_and(|exe| packaged(&exe)) {
        return Status::Packaged.message();
    }
    let Some(dir) = source_dir() else {
        return Status::NoSource.message();
    };
    let script = match write_script(&dir) {
        Ok(p) => p,
        Err(e) => return format!("update failed: {e}"),
    };
    match open_terminal(&script) {
        Some(term) => format!("update started in {term} — restart VirtMix afterwards"),
        None => "no terminal found — run ./assets/install.sh yourself".to_string(),
    }
}

/// Un fichier plutot qu'une longue ligne de commande : les terminaux ne s'accordent
/// pas sur la facon de passer des arguments.
///
/// **La version installee est retiree et tout est recompile de zero.** Une mise a
/// jour qui se contentait de reconstruire par-dessus le cache heritait des
/// artefacts lies aux ANCIENNES bibliotheques du systeme : si fontconfig ou
/// PipeWire ont ete mis a jour entre-temps, cargo reutilise ce qui a ete compile
/// contre l'ancienne version, et le binaire obtenu peut echouer a l'edition de
/// liens ou au lancement. `cargo clean` coute quelques minutes de compilation ;
/// une panne que personne ne sait diagnostiquer coute bien plus.
///
/// Les prerequis sont verifies, contrairement a avant : le terminal est justement
/// la pour que l'installeur puisse nommer le paquet manquant et proposer de
/// l'installer. Sans ca, une dependance nouvelle se manifeste par un echec au fond
/// de cargo qui ne nomme rien.
fn write_script(dir: &Path) -> std::io::Result<PathBuf> {
    let path = std::env::temp_dir().join("virtmix-maj.sh");
    let corps = format!(
        r#"#!/bin/sh
set -e
cd "{}"
echo "== VirtMix update =="
echo
git pull --ff-only
echo
echo "-- Retrait de la version installee et des artefacts de compilation --"
rm -f "$HOME/.local/bin/virtmix"
cargo clean
echo
./assets/install.sh -y
echo
echo "Done. Close VirtMix (tray icon > Close VirtMix), then start it again."
echo
printf "Appuie sur Entree pour fermer cette fenetre..."
read _
"#,
        dir.display()
    );
    std::fs::write(&path, corps)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(path)
}

/// `gnome-terminal` a retire `-e` au profit de `--` ; les autres gardent `-e`. On
/// commence par l'alternative Debian, qui pointe sur le terminal choisi par
/// l'utilisateur.
fn open_terminal(script: &Path) -> Option<String> {
    const TERMINAUX: &[(&str, &str)] = &[
        ("x-terminal-emulator", "-e"),
        ("xfce4-terminal", "-e"),
        ("konsole", "-e"),
        ("alacritty", "-e"),
        ("kitty", "-e"),
        ("gnome-terminal", "--"),
        ("xterm", "-e"),
    ];
    for (prog, flag) in TERMINAUX {
        if !crate::preflight::in_path(prog) {
            continue;
        }
        let lance = Command::new(prog)
            .arg(flag)
            .arg(script)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if lance.is_ok() {
            return Some((*prog).to_string());
        }
    }
    None
}

#[cfg(test)]
#[path = "tests/update.rs"]
mod tests;
