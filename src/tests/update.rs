use super::*;

#[test]
fn les_messages_disent_combien() {
    // Un nombre rend l'annonce credible ; "des mises a jour" ne dit rien.
    assert_eq!(Status::UpToDate.message(), "up to date");
    assert_eq!(Status::Available(1).message(), "1 update available");
    assert_eq!(Status::Available(4).message(), "4 updates available");
}

#[test]
fn seul_available_propose_la_mise_a_jour() {
    // Le bouton n'apparait que s'il y a vraiment quelque chose a faire : ni sur une
    // installation a jour, ni quand on ne sait pas.
    assert!(Status::Available(1).available());
    assert!(!Status::UpToDate.available());
    assert!(!Status::NoSource.available());
    assert!(!Status::Packaged.available());
    assert!(!Status::Failed("x".into()).available());
}

#[test]
fn une_installation_par_paquet_renvoie_vers_apt() {
    // Le seul signal disponible, et il suffit : /usr n'appartient qu'au
    // gestionnaire de paquets. L'installeur par les sources vise ~/.local/bin,
    // cargo target/ — aucun des deux ne peut etre confondu avec un paquet.
    assert!(packaged(Path::new("/usr/bin/virtmix")));
    assert!(!packaged(Path::new("/home/moi/.local/bin/virtmix")));
    assert!(!packaged(Path::new("/home/moi/dev/virtmix/target/release/virtmix")));

    // Le message nomme la commande : "mettre a jour par apt" sans dire laquelle
    // laisserait chercher.
    let m = Status::Packaged.message();
    assert!(m.contains("apt upgrade"), "{m}");
}

#[test]
fn un_echec_de_git_est_dit_a_l_ecran() {
    let m = Status::Failed("pas de branche suivie".into()).message();
    assert!(m.contains("pas de branche suivie"), "{m}");
}

#[test]
fn un_depot_sans_les_sources_de_virtmix_est_ecarte() {
    // `is_repo` demande les DEUX : un depot git quelconque qui contiendrait le
    // binaire (un dossier d'outils personnels, par exemple) n'est pas nos sources,
    // et y lancer `install.sh` n'aurait aucun sens.
    let base = std::env::temp_dir().join("virtmix-essai-depot");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join(".git")).unwrap();
    assert!(!is_repo(&base), "un .git seul ne suffit pas");

    std::fs::create_dir_all(base.join("assets")).unwrap();
    std::fs::write(base.join("assets/install.sh"), "#!/bin/sh\n").unwrap();
    assert!(is_repo(&base), "avec .git ET l'installeur, c'est bien nos sources");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn le_script_de_mise_a_jour_enchaine_pull_puis_installation() {
    let dir = std::env::temp_dir().join("virtmix-essai-maj");
    std::fs::create_dir_all(&dir).unwrap();
    let script = write_script(&dir).unwrap();
    let texte = std::fs::read_to_string(&script).unwrap();

    assert!(texte.contains("git pull --ff-only"), "{texte}");
    // La version installee part, et le cache de compilation avec : sans ca, cargo
    // reutilise des artefacts lies aux ANCIENNES bibliotheques du systeme.
    assert!(texte.contains("rm -f \"$HOME/.local/bin/virtmix\""), "{texte}");
    assert!(texte.contains("cargo clean"), "{texte}");
    // Plus de `--skip-deps` : le terminal est justement la pour que l'installeur
    // nomme un paquet manquant et propose de l'installer.
    assert!(texte.contains("./assets/install.sh -y"), "{texte}");
    assert!(!texte.contains("--skip-deps"), "{texte}");
    // L'ORDRE compte : on ne nettoie qu'apres un pull reussi, sinon un depot
    // modifie localement laisserait l'utilisateur sans binaire ET sans mise a jour.
    assert!(
        texte.find("git pull").unwrap() < texte.find("cargo clean").unwrap(),
        "{texte}"
    );
    assert!(
        texte.find("cargo clean").unwrap() < texte.find("install.sh").unwrap(),
        "{texte}"
    );
    // `set -e` : si le pull echoue (depot modifie localement), on n'installe pas
    // par-dessus en faisant croire que tout s'est bien passe.
    assert!(texte.contains("set -e"), "{texte}");
    // La fenetre reste ouverte : sans ca, une erreur de compilation disparaitrait
    // avant d'avoir ete lue.
    assert!(texte.contains("read _"), "{texte}");

    let _ = std::fs::remove_dir_all(&dir);
}
