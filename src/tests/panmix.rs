use super::*;

#[test]
fn la_conf_generee_reprend_la_topologie_verifiee_en_direct() {
    // copy+mixer BUILTIN : verifie en direct sur PipeWire avant d'ecrire ce
    // module (cf. Worklog du coffre, 02/09) — un filter-chain temporaire avec
    // exactement cette topologie a bien expose "mixL:Gain 1".."mixR:Gain 2",
    // linaires, par `pw-cli enum-params`, et accepte l'ecriture. Ce test fige
    // la structure textuelle qui produit cette topologie.
    let conf = build_conf("mon-micro");
    for attendu in [
        "type = builtin name = copyL label = copy",
        "type = builtin name = copyR label = copy",
        "type = builtin name = mixL label = mixer",
        "type = builtin name = mixR label = mixer",
        r#"{ output = "copyL:Out" input = "mixL:In 1" }"#,
        r#"{ output = "copyR:Out" input = "mixL:In 2" }"#,
        r#"{ output = "copyL:Out" input = "mixR:In 1" }"#,
        r#"{ output = "copyR:Out" input = "mixR:In 2" }"#,
        r#"inputs = [ "copyL:In" "copyR:In" ]"#,
        r#"outputs = [ "mixL:Out" "mixR:Out" ]"#,
        "audio.channels = 2",
    ] {
        assert!(conf.contains(attendu), "manque {attendu:?} dans {conf}");
    }
}

#[test]
fn le_noeud_et_le_fichier_portent_le_nom_du_micro() {
    let conf = build_conf("mon-micro");
    assert!(conf.contains(r#"node.name = "pan.mon-micro""#), "{conf}");
    assert!(conf.contains(r#"node.name = "capture.pan.mon-micro""#), "{conf}");
    assert_eq!(pan_node("mon-micro"), "pan.mon-micro");
}

/// Une sortie `pw-cli enum-params` synthetique, dans le meme format que la
/// vraie (verifiee en direct sur ce poste avant d'ecrire le module) : paires de
/// lignes `String "<port>"` / `Float <valeur>`.
fn props(pairs: &[(&str, f32)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("        String \"{k}\"\n        Float {v}\n"))
        .collect()
}

#[test]
fn value_of_lit_la_bonne_ligne() {
    let text = props(&[("mixL:Gain 1", 0.25), ("mixR:Gain 1", 0.75)]);
    assert_eq!(value_of(&text, "mixL:Gain 1"), Some(0.25));
    assert_eq!(value_of(&text, "mixR:Gain 1"), Some(0.75));
}

#[test]
fn value_of_absent_donne_rien() {
    let text = props(&[("mixL:Gain 1", 1.0)]);
    assert_eq!(value_of(&text, "mixR:Gain 2"), None);
    assert_eq!(value_of("", "mixL:Gain 1"), None);
}

#[test]
fn les_positions_par_defaut_reproduisent_l_ancien_panoramique_dur() {
    // -1/+1 (gauche a gauche, droite a droite) : c'est le comportement du
    // bouton ST d'avant la matrice, verifie en direct sur ce poste.
    let text = props(&[
        ("mixL:Gain 1", 1.0),
        ("mixL:Gain 2", 0.0),
        ("mixR:Gain 1", 0.0),
        ("mixR:Gain 2", 1.0),
    ]);
    assert_eq!(parse_positions(&text), Some((-1.0, 1.0)));
}

#[test]
fn le_centre_donne_des_positions_nulles() {
    let text = props(&[
        ("mixL:Gain 1", 0.5),
        ("mixL:Gain 2", 0.5),
        ("mixR:Gain 1", 0.5),
        ("mixR:Gain 2", 0.5),
    ]);
    assert_eq!(parse_positions(&text), Some((0.0, 0.0)));
}

#[test]
fn une_chaine_sans_les_ports_donne_none() {
    assert_eq!(parse_positions(""), None);
    assert_eq!(parse_positions(&props(&[("mixL:Gain 1", 1.0)])), None);
}

#[test]
fn la_loi_lineaire_reste_dans_0_1() {
    // `set_positions` ecrit ces quatre gains ; le mixer builtin de PipeWire les
    // veut lineaires (verifie en direct), jamais negatifs ni au-dela de 1.
    for pos_l in [-1.0, -0.5, 0.0, 0.5, 1.0] {
        for pos_r in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            let gains = [
                (1.0 - pos_l) / 2.0,
                (1.0 - pos_r) / 2.0,
                (1.0 + pos_l) / 2.0,
                (1.0 + pos_r) / 2.0,
            ];
            for g in gains {
                assert!((0.0..=1.0).contains(&g), "{g} hors bornes pour {pos_l},{pos_r}");
            }
        }
    }
}
