//! La boucle PipeWire, sur son thread dedie.
//!
//! Tout ce qui touche aux objets pw vit ici : ils ne sont pas `Send`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use pipewire as pw;

use super::meter::{meterable, spawn_meter};
use super::volume::watch_volume;
use super::{Order, PwNode, Shared};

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

    type Meter = (pw::stream::Stream, pw::stream::StreamListener<Arc<AtomicU32>>);
    let meters: Rc<RefCell<HashMap<u32, Meter>>> = Rc::new(RefCell::new(HashMap::new()));
    // Les mesures tournent-elles ? Partage avec l'apparition des noeuds : un
    // peripherique branche pendant que la console est rangee ne doit pas repartir
    // un flux actif dans son dos.
    let metering = Rc::new(Cell::new(true));
    // Proxys de noeud + leurs listeners, gardes en vie pour que l'abonnement aux
    // Props reste actif (les lacher couperait les notifications de volume).
    type Watch = (pw::node::Node, pw::node::NodeListener);
    let watches: Rc<RefCell<HashMap<u32, Watch>>> = Rc::new(RefCell::new(HashMap::new()));

    // Apparition d'un objet global.
    let core_g = core.clone();
    let shared_g = shared.clone();
    let meters_g = meters.clone();
    let registry_g = registry.clone();
    let watches_g = watches.clone();
    let metering_g = metering.clone();
    let _listener = registry
        .add_listener_local()
        .global(move |global| {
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
            let description = props
                .get("node.description")
                .unwrap_or(&name)
                .to_string();

            shared_g.nodes.lock().unwrap().push(PwNode {
                id,
                name: name.clone(),
                description,
                is_bus: false, // recalcule a la lecture, cf. `nodes()`
                is_source,
                plumbing: false, // decide a la liaison, cf. `watch_volume`
            });

            // La cellule est creee dans tous les cas — l'affichage attend une
            // entree par noeud ; seul le stream peut manquer, cf. `meterable`.
            let cell = Arc::new(AtomicU32::new(0));
            shared_g.levels.lock().unwrap().insert(id, cell.clone());
            if meterable(&name, is_source) {
                if let Some(m) = spawn_meter(&core_g, id, &name, is_source, cell) {
                    if !metering_g.get() {
                        let _ = m.0.set_active(false);
                    }
                    meters_g.borrow_mut().insert(id, m);
                }
            }

            // Abonnement au volume/mute du noeud.
            if let Some(w) = watch_volume(&registry_g, global, id, &shared_g) {
                watches_g.borrow_mut().insert(id, w);
            }
        })
        .global_remove({
            let shared_r = shared.clone();
            let meters_r = meters.clone();
            let watches_r = watches.clone();
            move |id| {
                shared_r.nodes.lock().unwrap().retain(|n| n.id != id);
                shared_r.levels.lock().unwrap().remove(&id);
                shared_r.volumes.lock().unwrap().remove(&id);
                meters_r.borrow_mut().remove(&id);
                watches_r.borrow_mut().remove(&id);
            }
        })
        .register();

    // Le recepteur doit vivre aussi longtemps que la boucle : le lacher retirerait
    // la source d'evenements.
    let _orders = orders.attach(mainloop.loop_(), {
        let shared_o = shared.clone();
        let meters_o = meters.clone();
        move |order| match order {
            Order::Metering(on) => {
                if metering.replace(on) == on {
                    return;
                }
                for (stream, _) in meters_o.borrow().values() {
                    let _ = stream.set_active(on);
                }
                // Un flux suspendu ne livre plus rien : sans cette remise a zero,
                // la console rouvrirait sur un niveau vieux de plusieurs heures.
                if !on {
                    for cell in shared_o.levels.lock().unwrap().values() {
                        cell.store(0f32.to_bits(), Ordering::Relaxed);
                    }
                }
            }
        }
    });

    mainloop.run();

    // La boucle ne rend la main que si le serveur est parti : ce qui est a l'ecran
    // est alors fige et faux.
    shared.down.store(true, Ordering::Relaxed);
}
