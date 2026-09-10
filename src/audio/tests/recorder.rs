use super::*;

#[test]
fn le_nom_de_fichier_asepetise_le_libelle_et_garde_l_horodatage() {
    assert_eq!(
        build_file_name("Micro Virtuel", "20260907-001500"),
        "micro-virtuel-20260907-001500.wav"
    );
}

#[test]
fn deux_horodatages_differents_ne_se_percutent_jamais() {
    let a = build_file_name("iD14", "20260907-001500");
    let b = build_file_name("iD14", "20260907-001501");
    assert_ne!(a, b);
}
