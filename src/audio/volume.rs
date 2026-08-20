//! Volume et mute d'un noeud, via `wpctl`.
//!
//! L'echelle est celle de wpctl (0.0..1.5), pas celle de PipeWire : lecture et
//! ecriture passent par le meme outil, donc restent coherentes entre elles.

use super::cmd;

pub fn get_volume(id: u32) -> (f32, bool) {
    parse_volume(&cmd::capture("wpctl", &["get-volume", &id.to_string()]))
}

/// "Volume: 0.74 [MUTED]". Toute sortie inattendue donne le neutre.
fn parse_volume(s: &str) -> (f32, bool) {
    let mute = s.contains("MUTED");
    let vol = s
        .split_whitespace()
        .nth(1)
        .and_then(|x| x.parse::<f32>().ok())
        .unwrap_or(1.0);
    (vol, mute)
}

pub fn set_volume(id: u32, vol: f32) {
    cmd::run(
        "wpctl",
        &["set-volume", &id.to_string(), &format!("{:.3}", vol.clamp(0.0, 1.5))],
    );
}

pub fn set_mute(id: u32, mute: bool) {
    cmd::run(
        "wpctl",
        &["set-mute", &id.to_string(), if mute { "1" } else { "0" }],
    );
}

#[cfg(test)]
#[path = "tests/volume.rs"]
mod tests;
