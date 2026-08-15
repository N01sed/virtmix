use super::*;

const GATE_PROPS: &str = include_str!("../../tests/fixtures/pw-cli-gate-props.txt");
const PW_LINK_L: &str = include_str!("../../tests/fixtures/pw-link-l.txt");
const MIC: &str = "alsa_input.usb-Audient_Audient_iD14-00.pro-input-0";

fn candidates() -> Vec<String> {
    ["micro-virtuel", "iD14_Stereo", "alsa_output.platform-snd_aloop.0.analog-stereo"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// La conf d'une chaine, avec des chemins de plugins fictifs.
fn conf_de(mic: &str) -> String {
    build_conf(
        mic,
        Path::new("/usr/lib/ladspa/gate_1410.so"),
        Path::new("/usr/lib/ladspa/sc4m_1916.so"),
    )
}

#[test]
fn le_micro_se_relit_dans_la_conf_du_gate() {
    // Le nom du fichier ne porte qu'un slug, irreversible : c'est le contenu
    // qui dit a quel micro appartient un gate.
    assert_eq!(mic_of_conf(&conf_de(MIC)).as_deref(), Some(MIC));
}

#[test]
fn la_chaine_enchaine_le_gate_puis_le_compresseur() {
    // L'ORDRE est le point : le gate coupe le silence, le compresseur nivelle ce
    // qui reste. L'inverse remonterait le bruit de fond avant qu'il soit coupe.
    let conf = conf_de(MIC);
    assert!(conf.contains("name = gate"), "{conf}");
    assert!(conf.contains("name = comp"), "{conf}");
    assert!(conf.contains(r#"{ output = "gate:Output" input = "comp:Input" }"#), "{conf}");
    // Les extremites de la chaine sont nommees explicitement.
    assert!(conf.contains(r#"inputs = [ "gate:Input" ]"#), "{conf}");
    assert!(conf.contains(r#"outputs = [ "comp:Output" ]"#), "{conf}");
    // La chaine reste mono : c'est pourquoi le compresseur est la version mono.
    assert!(conf.contains("audio.channels = 1"), "{conf}");
}

#[test]
fn une_conf_sans_compresseur_demande_une_mise_a_niveau() {
    // Le critere de `needs_upgrade`, applique au contenu : une conf ecrite par une
    // version d'avant le compresseur n'a pas le second nœud.
    let ancienne = r#"filter.graph = { nodes = [ { name = gate } ] }"#;
    assert!(!ancienne.contains("name = comp"));
    assert!(conf_de(MIC).contains("name = comp"));
}

/// Un faux disque : seuls les chemins listes existent.
fn disque<'a>(presents: &'a [&'a str]) -> impl Fn(&Path) -> bool + 'a {
    let presents: Vec<String> = presents.iter().map(|s| s.to_string()).collect();
    move |p: &Path| presents.iter().any(|q| Path::new(q) == p)
}

fn dirs(v: &[&str]) -> Vec<PathBuf> {
    v.iter().map(PathBuf::from).collect()
}

#[test]
fn le_plugin_se_trouve_ailleurs_que_dans_usr_lib_ladspa() {
    // Debian multiarch : le chemin ecrit en dur jusqu'ici n'existe pas, et le
    // gate passait pour actif sans jamais l'etre.
    let d = dirs(LADSPA_DIRS);
    let trouve = first_existing(
        &d,
        PLUGIN_FILE,
        disque(&["/usr/lib/x86_64-linux-gnu/ladspa/gate_1410.so"]),
    );
    assert_eq!(
        trouve,
        Some(PathBuf::from("/usr/lib/x86_64-linux-gnu/ladspa/gate_1410.so"))
    );
}

#[test]
fn le_premier_repertoire_qui_convient_gagne() {
    // L'ordre est la regle : ce qui vient de $LADSPA_PATH passe avant les
    // emplacements systeme, sinon designer une installation a soi ne servirait
    // a rien.
    let d = dirs(&["/opt/ladspa", "/usr/lib/ladspa"]);
    let trouve = first_existing(
        &d,
        PLUGIN_FILE,
        disque(&["/opt/ladspa/gate_1410.so", "/usr/lib/ladspa/gate_1410.so"]),
    );
    assert_eq!(trouve, Some(PathBuf::from("/opt/ladspa/gate_1410.so")));
}

#[test]
fn plugin_absent_partout_ne_renvoie_rien() {
    // `swh-plugins` pas installe : le gate est indisponible, et c'est un etat
    // que l'appli doit savoir dire (cf. preflight), pas une panne silencieuse.
    assert_eq!(first_existing(&dirs(LADSPA_DIRS), PLUGIN_FILE, disque(&[])), None);
}

#[test]
fn une_conf_qui_n_est_pas_la_notre_est_ignoree() {
    // filter-chain.conf.d peut contenir les propres filtres de l'utilisateur :
    // sans nom de micro lisible, on ne les compte pas — et on n'y touche pas.
    assert!(mic_of_conf("context.modules = [ { name = autre-chose } ]").is_none());
    assert!(mic_of_conf("").is_none());
}

#[test]
fn les_destinations_du_filter_chain_se_relevent_avant_suppression() {
    // Sur une vraie capture : le micro est gate et n'alimente que le micro
    // virtuel. C'est cette liste qu'il faut rebrancher sur le micro brut apres
    // la suppression — sinon le micro devient muet partout.
    let links = crate::audio::links::parse_graph_links(PW_LINK_L);
    let dests = dests_among(&fx_node(MIC), &links, &candidates());
    assert_eq!(dests, vec!["micro-virtuel".to_string()]);
}

#[test]
fn regarder_le_micro_brut_ne_donnerait_rien() {
    // Le pendant du test precedent, sur un graphe ou tout passe par le gate :
    // le micro brut n'alimente plus personne. C'est pour ca que la suppression
    // interroge `fx.<micro>` et non le micro — sinon elle ne trouverait aucune
    // destination a rebrancher, et le micro deviendrait muet partout.
    let links: std::collections::HashSet<(String, String)> = [
        (fx_node(MIC), "micro-virtuel".to_string()),
        (fx_node(MIC), "iD14_Stereo".to_string()),
    ]
    .into_iter()
    .collect();
    assert!(dests_among(MIC, &links, &candidates()).is_empty());
    assert_eq!(
        dests_among(&fx_node(MIC), &links, &candidates()),
        vec!["micro-virtuel".to_string(), "iD14_Stereo".to_string()]
    );
}

#[test]
fn une_sortie_non_alimentee_n_est_pas_retenue() {
    let links = crate::audio::links::parse_graph_links(PW_LINK_L);
    let dests = dests_among(&fx_node(MIC), &links, &candidates());
    assert!(!dests.contains(&"iD14_Stereo".to_string()));
}

#[test]
fn relit_les_valeurs_reelles() {
    // Fixture capturee sur un gate reellement regle par l'utilisateur : aucune
    // de ces valeurs n'est celle par defaut, c'est tout l'interet de les relire.
    let p = parse_gate(GATE_PROPS).unwrap();
    assert!(p.enabled); // Output select = 0 -> gate actif
    assert_eq!(p.threshold_db, -70.0);
    assert_eq!(p.hold_ms, 1500.5);
    assert_eq!(p.range_db, -90.0);
    assert_ne!(p.threshold_db, GateParams::default().threshold_db);
}

#[test]
fn les_fractions_du_plugin_ne_sont_pas_prises_pour_des_hz() {
    // LE bug qui rendait le gate muet. La fixture porte ce que le filter-chain
    // avait ecrit tout seul : 0,0007 et 0,49 — les bornes du plugin, qui sont
    // des FRACTIONS du taux d'echantillonnage. Prises pour des Hz, elles
    // donnent un passe-bas de detection a 0,49 Hz : le detecteur ne voit plus
    // rien et la porte ne s'ouvre jamais, quel que soit le seuil.
    let p = parse_gate(GATE_PROPS).unwrap();
    let d = GateParams::default();
    assert_eq!(p.lf_hz, d.lf_hz);
    assert_eq!(p.hf_hz, d.hf_hz);
    assert!(p.hf_hz > 1000.0, "un coupe-haut a {} Hz est muet", p.hf_hz);
}

#[test]
fn une_frequence_reellement_reglee_est_conservee() {
    // Le garde-fou ne doit pas ecraser un reglage volontaire de l'utilisateur.
    let text = "String \"gate:LF key filter (Hz)\"\nFloat 120\n\
                String \"gate:HF key filter (Hz)\"\nFloat 6000\n";
    let p = parse_gate(text).unwrap();
    assert_eq!(p.lf_hz, 120.0);
    assert_eq!(p.hf_hz, 6000.0);
}

#[test]
fn les_bornes_suivent_le_taux_d_echantillonnage() {
    // C'est tout l'objet du drapeau LADSPA_HINT_SAMPLE_RATE.
    let (lf_min, lf_max, hf_min, hf_max) = key_bounds(48_000);
    assert!((lf_min - 33.6).abs() < 0.01);
    assert_eq!(lf_max, 4800.0);
    assert_eq!(hf_min, 240.0);
    assert_eq!(hf_max, 23_520.0);

    let (_, _, _, hf_max_96) = key_bounds(96_000);
    assert_eq!(hf_max_96, 47_040.0);

    // Taux inconnu (pw-metadata muet) : on retombe sur 48 kHz plutot que sur 0,
    // qui donnerait des bornes toutes nulles.
    assert_eq!(key_bounds(0), key_bounds(48_000));
}

#[test]
fn ce_qui_est_ecrit_tient_toujours_dans_les_bornes() {
    // Les defauts sont des Hz fixes (independants du taux, qui peut changer
    // apres coup), donc ils peuvent sortir des bornes : a 192 kHz le coupe-bas
    // ne descend pas sous 134 Hz alors que le defaut est a 80. C'est le bornage
    // a l'ecriture qui rattrape ca — pas un defaut miraculeux.
    let d = GateParams::default();
    for rate in [44_100, 48_000, 88_200, 96_000, 192_000] {
        let (lf, hf) = clamp_key(&d, rate);
        let (lf_min, lf_max, hf_min, hf_max) = key_bounds(rate);
        assert!(lf >= lf_min && lf <= lf_max, "LF a {rate} Hz : {lf}");
        assert!(hf >= hf_min && hf <= hf_max, "HF a {rate} Hz : {hf}");
    }
    // A 48 kHz, cas courant, les defauts passent tels quels.
    assert_eq!(clamp_key(&d, 48_000), (d.lf_hz, d.hf_hz));
    // A 192 kHz, seul le coupe-bas est remonte au minimum possible.
    assert_eq!(clamp_key(&d, 192_000), (134.4, d.hf_hz));
}

#[test]
fn output_select_a_1_est_un_bypass() {
    let text = "String \"gate:Output select (-1 = key listen, 0 = gate, 1 = bypass)\"\nInt 1\n";
    assert!(!parse_gate(text).unwrap().enabled);
}

#[test]
fn un_port_manquant_retombe_sur_le_defaut() {
    // Seul le seuil est present : le reste doit prendre les valeurs par defaut
    // plutot que zero, sinon un gate a demi-lu paraitrait grand ouvert.
    let p = parse_gate("String \"gate:Threshold (dB)\"\nFloat -12.5\n").unwrap();
    let d = GateParams::default();
    assert_eq!(p.threshold_db, -12.5);
    assert_eq!(p.attack_ms, d.attack_ms);
    assert_eq!(p.decay_ms, d.decay_ms);
}

#[test]
fn sortie_sans_gate_donne_none() {
    assert!(parse_gate("").is_none());
    assert!(parse_gate("String \"foo:Threshold (dB)\"\nFloat -12.5\n").is_none());
}

// ---- La chaine a deux plugins, relue sur une vraie sortie de `pw-cli` ----

const CHAIN_PROPS: &str = include_str!("../../tests/fixtures/pw-cli-chain-props.txt");

#[test]
fn les_deux_plugins_ne_se_melangent_pas() {
    // LE piege de la chaine : les ports des deux plugins se suivent dans la meme
    // sortie. Un parseur qui ne verifie pas le prefixe attribuerait la valeur d'un
    // port `comp:` au dernier port `gate:` rencontre.
    let gate = parse_ports(CHAIN_PROPS, "gate");
    let comp = parse_ports(CHAIN_PROPS, "comp");
    assert_eq!(gate.len(), 8, "{gate:?}");
    assert_eq!(comp.len(), 7, "{comp:?}");
    assert!(gate.iter().all(|(p, _)| !p.contains("Ratio")));
    assert!(comp.iter().all(|(p, _)| !p.contains("key filter")));
}

#[test]
fn un_compresseur_a_ratio_1_est_coupe() {
    // SC4 n'a pas de port de bypass : le ratio 1:1 EST l'etat coupe. La fixture a
    // ete capturee sur une chaine fraichement mise a niveau, donc neutralisee.
    let c = parse_comp(CHAIN_PROPS).unwrap();
    assert!(!c.enabled, "{c:?}");
    assert_eq!(c.ratio, 1.0);
    assert_eq!(c.makeup_db, 0.0);
    // Les autres reglages restent lisibles, prets a etre repris a l'activation.
    assert_eq!(c.threshold_db, -18.0);
    assert_eq!(c.attack_ms, 10.0);
}

#[test]
fn le_gate_reste_lisible_dans_une_chaine_a_deux_plugins() {
    // La regression a eviter : ajouter le compresseur ne doit pas rendre le gate
    // illisible.
    let g = parse_gate(CHAIN_PROPS).unwrap();
    assert!(g.enabled);
    assert!(g.lf_hz >= 20.0 && g.hf_hz > 1000.0, "{g:?}");
}

#[test]
fn le_seuil_du_compresseur_descend_sous_la_borne_declaree() {
    // Le plugin DECLARE -30 dB ; on descend a -60. Les bornes LADSPA sont
    // consultatives, le filter-chain ne les applique pas, et SC4 calcule juste bien
    // en dessous (mesure hors PipeWire, cf. `COMP_THRESHOLD_MIN`). A -30, un micro
    // discret ne franchit jamais le seuil : compresseur actif, et sans effet.
    assert_eq!(COMP_THRESHOLD_MIN, -60.0);

    // Le defaut reste dans la plage utile, loin des deux bords.
    let d = CompParams::default();
    assert!(d.threshold_db > COMP_THRESHOLD_MIN && d.threshold_db < 0.0);
}

#[test]
fn un_seuil_hors_bornes_est_ramene() {
    // Le profil se retouche a la main : une valeur absurde ne doit pas partir
    // telle quelle vers le plugin.
    let bas = CompParams { threshold_db: -200.0, ..CompParams::default() };
    let haut = CompParams { threshold_db: 40.0, ..CompParams::default() };
    assert_eq!(bas.threshold_db.clamp(COMP_THRESHOLD_MIN, 0.0), COMP_THRESHOLD_MIN);
    assert_eq!(haut.threshold_db.clamp(COMP_THRESHOLD_MIN, 0.0), 0.0);
}
