//! Construire et rafraichir ce que les fenetres affichent.
//!
//! - `rebuild` — reconstruction STRUCTURELLE : le set de strips ou d'applications
//!   a change, tout est refait ;
//! - `sync` — rafraichissement LEGER : meme set, seuls les etats bougent. Ne touche
//!   que les lignes qui ont change, pour ne pas faire clignoter l'UI.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use slint::{Model, ModelRc, SharedString, VecModel};

use super::App;
use crate::audio;
use crate::config::Config;
use crate::routing;
use crate::{MatrixCell, MatrixRow, Strip};

fn bools(v: &[bool]) -> ModelRc<bool> {
    ModelRc::from(Rc::new(VecModel::from(v.to_vec())))
}

impl App {
    /// Reconstruction structurelle : les strips et la matrice applications x bus.
    pub(super) fn rebuild(&self) {
        self.refresh_outputs_if_changed();
        self.refresh_inputs_if_changed();
        let links = audio::graph_links();
        let slots = self.slots();
        let nodes = self.engine.nodes(&slots);
        // Une fois par reconstruction : remonter au processus qui porte chaque bus
        // n'est pas gratuit.
        let owned = audio::owned_buses();

        let (outputs, mics, inputs) = (&slots.outputs, &slots.mics, &slots.inputs);

        let mut strips: Vec<Strip> = nodes
            .iter()
            .filter(|n| shows_in_rack(&n.name, n.is_source, n.is_bus, outputs, mics, inputs))
            .map(|n| self.build_strip(n, &links, &owned, &slots))
            .collect();
        // L'ordre de la console est exactement celui des valeurs de `kind`. Tri
        // stable : dans une section, l'ordre alphabetique du moteur est conserve.
        strips.sort_by_key(|s| s.kind);
        // Ou s'arrete la section SOURCES : l'ecran en a besoin pour le bandeau et
        // l'ecart entre les deux zones.
        let sources = strips.iter().filter(|s| s.kind < KIND_BUS).count();
        if let Some(ui) = self.ui.upgrade() {
            ui.set_sources_count(sources as i32);
        }
        // Ici parce que c'est le seul endroit traverse par TOUS les chemins qui
        // posent un canal : demarrage, profil, apparition d'un peripherique. Sans
        // effet quand le lien est deja au bon endroit.
        for s in strips.iter().filter(|s| s.is_source) {
            audio::meter_channel(&s.node_name, s.id as u32, s.mic_channel, s.mic_stereo);
        }
        self.models.levels.set_vec(vec![0.0f32; strips.len()]);
        self.models.levels_r.set_vec(vec![0.0f32; strips.len()]);
        self.models.strips.set_vec(strips);

        // Colonnes = les bus.
        let buses: Vec<&audio::PwNode> = nodes.iter().filter(|n| n.is_bus).collect();
        let col_nodes: Vec<String> = buses.iter().map(|b| b.name.clone()).collect();
        let labels: Vec<SharedString> = buses.iter().map(|b| b.description.clone().into()).collect();
        *self.state.col_nodes.borrow_mut() = col_nodes.clone();
        self.models.cols.set_vec(labels);

        // Lignes = les applications qui jouent ; une case cochee, son bus.
        let rows: Vec<MatrixRow> = audio::list_apps()
            .iter()
            .map(|a| {
                let cells: Vec<MatrixCell> = col_nodes
                    .iter()
                    .map(|bus| MatrixCell {
                        active: &a.sink == bus,
                        enabled: true,
                    })
                    .collect();
                MatrixRow {
                    label: a.name.clone().into(),
                    src_node: a.index.to_string().into(), // index pulse
                    cells: ModelRc::from(Rc::new(VecModel::from(cells))),
                }
            })
            .collect();
        self.models.matrix.set_vec(rows);

        self.refresh_orphans();
    }

    fn build_strip(
        &self,
        n: &audio::PwNode,
        links: &HashSet<(String, String)>,
        owned: &HashMap<String, u32>,
        slots: &Config,
    ) -> Strip {
        let (outputs, mics) = (&slots.outputs, &slots.mics);
        // Le registry n'a pas forcement livre les Props d'un noeud tout neuf. Repli
        // sur wpctl, mais seulement ici : `rebuild` est rare.
        let (volume, muted) = self
            .engine
            .volume(n.id)
            .unwrap_or_else(|| audio::get_volume(n.id));
        let sends = routing::active_sends(&n.name, n.is_source, links, slots);
        // Un effet regle lors d'une session precedente : relire plutot que de le
        // montrer eteint. Le bouton s'allume des qu'UN des trois tourne.
        let fx_active = n.is_source
            && crate::fx::is_created(&n.name)
            && (self.gate_params_of(&n.name).enabled
                || self.comp_params_of(&n.name).enabled
                || self.eq_params_of(&n.name).enabled);
        // Canal memorise, borne au nombre disponible.
        let (mic_channels, mic_channel) = if n.is_source {
            let count = audio::source_channel_count(&n.name);
            let chosen = self.chosen_channel(&n.name).clamp(0, (count - 1).max(0));
            (count, chosen)
        } else {
            (0, 0)
        };
        let mic_pan = if n.is_source { self.chosen_pan(&n.name) } else { 0 };
        // Meme principe que `fx_active` pour le gate : la chaine survit sur
        // disque, sa presence fait foi — pas de cache pour le booleen lui-meme.
        let mic_stereo = n.is_source && crate::panmix::is_created(&n.name);
        let (mic_pos_l, mic_pos_r) = if mic_stereo {
            self.positions_of(&n.name)
        } else {
            (-1.0, 1.0)
        };
        Strip {
            id: n.id as i32,
            name: n.description.clone().into(),
            node_name: n.name.clone().into(),
            volume,
            muted,
            is_bus: n.is_bus,
            is_source: n.is_source,
            routed_to_mics: bools(&sends.mics),
            routed_to_outputs: bools(&sends.outputs),
            // La sortie principale a son propre strip : PipeWire refuse la boucle,
            // mais le bouton restait allume pour rien.
            output_self: outputs
                .iter()
                .position(|o| *o == n.name)
                .map_or(-1, |i| i as i32),
            // Meme regle : celui qui EST B ne se propose pas de s'y envoyer.
            mic_self: mics
                .iter()
                .position(|m| *m == n.name)
                .map_or(-1, |i| i as i32),
            kind: strip_kind(&n.name, n.is_source, n.is_bus, outputs, mics),
            // Tout ce qui est construit ici vient du registry : c'est la, par
            // definition.
            present: true,
            mic_channels,
            mic_channel,
            mic_pan,
            mic_stereo,
            mic_pos_l,
            mic_pos_r,
            fx_active,
            removable: owned.contains_key(&n.name),
            // Releve a chaque reconstruction plutot que suppose : une tranche
            // absente puis revenue ne doit pas paraitre enregistrer pour rien.
            recording: self.state.recordings.borrow().contains_key(&n.name),
        }
    }

    /// Etats des strips et cases de la matrice. Reflete aussi ce qui est fait hors
    /// de l'appli (wpctl, pavucontrol, touches media).
    pub(super) fn sync(&self) {
        // Le thread PipeWire peut mourir en cours de session : sans cette lecture,
        // l'ecran se figerait sans le dire.
        if let Some(ui) = self.ui.upgrade() {
            ui.set_engine_down(!self.engine.available());
        }
        let links = audio::graph_links();
        let slots = self.slots();
        let strips = &self.models.strips;
        for i in 0..strips.row_count() {
            let Some(mut s) = strips.row_data(i) else { continue };
            let sends = routing::active_sends(&s.node_name, s.is_source, &links, &slots);
            // Tant que le registry n'a rien livre, garder ce qui est affiche.
            let (volume, muted) = self
                .engine
                .volume(s.id as u32)
                .unwrap_or((s.volume, s.muted));
            // Les envois sont un modele Slint : comparer leur contenu coute moins
            // qu'un `set_row_data` inutile, qui redessine la tranche.
            let change = s.routed_to_mics.iter().ne(sends.mics.iter().copied())
                || s.routed_to_outputs.iter().ne(sends.outputs.iter().copied())
                || (volume - s.volume).abs() > 0.005
                || muted != s.muted;
            if change {
                s.routed_to_mics = bools(&sends.mics);
                s.routed_to_outputs = bools(&sends.outputs);
                s.volume = volume;
                s.muted = muted;
                strips.set_row_data(i, s);
            }
        }
        self.sync_matrix();
    }

    fn sync_matrix(&self) {
        let apps = audio::list_apps();
        let col_nodes = self.state.col_nodes.borrow();
        let matrix = &self.models.matrix;
        for i in 0..matrix.row_count() {
            let Some(row) = matrix.row_data(i) else { continue };
            let idx = row.src_node.to_string();
            let sink = apps
                .iter()
                .find(|a| a.index.to_string() == idx)
                .map(|a| a.sink.clone())
                .unwrap_or_default();
            let cells = row.cells.clone();
            for j in 0..cells.row_count().min(col_nodes.len()) {
                let Some(mut c) = cells.row_data(j) else { continue };
                let active = sink == col_nodes[j];
                if active != c.active {
                    c.active = active;
                    cells.set_row_data(j, c);
                }
            }
        }
    }

    /// Sans reconstruire le modele.
    pub(super) fn mutate_row(&self, id: i32, f: impl Fn(&mut Strip)) {
        let strips = &self.models.strips;
        for i in 0..strips.row_count() {
            if let Some(mut s) = strips.row_data(i) {
                if s.id == id {
                    f(&mut s);
                    strips.set_row_data(i, s);
                    return;
                }
            }
        }
    }

    /// Sert a detecter qu'un noeud apparait ou disparait.
    pub(super) fn shown_strip_ids(&self) -> Vec<u32> {
        let strips = &self.models.strips;
        (0..strips.row_count())
            .filter_map(|i| strips.row_data(i).map(|s| s.id as u32))
            .collect()
    }

    /// Les identifiants des nœuds que la rangee MONTRE.
    ///
    /// Le timer compare cette liste aux tranches affichees : les deux cotes doivent
    /// appliquer la MEME regle, sinon la comparaison echoue a chaque image et
    /// l'appli reconstruit 25 fois par seconde.
    pub(super) fn visible_node_ids(&self) -> Vec<u32> {
        let slots = self.slots();
        self.engine
            .nodes(&slots)
            .iter()
            .filter(|n| {
                shows_in_rack(
                    &n.name,
                    n.is_source,
                    n.is_bus,
                    &slots.outputs,
                    &slots.mics,
                    &slots.inputs,
                )
            })
            .map(|n| n.id)
            .collect()
    }

    /// Meme role, pour la matrice.
    pub(super) fn shown_app_indexes(&self) -> Vec<String> {
        let matrix = &self.models.matrix;
        (0..matrix.row_count())
            .filter_map(|i| matrix.row_data(i).map(|r| r.src_node.to_string()))
            .collect()
    }
}

/// Nature d'une tranche, telle que l'UI la colorie et l'ordonne.
///
/// L'ordre des tests compte : les categories se recouvrent — la sortie A1 est aussi
/// vue comme un bus, un micro virtuel est aussi une source. Du plus specifique au
/// plus general.
pub(super) fn strip_kind(
    name: &str,
    is_source: bool,
    is_bus: bool,
    outputs: &[String],
    mics: &[String],
) -> i32 {
    if mics.iter().any(|m| m == name) {
        KIND_VMIC
    } else if outputs.iter().any(|o| o == name) {
        KIND_OUTPUT
    } else if is_bus {
        KIND_BUS
    } else if is_source {
        KIND_HW_INPUT
    } else {
        // Un sink materiel qu'aucun emplacement ne reclame reste une sortie,
        // simplement sans lettre.
        KIND_OUTPUT
    }
}

/// Cette tranche a-t-elle sa place dans la rangee ?
///
/// **Un emplacement, une tranche** : ce que la machine expose n'y suffit pas, il
/// faut l'avoir choisi dans ⚙. Un sink materiel sans lettre ne joue jamais rien de
/// ce que la table produit, et une entree non declaree n'y entre pas — les afficher
/// laissait croire que le routage se decide dans la rangee.
///
/// Bus et micro virtuel ne sont pas concernes : l'appli les fabrique elle-meme.
///
/// La regle porte sur les nœuds VIVANTS : un emplacement dont le peripherique est
/// debranche n'a pas de tranche.
pub(super) fn shows_in_rack(
    name: &str,
    is_source: bool,
    is_bus: bool,
    outputs: &[String],
    mics: &[String],
    inputs: &[String],
) -> bool {
    match strip_kind(name, is_source, is_bus, outputs, mics) {
        KIND_OUTPUT => outputs.iter().any(|o| o == name),
        KIND_HW_INPUT => inputs.iter().any(|i| i == name),
        _ => true,
    }
}

pub(super) const KIND_HW_INPUT: i32 = 0;
pub(super) const KIND_BUS: i32 = 2;
pub(super) const KIND_OUTPUT: i32 = 3;
pub(super) const KIND_VMIC: i32 = 4;

#[cfg(test)]
#[path = "tests/models.rs"]
mod tests;
