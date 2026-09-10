//! La boucle PipeWire, sur son thread dedie.
//!
//! Tout ce qui touche aux objets pw vit ici : ils ne sont pas `Send`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use pipewire as pw;
use pw::spa;

use super::meter::{meterable, spawn_meter};
use super::volume::watch_volume;
use super::{Order, PwNode, Shared};

type Meter = (pw::stream::Stream, pw::stream::StreamListener<Arc<[AtomicU32; 2]>>);
/// Proxys de noeud + leurs listeners, gardes en vie pour que l'abonnement aux
/// Props reste actif (les lacher couperait les notifications de volume).
type Watch = (pw::node::Node, pw::node::NodeListener);

/// Ce dont l'apparition et la disparition d'un noeud ont besoin.
///
/// Les six champs voyageaient deja ensemble : c'etaient les clones que les deux
/// fermetures du registre capturaient un a un. Les reunir sort leur corps de
/// `run`, qui n'a plus qu'a monter la boucle.
struct Watcher {
    core: Rc<pw::core::Core>,
    registry: Rc<pw::registry::Registry>,
    shared: Arc<Shared>,
    meters: Rc<RefCell<HashMap<u32, Meter>>>,
    watches: Rc<RefCell<HashMap<u32, Watch>>>,
    /// Les mesures tournent-elles ? Partage avec l'apparition des noeuds : un
    /// peripherique branche pendant que la console est rangee ne doit pas repartir
    /// un flux actif dans son dos.
    metering: Rc<Cell<bool>>,
}

impl Watcher {
    /// Apparition d'un objet global.
    fn added(&self, global: &pw::registry::GlobalObject<&spa::utils::dict::DictRef>) {
        if global.type_ != pw::types::ObjectType::Node {
            return;
        }
        let Some(props) = global.props else { return };
        // `Audio/Source/Virtual` compte autant que `Audio/Source` : c'est la
        // classe des micros virtuels, donc celle de ce que l'appli fabrique
        // elle-meme. Les ecarter promettait une section « VIRTUAL MICS » que
        // rien ne pouvait remplir.
        let is_source = match props.get("media.class") {
            Some("Audio/Sink") => false,
            Some("Audio/Source" | "Audio/Source/Virtual") => true,
            _ => return,
        };
        let id = global.id;
        let name = props.get("node.name").unwrap_or("").to_string();
        let description = props.get("node.description").unwrap_or(&name).to_string();

        self.shared.nodes.lock().unwrap().push(PwNode {
            id,
            name: name.clone(),
            description,
            is_bus: false,   // recalcule a la lecture, cf. `nodes()`
            is_source,
            plumbing: false, // decide a la liaison, cf. `watch_volume`
        });

        // La cellule est creee dans tous les cas — l'affichage attend une
        // entree par noeud ; seul le stream peut manquer, cf. `meterable`.
        let cell = Arc::new([AtomicU32::new(0), AtomicU32::new(0)]);
        self.shared.levels.lock().unwrap().insert(id, cell.clone());
        self.spawn_meter_of(id, &name, is_source, cell);

        // Abonnement au volume/mute du noeud.
        if let Some(w) = watch_volume(&self.registry, global, id, &self.shared) {
            self.watches.borrow_mut().insert(id, w);
        }
    }

    fn spawn_meter_of(&self, id: u32, name: &str, is_source: bool, cell: Arc<[AtomicU32; 2]>) {
        if !meterable(name, is_source) {
            return;
        }
        let Some(m) = spawn_meter(&self.core, id, name, is_source, cell) else {
            return;
        };
        if !self.metering.get() {
            let _ = m.0.set_active(false);
        }
        self.meters.borrow_mut().insert(id, m);
    }

    fn removed(&self, id: u32) {
        self.shared.nodes.lock().unwrap().retain(|n| n.id != id);
        self.shared.levels.lock().unwrap().remove(&id);
        self.shared.volumes.lock().unwrap().remove(&id);
        self.meters.borrow_mut().remove(&id);
        self.watches.borrow_mut().remove(&id);
    }
}

/// Suspension et reprise des flux de mesure.
fn obey(
    order: Order,
    metering: &Cell<bool>,
    meters: &RefCell<HashMap<u32, Meter>>,
    shared: &Shared,
) {
    match order {
        Order::Metering(on) => {
            if metering.replace(on) == on {
                return;
            }
            for (stream, _) in meters.borrow().values() {
                let _ = stream.set_active(on);
            }
            // Un flux suspendu ne livre plus rien : sans cette remise a zero,
            // la console rouvrirait sur un niveau vieux de plusieurs heures.
            if !on {
                for cell in shared.levels.lock().unwrap().values() {
                    cell[0].store(0f32.to_bits(), Ordering::Relaxed);
                    cell[1].store(0f32.to_bits(), Ordering::Relaxed);
                }
            }
        }
    }
}

/// Boucle principale PipeWire (thread dedie).
///
/// Aucune etape ne panique : un `expect` tuerait le thread sans un mot, et
/// PipeWire arrete donnerait une fenetre vide impossible a distinguer d'une machine
/// sans peripherique. On leve `down`, que l'UI affiche.
pub(super) fn run(shared: Arc<Shared>, orders: pw::channel::Receiver<Order>) {
    pw::init();

    macro_rules! ou_abandonner {
        ($e:expr, $quoi:literal) => {
            match $e {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("pw: {}: {e}", $quoi);
                    shared.down.store(true, Ordering::Relaxed);
                    return;
                }
            }
        };
    }

    let mainloop = ou_abandonner!(pw::main_loop::MainLoop::new(None), "mainloop");
    let context = ou_abandonner!(pw::context::Context::new(&mainloop), "context");
    let core = Rc::new(ou_abandonner!(context.connect(None), "connexion au coeur"));
    let registry = Rc::new(ou_abandonner!(core.get_registry(), "registry"));

    let meters: Rc<RefCell<HashMap<u32, Meter>>> = Rc::new(RefCell::new(HashMap::new()));
    let metering = Rc::new(Cell::new(true));
    let watcher = Rc::new(Watcher {
        core,
        registry: registry.clone(),
        shared: shared.clone(),
        meters: meters.clone(),
        watches: Rc::new(RefCell::new(HashMap::new())),
        metering: metering.clone(),
    });

    let watcher_add = watcher.clone();
    let _listener = registry
        .add_listener_local()
        .global(move |global| watcher_add.added(global))
        .global_remove(move |id| watcher.removed(id))
        .register();

    // Le recepteur doit vivre aussi longtemps que la boucle : le lacher retirerait
    // la source d'evenements.
    let _orders = orders.attach(mainloop.loop_(), {
        let shared_o = shared.clone();
        move |order| obey(order, &metering, &meters, &shared_o)
    });

    mainloop.run();

    // La boucle ne rend la main que si le serveur est parti : ce qui est a l'ecran
    // est alors fige et faux.
    shared.down.store(true, Ordering::Relaxed);
}
