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

#[test]
fn le_tilt_bouge_grave_et_aigu_en_miroir_avec_des_portees_differentes() {
    // X = tilt : hi et lo s'ecartent en sens oppose, mid n'en sait rien. Portees
    // ASYMETRIQUES (cf. doc de `TILT_BOOST_DB`) : a +1, le HI (boost) plafonne au
    // maximum du plugin, le LO (coupe) va bien plus loin — jamais la meme valeur.
    let (lo, mid, hi) = pad_to_gains(EqPad { tilt: 1.0, presence: 0.0 });
    assert_eq!(hi, TILT_BOOST_DB);
    assert_eq!(lo, -TILT_CUT_DB);
    assert_eq!(mid, 0.0);
}

#[test]
fn le_plein_pad_boost_n_a_pas_de_zone_morte() {
    // LE bug signale : une portee symetrique a +12 dB, ecretee a la borne reelle du
    // plugin (+6 dB), laissait la moitie de la course du pad sans aucun effet
    // supplementaire. Le boost doit donc changer sur TOUTE la course, jusqu'a EQ_GAIN_MAX.
    let (_, _, mi_course) = pad_to_gains(EqPad { tilt: 0.5, presence: 0.0 });
    let (_, _, bord) = pad_to_gains(EqPad { tilt: 1.0, presence: 0.0 });
    assert!(mi_course < bord, "{mi_course} devrait etre strictement sous {bord}");
    assert_eq!(bord, EQ_GAIN_MAX);
}

#[test]
fn la_presence_ne_bouge_que_le_medium() {
    let (lo, mid, hi) = pad_to_gains(EqPad { tilt: 0.0, presence: -1.0 });
    assert_eq!(mid, -PRESENCE_CUT_DB);
    assert_eq!(lo, 0.0);
    assert_eq!(hi, 0.0);
}

#[test]
fn le_pad_fait_l_aller_retour_avec_les_gains() {
    // C'est la promesse du plan : le pad est une VUE, jamais stockee — reconvertir
    // ses gains doit redonner le meme point.
    let avant = EqPad { tilt: 0.5, presence: -0.25 };
    let (lo, mid, hi) = pad_to_gains(avant);
    let apres = gains_to_pad(lo, mid, hi);
    assert!((apres.tilt - avant.tilt).abs() < 0.001, "{apres:?}");
    assert!((apres.presence - avant.presence).abs() < 0.001, "{apres:?}");
}

#[test]
fn des_gains_hors_pad_retombent_sur_leur_moyenne() {
    // Un profil retouche a la main peut regler lo/hi independamment du pad, ou au
    // dela des bornes utiles du pad — gains_to_pad n'a alors qu'une approximation
    // a rendre, jamais paniquer ni sortir de [-1, 1].
    let p = gains_to_pad(-TILT_CUT_DB, 0.0, TILT_BOOST_DB * 3.0);
    assert!((-1.0..=1.0).contains(&p.tilt), "{p:?}");
}
