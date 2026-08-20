//! Le selecteur de fichier du bureau, emprunte comme le reste de la plomberie.

use crate::profile;

/// Un selecteur de fichier graphique, s'il y en a un sur cette machine.
///
/// Slint n'en fournit pas, et en ajouter un ferait entrer une dependance GUI
/// entiere pour deux boutons : on emprunte celui du bureau, comme le reste de
/// l'appli emprunte `pactl`. Sans lui, le champ de chemin reste utilisable.
pub(crate) fn file_picker() -> Option<&'static str> {
    ["zenity", "kdialog"]
        .into_iter()
        .find(|p| crate::preflight::in_path(p))
}

/// `save` distingue « enregistrer sous » de « ouvrir » : le premier accepte un
/// fichier qui n'existe pas encore. Bloque la boucle le temps du dialogue, ce qu'on
/// attend d'une fenetre modale.
pub(crate) fn pick_file(save: bool, suggestion: &str) -> Option<String> {
    let prog = file_picker()?;
    let depart = profile::expand(suggestion);
    let depart = depart.to_string_lossy();

    let args: Vec<String> = match prog {
        "zenity" => {
            let mut a = vec![
                "--file-selection".into(),
                "--title=Profil VirtMix".into(),
                format!("--filename={depart}"),
            ];
            if save {
                a.push("--save".into());
            }
            a
        }
        _ => vec![
            if save { "--getsavefilename" } else { "--getopenfilename" }.into(),
            depart.into_owned(),
            "*.json".into(),
        ],
    };

    // Un dialogue annule sort en erreur avec une sortie vide : rien a distinguer.
    let out = std::process::Command::new(prog)
        .args(&args)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let choix = out.trim().to_string();
    (!choix.is_empty()).then_some(choix)
}
