//! La regle de classification des tranches. Rien d'autre n'est testable ici : le
//! reste de `models` parle au graphe PipeWire.

use super::*;

fn noms(v: &[&str]) -> Vec<String> {
    v.iter().map(ToString::to_string).collect()
}

#[test]
fn un_micro_virtuel_n_est_pas_une_entree_materielle() {
    // Il se presente en `Audio/Source/Virtual` : PipeWire le donne pour une source,
    // comme un vrai micro. C'est la config qui les separe.
    let mics = noms(&["micro-virtuel"]);
    assert_eq!(
        strip_kind("micro-virtuel", true, false, &[], &mics),
        KIND_VMIC
    );
    assert_eq!(
        strip_kind("alsa_input.usb-Audient_iD14", true, false, &[], &mics),
        KIND_HW_INPUT
    );
}

#[test]
fn la_sortie_a1_est_une_sortie_pas_un_bus() {
    // `is_bus` est vrai pour A1 — elle se pilote comme un bus. La console, elle,
    // doit la ranger avec les sorties.
    let outputs = noms(&["alsa_output.usb-Audient_iD14"]);
    assert_eq!(
        strip_kind("alsa_output.usb-Audient_iD14", false, true, &outputs, &[]),
        KIND_OUTPUT
    );
}

#[test]
fn un_bus_cree_par_l_appli_reste_un_bus() {
    assert_eq!(strip_kind("sink.musique", false, true, &[], &[]), KIND_BUS);
}

#[test]
fn un_sink_materiel_sans_emplacement_est_une_sortie() {
    // Une sortie HDMI qu'aucun A1..A5 ne reclame : pas un bus, pas une entree.
    assert_eq!(strip_kind("alsa_output.hdmi", false, false, &[], &[]), KIND_OUTPUT);
}

#[test]
fn trier_par_nature_donne_l_ordre_des_sections() {
    // La rangee est triee par `kind`, et rien d'autre : c'est ce tri qui produit
    // SOURCES d'abord, puis bus, sorties et micros virtuels. Le test porte sur le
    // resultat du tri, pas sur les valeurs — ce sont elles qui doivent servir
    // l'ordre, pas l'inverse.
    let outputs = noms(&["alsa_output.id14"]);
    let mics = noms(&["micro-virtuel"]);
    let graphe = [
        ("micro-virtuel", true, false),
        ("alsa_output.id14", false, true),
        ("sink.musique", false, true),
        ("alsa_input.id14", true, false),
    ];

    let mut kinds: Vec<i32> = graphe
        .iter()
        .map(|(n, src, bus)| strip_kind(n, *src, *bus, &outputs, &mics))
        .collect();
    kinds.sort();

    assert_eq!(kinds, vec![KIND_HW_INPUT, KIND_BUS, KIND_OUTPUT, KIND_VMIC]);
}

// ---------------------------------------------------------------- ce que la rangee montre

#[test]
fn un_sink_materiel_sans_emplacement_ne_se_montre_pas() {
    // Le defaut signale : la carte expose plusieurs profils (Stereo, Pro), un seul
    // est branche en A1. Les autres n'ont pas d'envois, ne recoivent rien de la
    // table, et laissaient croire que les sorties se choisissent dans la rangee.
    let outputs = noms(&["alsa_output.id14_stereo"]);
    let entrees = noms(&["alsa_input.id14"]);
    assert!(!shows_in_rack("alsa_output.id14_pro", false, false, &outputs, &[], &entrees));
    assert!(!shows_in_rack("alsa_output.hdmi", false, false, &outputs, &[], &entrees));
}

#[test]
fn une_sortie_configuree_se_montre() {
    let outputs = noms(&["alsa_output.id14_stereo", "", "alsa_output.airpods"]);
    let entrees = noms(&["alsa_input.id14"]);
    // A1 : PipeWire la donne aussi pour un bus, elle reste une sortie affichee.
    assert!(shows_in_rack("alsa_output.id14_stereo", false, true, &outputs, &[], &entrees));
    // A3 : un emplacement plus loin dans la liste compte autant que le premier.
    assert!(shows_in_rack("alsa_output.airpods", false, false, &outputs, &[], &entrees));
}

#[test]
fn les_bus_et_le_micro_virtuel_ne_sont_jamais_masques() {
    // Ils ne viennent pas du materiel : c'est l'appli qui les fabrique, il n'y a
    // pas d'emplacement a reclamer.
    let mics = noms(&["micro-virtuel"]);
    assert!(shows_in_rack("sink.musique", false, true, &[], &mics, &[]));
    assert!(shows_in_rack("micro-virtuel", true, false, &[], &mics, &[]));
}

// ------------------------------------------------- les entrees materielles

#[test]
fn une_entree_sans_emplacement_ne_se_montre_pas() {
    // Le defaut signale : tout ce que la machine expose se retrouvait dans les
    // SOURCES — profils inutilises d'une carte, boucle noyau que rien n'alimente.
    let mics = noms(&["micro-virtuel"]);
    let entrees = noms(&["alsa_input.id14"]);
    assert!(!shows_in_rack("alsa_input.boucle", true, false, &[], &mics, &entrees));
    assert!(!shows_in_rack("alsa_input.webcam", true, false, &[], &mics, &entrees));
}

#[test]
fn une_entree_declaree_se_montre() {
    let mics = noms(&["micro-virtuel"]);
    let entrees = noms(&["alsa_input.id14", "", "alsa_input.webcam"]);
    assert!(shows_in_rack("alsa_input.id14", true, false, &[], &mics, &entrees));
    // Un emplacement plus loin dans la liste compte autant que le premier.
    assert!(shows_in_rack("alsa_input.webcam", true, false, &[], &mics, &entrees));
}

#[test]
fn aucun_emplacement_d_entree_ne_montre_aucune_entree() {
    // Les emplacements libres sont des chaines vides : les comparer au nom d'un
    // nœud ne doit reclamer personne.
    let entrees = noms(&["", "", ""]);
    assert!(!shows_in_rack("alsa_input.id14", true, false, &[], &[], &entrees));
}

#[test]
fn un_emplacement_vide_ne_montre_pas_tous_les_peripheriques() {
    // Les emplacements libres sont des chaines vides dans la config : les comparer
    // au nom d'un nœud ne doit reclamer personne.
    let outputs = noms(&["", "", ""]);
    let entrees = noms(&[]);
    assert!(!shows_in_rack("alsa_output.hdmi", false, false, &outputs, &[], &entrees));
}
