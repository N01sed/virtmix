//! Coeur natif PipeWire (pipewire-rs).
//!
//! Un thread dedie fait tourner la main loop : les objets pw sont !Send, tout
//! reste donc sur ce thread et le GUI ne voit qu'un etat partage.
//!
//! Les niveaux sont ecrits depuis le thread temps reel du stream : deux AtomicU32
//! (bits d'un f32, gauche et droite) par noeud, jamais de mutex dans le callback
//! `process`. Une source mono duplique le meme niveau sur les deux — c'est
//! `meter_channel` qui decide du cablage, pas ce module.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use pipewire as pw;

use crate::config::Config;

use mainloop::run;

/// Un noeud expose comme "strip" dans le GUI (sink de bus, sink materiel, ou micro).
#[derive(Clone)]
pub struct PwNode {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub is_bus: bool,
    pub is_source: bool,
    /// Nœud de PLOMBERIE : il porte du son, mais ce n'est pas une commande.
    ///
    /// Faux tant que PipeWire n'a pas livre les proprietes completes — elles
    /// n'arrivent qu'a la liaison (cf. `watch_volume`), jamais par le registre.
    /// Une tranche peut donc paraitre le temps d'une image : c'est le prix d'une
    /// regle exacte plutot que d'une regle sur le nom.
    pub plumbing: bool,
}

#[derive(Default)]
pub(super) struct Shared {
    pub(super) nodes: Mutex<Vec<PwNode>>,
    pub(super) levels: Mutex<HashMap<u32, Arc<[AtomicU32; 2]>>>,
    /// (volume echelle wpctl, mute) par noeud, tenu par abonnement aux `Props` :
    /// evite un `wpctl get-volume` par strip a chaque tic.
    pub(super) volumes: Mutex<HashMap<u32, (f32, bool)>>,
    /// Le thread n'a pas pu joindre PipeWire, ou l'a perdu.
    ///
    /// Un drapeau qui ne se leve qu'en cas d'ECHEC, plutot qu'un "connecte" qu'il
    /// faudrait attendre : la connexion prend quelques millisecondes, et un etat
    /// initial ferait clignoter une erreur a chaque demarrage normal.
    pub(super) down: AtomicBool,
}

/// Ce que le GUI peut DEMANDER au thread PipeWire.
///
/// Les objets pw ne sont pas `Send` : le seul passage est ce canal, greffe sur la
/// boucle, pour que l'ordre s'execute sur le thread qui possede les objets.
pub(super) enum Order {
    /// Suspendre (`false`) ou reprendre (`true`) les flux de mesure.
    Metering(bool),
}

/// Poignee cote GUI. Le thread pw tourne tant que le process vit.
pub struct PwEngine {
    shared: Arc<Shared>,
    orders: pw::channel::Sender<Order>,
}

impl PwEngine {
    pub fn new() -> Self {
        let shared = Arc::new(Shared::default());
        let (orders, receiver) = pw::channel::channel::<Order>();
        let thread_shared = shared.clone();
        let spawned = std::thread::Builder::new()
            .name("pipewire".into())
            .spawn(move || run(thread_shared, receiver));
        // Sans ce thread il n'y a ni liste de noeuds ni VU-metres : une fenetre
        // vide sans explication est exactement ce qu'on cherche a ne plus produire.
        if spawned.is_err() {
            shared.down.store(true, Ordering::Relaxed);
        }
        PwEngine { shared, orders }
    }

    /// Suspend ou reprend les VU-metres.
    ///
    /// Un flux de mesure est un flux de CAPTURE : tant qu'il est actif, PipeWire le
    /// programme a chaque quantum sur son thread temps reel, que quelqu'un regarde
    /// ou non — ~6 % d'un coeur pour dessiner ce que personne ne voit.
    ///
    /// L'ordre est POSTE : un echec d'envoi signifie qu'il n'y a pas de thread,
    /// donc aucun VU-metre a suspendre.
    pub fn set_metering(&self, on: bool) {
        let _ = self.orders.send(Order::Metering(on));
    }

    /// `false` = le thread n'a pas pu se connecter : les strips resteront vides et
    /// les VU a zero. L'UI le dit, au lieu de laisser croire a une machine
    /// silencieuse.
    pub fn available(&self) -> bool {
        !self.shared.down.load(Ordering::Relaxed)
    }

    /// Liste live des noeuds, triee pour l'affichage.
    ///
    /// Les emplacements sont PASSES : la nature "bus" depend de la sortie A1, que
    /// l'utilisateur peut changer en cours de route, et le moteur n'a pas a savoir
    /// ou ce choix est conserve.
    pub fn nodes(&self, slots: &Config) -> Vec<PwNode> {
        let mut nodes: Vec<PwNode> = self
            .shared
            .nodes
            .lock()
            .unwrap()
            .iter()
            .filter(|n| !n.plumbing)
            .cloned()
            .collect();
        for n in &mut nodes {
            n.is_bus = slots.is_bus(&n.name);
        }
        sort_nodes(&mut nodes);
        nodes
    }

    /// Peak courant (0.0 .. ~1.0), gauche et droite. Egaux pour une source mono
    /// (le meme canal duplique sur les deux, cf. `meter_channel`) ; distincts
    /// seulement pour une tranche en mode stereo (bouton ST).
    pub fn level(&self, id: u32) -> (f32, f32) {
        let cell = self.shared.levels.lock().unwrap().get(&id).cloned();
        cell.map(|c| {
            (
                f32::from_bits(c[0].load(Ordering::Relaxed)),
                f32::from_bits(c[1].load(Ordering::Relaxed)),
            )
        })
        .unwrap_or((0.0, 0.0))
    }

    /// Dans l'echelle de `wpctl`, la meme que les faders : lecture et ecriture
    /// restent coherentes.
    ///
    /// `None` tant que PipeWire n'a pas livre les `Props` du noeud — a l'appelant
    /// de garder ce qu'il affichait.
    pub fn volume(&self, id: u32) -> Option<(f32, bool)> {
        self.shared.volumes.lock().unwrap().get(&id).copied()
    }
}

/// Ce nœud est-il de la plomberie ?
///
/// Un casque Bluetooth en A2DP expose un `bluez_input.<MAC>` en `Audio/Source` qui
/// n'est PAS son micro : c'est le nœud interne portant sa SORTIE, marque
/// `bluez5.loopback`. La regle porte sur ce marqueur et non sur le prefixe du nom :
/// le vrai micro d'un casque n'existe qu'en HSP/HFP et ne le porte pas, filtrer sur
/// le nom masquerait les deux.
///
/// Les proprietes SPA sont des CHAINES, et leur forme varie selon qui les ecrit.
pub(super) fn is_plumbing(flag: Option<&str>) -> bool {
    matches!(
        flag.map(str::trim),
        Some("true" | "True" | "TRUE" | "1" | "yes")
    )
}

fn sort_nodes(nodes: &mut [PwNode]) {
    // Ordre : bus (0), sinks materiels (1), micros (2), puis par description.
    let rank = |n: &PwNode| -> u8 {
        if n.is_bus {
            0
        } else if n.is_source {
            2
        } else {
            1
        }
    };
    nodes.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.description.cmp(&b.description)));
}

mod mainloop;
mod meter;
mod volume;

pub(crate) use meter::meter_node_name;

#[cfg(test)]
#[path = "../tests/engine/plumbing.rs"]
mod tests;
