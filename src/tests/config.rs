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

fn stored(outputs: &[&str]) -> Config {
    Config {
        mics: vec![DEFAULT_MIC.into()],
        outputs: outputs.iter().map(|s| s.to_string()).collect(),
    }
}

/// Les emplacements de sortie attendus, completes a MAX_OUTPUTS pour comparer.
fn slots(outputs: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = outputs.iter().map(|s| s.to_string()).collect();
    pad(&mut v, MAX_OUTPUTS);
    v
}

/// Les emplacements de micro attendus, completes a MAX_MICS pour comparer.
fn mic_slots(mics: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = mics.iter().map(|s| s.to_string()).collect();
    pad(&mut v, MAX_MICS);
    v
}

#[test]
fn machine_neuve_prend_la_sortie_par_defaut() {
    // Rien de memorise : A1 = sortie par defaut du systeme, le reste libre.
    let c = resolve(&stored(&[]), &devices(), "hdmi");
    assert_eq!(c.outputs, slots(&["hdmi"]));
    assert_eq!(c.mics, mic_slots(&[DEFAULT_MIC]));
}

#[test]
fn le_choix_de_l_utilisateur_prime_sur_le_defaut_systeme() {
    let c = resolve(&stored(&["casque", "cable-virtuel"]), &devices(), "hdmi");
    assert_eq!(c.outputs, slots(&["casque", "cable-virtuel"]));
}

#[test]
fn une_sortie_absente_est_conservee() {
    // LE point qui a change avec le Bluetooth : les AirPods sont eteints les
    // trois quarts du temps. Les effacer a chaque demarrage rendrait le
    // reglage A2 inutilisable — on garde le nom, le bouton sera simplement
    // masque tant que le peripherique n'est pas la.
    let c = resolve(&stored(&["casque", "airpods"]), &devices(), "casque");
    assert_eq!(c.outputs, slots(&["casque", "airpods"]));
}

#[test]
fn les_emplacements_ne_se_compactent_pas() {
    // A2 vide ne fait pas remonter A3 : sinon les boutons d'un strip
    // changeraient de destination sous les doigts de l'utilisateur.
    let c = resolve(&stored(&["casque", "", "cable-virtuel"]), &devices(), "casque");
    assert_eq!(c.outputs, slots(&["casque", "", "cable-virtuel"]));
}

#[test]
fn aucune_sortie_presente_fait_installer_un_secours() {
    // Toutes les sorties memorisees sont absentes : on ne laisse pas la
    // machine muette, on installe la sortie par defaut du systeme...
    let c = resolve(&stored(&["interface-usb", "airpods"]), &devices(), "casque");
    // ...dans le premier emplacement LIBRE, sans rien ecraser.
    assert_eq!(c.outputs, slots(&["interface-usb", "airpods", "casque"]));
}

#[test]
fn le_secours_n_ecrase_jamais_un_choix_delibere() {
    // Cinq choix, tous absents aujourd'hui : en remplacer un d'autorite
    // serait pire que de laisser l'utilisateur corriger dans ⚙.
    let s = stored(&["partie-1", "partie-2", "partie-3", "partie-4", "partie-5"]);
    let c = resolve(&s, &devices(), "casque");
    assert_eq!(
        c.outputs,
        slots(&["partie-1", "partie-2", "partie-3", "partie-4", "partie-5"])
    );
}

#[test]
fn sans_defaut_systeme_on_prend_la_premiere_sortie() {
    let c = resolve(&stored(&[]), &devices(), "");
    assert_eq!(c.outputs, slots(&["casque"]));
}

#[test]
fn aucune_sortie_du_tout_ne_panique_pas() {
    // Session sans PipeWire, ou pactl absent : l'appli doit demarrer quand meme.
    let c = resolve(&stored(&["casque", "hdmi"]), &[], "casque");
    assert_eq!(c.outputs, slots(&["casque", "hdmi"]));
}

#[test]
fn un_doublon_dans_le_fichier_est_neutralise() {
    // Deux emplacements vers la meme destination : couper l'un couperait
    // l'autre. Seule la premiere occurrence survit.
    let c = resolve(&stored(&["casque", "hdmi", "casque"]), &devices(), "casque");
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
    assert_eq!(resolve(&vide, &devices(), "hdmi").mics, mic_slots(&[DEFAULT_MIC]));
}

#[test]
fn b1_ne_bouge_jamais_une_fois_pose() {
    // Le coeur de l'invariant : une valeur B1 deja memorisee n'est JAMAIS
    // remplacee, meme par le defaut. Les applications memorisent ce nom.
    let c = resolve(&stored_mics(&["mon-micro-a-moi"]), &devices(), "casque");
    assert_eq!(c.mics[0], "mon-micro-a-moi");
}

#[test]
fn b2_b3_restent_libres_par_defaut() {
    let c = resolve(&stored(&[]), &devices(), "casque");
    assert_eq!(c.mics, vec![DEFAULT_MIC.to_string(), String::new(), String::new()]);
}

#[test]
fn un_doublon_de_micro_est_neutralise() {
    let c = resolve(&stored_mics(&["micro-virtuel", "micro-virtuel"]), &devices(), "casque");
    assert_eq!(c.mics, mic_slots(&[DEFAULT_MIC]));
}

fn stored_mics(mics: &[&str]) -> Config {
    Config {
        mics: mics.iter().map(|s| s.to_string()).collect(),
        outputs: Vec::new(),
    }
}
