use super::*;

const SINKS: &str = include_str!("../../../tests/fixtures/pactl-sinks.txt");

#[test]
fn retient_le_nom_et_le_libelle() {
    let d = parse_sinks(SINKS);
    let id14 = d.iter().find(|d| d.name == "iD14_Stereo").unwrap();
    assert_eq!(id14.description, "Audient iD14 Stereo");
}

#[test]
fn ecarte_les_bus_de_la_table() {
    // sink.jeux / sink.musique... sont NOS bus : les proposer comme sortie A1
    // n'aurait pas de sens (un bus retombe deja dans A1).
    let d = parse_sinks(SINKS);
    assert!(!d.iter().any(|d| d.name.starts_with("sink.")), "{d:?}");
}

#[test]
fn garde_le_materiel_et_les_cables_virtuels() {
    let d = parse_sinks(SINKS);
    let noms: Vec<&str> = d.iter().map(|d| d.name.as_str()).collect();
    assert!(noms.contains(&"alsa_output.usb-Audient_Audient_iD14-00.pro-output-0"));
    assert!(noms.contains(&"alsa_output.platform-snd_aloop.0.analog-stereo"));
    assert_eq!(noms.len(), 3); // + iD14_Stereo
}

#[test]
fn un_sink_sans_description_retombe_sur_son_nom() {
    let d = parse_sinks("Sink #1\n\tName: brut\n");
    assert_eq!(d[0].description, "brut");
}

#[test]
fn les_sources_excluent_les_monitors_de_sink() {
    // Chaque sink expose un monitor qui apparait dans la liste des sources :
    // les retenir ferait passer tous les bus pour des micros.
    let text = "37\tmicro-virtuel\tPipeWire\tfloat32le 2ch\tIDLE\n\
                47\tiD14_Stereo.monitor\tPipeWire\tfloat32le 2ch\tRUNNING\n\
                94\talsa_input.usb-Audient\tPipeWire\ts32le 12ch\tRUNNING\n";
    assert_eq!(
        parse_sources(text),
        vec!["micro-virtuel", "alsa_input.usb-Audient"]
    );
}

#[test]
fn sortie_vide_donne_aucun_peripherique() {
    // pactl absent (autre systeme, session sans PipeWire) : liste vide, pas de
    // panique — l'appli doit rester utilisable sans sortie configuree.
    assert!(parse_sinks("").is_empty());
}

// ---- node_exists : la comparaison de `pactl list short` ----

const SOURCES: &str = "37\tmicro-virtuel\tPipeWire\tfloat32le 2ch 48000Hz\tIDLE\n\
                       47\tiD14_Stereo.monitor\tPipeWire\tfloat32le 2ch 48000Hz\tRUNNING\n";

#[test]
fn reconnait_un_noeud_deja_present() {
    assert!(has_node(SOURCES, "micro-virtuel"));
}

#[test]
fn ne_confond_pas_un_noeud_avec_son_monitor() {
    // "iD14_Stereo" n'est PAS present dans cette liste — seul son monitor l'est.
    // Une comparaison par prefixe aurait conclu l'inverse et saute la creation.
    assert!(!has_node(SOURCES, "iD14_Stereo"));
}

#[test]
fn absence_detectee_sur_une_liste_vide() {
    assert!(!has_node("", "micro-virtuel"));
}
