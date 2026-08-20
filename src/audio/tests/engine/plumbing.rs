//! Le marqueur `bluez5.loopback` : ce qui distingue un vrai micro de la
//! plomberie qu'un casque A2DP fait apparaitre.

use super::*;

#[test]
fn un_casque_a2dp_n_est_pas_une_entree_materielle() {
    // Le defaut signale : des AirPods connectes en lecture seule faisaient
    // apparaitre une entree « winpeas airpods » qui ne pouvait rien porter. Le
    // nœud existe bien, mais c'est celui qui porte leur SORTIE (`media.name` =
    // « winpeas airpods output »), pas leur micro.
    assert!(is_plumbing(Some("true")));
    assert!(is_plumbing(Some("True")));
}

#[test]
fn un_vrai_micro_n_a_pas_ce_marqueur() {
    // Absent sur tout le reste : cartes ALSA, micros virtuels, bus. Et un nœud qui
    // porterait le marqueur a `false` est un nœud normal — le marqueur ne se lit
    // pas comme « c'est du Bluetooth », mais comme « c'est de la plomberie ».
    assert!(!is_plumbing(None));
    assert!(!is_plumbing(Some("false")));
    assert!(!is_plumbing(Some("")));
}

#[test]
fn une_valeur_inattendue_ne_masque_rien() {
    // Masquer par erreur, c'est faire disparaitre le micro de l'utilisateur. Dans le
    // doute, on montre.
    assert!(!is_plumbing(Some("peut-etre")));
    assert!(!is_plumbing(Some("0")));
}
