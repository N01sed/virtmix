//! Tout ce qui parle a PipeWire.
//!
//! Deux moities : `engine`, le coeur natif (pipewire-rs) sur son thread dedie —
//! liste live des noeuds et niveaux des VU-metres, la partie *continue* — et les
//! autres modules, des actions ponctuelles deleguees aux outils de reference
//! (`wpctl`, `pw-link`, `pactl`, `pw-loopback`, `pw-metadata`), toutes passees par
//! `cmd`.
//!
//! Un module par outil : chacun a son format de sortie a analyser, et ces parsers
//! sont la seule partie testable (fixtures dans `tests/fixtures/`).
//!
//! Le module s'appelle `audio` et non `pipewire` : `crate::pipewire` entrerait en
//! ambiguite (E0659) avec la crate externe du meme nom.

mod cmd;

pub mod apps;
pub mod devices;
pub mod engine;
pub mod links;
pub mod loopback;
pub mod settings;
pub mod volume;
pub mod vmic;

pub use apps::{list_apps, move_app};
pub use devices::Device;
pub use engine::{PwEngine, PwNode};
pub use links::{
    graph_links, meter_channel, monitor_src, route_bus_to_mic, route_fx_mono, route_mic_to_mic,
    route_to_output,
    set_link, source_channel_count,
};
pub use loopback::{create_bus, create_bus_as, owned_buses, remove_bus};
pub use settings::{
    effective_quantum, effective_rate, forced_quantum, forced_rate, restart_engine, restart_full,
    set_quantum, set_rate,
};
pub use volume::{get_volume, set_mute, set_volume};

// Reutilises par `fx.rs`, qui cable lui-meme les ports du filter-chain.
pub(crate) use links::node_ports;
pub(crate) use loopback::slugify;

// Les noeuds cibles vivent dans `config` : ce sont des CHOIX lus a l'execution.
// `config::a1` n'est pas reexporte — la sortie principale ne garde un sens que
// pour `create_bus` et `is_bus`, qui passent par `config` directement.
pub use crate::config::{inputs, mic, mics, output, outputs};

/// Ce que la machine expose, releve d'un coup. Les quatre appels a `pactl` sont
/// faits ensemble : `config::resolve` les veut cohérents entre eux, et les repartir
/// dans le code appelant finissait par en oublier un.
pub fn hardware() -> crate::config::Hardware {
    crate::config::Hardware {
        outputs: devices::outputs(),
        default_output: devices::default_output(),
        inputs: devices::inputs(),
        default_input: devices::default_input(),
    }
}
