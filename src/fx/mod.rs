//! La chaine d'effets d'un micro : un filter-chain PipeWire portant un
//! noise gate puis un compresseur LADSPA.

mod chain;
mod control;
mod graph;
mod params;
mod plugins;

pub use chain::{
    create_and_restart, create_conf, fx_node, is_created, needs_upgrade, orphan_gates,
    remove_and_restart, remove_gates, restart_service,
};
pub use control::{read_comp, read_gate, set_comp, set_gate, set_key_filters};
pub use graph::{
    finish_removal, finish_setup, relink_mic_channel, snapshot_dests, snapshot_fx_dests,
};
pub use params::{key_bounds, CompParams, GateParams, COMP_THRESHOLD_MIN};
pub use plugins::{plugin_path_of, COMP_PLUGIN_FILE, PLUGIN_FILE};
