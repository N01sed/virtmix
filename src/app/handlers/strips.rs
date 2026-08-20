//! Les commandes d'une tranche : volume, mute, envois, canal, chaine d'effets.

use std::rc::Rc;
use std::time::Duration;

use slint::Model;

use crate::app::App;
use crate::audio;
use crate::fx;
use crate::routing;
use crate::AppWindow;

pub(super) fn wire(app: &Rc<App>, ui: &AppWindow) {
    // ---- Strips : volume, mute ----

    // Les peripheriques sont relus tout seuls : ce bouton est le rattrapage pour ce
    // qui ne se voit pas dans le registry.
    ui.on_refresh({
        let app = app.clone();
        move || {
            app.refresh_outputs();
            app.rebuild();
        }
    });

    ui.on_volume_changed({
        let app = app.clone();
        move |id, v| {
            audio::set_volume(id as u32, v);
            app.mutate_row(id, |s| s.volume = v);
        }
    });

    ui.on_mute_toggled({
        let app = app.clone();
        move |id, m| {
            audio::set_mute(id as u32, m);
            app.mutate_row(id, |s| s.muted = m);
        }
    });

    // ---- Strips : envois A1 / A2 / B1 / B2 ----

    // Un bus n'a pas de canal a choisir.
    ui.on_route_to_mic({
        let app = app.clone();
        move |slot, node_name, on| {
            let dst = app.slots().mic(slot.max(0) as usize);
            routing::send_to_mic(&node_name, false, 0, &dst, on);
            app.sync();
        }
    });

    ui.on_mic_send({
        let app = app.clone();
        move |slot, node_name, on| {
            let ch = app.chosen_channel(&node_name);
            let dst = app.slots().mic(slot.max(0) as usize);
            routing::send_to_mic(&node_name, true, ch, &dst, on);
            app.sync();
        }
    });

    // Un emplacement libre donne une destination vide, que `set_link` ignore.
    ui.on_route_to_output({
        let app = app.clone();
        move |slot, node_name, is_source, on| {
            let ch = app.chosen_channel(&node_name);
            let dst = app.slots().output(slot.max(0) as usize);
            routing::send_to_output(&node_name, is_source, ch, &dst, on);
            app.sync();
        }
    });

    ui.on_set_mic_channel({
        let app = app.clone();
        move |node_name, ch| {
            app.state
                .mic_channels
                .borrow_mut()
                .insert(node_name.to_string(), ch);
            let strips = &app.models.strips;
            for i in 0..strips.row_count() {
                let Some(mut s) = strips.row_data(i) else { continue };
                if s.node_name != node_name {
                    continue;
                }
                routing::change_mic_channel(
                    &node_name,
                    ch,
                    routing::ActiveSends {
                        outputs: s.routed_to_outputs.iter().collect(),
                        mics: s.routed_to_mics.iter().collect(),
                    },
                    &app.slots(),
                );
                // Ici et non dans `change_mic_channel` : celui-ci ne parle que de
                // cablage audio, et ne connait pas l'identifiant du nœud.
                audio::meter_channel(&node_name, s.id as u32, ch);
                s.mic_channel = ch;
                strips.set_row_data(i, s);
                break;
            }
            app.sync();
        }
    });

    // ---- Bus Mapper (dernier groupe du volet ⚙) ----

    // `src` = index pulse de l'application.
    ui.on_matrix_toggle({
        let app = app.clone();
        move |src, col, _on| {
            let dst = app.state.col_nodes.borrow().get(col as usize).cloned();
            if let (Ok(idx), Some(dst)) = (src.parse::<u32>(), dst) {
                audio::move_app(idx, &dst);
                app.sync();
            }
        }
    });

    // ---- Chaine d'effets (tiroir de la fenetre) ----

    // Le tiroir est recontextualise a chaque clic.
    ui.on_open_gate({
        let app = app.clone();
        move |node_name, display_name| {
            let Some(w) = app.ui.upgrade() else { return };
            let p = app.gate_params_of(&node_name);
            let c = app.comp_params_of(&node_name);
            let created = fx::is_created(&node_name);
            w.set_fx_node(node_name);
            w.set_fx_display(display_name);
            w.set_gate_enabled(p.enabled);
            w.set_gate_threshold(p.threshold_db);
            w.set_gate_attack(p.attack_ms);
            w.set_gate_hold(p.hold_ms);
            w.set_gate_decay(p.decay_ms);
            w.set_gate_range(p.range_db);
            w.set_gate_lf(p.lf_hz);
            w.set_gate_hf(p.hf_hz);
            w.set_comp_threshold_min(fx::COMP_THRESHOLD_MIN);
            w.set_comp_enabled(c.enabled);
            w.set_comp_threshold(c.threshold_db);
            w.set_comp_ratio(c.ratio);
            w.set_comp_attack(c.attack_ms);
            w.set_comp_release(c.release_ms);
            w.set_comp_knee(c.knee_db);
            w.set_comp_makeup(c.makeup_db);
            // Les bornes des filtres de detection changent avec le taux.
            let (lf_min, lf_max, hf_min, hf_max) = fx::key_bounds(audio::effective_rate());
            w.set_lf_min(lf_min);
            w.set_lf_max(lf_max);
            w.set_hf_min(hf_min);
            w.set_hf_max(hf_max);
            w.set_gate_created(created);
            w.set_confirm_remove(false); // rien d'herite du micro precedent
        }
    });

    // Meme chaine, donc meme chemin d'application.
    ui.on_gate_changed({
        let app = app.clone();
        move || app.apply_gate()
    });

    ui.on_comp_changed({
        let app = app.clone();
        move || app.apply_gate()
    });

    ui.on_gate_remove({
        let app = app.clone();
        move || app.remove_gate()
    });
}

impl App {
    /// Gate ET compresseur : ils vivent dans la MEME chaine, se reglent ensemble, et
    /// un seul chemin la cree. Creation paresseuse, au premier reglage reellement
    /// active : la creer coupe brievement l'audio.
    fn apply_gate(self: &Rc<Self>) {
        let Some(w) = self.ui.upgrade() else { return };
        let node_name = w.get_fx_node().to_string();
        if node_name.is_empty() {
            return;
        }
        let gate = fx::GateParams {
            enabled: w.get_gate_enabled(),
            threshold_db: w.get_gate_threshold(),
            attack_ms: w.get_gate_attack(),
            hold_ms: w.get_gate_hold(),
            decay_ms: w.get_gate_decay(),
            range_db: w.get_gate_range(),
            lf_hz: w.get_gate_lf(),
            hf_hz: w.get_gate_hf(),
        };
        let comp = fx::CompParams {
            enabled: w.get_comp_enabled(),
            threshold_db: w.get_comp_threshold(),
            ratio: w.get_comp_ratio(),
            attack_ms: w.get_comp_attack(),
            release_ms: w.get_comp_release(),
            knee_db: w.get_comp_knee(),
            makeup_db: w.get_comp_makeup(),
        };
        self.state
            .gate_params
            .borrow_mut()
            .insert(node_name.clone(), gate);
        self.state
            .comp_params
            .borrow_mut()
            .insert(node_name.clone(), comp);

        // En place ET a jour ? Une chaine anterieure au compresseur n'a pas ses
        // ports : il faut repasser par la creation, redemarrage et recablage compris.
        let a_jour = fx::is_created(&node_name) && !fx::needs_upgrade(&node_name);
        if a_jour {
            fx::set_gate(&node_name, &gate);
            fx::set_comp(&node_name, &comp);
            self.sync();
            return;
        }
        if !gate.enabled && !comp.enabled {
            return;
        }

        // Noter les destinations AVANT de toucher au filter-chain, pour les migrer
        // une fois le service redemarre : il detruit et recree le nœud.
        let slots = self.slots();
        let dests = if fx::is_created(&node_name) {
            fx::snapshot_fx_dests(&node_name, &slots)
        } else {
            fx::snapshot_dests(&node_name, &slots)
        };
        let channel = self.chosen_channel(&node_name);
        if !fx::create_and_restart(&node_name) {
            // Plugin absent : rien n'a ete ecrit, rien n'a ete debranche.
            return;
        }

        let app = self.clone();
        let timer = slint::Timer::default();
        timer.start(slint::TimerMode::SingleShot, Duration::from_millis(900), {
            let node_name = node_name.clone();
            move || {
                fx::finish_setup(&node_name, channel, &dests);
                // Le nœud vient d'etre (re)cree, ses ports sont aux defauts du
                // plugin : les DEUX effets sont a reecrire.
                if let Some(p) = app.state.gate_params.borrow().get(&node_name).copied() {
                    fx::set_gate(&node_name, &p);
                }
                let c = app.state.comp_params.borrow().get(&node_name).copied();
                fx::set_comp(&node_name, &c.unwrap_or_default());
                app.rebuild();
                app.sync();
            }
        });
        // Range par micro : deux gates actives coup sur coup ne doivent pas
        // s'annuler.
        self.timers.gate.borrow_mut().insert(node_name, timer);
    }

    /// Le miroir de `apply_gate` : relever ce que la chaine alimente avant de la
    /// faire disparaitre, puis rebrancher sur le micro brut. Sans cette reprise,
    /// supprimer un gate rendrait le micro muet partout.
    fn remove_gate(self: &Rc<Self>) {
        let Some(w) = self.ui.upgrade() else { return };
        let node_name = w.get_fx_node().to_string();
        if node_name.is_empty() || !fx::is_created(&node_name) {
            return;
        }
        let dests = fx::snapshot_fx_dests(&node_name, &self.slots());
        let channel = self.chosen_channel(&node_name);
        fx::remove_and_restart(&node_name);
        // Sinon le prochain tiroir afficherait les reglages d'un gate disparu.
        self.state.gate_params.borrow_mut().remove(&node_name);
        w.set_fx_open(false);

        let app = self.clone();
        let timer = slint::Timer::default();
        timer.start(slint::TimerMode::SingleShot, Duration::from_millis(900), {
            let node_name = node_name.clone();
            move || {
                fx::finish_removal(&node_name, channel, &dests);
                app.rebuild();
                app.sync();
            }
        });
        self.timers.gate.borrow_mut().insert(node_name, timer);
    }
}
