//! Piloter et relire les ports de controle du nœud vivant, via `pw-cli`.
//!
//! Le nœud est la seule source de verite des reglages : il survit a l'appli.

use std::process::Command;

use crate::audio;

use super::chain::capture_node;
use super::params::{
    clamp_key, CompParams, EqParams, GateParams, COMP_THRESHOLD_MIN, EQ_GAIN_MAX, EQ_GAIN_MIN,
    HZ_PLANCHER,
};

/// En direct, par les ports de controle LADSPA : pas de coupure, pas de
/// redemarrage. Gate desactive = bypass (`Output select` = 1.0).
pub fn set_gate(node_name: &str, p: &GateParams) {
    let (lf, hf) = clamp_key(p, audio::effective_rate());
    set_ports(
        node_name,
        "gate",
        &[
            (
                "Output select (-1 = key listen, 0 = gate, 1 = bypass)",
                if p.enabled { 0.0 } else { 1.0 },
            ),
            ("Threshold (dB)", p.threshold_db),
            ("Attack (ms)", p.attack_ms),
            ("Hold (ms)", p.hold_ms),
            ("Decay (ms)", p.decay_ms),
            ("Range (dB)", p.range_db),
            ("LF key filter (Hz)", lf),
            ("HF key filter (Hz)", hf),
        ],
    );
}

/// N'ecrit que les deux filtres de detection. Appele sans condition des qu'on
/// decouvre un gate : c'est la reparation de ceux crees avant que l'appli connaisse
/// le piege de `key_bounds`, et un gate laisse au defaut est muet a jamais.
pub fn set_key_filters(node_name: &str, p: &GateParams) {
    let (lf, hf) = clamp_key(p, audio::effective_rate());
    set_ports(
        node_name,
        "gate",
        &[("LF key filter (Hz)", lf), ("HF key filter (Hz)", hf)],
    );
}

/// En direct, comme le gate. SC4 n'ayant pas de port de bypass, l'etat coupe est
/// obtenu par ses propres reglages : ratio 1:1 et rattrapage 0 dB.
pub fn set_comp(node_name: &str, p: &CompParams) {
    let (ratio, makeup) = if p.enabled {
        (p.ratio.clamp(1.0, 20.0), p.makeup_db.clamp(0.0, 24.0))
    } else {
        (1.0, 0.0)
    };
    set_ports(
        node_name,
        "comp",
        &[
            // 0 = detection RMS : plus douce que le peak sur de la voix, et c'est
            // le defaut du plugin.
            ("RMS/peak", 0.0),
            ("Attack time (ms)", p.attack_ms.clamp(1.5, 400.0)),
            ("Release time (ms)", p.release_ms.clamp(2.0, 800.0)),
            ("Threshold level (dB)", p.threshold_db.clamp(COMP_THRESHOLD_MIN, 0.0)),
            ("Ratio (1:n)", ratio),
            ("Knee radius (dB)", p.knee_db.clamp(1.0, 10.0)),
            ("Makeup gain (dB)", makeup),
        ],
    );
}

/// En direct, comme le gate et le compresseur. `dj_eq_mono` n'a pas de port de
/// bypass : l'etat coupe est obtenu par ses propres reglages, les trois gains a
/// 0 dB — meme convention que `set_comp`.
pub fn set_eq(node_name: &str, p: &EqParams) {
    let (lo, mid, hi) = if p.enabled {
        (
            p.lo_db.clamp(EQ_GAIN_MIN, EQ_GAIN_MAX),
            p.mid_db.clamp(EQ_GAIN_MIN, EQ_GAIN_MAX),
            p.hi_db.clamp(EQ_GAIN_MIN, EQ_GAIN_MAX),
        )
    } else {
        (0.0, 0.0, 0.0)
    };
    set_ports(
        node_name,
        "eq",
        &[
            ("Lo gain (dB)", lo),
            ("Mid gain (dB)", mid),
            ("Hi gain (dB)", hi),
        ],
    );
}

/// Ecrit des ports de controle sur le noeud de capture. `plugin` = le nom du nœud
/// dans le graphe (`gate`, `comp` ou `eq`).
fn set_ports(node_name: &str, plugin: &str, ports: &[(&str, f32)]) {
    let Some(id) = audio::find_node_id(&capture_node(node_name)) else { return };
    for (port, val) in ports {
        let _ = Command::new("pw-cli")
            .arg("set-param")
            .arg(id.to_string())
            .arg("Props")
            .arg(format!("{{ params = [ \"{plugin}:{port}\" {val} ] }}"))
            .status();
    }
}

/// Le filter-chain survit a l'appli : au lancement suivant, le noeud tourne avec
/// SES valeurs. On les relit plutot que de les persister et risquer de mentir.
pub fn read_gate(node_name: &str) -> Option<GateParams> {
    parse_gate(&dump_props(node_name)?)
}

/// Meme chose pour le compresseur. `None` aussi pour une chaine d'avant lui.
pub fn read_comp(node_name: &str) -> Option<CompParams> {
    parse_comp(&dump_props(node_name)?)
}

/// Meme chose pour l'EQ. `None` aussi pour une chaine d'avant lui.
pub fn read_eq(node_name: &str) -> Option<EqParams> {
    parse_eq(&dump_props(node_name)?)
}

/// Les `Props` du noeud de capture, telles que `pw-cli` les rend.
fn dump_props(node_name: &str) -> Option<String> {
    let id = audio::find_node_id(&capture_node(node_name))?;
    let out = Command::new("pw-cli")
        .args(["enum-params", &id.to_string(), "Props"])
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn parse_gate(text: &str) -> Option<GateParams> {
    let found = parse_ports(text, "gate");
    if found.is_empty() {
        return None;
    }
    let get = |name: &str| {
        found
            .iter()
            .find(|(p, _)| p.starts_with(name))
            .map(|(_, v)| *v)
    };
    let d = GateParams::default();
    // Sous le plancher audible : la fraction brute laissee par le filter-chain, donc
    // un port jamais regle. La relire telle quelle laisserait le gate muet a jamais.
    let hz = |name: &str, defaut: f32| match get(name) {
        Some(v) if v >= HZ_PLANCHER => v,
        _ => defaut,
    };
    Some(GateParams {
        // Output select : 0 = gate actif, 1 = bypass (cf. `set_gate`).
        enabled: get("Output select").map(|v| v < 0.5).unwrap_or(d.enabled),
        threshold_db: get("Threshold").unwrap_or(d.threshold_db),
        attack_ms: get("Attack").unwrap_or(d.attack_ms),
        hold_ms: get("Hold").unwrap_or(d.hold_ms),
        decay_ms: get("Decay").unwrap_or(d.decay_ms),
        range_db: get("Range").unwrap_or(d.range_db),
        lf_hz: hz("LF key filter", d.lf_hz),
        hf_hz: hz("HF key filter", d.hf_hz),
    })
}

/// Les ports de controle d'un plugin, dans `pw-cli enum-params <id> Props`. Ils y
/// apparaissent par paires de lignes : `String "<plugin>:<port>"` puis la valeur.
fn parse_ports(text: &str, plugin: &str) -> Vec<(String, f32)> {
    let prefixe = format!("String \"{plugin}:");
    let mut port: Option<String> = None;
    let mut found: Vec<(String, f32)> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix(&prefixe) {
            port = rest.strip_suffix('"').map(ToString::to_string);
        } else if t.starts_with("String \"") {
            // Un port d'un AUTRE plugin de la chaine : sa valeur suit, il ne faut
            // surtout pas l'attribuer au port precedent.
            port = None;
        } else if let Some(p) = port.take() {
            // La ligne qui suit immediatement le nom du port porte sa valeur.
            if let Some(v) = t
                .strip_prefix("Float ")
                .or_else(|| t.strip_prefix("Int "))
                .and_then(|v| v.trim().parse::<f32>().ok())
            {
                found.push((p, v));
            }
        }
    }
    found
}

/// `None` si ses ports n'apparaissent pas : chaine d'avant le compresseur, ou pas
/// de chaine du tout.
fn parse_comp(text: &str) -> Option<CompParams> {
    let found = parse_ports(text, "comp");
    if found.is_empty() {
        return None;
    }
    let d = CompParams::default();
    let get = |name: &str, defaut: f32| {
        found
            .iter()
            .find(|(p, _)| p.starts_with(name))
            .map_or(defaut, |(_, v)| *v)
    };
    let ratio = get("Ratio", d.ratio);
    Some(CompParams {
        // Pas de port de bypass : un ratio de 1:1 EST l'etat coupe (cf. `set_comp`).
        enabled: ratio > 1.001,
        threshold_db: get("Threshold level", d.threshold_db),
        ratio,
        attack_ms: get("Attack time", d.attack_ms),
        release_ms: get("Release time", d.release_ms),
        knee_db: get("Knee radius", d.knee_db),
        makeup_db: get("Makeup gain", d.makeup_db),
    })
}

/// `None` si ses ports n'apparaissent pas : chaine d'avant l'EQ, ou pas de chaine
/// du tout.
fn parse_eq(text: &str) -> Option<EqParams> {
    let found = parse_ports(text, "eq");
    if found.is_empty() {
        return None;
    }
    let d = EqParams::default();
    let get = |name: &str, defaut: f32| {
        found
            .iter()
            .find(|(p, _)| p.starts_with(name))
            .map_or(defaut, |(_, v)| *v)
    };
    let lo_db = get("Lo gain", d.lo_db);
    let mid_db = get("Mid gain", d.mid_db);
    let hi_db = get("Hi gain", d.hi_db);
    Some(EqParams {
        // Pas de port de bypass : les trois gains a 0 dB SONT l'etat coupe (cf.
        // `set_eq`). Meme tolerance que le compresseur sur son ratio.
        enabled: lo_db.abs() > 0.01 || mid_db.abs() > 0.01 || hi_db.abs() > 0.01,
        lo_db,
        mid_db,
        hi_db,
    })
}

/// L'id courant d'un noeud, par son `node.name`. Les ids changent a chaque
/// (re)creation : pas de cache possible.
#[cfg(test)]
#[path = "../tests/fx/control.rs"]
mod tests;
