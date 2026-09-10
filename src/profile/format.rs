//! Le DOCUMENT : ce que le fichier contient, dans les deux sens.
//!
//! Lisible et modifiable a la main — c'est ce qui se partage. Toute section
//! absente vaut "vide", ce qui fait qu'un fichier d'une version anterieure se
//! relit sans conversion et sans rien perdre.

use serde_json::{json, Value};

use crate::config::{self, MAX_MICS, MAX_OUTPUTS};
use crate::fx::{CompParams, EqParams, GateParams};

use super::{AppRoute, Bus, Engine, Profile, Strip, VERSION};

/// Le meme arrondi en double precision, pour l'ECRITURE : `0.7` n'existe pas en
/// `f32`, et elargir en `f64` redonnait `0.699999988079071` dans le fichier.
pub(super) fn json_volume(v: f32) -> f64 {
    (v as f64 * 1000.0).round() / 1000.0
}

// ---- fichier ----

/// Lisible et modifiable a la main : c'est ce qui se partage.
pub fn to_json(p: &Profile) -> String {
    let v = json!({
        "version": VERSION,
        "outputs": trim(&p.slots.outputs),
        "inputs": trim(&p.slots.inputs),
        "mics": trim(&p.slots.mics),
        "engine": { "rate": p.engine.rate, "quantum": p.engine.quantum },
        "buses": p.buses.iter().map(bus_json).collect::<Vec<Value>>(),
        "strips": p.strips.iter().map(strip_json).collect::<Vec<Value>>(),
        "apps": p.apps.iter().map(app_json).collect::<Vec<Value>>(),
    });
    format!("{}\n", serde_json::to_string_pretty(&v).unwrap_or_default())
}

/// Toute section absente vaut "vide" : un `config.json` d'avant le profil se relit
/// sans conversion et sans rien perdre.
pub fn parse(text: &str) -> Option<Profile> {
    let v: Value = serde_json::from_str(text).ok()?;
    Some(Profile {
        slots: config::parse_slots(&v),
        engine: parse_engine(v.get("engine")),
        buses: array(v.get("buses")).filter_map(parse_bus).collect(),
        strips: array(v.get("strips")).filter_map(parse_strip).collect(),
        apps: array(v.get("apps")).filter_map(parse_app).collect(),
    })
}

fn array(v: Option<&Value>) -> impl Iterator<Item = &Value> {
    v.and_then(Value::as_array).into_iter().flatten()
}

fn text_field(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

/// Les emplacements libres de la fin sont omis : `config::resolve` recompletera.
fn trim(slots: &[String]) -> Vec<String> {
    let mut v = slots.to_vec();
    while v.last().is_some_and(String::is_empty) {
        v.pop();
    }
    v
}

fn parse_engine(v: Option<&Value>) -> Engine {
    let n = |k: &str| {
        v.and_then(|e| e.get(k))
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .max(0) as i32
    };
    Engine {
        rate: n("rate"),
        quantum: n("quantum"),
    }
}

fn bus_json(b: &Bus) -> Value {
    json!({ "node": b.node, "description": b.description })
}

fn parse_bus(v: &Value) -> Option<Bus> {
    let node = text_field(v, "node");
    if node.is_empty() {
        return None;
    }
    let description = match text_field(v, "description") {
        d if d.is_empty() => node.clone(),
        d => d,
    };
    Some(Bus { node, description })
}

fn app_json(a: &AppRoute) -> Value {
    json!({ "app": a.app, "bus": a.bus })
}

fn parse_app(v: &Value) -> Option<AppRoute> {
    let (app, bus) = (text_field(v, "app"), text_field(v, "bus"));
    (!app.is_empty() && !bus.is_empty()).then_some(AppRoute { app, bus })
}

fn strip_json(s: &Strip) -> Value {
    let mut o = json!({
        "node": s.node,
        "source": s.is_source,
        "volume": json_volume(s.volume),
        "muted": s.muted,
        "sends": send_labels(&s.outputs, &s.mics),
    });
    // Sur un bus, ces champs feraient croire a un reglage la ou il n'y en a pas.
    if s.is_source {
        o["channel"] = json!(s.channel);
        // Omis si centre : c'est le defaut, et la grande majorite des profils
        // n'en ont pas besoin — un fichier ecrit avant le panoramique se relit
        // donc sans rien perdre (`pan` absent = 0 = centre, cf. `parse_strip`).
        if s.pan != 0 {
            o["pan"] = json!(s.pan);
        }
        if s.stereo {
            o["stereo"] = json!(true);
            o["posL"] = json!(s.pos_l);
            o["posR"] = json!(s.pos_r);
        }
        if let Some(g) = &s.gate {
            o["gate"] = gate_json(g);
        }
        if let Some(c) = &s.comp {
            o["comp"] = comp_json(c);
        }
        if let Some(e) = &s.eq {
            o["eq"] = eq_json(e);
        }
    }
    o
}

fn parse_strip(v: &Value) -> Option<Strip> {
    let node = text_field(v, "node");
    if node.is_empty() {
        return None;
    }
    let (outputs, mics) = parse_sends(v.get("sends"));
    Some(Strip {
        node,
        is_source: v.get("source").and_then(Value::as_bool).unwrap_or(false),
        volume: v
            .get("volume")
            .and_then(Value::as_f64)
            .map_or(1.0, |x| (x as f32).clamp(0.0, 1.5)),
        muted: v.get("muted").and_then(Value::as_bool).unwrap_or(false),
        channel: v.get("channel").and_then(Value::as_i64).unwrap_or(0).max(0) as i32,
        pan: v.get("pan").and_then(Value::as_i64).unwrap_or(0).clamp(-1, 1) as i32,
        stereo: v.get("stereo").and_then(Value::as_bool).unwrap_or(false),
        pos_l: v.get("posL").and_then(Value::as_f64).map_or(-1.0, |x| x as f32).clamp(-1.0, 1.0),
        pos_r: v.get("posR").and_then(Value::as_f64).map_or(1.0, |x| x as f32).clamp(-1.0, 1.0),
        outputs,
        mics,
        gate: v.get("gate").map(parse_gate),
        comp: v.get("comp").map(parse_comp),
        eq: v.get("eq").map(parse_eq),
    })
}

/// Par ETIQUETTE (`["A1", "B1"]`) et non par un tableau de booleens : le fichier
/// reste lisible, et garde son sens si le nombre d'emplacements change.
fn send_labels(outputs: &[bool], mics: &[bool]) -> Vec<String> {
    let on = |(i, actif): (usize, &bool), lettre: char| {
        actif.then(|| format!("{lettre}{}", i + 1))
    };
    outputs
        .iter()
        .enumerate()
        .filter_map(|x| on(x, 'A'))
        .chain(mics.iter().enumerate().filter_map(|x| on(x, 'B')))
        .collect()
}

/// L'inverse. Une etiquette hors bornes — profil d'une version qui en aurait plus
/// — est ignoree.
pub(super) fn parse_sends(v: Option<&Value>) -> (Vec<bool>, Vec<bool>) {
    let mut outputs = vec![false; MAX_OUTPUTS];
    let mut mics = vec![false; MAX_MICS];
    for label in array(v).filter_map(Value::as_str) {
        match slot_of(label) {
            Some(('A', i)) if i < MAX_OUTPUTS => outputs[i] = true,
            Some(('B', i)) if i < MAX_MICS => mics[i] = true,
            _ => {}
        }
    }
    (outputs, mics)
}

/// `"A2"` -> `('A', 1)`.
fn slot_of(label: &str) -> Option<(char, usize)> {
    let mut chars = label.trim().chars();
    let lettre = chars.next()?.to_ascii_uppercase();
    if lettre != 'A' && lettre != 'B' {
        return None;
    }
    let n: usize = chars.as_str().parse().ok()?;
    (n >= 1).then(|| (lettre, n - 1))
}

fn gate_json(g: &GateParams) -> Value {
    json!({
        "enabled": g.enabled,
        "threshold": g.threshold_db,
        "attack": g.attack_ms,
        "hold": g.hold_ms,
        "decay": g.decay_ms,
        "range": g.range_db,
        "lf": g.lf_hz,
        "hf": g.hf_hz,
    })
}

fn comp_json(c: &CompParams) -> Value {
    json!({
        "enabled": c.enabled,
        "threshold": c.threshold_db,
        "ratio": c.ratio,
        "attack": c.attack_ms,
        "release": c.release_ms,
        "knee": c.knee_db,
        "makeup": c.makeup_db,
    })
}

fn parse_comp(v: &Value) -> CompParams {
    let d = CompParams::default();
    let f = |k: &str, defaut: f32| {
        v.get(k)
            .and_then(Value::as_f64)
            .map_or(defaut, |x| x as f32)
    };
    CompParams {
        enabled: v.get("enabled").and_then(Value::as_bool).unwrap_or(d.enabled),
        threshold_db: f("threshold", d.threshold_db),
        ratio: f("ratio", d.ratio),
        attack_ms: f("attack", d.attack_ms),
        release_ms: f("release", d.release_ms),
        knee_db: f("knee", d.knee_db),
        makeup_db: f("makeup", d.makeup_db),
    }
}

fn eq_json(e: &EqParams) -> Value {
    json!({
        "enabled": e.enabled,
        "lo": e.lo_db,
        "mid": e.mid_db,
        "hi": e.hi_db,
    })
}

fn parse_eq(v: &Value) -> EqParams {
    let d = EqParams::default();
    let f = |k: &str, defaut: f32| {
        v.get(k)
            .and_then(Value::as_f64)
            .map_or(defaut, |x| x as f32)
    };
    EqParams {
        enabled: v.get("enabled").and_then(Value::as_bool).unwrap_or(d.enabled),
        lo_db: f("lo", d.lo_db),
        mid_db: f("mid", d.mid_db),
        hi_db: f("hi", d.hi_db),
    }
}

fn parse_gate(v: &Value) -> GateParams {
    let d = GateParams::default();
    let f = |k: &str, defaut: f32| {
        v.get(k)
            .and_then(Value::as_f64)
            .map_or(defaut, |x| x as f32)
    };
    GateParams {
        enabled: v.get("enabled").and_then(Value::as_bool).unwrap_or(d.enabled),
        threshold_db: f("threshold", d.threshold_db),
        attack_ms: f("attack", d.attack_ms),
        hold_ms: f("hold", d.hold_ms),
        decay_ms: f("decay", d.decay_ms),
        range_db: f("range", d.range_db),
        lf_hz: f("lf", d.lf_hz),
        hf_hz: f("hf", d.hf_hz),
    }
}
