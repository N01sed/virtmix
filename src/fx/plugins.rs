//! Ou sont les plugins LADSPA sur CETTE machine.

use std::path::{Path, PathBuf};

/// La bibliotheque LADSPA qui porte le gate (paquet `swh-plugins`).
pub const PLUGIN_FILE: &str = "gate_1410.so";

/// Le compresseur, en version MONO : `sc4_1882` est stereo et laisserait une entree
/// et une sortie dans le vide dans nos chaines mono. Meme paquet que le gate.
pub const COMP_PLUGIN_FILE: &str = "sc4m_1916.so";

/// L'EQ 3 bandes, en version MONO. `dj_eq_1901.so` porte deux descripteurs LADSPA
/// distincts (verifie par introspection du .so) : le label `dj_eq_mono` (id 1907)
/// est celui a charger, `dj_eq` (id 1901, stereo) casserait le filter-chain — mauvais
/// compte de ports. Meme paquet que le gate et le compresseur.
pub const EQ_PLUGIN_FILE: &str = "dj_eq_1901.so";
pub const EQ_PLUGIN_LABEL: &str = "dj_eq_mono";

/// Ou chercher les plugins quand `$LADSPA_PATH` ne dit rien. Un seul chemin en dur
/// serait faux sur la moitie des distributions (multiarch Debian, `/usr/lib64`).
const LADSPA_DIRS: &[&str] = &[
    "/usr/lib/ladspa",
    "/usr/lib/x86_64-linux-gnu/ladspa",
    "/usr/lib/aarch64-linux-gnu/ladspa",
    "/usr/lib64/ladspa",
    "/usr/local/lib/ladspa",
];

/// `None` n'est pas une erreur : c'est un effet indisponible, que `preflight`
/// signale et que l'UI grise.
pub fn plugin_path_of(file: &str) -> Option<PathBuf> {
    first_existing(&search_dirs(), file, Path::exists)
}

/// Le plugin du gate — la question de reference de `preflight`, les deux effets
/// venant du meme paquet.
pub fn plugin_path() -> Option<PathBuf> {
    plugin_path_of(PLUGIN_FILE)
}

/// `$LADSPA_PATH` d'abord : la seule facon de designer une installation hors des
/// chemins systeme.
fn search_dirs() -> Vec<PathBuf> {
    let env = std::env::var("LADSPA_PATH").unwrap_or_default();
    env.split(':')
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .chain(LADSPA_DIRS.iter().map(PathBuf::from))
        .collect()
}

/// Predicat d'existence injecte : c'est l'ordre de recherche qu'on teste, pas
/// l'acces disque.
fn first_existing(
    dirs: &[PathBuf],
    file: &str,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    dirs.iter()
        .map(|d| d.join(file))
        .find(|p| exists(p))
}

#[cfg(test)]
#[path = "../tests/fx/plugins.rs"]
mod tests;
