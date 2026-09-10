//! Les reglages des deux effets, et les bornes reelles du gate.
//!
//! Pur : aucune I/O, aucun appel a PipeWire. C'est ici que vit le piege des
//! bornes declarees en fraction du taux d'echantillonnage.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GateParams {
    pub enabled: bool,
    pub threshold_db: f32, // -60..0, seuil d'ouverture
    pub attack_ms: f32,    // 2..500, vitesse d'ouverture
    pub hold_ms: f32,      // 2..4000, maintien ouvert apres passage sous le seuil
    pub decay_ms: f32,     // 2..4000, vitesse de fermeture
    pub range_db: f32,     // -90..0, attenuation appliquee porte fermee
    pub lf_hz: f32,        // passe-haut sur le signal de DETECTION
    pub hf_hz: f32,        // passe-bas sur le signal de detection
}

impl Default for GateParams {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_db: -40.0,
            attack_ms: 20.0,
            hold_ms: 200.0,
            decay_ms: 200.0,
            range_db: -60.0,
            lf_hz: 80.0,
            hf_hz: 15_000.0,
        }
    }
}

/// Jusqu'ou le seuil du compresseur peut descendre.
///
/// Plus bas que ce que le plugin DECLARE (-30 dB) : les bornes LADSPA sont
/// consultatives, le filter-chain ne les applique pas, et SC4 calcule juste bien en
/// dessous (verifie hors PipeWire). A -30 dB, un micro discret ne franchit jamais
/// le seuil — un effet actif qui ne fait rien.
pub const COMP_THRESHOLD_MIN: f32 = -60.0;

/// Reglages du compresseur (SC4 mono). Les bornes en commentaire sont celles du
/// descripteur LADSPA ; aucune n'est une fraction du taux, contrairement au gate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompParams {
    pub enabled: bool,
    pub threshold_db: f32, // COMP_THRESHOLD_MIN..0, au-dessus de quoi on compresse
    pub ratio: f32,        // 1..20, 1 = aucune compression
    pub attack_ms: f32,    // 1.5..400
    pub release_ms: f32,   // 2..800
    pub knee_db: f32,      // 1..10, douceur du coude
    pub makeup_db: f32,    // 0..24, gain de rattrapage
}

impl Default for CompParams {
    /// Un reglage de voix : compression douce, coude progressif, rattrapage modere.
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_db: -18.0,
            ratio: 3.0,
            attack_ms: 10.0,
            release_ms: 150.0,
            knee_db: 3.0,
            makeup_db: 6.0,
        }
    }
}

/// Bornes reelles des deux filtres de detection, en Hz.
///
/// `gate_1410` declare ces ports avec `LADSPA_HINT_SAMPLE_RATE` : les bornes
/// annoncees sont des FRACTIONS du taux, pas des Hz. Prises telles quelles par le
/// filter-chain, elles donnent un passe-bas de detection a 0,49 Hz — le detecteur
/// ne voit plus rien et le micro reste muet. D'ou l'ecriture explicite, toujours.
pub fn key_bounds(rate: i32) -> (f32, f32, f32, f32) {
    let sr = if rate > 0 { rate as f32 } else { 48_000.0 };
    (
        0.0007 * sr, // LF min
        0.1 * sr,    // LF max
        0.005 * sr,  // HF min
        0.49 * sr,   // HF max
    )
}

/// En dessous de quoi une valeur lue n'est pas une frequence audio mais la
/// fraction brute laissee par le filter-chain — donc un port jamais regle.
pub(super) const HZ_PLANCHER: f32 = 20.0;

/// Les bornes bougent avec le taux (31 Hz a 44,1 kHz, 134 Hz a 192 kHz) : aucun
/// defaut fixe n'est valable partout, on borne au moment d'ecrire.
pub(super) fn clamp_key(p: &GateParams, rate: i32) -> (f32, f32) {
    let (lf_min, lf_max, hf_min, hf_max) = key_bounds(rate);
    (
        p.lf_hz.clamp(lf_min, lf_max),
        p.hf_hz.clamp(hf_min, hf_max),
    )
}

/// Bornes REELLES de `dj_eq_mono` pour chacune de ses trois bandes (verifiees par
/// introspection ctypes du .so, cf. eq-matriciel dans le coffre) : le boost
/// plafonne bas, la coupe descend tres bas.
pub const EQ_GAIN_MIN: f32 = -70.0;
pub const EQ_GAIN_MAX: f32 = 6.0;

/// Portee du pad XY, en dB, appliquee aux gains bruts. ASYMETRIQUE, et c'est
/// deliberer : le plugin ne monte qu'a +6 dB mais descend tres bas, une portee
/// symetrique gaspillait la moitie de la course du pad cote boost (ecretee des la
/// moitie du trajet) tout en sous-exploitant la coupe. Le boost va donc pile
/// jusqu'a `EQ_GAIN_MAX` — aucune zone morte — et la coupe va bien plus loin, pour
/// un tilt audible sur toute la course (cf. Worklog 02/09, "modification trop
/// faible"). Pas figees, a affiner encore a l'oreille au besoin.
pub const TILT_BOOST_DB: f32 = EQ_GAIN_MAX; // X → +1 : hi = +6 dB, lo = -18 dB
pub const TILT_CUT_DB: f32 = 18.0;
pub const PRESENCE_BOOST_DB: f32 = EQ_GAIN_MAX; // Y → +1 : mid = +6 dB
pub const PRESENCE_CUT_DB: f32 = 15.0; // Y → -1 : mid = -15 dB

/// Reglages du 3e effet micro (EQ 3 bandes, `dj_eq_mono`). Valeurs BRUTES du
/// plugin, comme `CompParams` — le pad XY (tilt/presence) reste une vue UI pure,
/// recalculee a l'ouverture du tiroir et a l'application, jamais stockee.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqParams {
    pub enabled: bool,
    pub lo_db: f32,  // -70..6, grave
    pub mid_db: f32, // -70..6, medium
    pub hi_db: f32,  // -70..6, aigu
}

impl Default for EqParams {
    fn default() -> Self {
        Self {
            enabled: false,
            lo_db: 0.0,
            mid_db: 0.0,
            hi_db: 0.0,
        }
    }
}

/// Position du pad XY, dans [-1, 1] sur chaque axe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqPad {
    pub tilt: f32,     // X : chaud (-1) ↔ brillant (+1)
    pub presence: f32, // Y : fin (-1) ↔ plein (+1)
}

/// Un cote de l'echelle asymetrique : la moitie positive de l'axe part sur
/// `boost`, la negative sur `cut` — les deux portees valent `boost` en x = 0..1.
fn scale(x: f32, boost: f32, cut: f32) -> f32 {
    x * if x >= 0.0 { boost } else { cut }
}

/// L'inverse de `scale` : quelle position de l'axe donnerait ce gain, sur la
/// portee (boost ou cut) qui correspond a son signe.
fn unscale(gain_db: f32, boost: f32, cut: f32) -> f32 {
    (gain_db / if gain_db >= 0.0 { boost } else { cut }).clamp(-1.0, 1.0)
}

/// (x,y) → gains bruts. X en miroir sur grave/aigu (portees asymetriques, voir
/// `TILT_BOOST_DB`/`TILT_CUT_DB`), Y direct sur le medium — c'est la conversion,
/// pas les valeurs stockees (voir doc de module).
pub fn pad_to_gains(pad: EqPad) -> (f32, f32, f32) {
    let hi = scale(pad.tilt, TILT_BOOST_DB, TILT_CUT_DB);
    let lo = scale(-pad.tilt, TILT_BOOST_DB, TILT_CUT_DB);
    let mid = scale(pad.presence, PRESENCE_BOOST_DB, PRESENCE_CUT_DB);
    (lo, mid, hi)
}

/// Gains bruts → (x,y). Inverse de `pad_to_gains` ; approximatif si lo et hi ne
/// s'accordent pas (reglage fait ailleurs qu'au pad, ou a la main dans le fichier)
/// — on retombe alors sur leur moyenne.
pub fn gains_to_pad(lo_db: f32, mid_db: f32, hi_db: f32) -> EqPad {
    let tilt_hi = unscale(hi_db, TILT_BOOST_DB, TILT_CUT_DB);
    let tilt_lo = -unscale(lo_db, TILT_BOOST_DB, TILT_CUT_DB);
    EqPad {
        tilt: ((tilt_hi + tilt_lo) / 2.0).clamp(-1.0, 1.0),
        presence: unscale(mid_db, PRESENCE_BOOST_DB, PRESENCE_CUT_DB),
    }
}

#[cfg(test)]
#[path = "../tests/fx/params.rs"]
mod tests;
