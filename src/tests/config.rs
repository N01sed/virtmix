use super::*;

fn dev(name: &str) -> Device {
    Device {
        name: name.to_string(),
        description: name.to_string(),
    }
}

fn devices() -> Vec<Device> {
    vec![dev("casque"), dev("hdmi"), dev("cable-virtuel")]
}

fn entrees() -> Vec<Device> {
    vec![dev("micro-usb"), dev("webcam"), dev("boucle-noyau")]
}

/// Le materiel de reference : trois sorties, trois entrees, un defaut de chaque.
fn hw(default_output: &str) -> Hardware {
    Hardware {
        outputs: devices(),
        default_output: default_output.to_string(),
        inputs: entrees(),
        default_input: "micro-usb".to_string(),
    }
}

/// Materiel sans aucune sortie ni entree — machine sans PipeWire.
fn hw_vide(default_output: &str) -> Hardware {
    Hardware {
        outputs: Vec::new(),
        default_output: default_output.to_string(),
        inputs: Vec::new(),
        default_input: String::new(),
    }
}

fn stored(outputs: &[&str]) -> Config {
    Config {
        mics: vec![DEFAULT_MIC.into()],
        inputs: Vec::new(),
        outputs: outputs.iter().map(ToString::to_string).collect(),
    }
}

/// Une config qui declare deja ses entrees.
fn stored_inputs(inputs: &[&str]) -> Config {
    Config {
        mics: vec![DEFAULT_MIC.into()],
        inputs: inputs.iter().map(ToString::to_string).collect(),
        outputs: Vec::new(),
    }
}

/// Les emplacements d'entree attendus, completes a MAX_INPUTS pour comparer.
fn in_slots(inputs: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = inputs.iter().map(ToString::to_string).collect();
    pad(&mut v, MAX_INPUTS);
    v
}

/// Les emplacements de sortie attendus, completes a MAX_OUTPUTS pour comparer.
fn slots(outputs: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = outputs.iter().map(ToString::to_string).collect();
    pad(&mut v, MAX_OUTPUTS);
    v
}

/// Les emplacements de micro attendus, completes a MAX_MICS pour comparer.
fn mic_slots(mics: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = mics.iter().map(ToString::to_string).collect();
    pad(&mut v, MAX_MICS);
    v
}

#[test]
fn machine_neuve_prend_la_sortie_par_defaut() {
    // Rien de memorise : A1 = sortie par defaut du systeme, le reste libre.
    let c = resolve(&stored(&[]), &hw("hdmi"), &[]);
    assert_eq!(c.outputs, slots(&["hdmi"]));
    assert_eq!(c.mics, mic_slots(&[DEFAULT_MIC]));
}

#[test]
fn le_choix_de_l_utilisateur_prime_sur_le_defaut_systeme() {
    let c = resolve(&stored(&["casque", "cable-virtuel"]), &hw("hdmi"), &[]);
    assert_eq!(c.outputs, slots(&["casque", "cable-virtuel"]));
}

#[test]
fn une_sortie_absente_est_conservee() {
    // LE point qui a change avec le Bluetooth : les AirPods sont eteints les
    // trois quarts du temps. Les effacer a chaque demarrage rendrait le
    // reglage A2 inutilisable — on garde le nom, le bouton sera simplement
    // masque tant que le peripherique n'est pas la.
    let c = resolve(&stored(&["casque", "airpods"]), &hw("casque"), &[]);
    assert_eq!(c.outputs, slots(&["casque", "airpods"]));
}

#[test]
fn les_emplacements_ne_se_compactent_pas() {
    // A2 vide ne fait pas remonter A3 : sinon les boutons d'un strip
    // changeraient de destination sous les doigts de l'utilisateur.
    let c = resolve(&stored(&["casque", "", "cable-virtuel"]), &hw("casque"), &[]);
    assert_eq!(c.outputs, slots(&["casque", "", "cable-virtuel"]));
}

#[test]
fn aucune_sortie_presente_fait_installer_un_secours() {
    // Toutes les sorties memorisees sont absentes : on ne laisse pas la
    // machine muette, on installe la sortie par defaut du systeme...
    let c = resolve(&stored(&["interface-usb", "airpods"]), &hw("casque"), &[]);
    // ...dans le premier emplacement LIBRE, sans rien ecraser.
    assert_eq!(c.outputs, slots(&["interface-usb", "airpods", "casque"]));
}

#[test]
fn le_secours_n_ecrase_jamais_un_choix_delibere() {
    // Cinq choix, tous absents aujourd'hui : en remplacer un d'autorite
    // serait pire que de laisser l'utilisateur corriger dans ⚙.
    let s = stored(&["partie-1", "partie-2", "partie-3", "partie-4", "partie-5"]);
    let c = resolve(&s, &hw("casque"), &[]);
    assert_eq!(
        c.outputs,
        slots(&["partie-1", "partie-2", "partie-3", "partie-4", "partie-5"])
    );
}

#[test]
fn sans_defaut_systeme_on_prend_la_premiere_sortie() {
    let c = resolve(&stored(&[]), &hw(""), &[]);
    assert_eq!(c.outputs, slots(&["casque"]));
}

#[test]
fn aucune_sortie_du_tout_ne_panique_pas() {
    // Session sans PipeWire, ou pactl absent : l'appli doit demarrer quand meme.
    let c = resolve(&stored(&["casque", "hdmi"]), &hw_vide("casque"), &[]);
    assert_eq!(c.outputs, slots(&["casque", "hdmi"]));
}

#[test]
fn un_doublon_dans_le_fichier_est_neutralise() {
    // Deux emplacements vers la meme destination : couper l'un couperait
    // l'autre. Seule la premiere occurrence survit.
    let c = resolve(&stored(&["casque", "hdmi", "casque"]), &hw("casque"), &[]);
    assert_eq!(c.outputs, slots(&["casque", "hdmi"]));
}

/// Les emplacements lus dans un document JSON.
fn read(text: &str) -> Config {
    parse_slots(&serde_json::from_str(text).unwrap())
}

#[test]
fn l_ancienne_forme_a1_a2_est_relue() {
    // Une install existante ne doit pas perdre ses reglages a la mise a jour.
    let c = read(r#"{"mic":"micro-virtuel","a1":"casque","a2":"cable-virtuel"}"#);
    assert_eq!(c.mics, vec!["micro-virtuel"]);
    assert_eq!(c.outputs, vec!["casque", "cable-virtuel"]);
}

#[test]
fn json_incomplet() {
    // Fichier tronque a la main : les champs manquants valent "", et `resolve`
    // les reconstruira.
    let vide = read("{}");
    assert_eq!(vide.mics, vec![""]);
    assert_eq!(vide.outputs, vec!["", ""]);
    assert_eq!(resolve(&vide, &hw("hdmi"), &[]).mics, mic_slots(&[DEFAULT_MIC]));
}

#[test]
fn le_micro_virtuel_n_est_plus_un_reglage() {
    // L'INVERSE de l'invariant precedent, et c'est voulu : il n'y a qu'un micro
    // virtuel, c'est la sortie de l'application, et son nom n'est pas un choix.
    // Un profil qui en nommait un autre voit donc le sien remplace.
    let c = resolve(&stored_mics(&["mon-micro-a-moi"]), &hw("casque"), &[]);
    assert_eq!(c.mics, vec![DEFAULT_MIC.to_string()]);
}

#[test]
fn il_n_y_a_qu_un_seul_micro_virtuel() {
    // Un profil ecrit quand B1..B3 existaient : les deux autres disparaissent.
    let c = resolve(&stored_mics(&["a", "b", "c"]), &hw("casque"), &[]);
    assert_eq!(c.mics.len(), MAX_MICS);
    assert_eq!(c.mics, vec![DEFAULT_MIC.to_string()]);
}

// ------------------------------------------------- les entrees IN 1..3

#[test]
fn machine_neuve_prend_l_entree_par_defaut() {
    let c = resolve(&stored(&[]), &hw("casque"), &[]);
    assert_eq!(c.inputs, in_slots(&["micro-usb"]));
}

#[test]
fn une_mise_a_jour_reprend_les_entrees_deja_reglees() {
    // LE cas de la migration : un profil ecrit avant les emplacements d'entree
    // n'en declare aucun. Sans cette reprise, la mise a jour viderait la section
    // SOURCES d'une installation qui marchait.
    let deja = vec!["webcam".to_string(), "micro-usb".to_string()];
    let c = resolve(&stored(&[]), &hw("casque"), &deja);
    assert_eq!(c.inputs, in_slots(&["webcam", "micro-usb"]));
}

#[test]
fn une_entree_deja_reglee_mais_absente_n_est_pas_reprise() {
    // Elle n'existe plus sur cette machine : lui donner un emplacement
    // occuperait une place pour rien.
    let deja = vec!["micro-d-une-autre-machine".to_string()];
    let c = resolve(&stored(&[]), &hw("casque"), &deja);
    assert_eq!(c.inputs, in_slots(&["micro-usb"]));
}

#[test]
fn le_choix_de_l_utilisateur_prime_sur_la_reprise() {
    // Des qu'UNE entree est declaree, on ne complete plus : les emplacements
    // vides sont un choix, pas un oubli.
    let deja = vec!["webcam".to_string()];
    let c = resolve(&stored_inputs(&["boucle-noyau"]), &hw("casque"), &deja);
    assert_eq!(c.inputs, in_slots(&["boucle-noyau"]));
}

#[test]
fn une_entree_absente_est_conservee() {
    // Meme regle que les sorties : un micro USB debranche garde sa place.
    let c = resolve(&stored_inputs(&["micro-debranche"]), &hw("casque"), &[]);
    assert_eq!(c.inputs, in_slots(&["micro-debranche"]));
}

#[test]
fn un_doublon_d_entree_est_neutralise() {
    // Deux emplacements sur la meme entree donneraient deux tranches pour un
    // seul micro.
    let c = resolve(&stored_inputs(&["micro-usb", "micro-usb"]), &hw("casque"), &[]);
    assert_eq!(c.inputs, in_slots(&["micro-usb"]));
}

#[test]
fn sans_entree_du_tout_on_ne_panique_pas() {
    let c = resolve(&stored(&[]), &hw_vide("casque"), &["fantome".to_string()]);
    assert_eq!(c.inputs, in_slots(&[]));
}

fn stored_mics(mics: &[&str]) -> Config {
    Config {
        mics: mics.iter().map(ToString::to_string).collect(),
        inputs: Vec::new(),
        outputs: Vec::new(),
    }
}

// ---- affectation d'un emplacement ----
//
// La regle du non-doublon n'etait pas testable tant qu'elle ecrivait dans l'etat
// global : elle l'est depuis qu'elle rend une valeur.

#[test]
fn affecter_une_sortie_la_pose_dans_son_emplacement() {
    let c = stored(&["casque"]).with_output(1, "hdmi");
    assert_eq!(c.outputs, slots(&["casque", "hdmi"]));
}

#[test]
fn une_sortie_deja_prise_ailleurs_est_refusee() {
    // Deux emplacements vers la meme destination : couper l'un couperait l'autre.
    let c = stored(&["casque"]).with_output(1, "casque");
    assert_eq!(c.output(1), "");
    assert_eq!(c.output(0), "casque");
}

#[test]
fn liberer_un_emplacement_est_toujours_permis() {
    let c = stored(&["casque", "hdmi"]).with_output(0, "");
    assert_eq!(c.outputs, slots(&["", "hdmi"]));
}

#[test]
fn reaffecter_le_meme_nom_au_meme_emplacement_ne_le_vide_pas() {
    // Le doublon se juge sur les AUTRES emplacements, pas sur celui qu'on ecrit.
    let c = stored(&["casque", "hdmi"]).with_output(0, "casque");
    assert_eq!(c.output(0), "casque");
}

#[test]
fn un_emplacement_hors_bornes_ne_change_rien() {
    let avant = stored(&["casque"]);
    assert_eq!(avant.with_output(MAX_OUTPUTS, "hdmi"), avant);
    assert_eq!(avant.with_input(MAX_INPUTS, "micro-usb"), avant);
}

#[test]
fn une_entree_deja_prise_ailleurs_est_refusee() {
    // Sans ca, deux emplacements donneraient deux tranches pour un seul micro.
    let c = stored_inputs(&["micro-usb"]).with_input(1, "micro-usb");
    assert_eq!(c.input(1), "");
    assert_eq!(c.input(0), "micro-usb");
}

// ---- ce qu'est un bus ----

#[test]
fn un_sink_cree_par_l_appli_est_un_bus() {
    assert!(stored(&["casque"]).is_bus("sink.musique"));
}

#[test]
fn la_sortie_principale_se_pilote_comme_un_bus() {
    // Elle a son propre fader, et c'est a ce titre qu'elle est une colonne du
    // Bus Mapper — sans etre pour autant une tranche a envois (cf. `shows_in_rack`).
    let c = stored(&["casque", "hdmi"]);
    assert!(c.is_bus("casque"));
    assert!(!c.is_bus("hdmi"));
}

#[test]
fn sans_sortie_principale_aucun_peripherique_n_est_un_bus() {
    // A1 vide ne doit pas faire passer un nom vide pour la sortie principale.
    let c = stored(&[]);
    assert!(!c.is_bus("casque"));
    assert!(!c.is_bus(""));
}
