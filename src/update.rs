//! Mettre VirtMix a jour depuis ses sources.
//!
//! L'appli s'installe en la compilant : se mettre a jour, c'est donc `git pull`
//! puis relancer l'installeur. Deux difficultes, et elles decident de tout :
//!
//! 1. **Le binaire installe ne sait pas d'ou il vient.** `~/.local/bin/virtmix` n'a
//!    aucun lien avec le depot clone, qui peut etre n'importe ou — ou avoir ete
//!    efface. L'installeur laisse donc un marqueur (`~/.config/virtmix/source`).
//! 2. **Compiler prend des minutes et peut echouer.** Le faire en silence derriere
//!    une fenetre figee serait le pire des choix : la mise a jour s'execute dans un
//!    TERMINAL, ou l'utilisateur voit la compilation, les erreurs, et le moment ou
//!    c'est fini.
//!
//! La verification, elle, touche au reseau : elle part sur un thread et rend sa
//! reponse a la boucle d'evenements.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Ce que la verification a trouve.
pub enum Status {
    /// Rien a faire : on est sur le dernier commit connu du depot distant.
    UpToDate,
    /// Des commits attendent. Le nombre est ce qui rend le message credible.
    Available(u32),
    /// Pas de sources utilisables : installation depuis un paquet, depot efface,
    /// ou copie sans `.git`. La mise a jour se fera a la main.
    NoSource,
    /// Git a repondu autre chose. Le texte est destine a l'ecran.
    Failed(String),
}

impl Status {
    /// Le message tel qu'il s'affiche dans le panneau.
    pub fn message(&self) -> String {
        match self {
            Status::UpToDate => "à jour".to_string(),
            Status::Available(1) => "1 mise à jour disponible".to_string(),
            Status::Available(n) => format!("{n} mises à jour disponibles"),
            Status::NoSource => "sources introuvables — mise à jour manuelle".to_string(),
            Status::Failed(e) => format!("vérification impossible : {e}"),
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

/// Le depot des sources, s'il est utilisable.
///
/// Le marqueur d'abord ; a defaut, le depot qui contient l'executable courant —
/// c'est le cas du developpeur qui lance `target/debug/virtmix` sans avoir installe.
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

/// Un depot git avec les sources de VirtMix — les deux, pour ne pas confondre avec
/// un depot quelconque qui contiendrait le binaire.
fn is_repo(dir: &Path) -> bool {
    dir.join(".git").exists() && dir.join("assets/install.sh").exists()
}

/// Interroge le depot distant et compte ce qui manque. **Bloquant** (reseau) :
/// a appeler depuis un thread.
pub fn check() -> Status {
    let Some(dir) = source_dir() else {
        return Status::NoSource;
    };
    if let Err(e) = git(&dir, &["fetch", "--quiet"]) {
        return Status::Failed(e);
    }
    // Ce que le distant a et que nous n'avons pas. `@{u}` = la branche suivie ;
    // son absence est un depot local sans distant, pas une erreur a afficher
    // comme une panne.
    match git(&dir, &["rev-list", "--count", "HEAD..@{u}"]) {
        Ok(n) => match n.trim().parse::<u32>() {
            Ok(0) => Status::UpToDate,
            Ok(n) => Status::Available(n),
            Err(_) => Status::Failed("réponse de git illisible".to_string()),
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
        .map_err(|e| format!("git introuvable ({e})"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err.lines().next().unwrap_or("échec").trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Lance la mise a jour dans un terminal. Renvoie le message a afficher.
///
/// Volontairement PAS en silence : la compilation dure, elle parle, et elle peut
/// echouer sur un depot modifie localement. L'utilisateur doit voir ca.
pub fn apply() -> String {
    let Some(dir) = source_dir() else {
        return Status::NoSource.message();
    };
    let script = match write_script(&dir) {
        Ok(p) => p,
        Err(e) => return format!("mise à jour impossible : {e}"),
    };
    match open_terminal(&script) {
        Some(term) => format!("mise à jour lancée dans {term} — relance VirtMix ensuite"),
        None => "aucun terminal trouvé — lance ./assets/install.sh à la main".to_string(),
    }
}

/// Le script que le terminal executera. Un fichier plutot qu'une longue ligne de
/// commande : les terminaux ne s'accordent pas sur la facon de passer des arguments.
fn write_script(dir: &Path) -> std::io::Result<PathBuf> {
    let path = std::env::temp_dir().join("virtmix-maj.sh");
    let corps = format!(
        r#"#!/bin/sh
set -e
cd "{}"
echo "== Mise a jour de VirtMix =="
echo
git pull --ff-only
echo
./assets/install.sh --skip-deps -y
echo
echo "Termine. Ferme VirtMix (icone de la zone de notification > Fermer) puis relance-le."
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

/// Ouvre le premier terminal disponible sur ce script.
///
/// `gnome-terminal` a retire `-e` au profit de `--` ; les autres gardent `-e`. On
/// essaie dans l'ordre, en commencant par l'alternative Debian qui pointe sur le
/// terminal choisi par l'utilisateur.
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
