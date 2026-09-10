//! Les commandes d'une tranche : volume, mute, envois, canal, chaine d'effets.

use std::rc::Rc;
use std::time::Duration;

use slint::Model;

use crate::app::App;
use crate::audio;
use crate::fx;
use crate::panmix;
use crate::profile;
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

    // Sur TOUTE tranche, y compris les sorties : cf. `audio::recorder`.
    ui.on_set_record({
        let app = app.clone();
        move |node_name, on| app.toggle_record(&node_name, on)
    });

    // ---- Strips : envois A1 / A2 / B1 / B2 ----

    // Un bus n'a pas de canal a choisir, ni de panoramique : il est deja stereo.
    ui.on_route_to_mic({
        let app = app.clone();
        move |slot, node_name, on| {
            let dst = app.slots().mic(slot.max(0) as usize);
            routing::send_to_mic(&node_name, false, 0, 0, &dst, on);
            app.sync();
        }
    });

    ui.on_mic_send({
        let app = app.clone();
        move |slot, node_name, on| {
            let ch = app.chosen_channel(&node_name);
            let pan = app.chosen_pan(&node_name);
            let dst = app.slots().mic(slot.max(0) as usize);
            routing::send_to_mic(&node_name, true, ch, pan, &dst, on);
            app.sync();
        }
    });

    // Un emplacement libre donne une destination vide, que `set_link` ignore.
    ui.on_route_to_output({
        let app = app.clone();
        move |slot, node_name, is_source, on| {
            let ch = app.chosen_channel(&node_name);
            let pan = app.chosen_pan(&node_name);
            let dst = app.slots().output(slot.max(0) as usize);
            routing::send_to_output(&node_name, is_source, ch, pan, &dst, on);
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
            let pan = app.chosen_pan(&node_name);
            let strips = &app.models.strips;
            for i in 0..strips.row_count() {
                let Some(mut s) = strips.row_data(i) else { continue };
                if s.node_name != node_name {
                    continue;
                }
                routing::change_mic_channel(
                    &node_name,
                    ch,
                    pan,
                    routing::ActiveSends {
                        outputs: s.routed_to_outputs.iter().collect(),
                        mics: s.routed_to_mics.iter().collect(),
                    },
                    &app.slots(),
                );
                // Ici et non dans `change_mic_channel` : celui-ci ne parle que de
                // cablage audio, et ne connait pas l'identifiant du nœud.
                audio::meter_channel(&node_name, s.id as u32, ch, s.mic_stereo);
                s.mic_channel = ch;
                strips.set_row_data(i, s);
                break;
            }
            app.sync();
        }
    });

    // Panoramique DUR : gauche/centre/droite sur les destinations stereo. Meme
    // schema que `on_set_mic_channel`, mais `change_pan` (pas `change_mic_channel`)
    // pour la raison documentee dessus — un micro gate n'a rien a refaire cote
    // capture, ce sont ses envois depuis `fx.<micro>` qui doivent l'etre. Bouton
    // masque cote UI tant que `mic-stereo` est actif : le panoramique n'a pas de
    // prise sur une vraie paire stereo.
    ui.on_set_mic_pan({
        let app = app.clone();
        move |node_name, pan| {
            app.state
                .mic_pans
                .borrow_mut()
                .insert(node_name.to_string(), pan);
            let ch = app.chosen_channel(&node_name);
            let strips = &app.models.strips;
            for i in 0..strips.row_count() {
                let Some(mut s) = strips.row_data(i) else { continue };
                if s.node_name != node_name {
                    continue;
                }
                routing::change_pan(
                    &node_name,
                    ch,
                    pan,
                    routing::ActiveSends {
                        outputs: s.routed_to_outputs.iter().collect(),
                        mics: s.routed_to_mics.iter().collect(),
                    },
                    &app.slots(),
                );
                s.mic_pan = pan;
                strips.set_row_data(i, s);
                break;
            }
            app.sync();
        }
    });

    // Bascule la matrice de positionnement stereo (bouton ST). Bouton
    // desactive cote UI tant que fx-active : la chaine gate/comp/eq est mono,
    // incompatible avec deux canaux captes ensemble.
    ui.on_set_mic_stereo({
        let app = app.clone();
        move |node_name, on| {
            if on {
                app.apply_stereo(&node_name);
            } else {
                app.remove_stereo(&node_name);
            }
        }
    });

    // Position continue d'un canal capte, -1 (gauche) a +1 (droite). Pas de
    // recablage : seuls les gains du `mixer` builtin changent, en place.
    ui.on_set_mic_pos({
        let app = app.clone();
        move |node_name, pos_l, pos_r| {
            app.state
                .mic_positions
                .borrow_mut()
                .insert(node_name.to_string(), (pos_l, pos_r));
            crate::panmix::set_positions(&node_name, pos_l, pos_r);
            let strips = &app.models.strips;
            for i in 0..strips.row_count() {
                let Some(mut s) = strips.row_data(i) else { continue };
                if s.node_name != node_name {
                    continue;
                }
                s.mic_pos_l = pos_l;
                s.mic_pos_r = pos_r;
                strips.set_row_data(i, s);
                break;
            }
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
            let e = app.eq_params_of(&node_name);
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
            let pad = fx::gains_to_pad(e.lo_db, e.mid_db, e.hi_db);
            w.set_eq_enabled(e.enabled);
            w.set_eq_tilt(pad.tilt);
            w.set_eq_presence(pad.presence);
            w.set_eq_tilt_boost(fx::TILT_BOOST_DB);
            w.set_eq_tilt_cut(fx::TILT_CUT_DB);
            w.set_eq_presence_boost(fx::PRESENCE_BOOST_DB);
            w.set_eq_presence_cut(fx::PRESENCE_CUT_DB);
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

    ui.on_eq_changed({
        let app = app.clone();
        move || app.apply_gate()
    });

    // Pad XY : `moved` coalesce a ~25 Hz (voir `App::eq_drag_last`), `released`
    // garantit la position finale meme si le dernier point tombait sous le seuil.
    ui.on_eq_pad_moved({
        let app = app.clone();
        move || app.apply_eq_live(false)
    });

    ui.on_eq_pad_released({
        let app = app.clone();
        move || app.apply_eq_live(true)
    });

    ui.on_gate_remove({
        let app = app.clone();
        move || app.remove_gate()
    });
}

impl App {
    /// Gate, compresseur ET eq : ils vivent dans la MEME chaine, se reglent
    /// ensemble, et un seul chemin la cree. Creation paresseuse, au premier reglage
    /// reellement active : la creer coupe brievement l'audio.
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
        let (lo_db, mid_db, hi_db) = fx::pad_to_gains(fx::EqPad {
            tilt: w.get_eq_tilt(),
            presence: w.get_eq_presence(),
        });
        let eq = fx::EqParams {
            enabled: w.get_eq_enabled(),
            lo_db,
            mid_db,
            hi_db,
        };
        self.state
            .gate_params
            .borrow_mut()
            .insert(node_name.clone(), gate);
        self.state
            .comp_params
            .borrow_mut()
            .insert(node_name.clone(), comp);
        self.state
            .eq_params
            .borrow_mut()
            .insert(node_name.clone(), eq);

        // En place ET a jour ? Une chaine anterieure au compresseur ou a l'eq n'a
        // pas tous ses ports : il faut repasser par la creation, redemarrage et
        // recablage compris.
        let a_jour = fx::is_created(&node_name) && !fx::needs_upgrade(&node_name);
        if a_jour {
            fx::set_gate(&node_name, &gate);
            fx::set_comp(&node_name, &comp);
            fx::set_eq(&node_name, &eq);
            self.sync();
            return;
        }
        if !gate.enabled && !comp.enabled && !eq.enabled {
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
        let pan = self.chosen_pan(&node_name);
        if !fx::create_and_restart(&node_name) {
            // Plugin absent : rien n'a ete ecrit, rien n'a ete debranche.
            return;
        }

        let app = self.clone();
        let timer = slint::Timer::default();
        timer.start(slint::TimerMode::SingleShot, Duration::from_millis(900), {
            let node_name = node_name.clone();
            move || {
                fx::finish_setup(&node_name, channel, pan, &dests);
                // Le nœud vient d'etre (re)cree, ses ports sont aux defauts du
                // plugin : les TROIS effets sont a reecrire.
                if let Some(p) = app.state.gate_params.borrow().get(&node_name).copied() {
                    fx::set_gate(&node_name, &p);
                }
                let c = app.state.comp_params.borrow().get(&node_name).copied();
                fx::set_comp(&node_name, &c.unwrap_or_default());
                let e = app.state.eq_params.borrow().get(&node_name).copied();
                fx::set_eq(&node_name, &e.unwrap_or_default());
                app.relink_other_chains(&node_name);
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
        let pan = self.chosen_pan(&node_name);
        fx::remove_and_restart(&node_name);
        // Sinon le prochain tiroir afficherait les reglages d'une chaine disparue.
        self.state.gate_params.borrow_mut().remove(&node_name);
        self.state.comp_params.borrow_mut().remove(&node_name);
        self.state.eq_params.borrow_mut().remove(&node_name);
        w.set_fx_open(false);

        let app = self.clone();
        let timer = slint::Timer::default();
        timer.start(slint::TimerMode::SingleShot, Duration::from_millis(900), {
            let node_name = node_name.clone();
            move || {
                fx::finish_removal(&node_name, channel, pan, &dests);
                app.relink_other_chains(&node_name);
                app.rebuild();
                app.sync();
            }
        });
        self.timers.gate.borrow_mut().insert(node_name, timer);
    }

    /// Demarre ou arrete l'enregistrement d'une tranche. `is_source`/`name` sont
    /// relus sur la rangee au lieu d'etre passes par l'ecran : la seule source de
    /// verite sur "quelle tranche" reste `node_name`, comme partout ailleurs dans
    /// ce fichier.
    fn toggle_record(self: &Rc<Self>, node_name: &str, on: bool) {
        let strips = &self.models.strips;
        let Some(s) = (0..strips.row_count())
            .filter_map(|i| strips.row_data(i))
            .find(|s| s.node_name == node_name)
        else {
            return;
        };

        if on {
            let Some((child, _path)) =
                audio::start_recording(node_name, s.is_source, &s.name)
            else {
                // `pw-record` introuvable, ou le dossier n'a pas pu etre cree :
                // l'ecran reste sur "arrete" plutot que de mentir.
                return;
            };
            self.state
                .recordings
                .borrow_mut()
                .insert(node_name.to_string(), (child, _path));
        } else if let Some((child, _)) = self.state.recordings.borrow_mut().remove(node_name) {
            audio::stop_recording(child);
        }

        self.mutate_row(s.id, |s| s.recording = on);
    }

    /// Sur la fermeture reelle de l'appli (menu du tray > Close VirtMix) : un
    /// `Child` non attendu devient orphelin, pas tue, et continuerait sinon
    /// d'ecrire indefiniment dans son fichier.
    pub(crate) fn stop_all_recordings(&self) {
        for (_, (child, _)) in self.state.recordings.borrow_mut().drain() {
            audio::stop_recording(child);
        }
    }

    /// Le pad XY en direct, pendant le drag. Coalesce a ~25 Hz (40 ms) : chaque
    /// appel spawn un `pw-cli`, la cadence brute de la souris saturerait/lagguerait
    /// (cf. eq-matriciel dans le coffre). `force` = `released()`, garantit la
    /// position finale meme si le dernier point tombait sous le seuil de 40 ms.
    fn apply_eq_live(self: &Rc<Self>, force: bool) {
        const MIN_INTERVAL: std::time::Duration = std::time::Duration::from_millis(40);
        let Some(w) = self.ui.upgrade() else { return };
        let node_name = w.get_fx_node().to_string();
        if node_name.is_empty() {
            return;
        }
        let now = std::time::Instant::now();
        if !force {
            if let Some(last) = self.state.eq_drag_last.get() {
                if now.duration_since(last) < MIN_INTERVAL {
                    return;
                }
            }
        }
        self.state.eq_drag_last.set(if force { None } else { Some(now) });

        let (lo_db, mid_db, hi_db) = fx::pad_to_gains(fx::EqPad {
            tilt: w.get_eq_tilt(),
            presence: w.get_eq_presence(),
        });
        let eq = fx::EqParams {
            enabled: w.get_eq_enabled(),
            lo_db,
            mid_db,
            hi_db,
        };
        self.state
            .eq_params
            .borrow_mut()
            .insert(node_name.clone(), eq);
        // Chaine pas encore creee (aucun effet jamais active) : rien a piloter en
        // direct, la valeur reste en cache pour la premiere activation.
        if fx::is_created(&node_name) {
            fx::set_eq(&node_name, &eq);
        }
    }

    /// Bouton ST : matrice de positionnement stereo, creation paresseuse comme
    /// le gate. `node_name` vient directement de la tranche, pas d'un tiroir —
    /// rien a lire depuis l'ecran, seulement la creation et la migration du
    /// cablage.
    fn apply_stereo(self: &Rc<Self>, node_name: &str) {
        if panmix::is_created(node_name) {
            return;
        }
        let dests = fx::snapshot_dests(node_name, &self.slots());
        let channel = self.chosen_channel(node_name);
        if !panmix::create_and_restart(node_name) {
            // Ne devrait jamais arriver : `copy`/`mixer` sont BUILTIN, toujours
            // la avec le module filter-chain. Ecrire/redemarrer a pu echouer.
            return;
        }

        let app = self.clone();
        let node_name = node_name.to_string();
        let timer = slint::Timer::default();
        timer.start(slint::TimerMode::SingleShot, Duration::from_millis(900), {
            let node_name = node_name.clone();
            move || {
                panmix::finish_setup(&node_name, channel, &dests);
                // Le nœud vient d'etre (re)cree : ses gains sont a l'unite
                // (1.0 partout), pas au comportement voulu. -1/+1 reproduit
                // l'ancien panoramique dur "gauche a gauche, droite a droite".
                panmix::set_positions(&node_name, -1.0, 1.0);
                app.state
                    .mic_positions
                    .borrow_mut()
                    .insert(node_name.clone(), (-1.0, 1.0));
                app.relink_other_chains(&node_name);
                app.rebuild();
                app.sync();
            }
        });
        self.timers.pan.borrow_mut().insert(node_name, timer);
    }

    /// Le miroir : relever ce que la matrice alimente avant de la faire
    /// disparaitre, puis rebrancher le micro brut en panoramique dur centre.
    fn remove_stereo(self: &Rc<Self>, node_name: &str) {
        if !panmix::is_created(node_name) {
            return;
        }
        let dests = fx::snapshot_dests(&panmix::pan_node(node_name), &self.slots());
        let channel = self.chosen_channel(node_name);
        panmix::remove_and_restart(node_name);
        self.state.mic_positions.borrow_mut().remove(node_name);

        let app = self.clone();
        let node_name = node_name.to_string();
        let timer = slint::Timer::default();
        timer.start(slint::TimerMode::SingleShot, Duration::from_millis(900), {
            let node_name = node_name.clone();
            move || {
                panmix::finish_removal(&node_name, channel, &dests);
                app.relink_other_chains(&node_name);
                app.rebuild();
                app.sync();
            }
        });
        self.timers.pan.borrow_mut().insert(node_name, timer);
    }

    /// Un redemarrage de `filter-chain.service` recharge TOUT le service — pas
    /// que la chaine qu'on vient de creer/supprimer. `fx.<mic>`/`pan.<mic>` des
    /// AUTRES chaines deja actives sont donc detruits et recrees avec eux :
    /// leur capture ET leurs destinations sont perdues (`node.autoconnect =
    /// false` des deux cotes), jusqu'a la prochaine application complete du
    /// profil. Sans ce rattrapage, activer une 2e chaine (gate OU matrice de
    /// positionnement, sur N'IMPORTE QUELLE tranche) rendait muettes celles
    /// deja en train de fonctionner — bug reel signale et confirme en direct
    /// le 02/09 (`capture.fx.<mic>` sans lien entrant, `fx.<mic>` sans lien
    /// sortant, apres un essai de positionnement stereo sur une autre tranche).
    ///
    /// Les destinations viennent du PROFIL, pas d'un instantane du graphe : le
    /// graphe ne les montre justement plus, c'est le symptome a corriger.
    fn relink_other_chains(self: &Rc<Self>, except: &str) {
        let slots = self.slots();
        for s in &profile::current().strips {
            if !s.is_source || s.node == except {
                continue;
            }
            let channel = self.chosen_channel(&s.node);
            if fx::is_created(&s.node) {
                fx::relink_mic_channel(&s.node, channel);
                let fxn = fx::fx_node(&s.node);
                relink_dests(s, &slots, |dst, pan| audio::route_fx_mono(&fxn, dst, pan, true));
            }
            if panmix::is_created(&s.node) {
                panmix::relink_channel(&s.node, channel);
                let pan_node = panmix::pan_node(&s.node);
                relink_dests(s, &slots, |dst, _| audio::set_link(&pan_node, dst, true));
            }
        }
    }
}

/// Rebranche vers toutes les destinations que le PROFIL declare actives pour
/// cette tranche — sorties puis micros, meme ordre que `apply_sends`. `link`
/// prend la destination et le panoramique enregistre ; sans objet pour la
/// matrice de positionnement (deja un vrai flux stereo), qui l'ignore.
fn relink_dests(s: &profile::Strip, slots: &crate::config::Config, link: impl Fn(&str, i32)) {
    for (i, dst) in slots.outputs.iter().enumerate() {
        if s.outputs.get(i).copied().unwrap_or(false) {
            link(dst, s.pan);
        }
    }
    for (i, dst) in slots.mics.iter().enumerate() {
        if s.mics.get(i).copied().unwrap_or(false) {
            link(dst, s.pan);
        }
    }
}
