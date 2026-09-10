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

// --------------------------------------------- stereo_pair

#[test]
fn stereo_pair_double_sur_deux_ports_au_centre() {
    let dsts = vec!["b:in_FL".to_string(), "b:in_FR".to_string()];
    assert_eq!(stereo_pair(&dsts, 0), &dsts[..]);
}

#[test]
fn stereo_pair_ne_deborde_pas_sur_un_peripherique_a_plus_de_deux_ports() {
    // Le cas reel : l'iD14 pro-output-0 a six ports AUX0..AUX5. Une tranche
    // source qui l'envoie directement ne doit toucher que les deux premiers,
    // pas se disperser sur les quatre autres.
    let dsts: Vec<String> = (0..6).map(|i| format!("id14:playback_AUX{i}")).collect();
    assert_eq!(stereo_pair(&dsts, 0), &dsts[..2]);
}

#[test]
fn stereo_pair_garde_un_port_unique_tel_quel_quel_que_soit_le_panoramique() {
    let dsts = vec!["mono:in".to_string()];
    for pan in [-1, 0, 1] {
        assert_eq!(stereo_pair(&dsts, pan), &dsts[..]);
    }
}

#[test]
fn stereo_pair_d_une_liste_vide_est_vide() {
    let dsts: Vec<String> = Vec::new();
    assert!(stereo_pair(&dsts, 0).is_empty());
}

#[test]
fn le_panoramique_dur_isole_un_seul_cote() {
    let dsts = vec!["b:in_FL".to_string(), "b:in_FR".to_string()];
    assert_eq!(stereo_pair(&dsts, -1), &dsts[..1], "gauche");
    assert_eq!(stereo_pair(&dsts, 1), &dsts[1..], "droite");
    assert_eq!(stereo_pair(&dsts, 0), &dsts[..], "centre = les deux");
}

// ------------------------------------------------- stereo_sources

#[test]
fn stereo_sources_prend_le_canal_et_son_voisin() {
    let srcs: Vec<String> = (0..4).map(|i| format!("id14:capture_AUX{i}")).collect();
    let (gauche, droite) = stereo_sources(&srcs, 2).unwrap();
    assert_eq!(gauche, "id14:capture_AUX2");
    assert_eq!(droite, "id14:capture_AUX3");
}

#[test]
fn stereo_sources_double_le_canal_sans_voisin() {
    // Dernier port de la liste : pas de N+1, on redonne le meme port des deux
    // cotes plutot que de laisser le canal droit muet.
    let srcs: Vec<String> = (0..4).map(|i| format!("id14:capture_AUX{i}")).collect();
    let (gauche, droite) = stereo_sources(&srcs, 3).unwrap();
    assert_eq!(gauche, "id14:capture_AUX3");
    assert_eq!(droite, "id14:capture_AUX3");
}

#[test]
fn stereo_sources_replie_sur_le_premier_port_hors_bornes() {
    let srcs = vec!["mono:out".to_string()];
    let (gauche, droite) = stereo_sources(&srcs, 5).unwrap();
    assert_eq!(gauche, "mono:out");
    assert_eq!(droite, "mono:out");
}

#[test]
fn stereo_sources_d_une_liste_vide_ne_donne_rien() {
    assert!(stereo_sources(&[], 0).is_none());
}

// ------------------------------------------------- le VU suit le canal

/// `pw-link -l` : chaque source en colonne 0, ses destinations indentees.
const LIENS: &str = "\
alsa_input.id14:capture_AUX0
  |-> virtmix.meter.98:input_FL
  |-> virtmix.meter.98:input_FR
  |-> capture.fx.alsa_input.id14:input_MONO
alsa_input.id14:capture_AUX2
  |-> autre.chose:input_FL
sink.musique:monitor_FL
  |-> virtmix.meter.52:input_FL
";

#[test]
fn on_compte_les_liens_d_un_port_vers_un_noeud() {
    assert_eq!(count_links(LIENS, "alsa_input.id14:capture_AUX0", "virtmix.meter.98"), 2);
}

#[test]
fn un_canal_qui_n_alimente_pas_le_vu_ne_compte_pas() {
    // Le cas qui decide de tout : le VU est reste sur AUX0 alors que la tranche
    // envoie AUX2. Sans ce zero, on croirait le lien deja au bon endroit et on ne
    // le refera jamais.
    assert_eq!(count_links(LIENS, "alsa_input.id14:capture_AUX2", "virtmix.meter.98"), 0);
}

#[test]
fn les_destinations_d_un_autre_port_ne_debordent_pas() {
    // Les blocs se suivent sans separateur : mal delimiter le bloc courant ferait
    // compter les liens du voisin.
    assert_eq!(count_links(LIENS, "sink.musique:monitor_FL", "virtmix.meter.98"), 0);
    assert_eq!(count_links(LIENS, "sink.musique:monitor_FL", "virtmix.meter.52"), 1);
}

#[test]
fn un_noeud_dont_le_nom_est_un_prefixe_n_est_pas_confondu() {
    // `virtmix.meter.9` ne doit pas ramasser les liens de `virtmix.meter.98`.
    assert_eq!(count_links(LIENS, "alsa_input.id14:capture_AUX0", "virtmix.meter.9"), 0);
}

#[test]
fn un_listing_vide_ne_compte_rien() {
    assert_eq!(count_links("", "a:b", "c"), 0);
}
