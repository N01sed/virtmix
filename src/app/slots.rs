//! La plomberie des menus de ⚙ : sorties A1..A5, entrees IN 1..3, le micro
//! virtuel, et ce que le tiroir FX a besoin de relire (gate/comp, orphelins).
//!
//! Un seul theme les relie : traduire entre ce que la machine EXPOSE (les
//! peripheriques ALSA/PipeWire) et ce que le profil a CHOISI (un `node.name` par
//! emplacement, `""` = libre). `output_at`/`input_at` font le chemin inverse —
//! de l'index choisi dans un menu au nom de noeud a ecrire dans le profil.

use std::rc::Rc;

use slint::{ModelRc, SharedString, VecModel};

use super::App;
use crate::audio;
use crate::config::Device;
use crate::fx;
use crate::{MicSlot, OutputSlot};

impl App {
    /// Inconditionnel : demarrage, ⟳, et changement de sortie.
    pub(super) fn refresh_outputs(&self) {
        self.apply_outputs(audio::devices::outputs());
    }

    /// Les entrees que la machine propose, le micro virtuel exclu.
    fn hardware_inputs(&self) -> Vec<Device> {
        audio::devices::inputs(&self.slots().mic(0))
    }

    /// Uniquement si la liste a bouge, car appele a chaque reconstruction :
    /// reecrire les modeles des combos pour rien refermerait un menu ouvert sous le
    /// curseur.
    pub(super) fn refresh_outputs_if_changed(&self) {
        let devices = audio::devices::outputs();
        let changed = devices != *self.state.outputs.borrow();
        if changed {
            self.apply_outputs(devices);
        }
    }

    /// Tous ont "— none —" en tete, liberer un emplacement faisant partie du
    /// reglage : d'ou des index UI decales de 1. Une sortie configuree mais ABSENTE
    /// n'est dans aucun menu et se signale "hors ligne", plutot que de passer pour
    /// un reglage vide.
    fn apply_outputs(&self, devices: Vec<Device>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let cfg = self.slots();

        let mut labels = vec![SharedString::from("— none —")];
        labels.extend(devices.iter().map(|d| SharedString::from(&d.description)));

        let slots: Vec<OutputSlot> = cfg
            .outputs
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let found = devices.iter().position(|d| &d.name == name);
                OutputSlot {
                    label: format!("A{}", i + 1).into(),
                    // +1 pour l'entree "aucune", ou retombe un peripherique absent.
                    index: found.map_or(0, |j| j as i32 + 1),
                    configured: !name.is_empty(),
                    present: found.is_some(),
                }
            })
            .collect();

        ui.set_output_options(ModelRc::from(Rc::new(VecModel::from(labels))));
        ui.set_output_slots(ModelRc::from(Rc::new(VecModel::from(slots))));

        *self.state.outputs.borrow_mut() = devices;
    }

    /// Il n'y en a qu'UN et son nom n'est pas un reglage : rien ne vient du
    /// materiel ici, et rien n'est editable.
    pub(super) fn refresh_mics(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let cfg = self.slots();
        let slots: Vec<MicSlot> = cfg
            .mics
            .iter()
            .map(|name| MicSlot {
                // Une seule destination : le numero ne distinguerait rien.
                label: "B".into(),
                name: name.clone().into(),
                configured: !name.is_empty(),
            })
            .collect();
        ui.set_mic_slots(ModelRc::from(Rc::new(VecModel::from(slots))));
        ui.set_vmic_name(cfg.mics.first().cloned().unwrap_or_default().into());
    }

    pub(super) fn refresh_inputs(&self) {
        self.apply_inputs(self.hardware_inputs());
    }

    /// Meme garde-fou que `refresh_outputs_if_changed`.
    pub(super) fn refresh_inputs_if_changed(&self) {
        let devices = self.hardware_inputs();
        if devices != *self.state.inputs.borrow() {
            self.apply_inputs(devices);
        }
    }

    /// Meme convention que les sorties.
    fn apply_inputs(&self, devices: Vec<Device>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let cfg = self.slots();

        let mut labels = vec![SharedString::from("— none —")];
        labels.extend(devices.iter().map(|d| SharedString::from(&d.description)));

        let slots: Vec<OutputSlot> = cfg
            .inputs
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let found = devices.iter().position(|d| &d.name == name);
                OutputSlot {
                    label: format!("IN {}", i + 1).into(),
                    index: found.map_or(0, |j| j as i32 + 1),
                    configured: !name.is_empty(),
                    present: found.is_some(),
                }
            })
            .collect();

        ui.set_input_options(ModelRc::from(Rc::new(VecModel::from(labels))));
        ui.set_input_slots(ModelRc::from(Rc::new(VecModel::from(slots))));

        *self.state.inputs.borrow_mut() = devices;
    }

    /// Compte ce que ⚙ propose au menage. La liste des micros vient de `pactl` et
    /// non du registry natif, encore vide au premier `rebuild` : tous les gates
    /// passeraient pour orphelins.
    pub(super) fn refresh_orphans(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let n = fx::orphan_gates(&audio::devices::sources()).len();
        ui.set_orphan_gates(n as i32);
        // Meme idee cote profil. Tant que le pupitre n'est pas remonte, la liste
        // des nœuds presents est incomplete et TOUT passerait pour absent.
        let n = if self.state.applied.get() {
            self.absent_strips().len()
        } else {
            0
        };
        ui.set_absent_strips(n as i32);
    }

    /// Decale de l'entree "aucune".
    pub(super) fn output_at(&self, index: i32, offset: i32) -> String {
        let i = index - offset;
        if i < 0 {
            return String::new();
        }
        self.state
            .outputs
            .borrow()
            .get(i as usize)
            .map(|d| d.name.clone())
            .unwrap_or_default()
    }

    /// Meme decalage, cote entrees.
    pub(super) fn input_at(&self, index: i32, offset: i32) -> String {
        let i = index - offset;
        if i < 0 {
            return String::new();
        }
        self.state
            .inputs
            .borrow()
            .get(i as usize)
            .map(|d| d.name.clone())
            .unwrap_or_default()
    }

    /// Relus depuis le noeud si on ne les connait pas : le filter-chain survit a
    /// l'appli, et le tiroir afficherait sinon les defauts sur un gate actif.
    pub(super) fn gate_params_of(&self, node_name: &str) -> fx::GateParams {
        if let Some(p) = self.state.gate_params.borrow().get(node_name) {
            return *p;
        }
        // En cas d'echec on ne memorise rien : le noeud peut n'etre pas pret.
        let Some(p) = fx::read_gate(node_name) else {
            return fx::GateParams::default();
        };
        // Premiere rencontre : reecrire ses filtres de detection, sans quoi un gate
        // anterieur au correctif reste muet (cf. `fx::key_bounds`).
        fx::set_key_filters(node_name, &p);
        self.state
            .gate_params
            .borrow_mut()
            .insert(node_name.to_string(), p);
        p
    }

    /// Meme relecture que pour le gate, meme raison.
    pub(super) fn comp_params_of(&self, node_name: &str) -> fx::CompParams {
        if let Some(p) = self.state.comp_params.borrow().get(node_name) {
            return *p;
        }
        // `None` = pas de chaine, ou une chaine d'avant le compresseur : les
        // defauts sont ce qu'il faut proposer, et on ne memorise rien.
        let Some(p) = fx::read_comp(node_name) else {
            return fx::CompParams::default();
        };
        self.state
            .comp_params
            .borrow_mut()
            .insert(node_name.to_string(), p);
        p
    }

    /// Meme relecture que pour le gate et le compresseur, meme raison.
    pub(super) fn eq_params_of(&self, node_name: &str) -> fx::EqParams {
        if let Some(p) = self.state.eq_params.borrow().get(node_name) {
            return *p;
        }
        // `None` = pas de chaine, ou une chaine d'avant l'EQ : les defauts sont ce
        // qu'il faut proposer, et on ne memorise rien.
        let Some(p) = fx::read_eq(node_name) else {
            return fx::EqParams::default();
        };
        self.state
            .eq_params
            .borrow_mut()
            .insert(node_name.to_string(), p);
        p
    }

    /// Sans objet pour un bus.
    pub(super) fn chosen_channel(&self, node_name: &str) -> i32 {
        self.state
            .mic_channels
            .borrow()
            .get(node_name)
            .copied()
            .unwrap_or(0)
    }

    /// Sans objet pour un bus. Defaut 0 = centre.
    pub(super) fn chosen_pan(&self, node_name: &str) -> i32 {
        self.state.mic_pans.borrow().get(node_name).copied().unwrap_or(0)
    }

    /// Relues depuis le noeud si on ne les connait pas, meme raison que
    /// `gate_params_of` : la matrice survit a l'appli. Defaut (-1, 1) : le
    /// panoramique dur "gauche a gauche, droite a droite" qu'offrait l'ancien
    /// bouton ST, avant la position continue.
    pub(super) fn positions_of(&self, node_name: &str) -> (f32, f32) {
        if let Some(p) = self.state.mic_positions.borrow().get(node_name) {
            return *p;
        }
        let Some(p) = crate::panmix::read_positions(node_name) else {
            return (-1.0, 1.0);
        };
        self.state
            .mic_positions
            .borrow_mut()
            .insert(node_name.to_string(), p);
        p
    }
}
