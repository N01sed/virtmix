//! Volume et mute d'un noeud, via `wpctl`.
//!
//! L'echelle est celle de wpctl (0.0..1.5), pas celle de PipeWire : lecture et
//! ecriture passent par le meme outil, donc restent coherentes entre elles.

use super::cmd;

/// Lit le volume (echelle wpctl, 0.0..1.0+) et l'etat mute d'un noeud.
pub fn get_volume(id: u32) -> (f32, bool) {
    parse_volume(&cmd::capture("wpctl", &["get-volume", &id.to_string()]))
}

/// Extrait (volume, mute) de `wpctl get-volume` ("Volume: 0.74 [MUTED]"). Toute
/// sortie inattendue donne le neutre (1.0, non mute).
fn parse_volume(s: &str) -> (f32, bool) {
    let mute = s.contains("MUTED");
    let vol = s
        .split_whitespace()
        .nth(1)
        .and_then(|x| x.parse::<f32>().ok())
        .unwrap_or(1.0);
    (vol, mute)
}

/// Regle le volume d'un noeud (echelle wpctl).
pub fn set_volume(id: u32, vol: f32) {
    cmd::run(
        "wpctl",
        &["set-volume", &id.to_string(), &format!("{:.3}", vol.clamp(0.0, 1.5))],
    );
}

/// Coupe / retablit un noeud.
pub fn set_mute(id: u32, mute: bool) {
    cmd::run(
        "wpctl",
        &["set-mute", &id.to_string(), if mute { "1" } else { "0" }],
    );
}

#[cfg(test)]
#[path = "tests/volume.rs"]
mod tests;
