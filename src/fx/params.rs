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

#[cfg(test)]
#[path = "../tests/fx/params.rs"]
mod tests;
