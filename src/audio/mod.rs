//! Tout ce qui parle a PipeWire.
//!
//! Deux moities : `engine`, le coeur natif sur son thread dedie — la partie
//! *continue* — et les autres modules, des actions ponctuelles deleguees aux outils
//! de reference, toutes passees par `cmd`. Un module par outil : chacun a son
//! format de sortie a analyser, et ces parsers sont la seule partie testable.
//!
//! Le module s'appelle `audio` et non `pipewire` : `crate::pipewire` entrerait en
//! ambiguite (E0659) avec la crate externe du meme nom.
//!
//! **Rien ici ne lit la configuration.** Ce qui depend d'un choix de l'utilisateur —
//! la sortie A1, le nom du micro virtuel — est passe en argument par l'appelant :
//! les dependances vont de l'infrastructure vers la regle, jamais l'inverse.

mod cmd;

pub mod apps;
pub mod devices;
pub mod engine;
pub mod links;
pub mod loopback;
pub mod recorder;
pub mod settings;
pub mod volume;
pub mod vmic;

pub use apps::{list_apps, move_app};
pub use engine::{PwEngine, PwNode};
pub use links::{
    graph_links, meter_channel, monitor_src, route_bus_to_mic, route_fx_mono, route_mic_to_mic,
    route_to_output,
    set_link, source_channel_count,
};
pub use loopback::{create_bus, create_bus_as, owned_buses, remove_bus};
pub use recorder::{start_recording, stop_recording};
pub use settings::{
    effective_quantum, effective_rate, forced_quantum, forced_rate, restart_engine, restart_full,
    set_quantum, set_rate,
};
pub use volume::{get_volume, set_mute, set_volume};

// Reutilises par `fx.rs` et `panmix.rs`, qui cablent eux-memes les ports de
// leur filter-chain et pilotent son noeud vivant par `pw-cli`.
pub(crate) use links::{find_node_id, node_ports, stereo_sources};
pub(crate) use loopback::slugify;
