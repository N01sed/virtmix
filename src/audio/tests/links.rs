use super::*;

const PW_LINK_L: &str = include_str!("../../../tests/fixtures/pw-link-l.txt");

// ---- parse_node_ports ----

#[test]
fn node_ports_filtre_sur_le_noeud() {
    let text = "sink.jeux:output_FL\nsink.jeux:output_FR\niD14_Stereo:playback_FL\n";
    assert_eq!(
        parse_node_ports(text, "sink.jeux"),
        vec!["sink.jeux:output_FL", "sink.jeux:output_FR"]
    );
}

#[test]
fn node_ports_ne_confond_pas_un_prefixe() {
    // Le ':' du prefixe evite que "sink.jeux" attrape les ports de "sink.jeux-2".
    let text = "sink.jeux-2:output_FL\nsink.jeux:output_FL\n";
    assert_eq!(parse_node_ports(text, "sink.jeux"), vec!["sink.jeux:output_FL"]);
}

#[test]
fn node_ports_conserve_l_ordre() {
    // L'ordre EST la semantique : c'est lui qui donne "canal 0, canal 1, ..."
    // du selecteur de canal micro.
    let text = (0..12)
        .map(|i| format!("mic:capture_AUX{i}\n"))
        .collect::<String>();
    let ports = parse_node_ports(&text, "mic");
    assert_eq!(ports.len(), 12);
    assert_eq!(ports[0], "mic:capture_AUX0");
    assert_eq!(ports[11], "mic:capture_AUX11");
}

// ---- parse_graph_links ----

#[test]
fn graph_links_retient_les_sorties() {
    let links = parse_graph_links(PW_LINK_L);
    // Un bus qui sort dans le casque, via le noeud de lecture de son loopback.
    assert!(links.contains(&("playback.sink.jeux".into(), "iD14_Stereo".into())));
    // Le micro passe par son filter-chain avant d'entrer dans le micro virtuel.
    assert!(links.contains(&(
        "fx.alsa_input.usb-Audient_Audient_iD14-00.pro-input-0".into(),
        "micro-virtuel".into()
    )));
}

#[test]
fn graph_links_ignore_les_entrees() {
    // "iD14_Stereo:playback_FL |<- playback.sink.jeux:output_FL" ne doit PAS
    // produire (iD14_Stereo -> playback.sink.jeux) : les '|<-' sont ignores.
    let links = parse_graph_links(PW_LINK_L);
    assert!(!links.contains(&("iD14_Stereo".into(), "playback.sink.jeux".into())));
}

#[test]
fn graph_links_ignore_nos_streams_de_metering() {
    let text = "sink.musique:monitor_FL\n  |-> virtmix.meter.42:input_FL\n  |-> iD14_Stereo:playback_FL\n";
    let links = parse_graph_links(text);
    assert!(links.contains(&("sink.musique".into(), "iD14_Stereo".into())));
    assert_eq!(links.len(), 1);
}

#[test]
fn graph_links_dedoublonne_les_canaux() {
    // Un lien stereo = 2 ports, mais une seule paire (source, destination) :
    // c'est ce qui permet de tester l'etat d'un bouton A1/A2/MIC par simple
    // appartenance a l'ensemble.
    let text = "a:out_FL\n  |-> b:in_FL\na:out_FR\n  |-> b:in_FR\n";
    assert_eq!(parse_graph_links(text).len(), 1);
}

#[test]
fn graph_links_accepte_un_espace_dans_le_nom() {
    // "WEBRTC VoiceEngine" (Discord) : le decoupage se fait sur le DERNIER ':'.
    let links = parse_graph_links(PW_LINK_L);
    assert!(links.contains(&("WEBRTC VoiceEngine".into(), "sink.discord".into())));
}

#[test]
fn graph_links_decoupe_source_et_destination_pareil() {
    // Les deux cotes se decoupent sur le DERNIER ':'. Avant, l'entete utilisait
    // rsplit_once et la destination split(':').next() : un node.name contenant
    // un ':' donnait deux noms differents pour le meme noeud, selon le cote du
    // lien ou il apparaissait — et donc un bouton A1/A2/MIC affiche a tort eteint.
    let text = "a:b:out_FL\n  |-> c:d:in_FL\n";
    let links = parse_graph_links(text);
    assert!(links.contains(&("a:b".into(), "c:d".into())));
}

#[test]
fn graph_links_ignore_un_identifiant_sans_noeud() {
    assert!(parse_graph_links("x:out\n  |-> :in_FL\n").is_empty());
    assert!(parse_graph_links(":out\n  |-> b:in_FL\n").is_empty());
}
