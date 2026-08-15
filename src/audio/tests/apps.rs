use super::*;

const SINKS_SHORT: &str = include_str!("../../../tests/fixtures/pactl-sinks-short.txt");
const SINK_INPUTS: &str = include_str!("../../../tests/fixtures/pactl-sink-inputs.txt");

#[test]
fn sink_map_index_vers_node_name() {
    let map = parse_sink_map(SINKS_SHORT);
    assert_eq!(map.get(&47).map(String::as_str), Some("iD14_Stereo"));
    assert_eq!(map.get(&55).map(String::as_str), Some("sink.musique"));
    assert_eq!(map.len(), 7);
}

#[test]
fn sink_inputs_nomme_par_application_name() {
    let apps = parse_sink_inputs(SINK_INPUTS, &parse_sink_map(SINKS_SHORT));
    let discord = apps.iter().find(|a| a.name == "WEBRTC VoiceEngine").unwrap();
    assert_eq!(discord.index, 173201);
    assert_eq!(discord.sink, "sink.discord"); // Sink: 53
}

#[test]
fn sink_inputs_exclut_notre_plomberie() {
    let apps = parse_sink_inputs(SINK_INPUTS, &parse_sink_map(SINKS_SHORT));
    assert!(
        !apps.iter().any(|a| a.name.starts_with("playback.")),
        "les loopbacks de bus ne sont pas des applications : {:?}",
        apps.iter().map(|a| &a.name).collect::<Vec<_>>()
    );
}

#[test]
fn sink_inputs_exclut_le_noeud_fx() {
    // La sortie d'un filter-chain (fx.<micro>) est de la plomberie, pas une
    // application : elle apparaissait dans le Bus Mapper des qu'un gate etait
    // actif, sur une ligne sans bus (son "Sink: 4294967295" etant inconnu).
    let apps = parse_sink_inputs(SINK_INPUTS, &parse_sink_map(SINKS_SHORT));
    assert!(
        !apps.iter().any(|a| a.name.starts_with("fx.")),
        "{:?}",
        apps.iter().map(|a| &a.name).collect::<Vec<_>>()
    );
}

#[test]
fn is_plumbing_couvre_les_quatre_prefixes() {
    for nom in [
        "playback.sink.musique",
        "capture.fx.mon-micro",
        "fx.mon-micro",
        "virtmix.meter.42",
    ] {
        assert!(is_plumbing(nom), "{nom}");
    }
    // Une vraie application ne doit surtout pas etre filtree.
    for nom in ["WEBRTC VoiceEngine", "Google Chrome", "mpv", "OBS"] {
        assert!(!is_plumbing(nom), "{nom}");
    }
}

#[test]
fn sink_inputs_repli_sur_media_name_puis_index() {
    let sinks = HashMap::new();
    // Pas d'application.name -> media.name.
    let apps = parse_sink_inputs("Sink Input #7\n\tmedia.name = \"playStream\"\n", &sinks);
    assert_eq!(apps[0].name, "playStream");
    // Ni l'un ni l'autre -> "app <index>".
    let apps = parse_sink_inputs("Sink Input #7\n\tSink: 1\n", &sinks);
    assert_eq!(apps[0].name, "app 7");
}

#[test]
fn sink_inputs_application_name_prime_sur_media_name() {
    let apps = parse_sink_inputs(
        "Sink Input #7\n\tmedia.name = \"playStream\"\n\tapplication.name = \"Discord\"\n",
        &HashMap::new(),
    );
    assert_eq!(apps[0].name, "Discord");
}

#[test]
fn sink_inputs_sink_inconnu_donne_une_chaine_vide() {
    let apps = parse_sink_inputs("Sink Input #7\n\tSink: 4294967295\n", &HashMap::new());
    assert_eq!(apps[0].sink, "");
}

#[test]
fn sink_inputs_vide() {
    assert!(parse_sink_inputs("", &HashMap::new()).is_empty());
}
