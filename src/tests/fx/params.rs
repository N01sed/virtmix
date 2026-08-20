use super::*;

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
