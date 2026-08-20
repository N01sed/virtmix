//! La configuration DURE : un seul fichier qui decrit tout le pupitre.
//!
//! Jusqu'ici l'appli ne conservait que ses cibles (les sorties A1..An et les micros
//! virtuels B1..Bn). Tout le reste — les bus, les volumes, les canaux, les gates et
//! surtout LE ROUTAGE — mourait avec la session : les liens `pw-link` ne survivent
//! pas a un redemarrage de PipeWire, et les processus `pw-loopback` qui portent les
//! bus encore moins.
//!
//! Ce module tient donc l'etat complet du pupitre, en memoire et sur disque
//! (`~/.config/virtmix/config.json`). Il est :
//!
//! - **applique au demarrage** — le pupitre se remonte tout seul, cablage compris ;
//! - **releve en continu** — ce qu'on voit a l'ecran est ce qui sera reconserve ;
//! - **exportable / importable** — un fichier, lisible, qui se donne a quelqu'un
//!   d'autre ou se garde par configuration (jeu, stream, reunion).
//!
//! Deux invariants gouvernent les fusions (`merge`) :
//!
//! 1. **Ce qui est absent n'est jamais efface.** Un micro USB debranche garde son
//!    canal, son gate et ses envois — c'est la meme regle que pour une sortie
//!    absente (`config::resolve`), et pour la meme raison : un peripherique eteint
//!    est indiscernable d'un peripherique disparu.
//! 2. **Sauf les bus**, que l'appli fabrique elle-meme : un bus qui n'est plus la
//!    est un bus que l'utilisateur a retire.

use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock};

use serde_json::{json, Value};

use crate::config::{self, Config, MAX_MICS, MAX_OUTPUTS};
use crate::fx::{CompParams, GateParams};

/// Version du format. Un fichier plus ancien (ou sans version) est relu par les
/// memes fonctions : les sections absentes valent "vide".
pub const VERSION: u64 = 2;

/// Reglages globaux du moteur audio. `0` = automatique, des deux cotes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Engine {
    pub rate: i32,
    pub quantum: i32,
}

/// Un bus a recreer au demarrage. Le `node.name` est conserve tel quel plutot que
/// recalcule depuis le libelle : un fichier ecrit a la main peut les desaccorder,
/// et c'est le `node.name` qui porte le routage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bus {
    pub node: String,
    pub description: String,
}

/// Une tranche du pupitre, telle qu'elle doit se retrouver au demarrage suivant.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    /// `node.name` PipeWire — l'identifiant stable.
    pub node: String,
    pub is_source: bool,
    pub volume: f32,
    pub muted: bool,
    /// Canal du micro envoye (sans objet pour un bus).
    pub channel: i32,
    /// Envois vers A1..An, dans l'ordre des emplacements de `config`.
    pub outputs: Vec<bool>,
    /// Envois vers B1..Bn, meme convention.
    pub mics: Vec<bool>,
    /// Reglages du noise gate, s'il y en a un. `None` = pas de filter-chain.
    pub gate: Option<GateParams>,
    /// Reglages du compresseur. Meme chaine d'effets que le gate, donc `None` dans
    /// les memes cas — plus celui d'une chaine creee avant que le compresseur
    /// n'existe (cf. `fx::needs_upgrade`).
    pub comp: Option<CompParams>,
}

/// Une application et le bus sur lequel elle doit jouer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppRoute {
    pub app: String,
    pub bus: String,
}

/// Le pupitre complet — ce que le fichier contient.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    /// Les sorties A1..An et les micros B1..Bn. `config` en est l'autorite a
    /// l'execution ; ils sont ici parce qu'ils font partie du meme document.
    pub slots: Config,
    pub engine: Engine,
    pub buses: Vec<Bus>,
    pub strips: Vec<Strip>,
    pub apps: Vec<AppRoute>,
}

impl Profile {
    const fn empty() -> Self {
        Profile {
            slots: Config::empty(),
            engine: Engine {
                rate: 0,
                quantum: 0,
            },
            buses: Vec::new(),
            strips: Vec::new(),
            apps: Vec::new(),
        }
    }
}

impl Default for Profile {
    fn default() -> Self {
        Profile::empty()
    }
}

/// Les `node.name` des entrees que le pupitre ROUTAIT vers quelque chose.
///
/// Sert a la migration : un profil ecrit avant les emplacements d'entree n'en
/// declare aucun, et sans cette liste la mise a jour viderait la section SOURCES
/// d'une installation qui marchait.
///
/// Le critere est l'ENVOI, pas la simple presence d'une tranche. Jusqu'ici la
/// rangee montrait toutes les entrees de la machine et le pupitre en conservait
/// donc une pour chacune — y compris celles que l'utilisateur n'a jamais
/// utilisees. Reprendre ces tranches-la reviendrait a remettre en place le
/// desordre qu'on retire. Un envoi actif, lui, est un geste : quelqu'un a clique.
pub fn routed_sources() -> Vec<String> {
    PROFILE
        .read()
        .map(|p| {
            p.strips
                .iter()
                .filter(|s| s.is_source && (s.outputs.contains(&true) || s.mics.contains(&true)))
                .map(|s| s.node.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// Un releve de l'etat courant, tel que l'appli l'affiche. C'est ce qui se fusionne
/// dans le profil conserve : les emplacements A/B n'en font pas partie, ils ne se
/// deduisent pas du graphe mais du panneau ⚙.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub engine: Engine,
    pub buses: Vec<Bus>,
    pub strips: Vec<Strip>,
    pub apps: Vec<AppRoute>,
}

/// L'etat VIVANT du pupitre. Les emplacements A/B y font autorite a l'execution.
static PROFILE: RwLock<Profile> = RwLock::new(Profile::empty());

/// Ce que le FICHIER contient, sous sa forme ecrite.
///
/// Garde en JSON et non en `Profile` parce que la question posee a l'ecran est
/// exactement « le fichier changerait-il ? ». `to_json` normalise (emplacements
/// libres de fin retires, volumes arrondis) : comparer les documents evite de
/// signaler comme modifie ce qui ne s'ecrirait pas differemment — un profil
/// fraichement lu passerait sinon pour modifie des le demarrage, l'ajustement au
/// materiel repassant les emplacements de 2 a 5.
static SAVED: RwLock<String> = RwLock::new(String::new());

/// Un verrou empoisonne ne doit pas rendre l'appli muette : on reprend la valeur.
fn read() -> Profile {
    PROFILE
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

fn store(p: Profile) {
    *PROFILE.write().unwrap_or_else(PoisonError::into_inner) = p;
}

fn store_saved(json: String) {
    *SAVED.write().unwrap_or_else(PoisonError::into_inner) = json;
}

fn saved() -> String {
    SAVED.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Le profil courant, en memoire.
pub fn current() -> Profile {
    read()
}

/// Les emplacements A/B du profil. `config` lit ici — il n'y a qu'un seul etat
/// global, pour qu'aucune des deux moities ne puisse mentir a l'autre.
pub fn slots() -> Config {
    PROFILE
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .slots
        .clone()
}

/// Remplace les emplacements A/B en memoire. **N'ecrit rien** : choisir une sortie
/// dans ⚙ est une modification comme une autre, elle attend ENREGISTRER.
pub fn set_slots(cfg: Config) {
    let mut p = read();
    p.slots = cfg;
    store(p);
}

/// Prend un profil entier (demarrage, ou import). N'ecrit rien non plus : un profil
/// importe ne devient la config de demarrage que si on l'enregistre.
pub fn adopt(p: Profile) {
    store(p);
}

/// Fusionne un releve dans le profil et l'ECRIT. Le geste explicite, celui du
/// bouton ENREGISTRER : c'est le seul chemin par lequel le fichier de demarrage
/// change.
pub fn commit(live: &Snapshot) -> Result<(), String> {
    let p = merge(&read(), live);
    let json = to_json(&p);
    let dest = path().ok_or_else(|| "impossible de situer ~/.config".to_string())?;
    write_to(&dest, &json)?;
    store(p);
    store_saved(json);
    Ok(())
}

/// Ecrit un document, en creant le repertoire au besoin. Le message d'erreur est
/// destine a l'ecran : il nomme le chemin, seule chose que l'utilisateur puisse
/// corriger.
fn write_to(dest: &Path, json: &str) -> Result<(), String> {
    if let Some(dir) = dest.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(dest, json)
        .map_err(|e| format!("ecriture impossible ({}) : {e}", dest.display()))
}

/// Ce releve s'ecrirait-il differemment de ce qui est enregistre ?
///
/// Rien ne se conserve tout seul : c'est donc a l'ecran de dire qu'il reste
/// quelque chose a enregistrer. Le calcul est celui de `commit`, sans l'ecriture —
/// les deux ne peuvent pas se contredire.
pub fn differs(live: &Snapshot) -> bool {
    to_json(&merge(&read(), live)) != saved()
}

/// Fusionne un releve de l'etat courant dans le profil conserve.
///
/// Ce qui est PRESENT est mis a jour, ce qui est ABSENT est conserve — sauf les
/// bus, que l'appli fabrique elle-meme (cf. l'entete du module). Un bus retire
/// emmene sa tranche : sans ca, chaque bus cree puis supprime laisserait un
/// reglage fantome dans le fichier.
///
/// Pure, et testee : c'est la regle qui decide de ce que l'utilisateur retrouve.
pub fn merge(stored: &Profile, live: &Snapshot) -> Profile {
    let disparus: Vec<&str> = stored
        .buses
        .iter()
        .filter(|b| !live.buses.iter().any(|x| x.node == b.node))
        .map(|b| b.node.as_str())
        .collect();

    let mut strips: Vec<Strip> = stored
        .strips
        .iter()
        .filter(|s| !disparus.contains(&s.node.as_str()))
        .cloned()
        .collect();
    for s in &live.strips {
        match strips.iter_mut().find(|x| x.node == s.node) {
            Some(x) => *x = s.clone(),
            None => strips.push(s.clone()),
        }
    }

    let mut apps = stored.apps.clone();
    for a in &live.apps {
        match apps.iter_mut().find(|x| x.app == a.app) {
            Some(x) => *x = a.clone(),
            None => apps.push(a.clone()),
        }
    }

    Profile {
        slots: stored.slots.clone(),
        engine: live.engine,
        buses: live.buses.clone(),
        strips,
        apps,
    }
}

/// Les tranches conservees pour un nœud qui n'est PAS la aujourd'hui.
///
/// Conserver les reglages d'un peripherique absent est voulu (cf. l'entete du
/// module) : un micro USB debranche les retrouve au retour. Mais rien ne distingue
/// « absent aujourd'hui » de « disparu pour toujours », et un bus supprime ou une
/// carte revendue laissent une entree que rien ne viendra jamais reclamer.
///
/// D'ou cette liste, et le bouton qu'elle alimente : le menage est **propose**,
/// jamais fait d'office — c'est exactement la regle des gates orphelins
/// (`fx::orphan_gates`), et pour la meme raison.
pub fn absent_strips(presents: &[String]) -> Vec<String> {
    read()
        .strips
        .iter()
        .map(|s| s.node.clone())
        .filter(|n| !presents.contains(n))
        .collect()
}

/// Retire ces tranches du profil. En memoire seulement : comme tout le reste, ca
/// n'atteint le fichier qu'a l'enregistrement.
pub fn forget_strips(nodes: &[String]) {
    let mut p = read();
    p.strips.retain(|s| !nodes.contains(&s.node));
    p.apps.retain(|a| !nodes.contains(&a.bus));
    store(p);
}

/// Arrondit un volume au millieme — la precision que `audio::set_volume` ecrit
/// reellement. Sans ca, le bruit de conversion d'un fader ferait voir un
/// changement a chaque releve, et donc une ecriture disque toutes les 2 secondes.
pub fn round_volume(v: f32) -> f32 {
    (v * 1000.0).round() / 1000.0
}

/// Le meme arrondi, calcule en double precision pour l'ECRITURE.
///
/// `0.7` n'existe pas en `f32` : l'y arrondir puis elargir en `f64` redonne
/// `0.699999988079071`, et c'est ce que le fichier affichait. Le document se lit,
/// il n'a pas a exhiber les limites du format interne.
fn json_volume(v: f32) -> f64 {
    (v as f64 * 1000.0).round() / 1000.0
}

// ---- fichier ----

/// Le fichier de configuration. Meme emplacement qu'avant l'arrivee du profil :
/// une installation existante est relue telle quelle, puis completee.
pub fn path() -> Option<PathBuf> {
    let dir = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    };
    Some(dir.join("virtmix").join("config.json"))
}

/// Lit la config de demarrage et la prend pour etat vivant. C'est la seule lecture
/// automatique du fichier ; toutes les ecritures, elles, passent par `commit`.
pub fn init_from_disk() {
    let p = load();
    store_saved(to_json(&p));
    store(p);
}

/// Lit le profil conserve. Un fichier absent donne un profil vide, que
/// `config::resolve` completera au materiel present.
///
/// Un fichier ILLISIBLE, lui, est d'abord mis de cote (`config.json.invalide`) :
/// c'est un document que l'utilisateur peut editer a la main, et une accolade
/// oubliee ne doit pas se solder par la perte silencieuse de tout son pupitre au
/// premier enregistrement.
pub fn load() -> Profile {
    let Some(p) = path() else {
        return Profile::default();
    };
    let Ok(text) = std::fs::read_to_string(&p) else {
        return Profile::default();
    };
    match parse(&text) {
        Some(profile) => profile,
        None => {
            let _ = std::fs::rename(&p, p.with_extension("json.invalide"));
            Profile::default()
        }
    }
}

/// Ecrit le pupitre courant a l'endroit demande — une COPIE, a archiver ou a
/// donner. Ne touche ni a l'etat vivant ni a la config de demarrage : exporter ne
/// vaut pas enregistrer, et l'ecran continue de signaler ce qui ne l'est pas.
pub fn export(dest: &Path, live: &Snapshot) -> Result<(), String> {
    write_to(dest, &to_json(&merge(&read(), live)))
}

/// Relit un profil exporte. Ne touche a rien : c'est a l'appelant de l'adopter et
/// de l'appliquer, une fois qu'il a de quoi le faire.
pub fn import(src: &Path) -> Result<Profile, String> {
    let text = std::fs::read_to_string(src)
        .map_err(|e| format!("lecture impossible ({}) : {e}", src.display()))?;
    parse(&text).ok_or_else(|| format!("fichier illisible : {}", src.display()))
}

/// Developpe un `~` de tete. Le champ de chemin du panneau ⚙ se tape a la main, et
/// `~/mon-profil.json` est ce que tout le monde ecrit.
pub fn expand(path: &str) -> PathBuf {
    let path = path.trim();
    match path.strip_prefix("~/") {
        Some(rest) => match std::env::var_os("HOME") {
            Some(home) => PathBuf::from(home).join(rest),
            None => PathBuf::from(path),
        },
        None => PathBuf::from(path),
    }
}

// ---- format ----

/// Ecrit le document. Lisible et modifiable a la main : c'est ce qui se partage.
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

/// Relit le document. Toute section absente vaut "vide" : c'est ce qui fait qu'un
/// `config.json` d'avant le profil (v1 : `mics` / `outputs` seuls, voire `a1` /
/// `mic`) se relit sans conversion et sans rien perdre.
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

/// Les elements d'un tableau JSON, ou rien si le champ n'en est pas un.
fn array(v: Option<&Value>) -> impl Iterator<Item = &Value> {
    v.and_then(Value::as_array).into_iter().flatten()
}

fn text_field(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

/// Les emplacements libres de la fin sont omis a l'ecriture : `config::resolve`
/// les recompletera a la lecture.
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
    // Deux champs qui n'ont de sens que sur une entree : les ecrire sur un bus
    // ferait croire a un reglage la ou il n'y en a pas.
    if s.is_source {
        o["channel"] = json!(s.channel);
        if let Some(g) = &s.gate {
            o["gate"] = gate_json(g);
        }
        if let Some(c) = &s.comp {
            o["comp"] = comp_json(c);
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
        outputs,
        mics,
        gate: v.get("gate").map(parse_gate),
        comp: v.get("comp").map(parse_comp),
    })
}

/// Les envois s'ecrivent par leur ETIQUETTE (`["A1", "B1"]`) et non par un tableau
/// de booleens : c'est ce qui rend le fichier lisible, et surtout ce qui garde son
/// sens si le nombre d'emplacements change d'une version a l'autre.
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

/// L'inverse : deux tableaux a la taille des emplacements. Une etiquette hors
/// bornes (profil d'une version qui en aurait plus) est simplement ignoree.
fn parse_sends(v: Option<&Value>) -> (Vec<bool>, Vec<bool>) {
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

/// `"A2"` -> `('A', 1)`. Rien d'autre n'est un envoi.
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

#[cfg(test)]
#[path = "tests/profile.rs"]
mod tests;
