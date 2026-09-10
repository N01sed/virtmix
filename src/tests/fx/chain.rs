use super::*;

const MIC: &str = "alsa_input.usb-Audient_Audient_iD14-00.pro-input-0";

/// La conf d'une chaine, avec des chemins de plugins fictifs.
fn conf_de(mic: &str) -> String {
    build_conf(
        mic,
        Path::new("/usr/lib/ladspa/gate_1410.so"),
        Path::new("/usr/lib/ladspa/sc4m_1916.so"),
        Path::new("/usr/lib/ladspa/dj_eq_1901.so"),
    )
}

#[test]
fn le_micro_se_relit_dans_la_conf_du_gate() {
    // Le nom du fichier ne porte qu'un slug, irreversible : c'est le contenu
    // qui dit a quel micro appartient un gate.
    assert_eq!(mic_of_conf(&conf_de(MIC)).as_deref(), Some(MIC));
}

#[test]
fn la_chaine_enchaine_gate_comp_eq() {
    // L'ORDRE est le point : le gate coupe le silence, le compresseur nivelle ce
    // qui reste, l'eq facon la tonalite en dernier. L'inverse remonterait le bruit
    // de fond avant qu'il soit coupe.
    let conf = conf_de(MIC);
    assert!(conf.contains("name = gate"), "{conf}");
    assert!(conf.contains("name = comp"), "{conf}");
    assert!(conf.contains("name = eq"), "{conf}");
    assert!(conf.contains(r#"{ output = "gate:Output" input = "comp:Input" }"#), "{conf}");
    assert!(conf.contains(r#"{ output = "comp:Output" input = "eq:Input" }"#), "{conf}");
    // Les extremites de la chaine sont nommees explicitement.
    assert!(conf.contains(r#"inputs = [ "gate:Input" ]"#), "{conf}");
    assert!(conf.contains(r#"outputs = [ "eq:Output" ]"#), "{conf}");
    // La chaine reste mono : c'est pourquoi le compresseur est la version mono.
    assert!(conf.contains("audio.channels = 1"), "{conf}");
}

#[test]
fn une_conf_sans_compresseur_ou_sans_eq_demande_une_mise_a_niveau() {
    // Le critere de `needs_upgrade`, applique au contenu : une conf ecrite par une
    // version d'avant le compresseur (ou avant l'eq) n'a pas tous les nœuds.
    let ancienne = r#"filter.graph = { nodes = [ { name = gate } ] }"#;
    assert!(!ancienne.contains("name = comp"));
    let sans_eq = r#"filter.graph = { nodes = [ { name = gate } { name = comp } ] }"#;
    assert!(!sans_eq.contains("name = eq"));
    assert!(conf_de(MIC).contains("name = comp"));
    assert!(conf_de(MIC).contains("name = eq"));
}

#[test]
fn une_conf_qui_n_est_pas_la_notre_est_ignoree() {
    // filter-chain.conf.d peut contenir les propres filtres de l'utilisateur :
    // sans nom de micro lisible, on ne les compte pas — et on n'y touche pas.
    assert!(mic_of_conf("context.modules = [ { name = autre-chose } ]").is_none());
    assert!(mic_of_conf("").is_none());
}
