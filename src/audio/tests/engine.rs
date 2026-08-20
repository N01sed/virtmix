use super::*;

#[test]
fn le_micro_d_un_casque_bluetooth_n_est_jamais_mesure() {
    // Le bug qui degradait l'ecoute : poser un VU-metre dessus ouvre le
    // transport SCO et fait tomber tout le casque en HFP mono 16 kHz.
    assert!(!meterable("bluez_input.70:8C:F2:63:B0:49", true));
}

#[test]
fn le_sink_du_meme_casque_reste_mesure() {
    // C'est son monitor qu'on capture, pas son micro : aucun transport SCO
    // reclame, et c'est le VU dont l'utilisateur a besoin pour l'ecoute.
    assert!(meterable("bluez_output.70_8C_F2_63_B0_49.1", false));
}

#[test]
fn les_micros_filaires_restent_mesures() {
    // La restriction ne doit toucher QUE le Bluetooth : un micro USB ou
    // interne n'a pas de profil a basculer.
    assert!(meterable(
        "alsa_input.usb-Audient_Audient_iD14-00.pro-input-0",
        true
    ));
    assert!(meterable("micro-virtuel", true));
    assert!(meterable("fx.alsa_input.usb-Audient", true));
}

#[test]
fn les_bus_et_sinks_materiels_restent_mesures() {
    for n in ["sink.jeux", "iD14_Stereo", "alsa_output.usb-Audient"] {
        assert!(meterable(n, false), "{n}");
    }
}

// ------------------------------------------------- plomberie Bluetooth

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
