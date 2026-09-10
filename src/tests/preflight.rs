use super::*;

/// Tout est la sauf ce qui est cite.
fn sauf(absents: &[&str]) -> Report {
    let absents: Vec<String> = absents.iter().map(ToString::to_string).collect();
    Report::of(|what| !absents.iter().any(|a| a == what))
}

#[test]
fn une_machine_complete_n_a_rien_a_dire() {
    let r = sauf(&[]);
    assert!(r.missing.is_empty());
    assert!(!r.is_fatal());
    assert_eq!(r.banner(), "");
    assert!(r.fx_available() && r.bus_available() && r.engine_tunable());
    assert!(r.recording_available());
}

#[test]
fn pipewire_arrete_est_fatal() {
    // Le cas qui donnait une fenetre vide sans un mot d'explication.
    let r = sauf(&["pipewire"]);
    assert!(r.is_fatal());
    assert!(r.fatal_text().contains("pipewire"));
}

#[test]
fn les_outils_de_base_sont_fatals() {
    for outil in ["pactl", "pw-link", "wpctl"] {
        assert!(sauf(&[outil]).is_fatal(), "{outil}");
    }
}

#[test]
fn le_plugin_du_gate_ne_l_est_pas() {
    // Sans swh-plugins l'appli reste entierement utilisable : c'est le gate,
    // et lui seul, qui disparait.
    let r = sauf(&[fx::PLUGIN_FILE]);
    assert!(!r.is_fatal());
    assert!(!r.fx_available());
    assert!(r.bus_available() && r.engine_tunable());
    assert!(r.banner().contains("swh-plugins"));
}

#[test]
fn un_gate_qu_on_ne_peut_pas_regler_ne_compte_pas_comme_disponible() {
    // Le plugin est la, mais sans pw-cli aucun reglage ne s'applique : proposer
    // le gate donnerait exactement le bouton inerte qu'on cherche a supprimer.
    assert!(!sauf(&["pw-cli"]).fx_available());
}

#[test]
fn chaque_manque_degrade_sa_seule_fonction() {
    assert!(!sauf(&["pw-loopback"]).bus_available());
    assert!(sauf(&["pw-loopback"]).fx_available());
    assert!(!sauf(&["pw-metadata"]).engine_tunable());
    assert!(sauf(&["pw-metadata"]).bus_available());
    assert!(!sauf(&["pw-record"]).recording_available());
    assert!(sauf(&["pw-record"]).bus_available() && sauf(&["pw-record"]).fx_available());
}

#[test]
fn le_meme_paquet_n_est_annonce_qu_une_fois() {
    // pw-link et wpctl viennent de paquets differents, mais pw-loopback,
    // pw-cli et pw-metadata sont tous dans pipewire-bin : une seule mention.
    let r = sauf(&["pw-loopback", "pw-cli", "pw-metadata"]);
    assert_eq!(r.packages(Level::Degraded), vec!["pipewire-bin"]);
}

#[test]
fn la_fenetre_fatale_nomme_le_paquet_a_installer() {
    let t = sauf(&["pactl", "wpctl"]).fatal_text();
    assert!(t.contains("pulseaudio-utils"), "{t}");
    assert!(t.contains("wireplumber"), "{t}");
    assert!(t.contains("apt install"), "{t}");
}

#[test]
fn un_plugin_ladspa_ne_se_cherche_pas_dans_le_path() {
    // Le bug attrape sur une capture d'ecran : en ajoutant le compresseur aux
    // prerequis sans etendre la detection, il retombait sur la recherche
    // d'executable. Resultat : un bandeau « compresseur indisponible » alors que le
    // fichier etait bien installe, et le bouton FX grise pour rien.
    let plugins: Vec<&str> = REQUIREMENTS
        .iter()
        .map(|r| r.what)
        .filter(|w| w.ends_with(".so"))
        .collect();
    assert!(plugins.contains(&fx::PLUGIN_FILE));
    assert!(plugins.contains(&fx::COMP_PLUGIN_FILE));
    // Aucun n'a sa place dans $PATH : ce sont des bibliotheques, pas des commandes.
    assert!(plugins.iter().all(|p| !in_path(p)));
}

#[test]
fn les_trois_effets_partagent_leur_disponibilite() {
    // Ils vivent dans la meme conf : il suffit qu'un fichier manque pour que le
    // service refuse de la charger, donc pour que les TROIS effets disparaissent.
    assert!(!sauf(&[fx::COMP_PLUGIN_FILE]).fx_available());
    assert!(!sauf(&[fx::PLUGIN_FILE]).fx_available());
    assert!(!sauf(&[fx::EQ_PLUGIN_FILE]).fx_available());
    // Et le paquet a installer ne se dit qu'une fois, meme s'il manque les trois.
    let r = sauf(&[fx::PLUGIN_FILE, fx::COMP_PLUGIN_FILE, fx::EQ_PLUGIN_FILE]);
    assert_eq!(r.banner().matches("swh-plugins").count(), 1, "{}", r.banner());
}
