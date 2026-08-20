//! Coeur natif PipeWire (pipewire-rs).
//!
//! Un thread dedie fait tourner la main loop PipeWire (les objets pw sont !Send,
//! donc tout reste sur ce thread). On expose vers le GUI, via un etat partage
//! thread-safe :
//!
//! - `nodes()` : la liste live des sinks (registry) — remplace le polling pw-dump ;
//! - `level(id)` : le peak temps reel d'un sink (via un stream de capture sur son
//!   monitor) — remplace le hack pw-record.
//!
//! Les niveaux sont ecrits depuis le thread temps reel du stream : on utilise un
//! AtomicU32 (bits d'un f32) par noeud, jamais de mutex dans le callback `process`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::Cursor;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use pipewire as pw;
use pw::spa;

/// Un noeud expose comme "strip" dans le GUI (sink de bus, sink materiel, ou micro).
#[derive(Clone)]
pub struct PwNode {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub is_bus: bool,
    pub is_source: bool, // true = micro (Audio/Source) : retour son possible vers le casque
    /// Nœud de PLOMBERIE : il porte du son, mais ce n'est pas une commande.
    ///
    /// Faux tant que PipeWire n'a pas livre les proprietes completes du nœud —
    /// elles n'arrivent qu'apres la liaison (cf. `watch_volume`), et jamais par le
    /// registre. Une tranche peut donc apparaitre le temps d'une image avant de
    /// disparaitre ; c'est sans consequence, et c'est le prix d'une regle exacte
    /// plutot que d'une regle sur le nom.
    pub plumbing: bool,
}

#[derive(Default)]
struct Shared {
    nodes: Mutex<Vec<PwNode>>,
    levels: Mutex<HashMap<u32, Arc<AtomicU32>>>,
    /// (volume echelle wpctl, mute) par noeud, tenu a jour par abonnement aux
    /// `Props` : evite de lancer un `wpctl get-volume` par strip a chaque tic.
    volumes: Mutex<HashMap<u32, (f32, bool)>>,
    /// Le thread n'a pas pu joindre PipeWire, ou l'a perdu.
    ///
    /// Un drapeau qui ne se leve qu'en cas d'ECHEC, plutot qu'un "connecte" qu'il
    /// faudrait attendre : la connexion prend quelques millisecondes, et un etat
    /// initial "pas encore connecte" ferait clignoter un message d'erreur a chaque
    /// demarrage normal. Ici, tant qu'il ne s'est rien passe, il ne se passe rien.
    down: AtomicBool,
}

/// Ce que le GUI peut DEMANDER au thread PipeWire.
///
/// Les objets pw ne sont pas `Send` : on ne peut pas toucher aux streams depuis le
/// GUI. Le seul passage est ce canal, dont le recepteur est greffe sur la boucle
/// PipeWire — l'ordre s'execute donc sur le thread qui possede les objets.
enum Order {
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
        // Meme un thread qu'on ne peut pas creer se dit : sans lui il n'y a ni
        // liste de noeuds ni VU-metres, et une fenetre vide sans explication est
        // exactement ce qu'on cherche a ne plus produire.
        if spawned.is_err() {
            shared.down.store(true, Ordering::Relaxed);
        }
        PwEngine { shared, orders }
    }

    /// Suspend ou reprend les VU-metres.
    ///
    /// Un flux de mesure est un flux de CAPTURE : tant qu'il est actif, PipeWire le
    /// programme a chaque quantum sur son thread temps reel et lui livre de l'audio,
    /// que quelqu'un regarde les barres ou non. Rangee dans la zone de notification,
    /// la console en laissait un par noeud tourner indefiniment — mesure sur cette
    /// machine : ~6 % d'un coeur pour dessiner ce que personne ne voit.
    ///
    /// L'ordre est POSTE, pas execute ici : c'est le thread PipeWire qui touche aux
    /// streams. Un echec d'envoi signifie que ce thread n'existe pas — il n'y a
    /// alors aucun VU-metre a suspendre.
    pub fn set_metering(&self, on: bool) {
        let _ = self.orders.send(Order::Metering(on));
    }

    /// Le coeur natif repond-il ?
    ///
    /// `false` = le thread PipeWire n'a pas pu se connecter (serveur arrete, socket
    /// absente) : les strips ne se rempliront pas et les VU-metres resteront a zero.
    /// L'UI le dit au lieu de laisser croire a une machine silencieuse.
    pub fn available(&self) -> bool {
        !self.shared.down.load(Ordering::Relaxed)
    }

    /// Liste live des sinks (bus + hardware), triee pour l'affichage.
    ///
    /// La nature "bus" et l'ordre sont calcules ICI, pas au moment ou le noeud
    /// apparait : ils dependent de la sortie A1, que l'utilisateur peut changer en
    /// cours de route. Les figer a la decouverte laisserait l'ancienne sortie
    /// affichee comme un bus jusqu'au prochain redemarrage.
    pub fn nodes(&self) -> Vec<PwNode> {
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
            n.is_bus = is_bus(&n.name);
        }
        sort_nodes(&mut nodes);
        nodes
    }

    /// Peak courant d'un sink (0.0 .. ~1.0).
    pub fn level(&self, id: u32) -> f32 {
        let cell = self.shared.levels.lock().unwrap().get(&id).cloned();
        cell.map(|c| f32::from_bits(c.load(Ordering::Relaxed)))
            .unwrap_or(0.0)
    }

    /// (volume, mute) d'un noeud, dans l'echelle de `wpctl` — la meme que celle
    /// des faders et de `audio::set_volume`, pour que lecture et ecriture restent
    /// coherentes.
    ///
    /// `None` tant que PipeWire n'a pas encore livre les `Props` du noeud (juste
    /// apres son apparition) : a l'appelant de garder ce qu'il affichait.
    pub fn volume(&self, id: u32) -> Option<(f32, bool)> {
        self.shared.volumes.lock().unwrap().get(&id).copied()
    }
}

/// Convertit les `channelVolumes` de PipeWire vers l'echelle de wpctl.
///
/// PipeWire stocke un gain lineaire, wpctl expose la racine cubique de ce gain.
/// Verifie empiriquement sur trois points (0.25 -> 0.015625, 0.6 -> 0.216,
/// 0.8 -> 0.512, ecart <= 3e-17). C'est la question "cubique ou lineaire" que
/// l'ancien backend signalait comme non tranchee : elle l'est.
///
/// On retient le canal le plus fort — l'appli n'expose pas de balance, et wpctl
/// affiche la meme valeur quand les canaux sont egaux, ce qui est notre cas.
fn wpctl_scale(channel_volumes: &[f32]) -> f32 {
    channel_volumes
        .iter()
        .copied()
        .fold(0.0f32, f32::max)
        .cbrt()
}

/// Un "bus" au sens de l'appli : un sink virtuel cree par `create_bus`, ou la
/// sortie A1 elle-meme (qui se pilote comme un bus, avec son propre fader).
fn is_bus(name: &str) -> bool {
    name.starts_with("sink.") || name == crate::config::a1()
}

/// Boucle principale PipeWire (tourne sur le thread dedie).
///
/// **Aucune de ces trois etapes ne panique.** Elles echouaient par `expect`, ce qui
/// tuait le thread sans un mot : PipeWire arrete donnait une fenetre vide, sans rien
/// pour la distinguer d'une machine sans peripherique. On rend la main proprement et
/// on leve `down`, que l'UI affiche.
fn run(shared: Arc<Shared>, orders: pw::channel::Receiver<Order>) {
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

    // Streams de metering vivants, indexes par id de sink.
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
            // Sinks (bus + materiel) et micros deviennent des strips.
            //
            // `Audio/Source/Virtual` compte autant que `Audio/Source` : c'est la
            // classe des MICROS VIRTUELS, et donc celle des bus B — ce que l'appli
            // fabrique elle-meme (cf. `vmic::load_now`). Les ecarter revenait a
            // promettre une section « VIRTUAL MICS » que rien ne pouvait remplir :
            // le noeud existait, les applications le voyaient, et la console
            // n'avait pas de tranche pour lui, donc pas de VU-metre. « Je ne la
            // vois jamais s'allumer » : elle n'etait pas la.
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

            // Cellule de niveau + stream de capture : sur le monitor pour un sink,
            // directement sur le noeud pour un micro (Audio/Source).
            //
            // La cellule est creee dans tous les cas (l'affichage attend une entree
            // par noeud) ; seul le stream peut manquer, cf. `meterable`.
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

    // Les ordres venus du GUI. Le recepteur doit rester en vie aussi longtemps que
    // la boucle : le lacher retirerait la source d'evenements.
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
                // Un flux suspendu ne livre plus rien : sans ca, les barres
                // resteraient figees sur leur derniere valeur, et la console
                // rouvrirait sur un niveau qui n'est plus mesure depuis des heures.
                if !on {
                    for cell in shared_o.levels.lock().unwrap().values() {
                        cell.store(0f32.to_bits(), Ordering::Relaxed);
                    }
                }
            }
        }
    });

    mainloop.run();

    // La boucle ne rend la main que si le serveur est parti (ou l'a fait sortir).
    // Ce qui est affiche a l'ecran est alors fige et faux : on le dit.
    shared.down.store(true, Ordering::Relaxed);
}

/// Ce nœud est-il de la plomberie ?
///
/// Un casque Bluetooth en A2DP (lecture seule) fait quand meme apparaitre un
/// `bluez_input.<MAC>` en `Audio/Source`. Ce n'est PAS son micro : c'est le nœud
/// interne qui porte sa SORTIE — `media.name` le dit (« … output »),
/// `object.register` vaut false, et PipeWire le marque `bluez5.loopback`. Affiche,
/// il devenait une entree materielle de plus, avec un VU-metre qui ne pouvait rien
/// montrer : « des inputs detectees mais qui ne joueront jamais de son ».
///
/// Le VRAI micro d'un casque n'existe qu'en profil HSP/HFP, et il ne porte pas ce
/// marqueur — c'est pourquoi la regle porte sur lui et non sur le prefixe du nom,
/// qui masquerait les deux.
///
/// Les proprietes SPA sont des CHAINES — pas des booleens — et leur forme varie
/// selon qui les ecrit.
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

/// Lie le noeud et s'abonne a ses `Props`, pour tenir `shared.volumes` a jour sans
/// interroger personne. PipeWire emet un evenement `param` a l'abonnement puis a
/// chaque changement, d'ou qu'il vienne (nos faders, wpctl, pavucontrol, les
/// touches multimedia du clavier).
///
/// Le couple (proxy, listener) rendu doit rester en vie : le lacher desabonne.
fn watch_volume(
    registry: &pw::registry::Registry,
    global: &pw::registry::GlobalObject<&spa::utils::dict::DictRef>,
    id: u32,
    shared: &Arc<Shared>,
) -> Option<(pw::node::Node, pw::node::NodeListener)> {
    let node: pw::node::Node = registry.bind(global).ok()?;
    let shared_p = shared.clone();
    let shared_i = shared.clone();
    let listener = node
        .add_listener_local()
        .param(move |_seq, _type, _index, _next, param| {
            let Some(pod) = param else { return };
            let Some(v) = read_volume(pod) else { return };
            shared_p.volumes.lock().unwrap().insert(id, v);
        })
        // Les proprietes COMPLETES du nœud, que le registre ne porte pas : c'est la
        // seule fois ou l'appli peut voir `bluez5.loopback` (cf. `PwNode::plumbing`).
        .info(move |info| {
            let Some(props) = info.props() else { return };
            if !is_plumbing(props.get("bluez5.loopback")) {
                return;
            }
            if let Some(n) = shared_i.nodes.lock().unwrap().iter_mut().find(|n| n.id == id) {
                n.plumbing = true;
            }
        })
        .register();
    node.subscribe_params(&[spa::param::ParamType::Props]);
    Some((node, listener))
}

/// Extrait (volume echelle wpctl, mute) d'un pod `Props`. `None` si le pod ne porte
/// pas de volume — un `Props` peut n'annoncer que ce qui a change.
fn read_volume(pod: &spa::pod::Pod) -> Option<(f32, bool)> {
    use spa::pod::{deserialize::PodDeserializer, Value, ValueArray};

    let (_, value) = PodDeserializer::deserialize_any_from(pod.as_bytes()).ok()?;
    let Value::Object(obj) = value else { return None };

    let mut channel_volumes: Option<Vec<f32>> = None;
    let mut mute = false;
    for p in &obj.properties {
        match (p.key, &p.value) {
            (spa::sys::SPA_PROP_channelVolumes, Value::ValueArray(ValueArray::Float(v))) => {
                channel_volumes = Some(v.clone());
            }
            (spa::sys::SPA_PROP_mute, Value::Bool(m)) => mute = *m,
            _ => {}
        }
    }
    Some((wpctl_scale(&channel_volumes?), mute))
}

/// Peut-on poser un VU-metre sur ce noeud sans rien casser ?
///
/// **Non sur le micro d'un casque Bluetooth**, et c'est le seul cas. Mesurer un
/// micro, c'est ouvrir un stream de capture dessus ; sur un peripherique Bluetooth
/// cela reclame le transport SCO, donc bascule la carte de A2DP (stereo, 48 kHz)
/// vers HFP — `headset-head-unit`, **mono 16 kHz**. La qualite d'ECOUTE s'effondre
/// parce qu'on affichait un VU-metre.
///
/// Constate en direct : `bluez_input.<MAC>:capture_MONO -> virtmix.meter.<id>`, et
/// le sink du meme casque passe a `s16le 1ch 16000Hz`. `bluez5.autoswitch-profile
/// = false` cote WirePlumber ne protege pas de ca : la demande vient de nous.
///
/// Le noeud reste un strip a part entiere — l'utilisateur peut toujours choisir
/// d'utiliser ce micro, et alors la bascule en HFP est un choix assume. Ce qui
/// n'est pas acceptable, c'est de la declencher pour dessiner une barre.
///
/// Le nom est le seul discriminant disponible ici : le noeud expose par
/// WirePlumber (`bluez_input.<MAC>`, `Audio/Source`) ne porte NI `device.api` NI
/// `api.bluez5.profile` — ces proprietes ne sont que sur le noeud SCO interne
/// qu'il enrobe (`bluez_input_internal.*`, `Audio/Source/Internal`, jamais un
/// strip). Meme convention de nommage que `bluez_output.*` / `bluez_card.*`.
fn meterable(node_name: &str, is_source: bool) -> bool {
    !(is_source && node_name.starts_with("bluez_input"))
}

/// Le `node.name` du flux de mesure d'un nœud. Ecrit ici, lu par `links` : c'est
/// par ce nom que le VU se recable sur le canal choisi, et l'inventer deux fois
/// serait l'inventer differemment un jour.
pub(crate) fn meter_node_name(node_id: u32) -> String {
    format!("virtmix.meter.{node_id}")
}

/// Cree un stream de capture et calcule le peak. Pour un sink on capture son
/// monitor (`stream.capture.sink`) ; pour un micro (Audio/Source) on capture
/// directement le noeud.
fn spawn_meter(
    core: &pw::core::Core,
    node_id: u32,
    node_name: &str,
    is_source: bool,
    cell: Arc<AtomicU32>,
) -> Option<(pw::stream::Stream, pw::stream::StreamListener<Arc<AtomicU32>>)> {
    let mut props = pw::properties::properties! {
        "media.type" => "Audio",
        "media.category" => "Capture",
        "media.role" => "Music",
        "node.name" => meter_node_name(node_id),
        "node.description" => format!("VirtMix meter {node_name}"),
    };
    // Un sink n'a pas d'entree capturable directement : on lit son monitor.
    if !is_source {
        props.insert("stream.capture.sink", "true");
    }

    let stream = pw::stream::Stream::new(core, "virtmix-meter", props).ok()?;

    let listener = stream
        .add_local_listener_with_user_data(cell)
        .process(|stream, cell| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let datas = buffer.datas_mut();
            let Some(data) = datas.first_mut() else { return };
            let Some(bytes) = data.data() else { return };

            let mut peak = 0f32;
            let n = bytes.len() / 4;
            for i in 0..n {
                let o = i * 4;
                let s = f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
                let a = s.abs();
                if a > peak {
                    peak = a;
                }
            }
            cell.store(peak.min(1.0).to_bits(), Ordering::Relaxed);
        })
        .register()
        .ok()?;

    // Format demande : f32 (rate/canaux negocies par PipeWire).
    let mut audio_info = spa::param::audio::AudioInfoRaw::new();
    audio_info.set_format(spa::param::audio::AudioFormat::F32LE);
    let obj = spa::pod::Object {
        type_: spa::sys::SPA_TYPE_OBJECT_Format,
        id: spa::sys::SPA_PARAM_EnumFormat,
        properties: audio_info.into(),
    };
    let values: Vec<u8> = spa::pod::serialize::PodSerializer::serialize(
        Cursor::new(Vec::new()),
        &spa::pod::Value::Object(obj),
    )
    .ok()?
    .0
    .into_inner();
    let mut params = [spa::pod::Pod::from_bytes(&values)?];

    stream
        .connect(
            spa::utils::Direction::Input,
            Some(node_id),
            pw::stream::StreamFlags::AUTOCONNECT
                | pw::stream::StreamFlags::MAP_BUFFERS
                | pw::stream::StreamFlags::RT_PROCESS,
            &mut params,
        )
        .ok()?;

    Some((stream, listener))
}

#[cfg(test)]
#[path = "tests/engine.rs"]
mod tests;
