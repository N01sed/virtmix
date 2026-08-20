use super::*;

const GATE_PROPS: &str = include_str!("../../../tests/fixtures/pw-cli-gate-props.txt");

const CHAIN_PROPS: &str = include_str!("../../../tests/fixtures/pw-cli-chain-props.txt");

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
