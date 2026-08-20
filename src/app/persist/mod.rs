//! Le profil vivant : le RELEVER depuis ce qui est a l'ecran, et l'APPLIQUER au
//! graphe. `crate::profile` tient le document ; ce module est le seul endroit qui
//! le confronte au materiel.
//!
//! **Rien ne s'ecrit tout seul** : le fichier ne change que sur ENREGISTRER. Le
//! releve tourne quand meme une fois par seconde, non pour conserver, mais pour
//! dire a l'ecran qu'il reste quelque chose a enregistrer — le seul filet qui
//! remplace la sauvegarde automatique.
//!
//! **Le releve se prend sur les modeles Slint, pas sur le graphe** : ce qui
//! s'affiche est deja le resultat d'une lecture du graphe, et le reprendre couterait
//! une seconde salve de `pw-link` pour le meme resultat.
//!
//! **L'application se fait en deux temps** : on ne peut pas cabler sur des noeuds
//! qui n'existent pas encore. La premiere phase fait exister, la seconde cable.

mod apply;
mod capture;
mod picker;

pub(super) use picker::{file_picker, pick_file};

pub(super) fn default_export_path() -> String {
    "~/virtmix-profil.json".to_string()
}
