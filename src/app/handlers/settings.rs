//! Le volet ⚙ : emplacements, moteur, bus, pupitre-fichier et mise a jour.

use std::rc::Rc;
use std::time::Duration;

use slint::Model;

use crate::app::App;
use crate::audio;
use crate::fx;
use crate::routing;
use crate::AppWindow;

pub(super) fn wire(app: &Rc<App>, ui: &AppWindow) {
    // ---- Choix des sorties A1..An ----

    // L'entree 0 vaut "aucune", d'ou le decalage. A1 se libere comme les autres :
    // `config::resolve` garantit qu'il restera de quoi s'entendre.
    ui.on_set_output({
        let app = app.clone();
        move |slot, i| {
            let dst = app.output_at(i, 1);
            app.change_output(slot.max(0) as usize, dst);
        }
    });

    // ---- Entrees materielles IN 1..3 ----
    ui.on_set_input({
        let app = app.clone();
        move |slot, index| {
            app.change_input(slot.max(0) as usize, index);
        }
    });

    // ---- Panneau moteur : echantillonnage, buffer, redemarrage ----

    ui.on_set_rate({
        let app = app.clone();
        move |v| {
            audio::set_rate(parse_opt(&v));
            app.refresh_settings();
        }
    });

    ui.on_set_quantum({
        let app = app.clone();
        move |v| {
            audio::set_quantum(parse_opt(&v));
            app.refresh_settings();
        }
    });

    // Recalculee au clic et non reprise de l'affichage : un micro a pu revenir.
    ui.on_purge_gates({
        let app = app.clone();
        move || {
            fx::remove_gates(&fx::orphan_gates(&audio::devices::sources()));
            app.rebuild();
        }
    });

    ui.on_restart_engine(audio::restart_engine);
    ui.on_restart_full(audio::restart_full);

    // ---- Configuration : le pupitre comme fichier ----

    ui.on_save_profile({
        let app = app.clone();
        move || app.save_profile()
    });

    // ---- Mise a jour de l'application ----

    // Reseau : sur un thread, avec retour par la boucle d'evenements. La faire ici
    // figerait la fenetre le temps d'un aller-retour.
    ui.on_check_update({
        let ui = app.ui.clone();
        move || {
            let Some(w) = ui.upgrade() else { return };
            w.set_update_checking(true);
            w.set_update_status("".into());
            let ui = ui.clone();
            let lance = std::thread::Builder::new()
                .name("maj".into())
                .spawn(move || {
                    let etat = crate::update::check();
                    let _ = ui.upgrade_in_event_loop(move |w| {
                        w.set_update_checking(false);
                        w.set_update_available(etat.available());
                        w.set_update_status(etat.message().into());
                    });
                });
            if lance.is_err() {
                w.set_update_checking(false);
                w.set_update_status("check failed".into());
            }
        }
    });

    ui.on_apply_update({
        let ui = app.ui.clone();
        move || {
            let Some(w) = ui.upgrade() else { return };
            w.set_update_status(crate::update::apply().into());
            // La suite se passe dans le terminal : plus rien a proposer ici tant
            // que VirtMix n'a pas ete relance.
            w.set_update_available(false);
        }
    });

    ui.on_purge_absent_strips({
        let app = app.clone();
        move || app.purge_absent_strips()
    });

    ui.on_export_profile({
        let app = app.clone();
        move |path| app.export_profile(&path)
    });

    ui.on_import_profile({
        let app = app.clone();
        move |path| app.import_profile(&path)
    });

    // Le selecteur ecrit le chemin dans le champ, c'est ensuite EXPORTER ou
    // IMPORTER qui agit : choisir un fichier ne doit rien declencher, surtout pas un
    // import, qui remplace tout le pupitre.
    ui.on_browse_profile({
        let ui = app.ui.clone();
        move |save| {
            let Some(w) = ui.upgrade() else { return };
            if let Some(p) = crate::app::persist::pick_file(save, &w.get_profile_path()) {
                w.set_profile_path(p.into());
            }
        }
    });

    // Retirer un bus = arreter le processus qui le porte. Le timer voit le set
    // changer et reconstruit, comme pour un peripherique debranche.
    ui.on_remove_bus(move |node_name| audio::remove_bus(&node_name));

    // Le loopback met un instant a apparaitre : reconstruire tout de suite le
    // laisserait de cote.
    ui.on_create_bus({
        let app = app.clone();
        move |name| {
            let Some(ui) = app.ui.upgrade() else { return };
            if !audio::create_bus(&name, &app.slots().a1()) {
                // Le dire, plutot que de laisser croire a une creation qui n'a pas
                // eu lieu. Court : la place a cote du titre est comptee.
                ui.set_bus_status(if name.trim().is_empty() {
                    "name the bus first".into()
                } else {
                    "that name is already taken".into()
                });
                return;
            }
            ui.set_bus_status("".into());
            let app = app.clone();
            app.clone().timers.new_bus.start(
                slint::TimerMode::SingleShot,
                Duration::from_millis(1200),
                move || app.rebuild(),
            );
        }
    });
}

/// "Auto", ou toute valeur illisible, vaut 0 : laisser PipeWire decider.
fn parse_opt(v: &str) -> i32 {
    if v == "Auto" {
        0
    } else {
        v.parse().unwrap_or(0)
    }
}

impl App {
    /// Change la sortie de l'emplacement `slot` et emmene ce qui y etait envoye.
    ///
    /// Sans ce deplacement, changer de casque eteindrait les envois un a un : les
    /// liens pointeraient encore sur l'ancien peripherique.
    ///
    /// **La nouvelle sortie est exclue du deplacement**, et c'est vital : elle peut
    /// alimenter l'ANCIENNE (un sous-mixage `bus -> sous-mixage -> carte` monte par
    /// l'utilisateur). La deplacer revenait a la debrancher de la carte pour la
    /// boucler sur elle-meme, et WirePlumber rattachait alors le flux orphelin a la
    /// sortie par defaut — le sous-mixage — recreant la boucle a chaque reparation.
    fn change_output(&self, slot: usize, dst: String) {
        let old = self.slots().output(slot);
        if old == dst {
            return;
        }

        let moved: Vec<(String, bool, i32, i32)> = self
            .sends_towards(slot)
            .into_iter()
            .filter(|(node, ..)| *node != dst)
            .collect();
        for (node, is_source, channel, pan) in &moved {
            routing::send_to_output(node, *is_source, *channel, *pan, &old, false);
        }

        // Ce qui a ete RETENU : `set_output` refuse un peripherique deja affecte
        // ailleurs, et brancher sur la valeur demandee recreerait le doublon.
        let new_dst = crate::profile::set_output(slot, &dst).output(slot);

        for (node, is_source, channel, pan) in &moved {
            routing::send_to_output(node, *is_source, *channel, *pan, &new_dst, true);
        }
        self.refresh_outputs();
        self.rebuild();
    }

    /// (node.name, micro ?, canal, panoramique) pour chaque strip envoye vers
    /// cette sortie. Le mode stereo (`pan.<micro>`) n'a rien a fournir ici :
    /// `routing::send_to_output` le detecte lui-meme via `resolve`.
    fn sends_towards(&self, slot: usize) -> Vec<(String, bool, i32, i32)> {
        let links = audio::graph_links();
        let slots = self.slots();
        let strips = &self.models.strips;
        (0..strips.row_count())
            .filter_map(|i| strips.row_data(i))
            .filter(|s| routing::active_sends(&s.node_name, s.is_source, &links, &slots).output(slot))
            .map(|s| {
                let channel = self.chosen_channel(&s.node_name);
                let pan = self.chosen_pan(&s.node_name);
                (s.node_name.to_string(), s.is_source, channel, pan)
            })
            .collect()
    }

    /// Change l'entree materielle de l'emplacement `slot`.
    ///
    /// Rien n'est emmene, contrairement a `change_output` : une entree est un point
    /// de depart, celle qu'on retire n'a rien a transmettre a celle qui la remplace.
    /// Ses envois sont en revanche COUPES — sans ca elle continuerait d'alimenter la
    /// table depuis nulle part, sans plus aucune tranche pour la couper.
    fn change_input(&self, slot: usize, index: i32) {
        let slots = self.slots();
        let old = slots.input(slot);
        let new_name = self.input_at(index, 1);
        if old == new_name {
            return;
        }

        if !old.is_empty() {
            let links = audio::graph_links();
            let sends = routing::active_sends(&old, true, &links, &slots);
            let channel = self.chosen_channel(&old);
            // Extinction : le panoramique n'a pas de prise sur un lien qu'on coupe.
            for (i, dst) in slots.outputs.iter().enumerate() {
                if sends.output(i) {
                    routing::send_to_output(&old, true, channel, 0, dst, false);
                }
            }
            for (i, dst) in slots.mics.iter().enumerate() {
                if sends.mic(i) {
                    routing::send_to_mic(&old, true, channel, 0, dst, false);
                }
            }
        }

        crate::profile::set_input(slot, &new_name);
        self.refresh_inputs();
        self.rebuild();
    }
}
