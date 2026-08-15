use super::*;

const PW_METADATA: &str = include_str!("../../../tests/fixtures/pw-metadata-settings.txt");

#[test]
fn setting_lit_la_valeur() {
    assert_eq!(parse_setting(PW_METADATA, "clock.rate"), 48000);
    assert_eq!(parse_setting(PW_METADATA, "clock.quantum"), 512);
}

#[test]
fn setting_distingue_force_et_courant() {
    // La cle est ancree sur "key:'...'", sinon "clock.rate" attraperait aussi
    // la ligne "clock.force-rate" et l'appli croirait un taux force.
    assert_eq!(parse_setting(PW_METADATA, "clock.force-rate"), 0);
    assert_eq!(parse_setting(PW_METADATA, "clock.force-quantum"), 0);
    assert_eq!(parse_setting(PW_METADATA, "clock.rate"), 48000);
}

#[test]
fn setting_absent_ou_non_entier() {
    assert_eq!(parse_setting(PW_METADATA, "clock.inexistant"), 0);
    // "clock.allowed-rates" vaut "[ 48000 ]" : pas un entier -> 0.
    assert_eq!(parse_setting(PW_METADATA, "clock.allowed-rates"), 0);
}
