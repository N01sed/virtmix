//! Applications qui jouent du son et leur bus, via `pactl`.
//!
//! L'interface "sink-input" de la couche de compatibilite PulseAudio, celle que
//! pavucontrol utilise : elle donne le nom lisible de l'application et permet de la
//! deplacer d'un bus a l'autre, ce que le registry natif ne fait pas aussi bien.

use std::collections::HashMap;

use super::cmd;

/// Une application qui joue du son (sink-input PulseAudio/PipeWire).
pub struct AppStream {
    pub index: u32,   // index pulse (pour move-sink-input)
    pub name: String, // nom lisible (application.name / media.name)
    pub sink: String, // node.name du sink ou elle joue actuellement
}

/// Liste les applications qui font du son + le bus sur lequel chacune joue.
pub fn list_apps() -> Vec<AppStream> {
    let sinks = parse_sink_map(&cmd::capture("pactl", &["list", "sinks", "short"]));
    parse_sink_inputs(&cmd::capture("pactl", &["list", "sink-inputs"]), &sinks)
}

/// Parse `pactl list sinks short` : index de sink pulse -> node.name.
fn parse_sink_map(text: &str) -> HashMap<u32, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let mut it = line.split('\t');
        if let (Some(i), Some(n)) = (it.next(), it.next()) {
            if let Ok(idx) = i.parse::<u32>() {
                map.insert(idx, n.to_string());
            }
        }
    }
    map
}

/// Notre propre plomberie, a ne pas presenter comme une application :
/// - `playback.` / `capture.` — les deux bouts d'un loopback de bus, et l'entree
///   d'un filter-chain ;
/// - `fx.` — la sortie d'un filter-chain (le gate d'un micro, cf. `fx.rs`) ;
/// - `virtmix` — nos streams de metering.
fn is_plumbing(node_name: &str) -> bool {
    ["playback.", "capture.", "fx.", "virtmix"]
        .iter()
        .any(|p| node_name.starts_with(p))
}

/// Un enregistrement "Sink Input #N" en cours de lecture.
#[derive(Default)]
struct SinkInput {
    index: Option<u32>,
    sink: Option<u32>,
    app_name: Option<String>,
    media_name: Option<String>,
    node_name: Option<String>,
}

impl SinkInput {
    /// Convertit en `AppStream`, ou `None` si l'enregistrement est a ignorer. Le
    /// libelle retombe sur `media.name` puis "app <index>" ; le bus vaut "" si
    /// l'index de sink est inconnu (4294967295 = non rattache).
    fn into_app(self, sinks: &HashMap<u32, String>) -> Option<AppStream> {
        let index = self.index?;
        if self.node_name.as_deref().is_some_and(is_plumbing) {
            return None;
        }
        let name = self
            .app_name
            .or(self.media_name)
            .unwrap_or_else(|| format!("app {index}"));
        let sink = self
            .sink
            .and_then(|s| sinks.get(&s).cloned())
            .unwrap_or_default();
        Some(AppStream { index, name, sink })
    }
}

/// Parse `pactl list sink-inputs` : index, sink et proprietes de nommage.
fn parse_sink_inputs(text: &str, sinks: &HashMap<u32, String>) -> Vec<AppStream> {
    let mut apps = Vec::new();
    let mut cur = SinkInput::default();
    let unquote = |s: &str| s.trim().trim_matches('"').to_string();

    for line in text.lines() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix("Sink Input #") {
            apps.extend(std::mem::take(&mut cur).into_app(sinks));
            cur.index = rest.trim().parse().ok();
        } else if let Some(rest) = t.strip_prefix("Sink: ") {
            cur.sink = rest.trim().parse().ok();
        } else if let Some(rest) = t.strip_prefix("application.name = ") {
            cur.app_name = Some(unquote(rest));
        } else if let Some(rest) = t.strip_prefix("media.name = ") {
            cur.media_name = Some(unquote(rest));
        } else if let Some(rest) = t.strip_prefix("node.name = ") {
            cur.node_name = Some(unquote(rest));
        }
    }
    apps.extend(cur.into_app(sinks));
    apps
}

/// Route une application vers un bus (comme pavucontrol ; WirePlumber le memorise).
pub fn move_app(index: u32, sink_name: &str) {
    cmd::run("pactl", &["move-sink-input", &index.to_string(), sink_name]);
}

#[cfg(test)]
#[path = "tests/apps.rs"]
mod tests;
