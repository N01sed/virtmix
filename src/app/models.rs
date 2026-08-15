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
use crate::routing;
use crate::{MatrixCell, MatrixRow, Strip};

/// Une suite de booleens telle que Slint l'attend dans un champ de structure.
fn bools(v: &[bool]) -> ModelRc<bool> {
    ModelRc::from(Rc::new(VecModel::from(v.to_vec())))
}

impl App {
    /// Reconstruction structurelle : les strips (un par sink/micro) et la matrice
    /// applications x bus.
    pub(super) fn rebuild(&self) {
        // Ne touche aux menus de ⚙ que si la liste des peripheriques a change.
        self.refresh_outputs_if_changed();
        let links = audio::graph_links();
        let nodes = self.engine.nodes();
        // Releve une fois par reconstruction : remonter au processus qui porte
        // chaque bus n'est pas gratuit.
        let owned = audio::owned_buses();

        let strips: Vec<Strip> = nodes
            .iter()
            .map(|n| self.build_strip(n, &links, &owned))
            .collect();
        self.models.levels.set_vec(vec![0.0f32; strips.len()]);
        self.models.strips.set_vec(strips);

        // --- colonnes = les bus ---
        let buses: Vec<&audio::PwNode> = nodes.iter().filter(|n| n.is_bus).collect();
        let col_nodes: Vec<String> = buses.iter().map(|b| b.name.clone()).collect();
        let labels: Vec<SharedString> = buses.iter().map(|b| b.description.clone().into()).collect();
        *self.state.col_nodes.borrow_mut() = col_nodes.clone();
        self.models.cols.set_vec(labels);

        // --- lignes = les applications qui jouent, une case cochee = son bus ---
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
                    src_node: a.index.to_string().into(), // index pulse de l'appli
                    cells: ModelRc::from(Rc::new(VecModel::from(cells))),
                }
            })
            .collect();
        self.models.matrix.set_vec(rows);

        self.refresh_orphans();
    }

    /// Un strip, tel qu'il doit s'afficher pour l'etat actuel du graphe.
    fn build_strip(
        &self,
        n: &audio::PwNode,
        links: &HashSet<(String, String)>,
        owned: &HashMap<String, u32>,
    ) -> Strip {
        // Le registry n'a pas forcement livre les Props d'un noeud tout neuf :
        // repli sur wpctl, mais seulement ici (rebuild est rare).
        let (volume, muted) = self
            .engine
            .volume(n.id)
            .unwrap_or_else(|| audio::get_volume(n.id));
        let sends = routing::active_sends(&n.name, n.is_source, links);
        // Un effet regle lors d'une session precedente : relire ses valeurs plutot
        // que de le montrer eteint. Le bouton s'allume des qu'UN des deux tourne —
        // c'est la meme chaine, et le meme popup pour les regler.
        let fx_active = n.is_source
            && crate::fx::is_created(&n.name)
            && (self.gate_params_of(&n.name).enabled || self.comp_params_of(&n.name).enabled);
        // Micro : nb de canaux + canal choisi (memorise, borne au nb dispo).
        let (mic_channels, mic_channel) = if n.is_source {
            let count = audio::source_channel_count(&n.name);
            let chosen = self.chosen_channel(&n.name).clamp(0, (count - 1).max(0));
            (count, chosen)
        } else {
            (0, 0)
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
            // La sortie principale a son propre strip : ne pas lui proposer de
            // s'envoyer vers elle-meme. PipeWire refuse la boucle, mais le bouton
            // restait allume pour rien.
            output_self: audio::outputs()
                .iter()
                .position(|o| *o == n.name)
                .map_or(-1, |i| i as i32),
            mic_channels,
            mic_channel,
            fx_active,
            removable: owned.contains_key(&n.name),
        }
    }

    /// Rafraichissement leger : etats des strips et cases de la matrice. Reflete
    /// aussi ce qui est fait hors de l'appli (wpctl, pavucontrol, touches media).
    pub(super) fn sync(&self) {
        // Le thread PipeWire peut mourir en cours de session : sans cette lecture
        // (une atomique, 2 fois par seconde) l'ecran se figerait sans le dire.
        if let Some(ui) = self.ui.upgrade() {
            ui.set_engine_down(!self.engine.available());
        }
        let links = audio::graph_links();
        let strips = &self.models.strips;
        for i in 0..strips.row_count() {
            let Some(mut s) = strips.row_data(i) else { continue };
            let sends = routing::active_sends(&s.node_name, s.is_source, &links);
            // Tant que le registry n'a rien livre pour ce noeud, garder l'affiche.
            let (volume, muted) = self
                .engine
                .volume(s.id as u32)
                .unwrap_or((s.volume, s.muted));
            // Les envois sont un modele Slint : on compare le contenu. Quelques
            // elements a 2 Hz, sans commune mesure avec un `set_row_data` inutile,
            // qui redessine la tranche.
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

    /// Recoche les cases de la matrice sur le bus courant de chaque application.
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

    /// Applique une mutation ciblee a la ligne d'un id, sans reconstruire le modele.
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

    /// Les identifiants des strips affiches. Sert a detecter qu'un sink apparait
    /// ou disparait.
    pub(super) fn shown_strip_ids(&self) -> Vec<u32> {
        let strips = &self.models.strips;
        (0..strips.row_count())
            .filter_map(|i| strips.row_data(i).map(|s| s.id as u32))
            .collect()
    }

    /// Les index pulse des applications affichees. Meme role pour la matrice.
    pub(super) fn shown_app_indexes(&self) -> Vec<String> {
        let matrix = &self.models.matrix;
        (0..matrix.row_count())
            .filter_map(|i| matrix.row_data(i).map(|r| r.src_node.to_string()))
            .collect()
    }
}
