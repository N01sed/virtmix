//! La configuration DURE : un seul fichier qui decrit tout le pupitre.
//!
//! Sans lui, tout ce qui n'est pas une cible — bus, volumes, canaux, gates et
//! surtout LE ROUTAGE — mourrait avec la session : les liens `pw-link` ne survivent
//! pas a un redemarrage de PipeWire, et les processus `pw-loopback` encore moins.
//!
//! L'etat vit donc en memoire et sur disque (`~/.config/virtmix/config.json`),
//! applique au demarrage, releve en continu, exportable et importable.
//!
//! Deux invariants gouvernent `merge` :
//!
//! 1. **Ce qui est absent n'est jamais efface** — un peripherique eteint est
//!    indiscernable d'un peripherique disparu.
//! 2. **Sauf les bus**, que l'appli fabrique elle-meme : un bus qui n'est plus la
//!    est un bus que l'utilisateur a retire.

use crate::config::Config;
use crate::fx::{CompParams, EqParams, GateParams};

/// Un fichier plus ancien, ou sans version, est relu par les memes fonctions :
/// toute section absente vaut "vide".
pub const VERSION: u64 = 2;

/// `0` = automatique, des deux cotes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Engine {
    pub rate: i32,
    pub quantum: i32,
}

/// Le `node.name` est conserve tel quel plutot que recalcule depuis le libelle :
/// un fichier ecrit a la main peut les desaccorder, et c'est lui qui porte le
/// routage.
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
    /// Sans objet pour un bus.
    pub channel: i32,
    /// Panoramique DUR sur les destinations stereo : -1 gauche, 0 centre (defaut,
    /// comportement historique), 1 droite. Sans objet pour un bus (deja stereo),
    /// ni si `stereo` est actif (`pan` est alors ignore).
    pub pan: i32,
    /// Matrice de positionnement stereo active (bouton ST) : capte `channel` et
    /// `channel + 1` ensemble au lieu d'un seul port. Incompatible avec le
    /// gate/comp/eq (chaine mono) : desactive cote UI tant que la chaine
    /// d'effets tourne.
    pub stereo: bool,
    /// Position du canal GAUCHE capte dans le champ stereo d'une destination,
    /// -1 (gauche) a +1 (droite). Sans objet si `stereo` est faux.
    pub pos_l: f32,
    /// Meme chose pour le canal DROIT capte.
    pub pos_r: f32,
    /// Envois vers A1..An et B1..Bn, dans l'ordre des emplacements de `config`.
    pub outputs: Vec<bool>,
    pub mics: Vec<bool>,
    /// `None` = pas de filter-chain.
    pub gate: Option<GateParams>,
    /// Meme chaine que le gate, donc `None` dans les memes cas — plus celui d'une
    /// chaine anterieure au compresseur (cf. `fx::needs_upgrade`).
    pub comp: Option<CompParams>,
    /// Meme chaine que le gate et le compresseur, donc `None` dans les memes cas —
    /// plus celui d'une chaine anterieure a l'EQ (cf. `fx::needs_upgrade`).
    pub eq: Option<EqParams>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppRoute {
    pub app: String,
    pub bus: String,
}

/// Le pupitre complet — ce que le fichier contient.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    /// `config` en est l'autorite a l'execution ; ils sont ici parce qu'ils font
    /// partie du meme document.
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

impl Profile {
    /// Les tranches conservees pour un nœud qui n'est PAS la aujourd'hui.
    ///
    /// Rien ne distingue « absent aujourd'hui » de « disparu pour toujours » : le
    /// menage est donc propose, jamais fait d'office — meme regle que
    /// `fx::orphan_gates`.
    pub fn absent_strips(&self, presents: &[String]) -> Vec<String> {
        self.strips
            .iter()
            .map(|s| s.node.clone())
            .filter(|n| !presents.contains(n))
            .collect()
    }

    /// Retire ces tranches, et le routage applicatif qui en dependait : un bus
    /// oublie laisserait sinon des applications pointant vers un nœud disparu.
    pub fn forget_strips(&mut self, nodes: &[String]) {
        self.strips.retain(|s| !nodes.contains(&s.node));
        self.apps.retain(|a| !nodes.contains(&a.bus));
    }

    /// Les entrees que le pupitre ROUTAIT, pour la migration d'un profil anterieur
    /// aux emplacements d'entree.
    ///
    /// Le critere est l'ENVOI, pas la presence d'une tranche : le pupitre en
    /// conservait une pour chaque entree de la machine, y compris celles qu'on n'a
    /// jamais utilisees, et les reprendre remettrait le desordre qu'on retire. Un
    /// envoi actif, lui, est un geste.
    pub fn routed_sources(&self) -> Vec<String> {
        self.strips
            .iter()
            .filter(|s| s.is_source && (s.outputs.contains(&true) || s.mics.contains(&true)))
            .map(|s| s.node.clone())
            .collect()
    }
}

/// Ce qui se fusionne dans le profil conserve. Les emplacements A/B n'en font pas
/// partie : ils ne se deduisent pas du graphe, mais du panneau ⚙.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub engine: Engine,
    pub buses: Vec<Bus>,
    pub strips: Vec<Strip>,
    pub apps: Vec<AppRoute>,
}

/// Ce qui est PRESENT est mis a jour, ce qui est ABSENT est conserve — sauf les
/// bus (cf. l'entete du module). Un bus retire emmene sa tranche, sinon chaque bus
/// cree puis supprime laisserait un reglage fantome dans le fichier.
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

/// Au millieme, la precision que `audio::set_volume` ecrit reellement : sans ca le
/// bruit de conversion d'un fader ferait voir un changement a chaque releve.
pub fn round_volume(v: f32) -> f32 {
    (v * 1000.0).round() / 1000.0
}

mod file;
mod format;
mod store;

pub use file::{expand, export, import, init_from_disk};
pub use store::{
    absent_strips, adopt, commit, current, differs, forget_strips, resolve_slots,
    routed_sources, set_input, set_output, slots,
};

// Le format ne sort pas du module : `commit`, `export` et `differs` sont les seuls
// a ecrire un document. Les tests, eux, l'attaquent directement.
#[cfg(test)]
use format::{parse, parse_sends, to_json};

#[cfg(test)]
#[path = "../tests/profile.rs"]
mod tests;
