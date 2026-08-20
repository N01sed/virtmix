//! Les VU-metres : un flux de capture par nœud, et le peak calcule sur le
//! thread temps reel de PipeWire.

use std::io::Cursor;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use pipewire as pw;
use pw::spa;

/// Peut-on poser un VU-metre sur ce noeud sans rien casser ?
///
/// Non sur le micro d'un casque Bluetooth, seul cas. Mesurer, c'est ouvrir un flux
/// de capture ; en Bluetooth cela reclame le SCO, donc bascule la carte de A2DP
/// vers HFP — mono 16 kHz. La qualite d'ECOUTE s'effondre parce qu'on dessinait une
/// barre. Le noeud reste un strip : utiliser ce micro est un choix assume, le
/// declencher pour un VU-metre n'en est pas un.
///
/// Le nom est le seul discriminant ici : le noeud expose par WirePlumber ne porte
/// ni `device.api` ni `api.bluez5.profile`, qui ne sont que sur le nœud SCO interne
/// qu'il enrobe.
pub(super) fn meterable(node_name: &str, is_source: bool) -> bool {
    !(is_source && node_name.starts_with("bluez_input"))
}

/// Ecrit ici, lu par `links` : l'inventer deux fois serait l'inventer differemment
/// un jour.
pub(crate) fn meter_node_name(node_id: u32) -> String {
    format!("virtmix.meter.{node_id}")
}

/// Pour un sink on capture son monitor (`stream.capture.sink`), pour un micro le
/// noeud directement.
pub(super) fn spawn_meter(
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
#[path = "../tests/engine/meter.rs"]
mod tests;
