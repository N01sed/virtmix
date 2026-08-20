//! L'abonnement aux `Props` d'un nœud : volume et mute, sans interroger personne.

use std::sync::Arc;

use pipewire as pw;
use pw::spa;

use super::{is_plumbing, Shared};

/// S'abonne aux `Props` du noeud pour tenir `shared.volumes` a jour sans interroger
/// personne : PipeWire emet a chaque changement, d'ou qu'il vienne (nos faders,
/// wpctl, pavucontrol, les touches du clavier).
///
/// Le couple (proxy, listener) rendu doit rester en vie : le lacher desabonne.
pub(super) fn watch_volume(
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
        // Les proprietes COMPLETES, que le registre ne porte pas : la seule
        // occasion de voir `bluez5.loopback` (cf. `PwNode::plumbing`).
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

/// `None` si le pod ne porte pas de volume : un `Props` peut n'annoncer que ce qui
/// a change.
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

/// PipeWire stocke un gain lineaire, wpctl expose sa racine cubique (verifie sur
/// trois points, ecart <= 3e-17). On retient le canal le plus fort : l'appli
/// n'expose pas de balance.
fn wpctl_scale(channel_volumes: &[f32]) -> f32 {
    channel_volumes
        .iter()
        .copied()
        .fold(0.0f32, f32::max)
        .cbrt()
}
