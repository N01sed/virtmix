use super::*;

#[test]
fn volume_simple() {
    assert_eq!(parse_volume("Volume: 0.74\n"), (0.74, false));
}

#[test]
fn volume_mute() {
    assert_eq!(parse_volume("Volume: 0.74 [MUTED]\n"), (0.74, true));
}

#[test]
fn volume_au_dela_de_un() {
    // wpctl accepte le boost au-dela de 100 % : il ne faut pas le tronquer.
    assert_eq!(parse_volume("Volume: 1.35\n"), (1.35, false));
}

#[test]
fn volume_sortie_inattendue_est_neutre() {
    // Noeud inexistant : wpctl n'ecrit rien sur stdout -> on affiche 100 %.
    assert_eq!(parse_volume(""), (1.0, false));
    assert_eq!(parse_volume("Node '47' not found\n"), (1.0, false));
}
