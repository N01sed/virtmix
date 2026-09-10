//! RELEVER le pupitre depuis l'ecran, et l'enregistrer.
//!
//! Le releve se prend sur les modeles Slint et non sur le graphe : ce qui
//! s'affiche est deja le resultat d'une lecture du graphe.

use std::path::PathBuf;

use slint::Model;

use crate::app::App;
use crate::profile::{self, AppRoute, Bus, Engine, Snapshot};

impl App {

    /// L'etat du pupitre, tel que l'ecran le montre.
    pub(crate) fn capture(&self) -> Snapshot {
        Snapshot {
            engine: Engine {
                rate: self.selected_rate(),
                quantum: self.selected_quantum(),
            },
            buses: self.capture_buses(),
            strips: self.capture_strips(),
            apps: self.capture_apps(),
        }
    }

    fn capture_strips(&self) -> Vec<profile::Strip> {
        let gates = self.state.gate_params.borrow();
        let comps = self.state.comp_params.borrow();
        let eqs = self.state.eq_params.borrow();
        let strips = &self.models.strips;
        (0..strips.row_count())
            .filter_map(|i| strips.row_data(i))
            .map(|s| {
                let node = s.node_name.to_string();
                profile::Strip {
                    is_source: s.is_source,
                    volume: profile::round_volume(s.volume),
                    muted: s.muted,
                    channel: s.mic_channel,
                    pan: s.mic_pan,
                    stereo: s.mic_stereo,
                    pos_l: s.mic_pos_l,
                    pos_r: s.mic_pos_r,
                    outputs: s.routed_to_outputs.iter().collect(),
                    mics: s.routed_to_mics.iter().collect(),
                    // Le cache est rempli par `build_strip` pour tout micro dont la
                    // chaine existe : absent d'ici, absent de la machine.
                    gate: s.is_source.then(|| gates.get(&node).copied()).flatten(),
                    comp: s.is_source.then(|| comps.get(&node).copied()).flatten(),
                    eq: s.is_source.then(|| eqs.get(&node).copied()).flatten(),
                    node,
                }
            })
            .collect()
    }

    /// Ceux que l'appli PORTE, pas les sinks de la conf PipeWire de l'utilisateur :
    /// les recreer au demarrage en ferait des doublons.
    fn capture_buses(&self) -> Vec<Bus> {
        let strips = &self.models.strips;
        (0..strips.row_count())
            .filter_map(|i| strips.row_data(i))
            .filter(|s| s.is_bus && s.removable)
            .map(|s| Bus {
                node: s.node_name.to_string(),
                description: s.name.to_string(),
            })
            .collect()
    }

    fn capture_apps(&self) -> Vec<AppRoute> {
        let cols = self.state.col_nodes.borrow();
        let matrix = &self.models.matrix;
        (0..matrix.row_count())
            .filter_map(|i| matrix.row_data(i))
            .filter_map(|row| {
                let j = (0..row.cells.row_count())
                    .find(|&j| row.cells.row_data(j).is_some_and(|c| c.active))?;
                Some(AppRoute {
                    app: row.label.to_string(),
                    bus: cols.get(j)?.clone(),
                })
            })
            .collect()
    }

    /// 0 = Auto.
    fn selected_rate(&self) -> i32 {
        let Some(ui) = self.ui.upgrade() else { return 0 };
        crate::app::RATE_OPTS
            .get(ui.get_rate_index().max(0) as usize)
            .copied()
            .unwrap_or(0)
    }

    /// 0 = Auto.
    fn selected_quantum(&self) -> i32 {
        let Some(ui) = self.ui.upgrade() else { return 0 };
        crate::app::BUF_OPTS
            .get(ui.get_buffer_index().max(0) as usize)
            .copied()
            .unwrap_or(0)
    }

    // ---- enregistrer ----

    /// Le SEUL geste qui touche `~/.config/virtmix/config.json`. Quitter sans
    /// cliquer perd les modifications de la session, et c'est le comportement voulu.
    pub(crate) fn save_profile(&self) {
        // Avant la fin de l'application, l'ecran ne montre pas encore le pupitre :
        // enregistrer conserverait un demi-etat par-dessus la config qu'on remonte.
        if !self.state.applied.get() {
            return self.set_status("profile not applied yet — hold on a moment");
        }
        match profile::commit(&self.capture()) {
            Ok(()) => {
                self.set_status("config saved");
                self.refresh_dirty();
            }
            Err(e) => self.set_status(&e),
        }
    }

    /// Les tranches conservees pour un nœud absent, telles que ⚙ les propose au
    /// menage.
    ///
    /// La liste des presents vient du GRAPHE, pas de l'affichage : la rangee ne
    /// montre plus tout ce qui existe (cf. `shows_in_rack`), et la lire reviendrait
    /// a proposer d'oublier les reglages d'un peripherique pourtant branche.
    pub(crate) fn absent_strips(&self) -> Vec<String> {
        let presents: Vec<String> = self
            .engine
            .nodes(&self.slots())
            .iter()
            .map(|n| n.name.clone())
            .collect();
        profile::absent_strips(&presents)
    }

    /// La liste est RECALCULEE au clic : un peripherique a pu revenir entre-temps,
    /// et c'est justement celui qu'il ne faut pas jeter.
    pub(crate) fn purge_absent_strips(&self) {
        let absents = self.absent_strips();
        profile::forget_strips(&absents);
        self.refresh_orphans();
        self.refresh_dirty();
        self.set_status(&format!("{} setting(s) dropped — save to keep it", absents.len()));
    }

    /// Le temoin « modifications non enregistrees » — la seule chose qui dise a
    /// l'utilisateur qu'il lui reste un geste a faire.
    pub(crate) fn refresh_dirty(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        // Tant que le pupitre n'est pas remonte, l'ecart avec le fichier n'est pas
        // une modification de l'utilisateur : c'est l'application en cours.
        let modifie = self.state.applied.get() && profile::differs(&self.capture());
        ui.set_profile_dirty(modifie);
        // Range, le menu du tray est le seul endroit ou l'utilisateur peut encore
        // le voir, et le seul depuis lequel il peut enregistrer.
        if let Some(tray) = self.tray.upgrade() {
            tray.set_dirty(modifie);
        }
    }

    /// Ne vaut PAS enregistrement : la config de demarrage n'est pas touchee.
    pub(crate) fn export_profile(&self, path: &str) {
        let Some(dest) = self.chosen_path(path) else { return };
        match profile::export(&dest, &self.capture()) {
            Ok(()) => self.set_status(&format!("exported to {}", dest.display())),
            Err(e) => self.set_status(&e),
        }
    }

    /// `~` developpe. Vide = rien a faire, et on le dit.
    pub(crate) fn chosen_path(&self, path: &str) -> Option<PathBuf> {
        if path.trim().is_empty() {
            self.set_status("enter a file path");
            return None;
        }
        Some(profile::expand(path))
    }

    pub(crate) fn set_status(&self, message: &str) {
        if let Some(ui) = self.ui.upgrade() {
            ui.set_profile_status(message.into());
        }
    }
}
