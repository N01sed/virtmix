use super::*;

fn fichiers(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn la_conf_d_un_ancien_micro_est_retiree() {
    // La limitation n°1 : changer `mic` laissait les deux confs, donc deux
    // micros virtuels au demarrage suivant.
    let f = fichiers(&["60-virtmix-ancien.conf", "60-virtmix-nouveau.conf"]);
    assert_eq!(
        stale_confs(&f, &fichiers(&["60-virtmix-nouveau.conf"])),
        vec!["60-virtmix-ancien.conf"]
    );
}

#[test]
fn la_conf_du_micro_courant_ne_l_est_jamais() {
    let f = fichiers(&["60-virtmix-courant.conf"]);
    assert!(stale_confs(&f, &fichiers(&["60-virtmix-courant.conf"])).is_empty());
}

#[test]
fn plusieurs_micros_configures_sont_tous_gardes() {
    // B1, B2, B3 actifs en meme temps : aucun des trois n'est jete.
    let f = fichiers(&[
        "60-virtmix-b1.conf",
        "60-virtmix-b2.conf",
        "60-virtmix-b3.conf",
        "60-virtmix-orphelin.conf",
    ]);
    let garder = fichiers(&["60-virtmix-b1.conf", "60-virtmix-b2.conf", "60-virtmix-b3.conf"]);
    assert_eq!(stale_confs(&f, &garder), vec!["60-virtmix-orphelin.conf"]);
}

#[test]
fn on_ne_touche_a_rien_qui_ne_soit_a_nous() {
    // On supprime dans `~/.config/pipewire/pipewire.conf.d`, un repertoire ou
    // l'utilisateur met ses propres confs. Le prefixe est le seul titre de
    // propriete dont on dispose.
    let f = fichiers(&[
        "10-mon-sink.conf",
        "60-autre-appli-bidule.conf",
        "virtmix-note.txt",
        "60-virtmix-ancien.conf.bak",
        "60-virtmix-ancien.conf",
    ]);
    assert_eq!(
        stale_confs(&f, &fichiers(&["60-virtmix-courant.conf"])),
        vec!["60-virtmix-ancien.conf"]
    );
}

#[test]
fn la_conf_porte_le_nom_demande() {
    let conf = build_conf("mon-micro", "Mon Micro");
    assert!(conf.contains("node.name        = \"mon-micro\""));
    assert!(conf.contains("media.class      = \"Audio/Source/Virtual\""));
}
