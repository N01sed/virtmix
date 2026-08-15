//! Branchement des callbacks des fenetres.
//!
//! Chaque callback fait la meme chose : appliquer l'action au graphe, puis
//! resynchroniser l'affichage. Le routage lui-meme est dans `routing`.

use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Model};

use super::App;
use crate::audio;
use crate::fx;
use crate::routing;

pub(super) fn wire(app: &Rc<App>) {
    let Some(ui) = app.ui.upgrade() else { return };
    let Some(gate_win) = app.gate_win.upgrade() else { return };
    let Some(tray) = app.tray.upgrade() else { return };

    // ---- Zone de notification ----

    // La croix ne quitte plus : elle range. `HideWindow` est deja le comportement
    // par defaut de Slint, mais on l'ecrit — c'est ici qu'on veut lire pourquoi
    // fermer la fenetre ne ferme pas l'appli, et c'est ici qu'on arrete les timers.
    ui.window().on_close_requested({
        let app = app.clone();
        move || {
            app.hide_to_tray();
            slint::CloseRequestResponse::HideWindow
        }
    });

    // Clic gauche sur l'icone, ou "Ouvrir VirtMix" dans son menu.
    tray.on_open({
        let app = app.clone();
        move || app.show_from_tray()
    });

    // Meme geste, demande par une SECONDE invocation de VirtMix : relancer l'appli
    // rangee la fait revenir au lieu d'en demarrer une autre.
    ui.on_show_requested({
        let app = app.clone();
        move || app.show_from_tray()
    });

    tray.on_save({
        let app = app.clone();
        move || app.save_profile()
    });

    // Case "Démarrer avec la session". On relit l'etat REEL apres coup : si le
    // fichier n'a pas pu etre ecrit, la case ne doit pas rester cochee pour rien.
    tray.on_toggle_autostart({
        let tray = app.tray.clone();
        move || {
            let Some(t) = tray.upgrade() else { return };
            crate::autostart::set(!t.get_autostart());
            t.set_autostart(crate::autostart::is_enabled());
        }
    });

    // La seule vraie sortie. La boucle d'evenements s'arrete, `main` rend la main.
    tray.on_quit(|| {
        let _ = slint::quit_event_loop();
    });

    // ---- Strips : volume, mute ----

    // ⟳ : les peripheriques sont relus tout seuls (`refresh_outputs_if_changed`) ;
    // ce bouton reste le rattrapage pour ce qui ne se voit pas dans le registry.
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

    // Envoyer un bus dans un micro virtuel (un bus n'a pas de canal a choisir).
    ui.on_route_to_mic({
        let app = app.clone();
        move |slot, node_name, on| {
            let dst = audio::mic(slot.max(0) as usize);
            routing::send_to_mic(&node_name, false, 0, &dst, on);
            app.sync();
        }
    });

    // Envoyer un vrai micro (canal choisi) dans un micro virtuel (Discord).
    ui.on_mic_send({
        let app = app.clone();
        move |slot, node_name, on| {
            let ch = app.chosen_channel(&node_name);
            let dst = audio::mic(slot.max(0) as usize);
            routing::send_to_mic(&node_name, true, ch, &dst, on);
            app.sync();
        }
    });

    // Un seul callback pour toutes les sorties : un emplacement libre donne une
    // destination vide, que `audio::set_link` ignore.
    ui.on_route_to_output({
        let app = app.clone();
        move |slot, node_name, is_source, on| {
            let ch = app.chosen_channel(&node_name);
            let dst = audio::output(slot.max(0) as usize);
            routing::send_to_output(&node_name, is_source, ch, &dst, on);
            app.sync();
        }
    });

    // Changer le canal d'un micro : memorise le choix et re-cable les liens actifs.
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
                );
                s.mic_channel = ch;
                strips.set_row_data(i, s);
                break;
            }
            app.sync();
        }
    });

    // ---- Bus Mapper (dernier groupe du volet ⚙) ----

    // Case de matrice : route l'appli (src = index pulse) vers le bus de la colonne.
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

    // ---- Noise gate (fenetre detachee) ----

    // Bouton "GATE" d'un micro : ouvre le popup, recontextualise a chaque clic.
    ui.on_open_gate({
        let app = app.clone();
        move |node_name, display_name| {
            let Some(w) = app.gate_win.upgrade() else { return };
            let p = app.gate_params_of(&node_name);
            let c = app.comp_params_of(&node_name);
            let created = fx::is_created(&node_name);
            w.set_node_name(node_name);
            w.set_display_name(display_name);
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
            // Les bornes des filtres de detection sont des fractions du taux
            // d'echantillonnage : elles changent avec lui.
            let (lf_min, lf_max, hf_min, hf_max) = fx::key_bounds(audio::effective_rate());
            w.set_lf_min(lf_min);
            w.set_lf_max(lf_max);
            w.set_hf_min(hf_min);
            w.set_hf_max(hf_max);
            w.set_gate_created(created);
            w.set_confirm_remove(false); // pas de confirmation heritee du micro precedent
            let _ = w.show();
        }
    });

    gate_win.on_close_requested_by_user({
        let gate_win = app.gate_win.clone();
        move || {
            if let Some(w) = gate_win.upgrade() {
                let _ = w.hide();
            }
        }
    });

    // Les deux effets partagent la meme chaine, donc le meme chemin d'application.
    gate_win.on_gate_changed({
        let app = app.clone();
        move || app.apply_gate()
    });

    gate_win.on_comp_changed({
        let app = app.clone();
        move || app.apply_gate()
    });

    gate_win.on_gate_remove({
        let app = app.clone();
        move || app.remove_gate()
    });

    // ---- Choix des sorties A1..An ----

    // L'entree 0 vaut "aucune", d'ou le decalage de 1. A1 se libere comme les
    // autres — `config::resolve` garantit qu'il restera de quoi s'entendre.
    ui.on_set_output({
        let app = app.clone();
        move |slot, i| {
            let dst = app.output_at(i, 1);
            app.change_output(slot.max(0) as usize, dst);
        }
    });

    // ---- Micros virtuels B1..Bn : un nom, pas un choix dans une liste ----
    // Rien n'empeche de renommer B1 depuis ⚙ ; l'appli, elle, ne le fait jamais
    // d'elle-meme (cf. `config.rs`).
    ui.on_set_mic({
        let app = app.clone();
        move |slot, name| {
            app.change_mic(slot.max(0) as usize, name.to_string());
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

    // La liste est recalculee au clic, pas reprise de l'affichage : un micro a pu
    // revenir depuis.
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

    // La verification interroge le depot distant : elle part sur un thread, et rend
    // sa reponse a la boucle d'evenements. La faire ici figerait la fenetre le temps
    // d'un aller-retour reseau.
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
                w.set_update_status("vérification impossible".into());
            }
        }
    });

    ui.on_apply_update({
        let ui = app.ui.clone();
        move || {
            let Some(w) = ui.upgrade() else { return };
            w.set_update_status(crate::update::apply().into());
            // La suite se passe dans le terminal : rien a proposer de plus ici tant
            // que l'utilisateur n'a pas relance VirtMix.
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

    // Le selecteur du bureau ecrit le chemin choisi dans le champ ; c'est ensuite
    // EXPORTER ou IMPORTER qui agit. Choisir un fichier ne doit rien declencher —
    // surtout pas un import, qui remplace tout le pupitre.
    ui.on_browse_profile({
        let ui = app.ui.clone();
        move |save| {
            let Some(w) = ui.upgrade() else { return };
            if let Some(p) = super::persist::pick_file(save, &w.get_profile_path()) {
                w.set_profile_path(p.into());
            }
        }
    });

    // Retirer un bus = arreter le processus qui le porte. Le timer voit le set de
    // noeuds changer et reconstruit, comme pour un peripherique debranche.
    ui.on_remove_bus(move |node_name| audio::remove_bus(&node_name));

    // Le loopback met un instant a apparaitre : reconstruire tout de suite le
    // laisserait de cote.
    ui.on_create_bus({
        let app = app.clone();
        move |name| {
            let Some(ui) = app.ui.upgrade() else { return };
            if !audio::create_bus(&name) {
                // Nom vide, ou bus deja present : le dire, plutot que de laisser
                // croire a une creation qui n'a pas eu lieu (ou d'en faire un
                // second, indiscernable du premier).
                // Court : la place a cote du titre de la carte est comptee, et un
                // nom de bus un peu long y serait tronque au milieu du message.
                ui.set_bus_status(if name.trim().is_empty() {
                    "donne un nom au bus".into()
                } else {
                    "ce nom existe déjà".into()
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

/// Valeur d'un combo du panneau moteur : "Auto" (ou toute valeur illisible) = 0,
/// c'est-a-dire "laisser PipeWire decider".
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
    /// liens pointeraient encore sur l'ancien peripherique. On releve donc qui
    /// envoie vers l'ancienne sortie AVANT de toucher a la config, on coupe, puis
    /// on refait vers la nouvelle. Une destination vide ("aucune") est normale :
    /// la coupure a lieu, le rebranchement ne fait rien.
    ///
    /// **La nouvelle sortie est exclue de ce deplacement**, et c'est vital. Elle
    /// peut tres bien alimenter l'ANCIENNE — c'est le cas d'un sous-mixage
    /// intermediaire, ou l'utilisateur a monte `bus -> sous-mixage -> carte` dans sa
    /// propre configuration PipeWire. Choisir ce sous-mixage comme A1 la faisait
    /// alors figurer parmi les tranches "a deplacer" : on la debranchait de la
    /// carte pour la rebrancher sur elle-meme. Plus rien n'atteignait le materiel,
    /// et WirePlumber, voyant le flux orphelin, le rattachait a la sortie par
    /// defaut — le sous-mixage lui-meme — ce qui recreait la boucle a chaque
    /// tentative de reparation.
    fn change_output(&self, slot: usize, dst: String) {
        let old = crate::config::output(slot);
        if old == dst {
            return;
        }

        let moved: Vec<(String, bool, i32)> = self
            .sends_towards(slot)
            .into_iter()
            .filter(|(node, _, _)| *node != dst)
            .collect();
        for (node, is_source, channel) in &moved {
            routing::send_to_output(node, *is_source, *channel, &old, false);
        }

        // Relire ce qui a ete RETENU : `set_output` refuse un peripherique deja
        // affecte ailleurs, et brancher sur la valeur demandee recreerait le doublon.
        let new_dst = crate::config::set_output(slot, &dst).outputs[slot].clone();

        for (node, is_source, channel) in &moved {
            routing::send_to_output(node, *is_source, *channel, &new_dst, true);
        }
        self.refresh_outputs();
        self.rebuild();
    }

    /// Les strips actuellement envoyes vers une sortie : (node.name, micro ?, canal).
    fn sends_towards(&self, slot: usize) -> Vec<(String, bool, i32)> {
        let links = audio::graph_links();
        let strips = &self.models.strips;
        (0..strips.row_count())
            .filter_map(|i| strips.row_data(i))
            .filter(|s| routing::active_sends(&s.node_name, s.is_source, &links).output(slot))
            .map(|s| {
                let channel = self.chosen_channel(&s.node_name);
                (s.node_name.to_string(), s.is_source, channel)
            })
            .collect()
    }

    /// Change le nom du micro virtuel `slot` et emmene ce qui y etait envoye —
    /// le pendant exact de `change_output`.
    ///
    /// `""` desactive l'emplacement (normal pour B2/B3). Sur B1, `config::resolve`
    /// redonnera `DEFAULT_MIC` au prochain demarrage : on ne force pas un
    /// redemarrage pour un champ texte.
    fn change_mic(&self, slot: usize, name: String) {
        let old = crate::config::mic(slot);
        let new_name = name.trim().to_string();
        if old == new_name {
            return;
        }

        let moved = self.sends_towards_mic(slot);
        for (node, is_source, channel) in &moved {
            routing::send_to_mic(node, *is_source, *channel, &old, false);
        }

        // Relire ce qui a ete retenu : `set_mic` refuse un nom deja pris.
        let cfg = crate::config::set_mic(slot, &new_name);
        let new_dst = cfg.mics[slot].clone();
        audio::vmic::ensure_all(&cfg.mics);

        for (node, is_source, channel) in &moved {
            routing::send_to_mic(node, *is_source, *channel, &new_dst, true);
        }
        self.refresh_mics();
        self.rebuild();
    }

    /// Les strips actuellement envoyes vers un micro virtuel : (node.name, micro ?, canal).
    fn sends_towards_mic(&self, slot: usize) -> Vec<(String, bool, i32)> {
        let links = audio::graph_links();
        let strips = &self.models.strips;
        (0..strips.row_count())
            .filter_map(|i| strips.row_data(i))
            .filter(|s| routing::active_sends(&s.node_name, s.is_source, &links).mic(slot))
            .map(|s| {
                let channel = self.chosen_channel(&s.node_name);
                (s.node_name.to_string(), s.is_source, channel)
            })
            .collect()
    }

    /// Applique les reglages du popup au micro courant — gate ET compresseur.
    ///
    /// Les deux vivent dans la MEME chaine : ils se reglent donc ensemble, et un
    /// seul chemin cree cette chaine. Elle l'est paresseusement, au premier reglage
    /// reellement active : la creer coupe brievement l'audio, autant ne pas le faire
    /// pour rien. Une fois la, les reglages s'appliquent en direct.
    fn apply_gate(self: &Rc<Self>) {
        let Some(w) = self.gate_win.upgrade() else { return };
        let node_name = w.get_node_name().to_string();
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

        // La chaine est-elle en place ET a jour ? Une chaine ecrite avant le
        // compresseur n'a pas ses ports : il faut la reecrire, donc repasser par la
        // creation, avec le redemarrage et le recablage que ca implique.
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

        // Premiere activation (ou mise a niveau) : noter les destinations AVANT de
        // toucher au filter-chain, puis les migrer une fois le service redemarre.
        // Elles partent de `fx.<micro>` si une chaine existait deja, du micro brut
        // sinon — le redemarrage detruit et recree le nœud dans les deux cas.
        let dests = if fx::is_created(&node_name) {
            fx::snapshot_fx_dests(&node_name)
        } else {
            fx::snapshot_dests(&node_name)
        };
        let channel = self.chosen_channel(&node_name);
        if !fx::create_and_restart(&node_name) {
            // Plugin LADSPA absent : rien n'a ete ecrit, rien n'a ete debranche.
            return;
        }

        let app = self.clone();
        let timer = slint::Timer::default();
        timer.start(slint::TimerMode::SingleShot, Duration::from_millis(900), {
            let node_name = node_name.clone();
            move || {
                fx::finish_setup(&node_name, channel, &dests);
                // Le nœud vient d'etre (re)cree : ses ports sont aux defauts du
                // plugin. Les deux effets doivent etre reecrits, pas seulement
                // celui qu'on vient de toucher.
                if let Some(p) = app.state.gate_params.borrow().get(&node_name).copied() {
                    fx::set_gate(&node_name, &p);
                }
                let c = app.state.comp_params.borrow().get(&node_name).copied();
                fx::set_comp(&node_name, &c.unwrap_or_default());
                app.rebuild();
                app.sync();
            }
        });
        // Le timer doit survivre a cette fonction, et etre range par micro : deux
        // gates actives coup sur coup ne doivent pas s'annuler.
        self.timers.gate.borrow_mut().insert(node_name, timer);
    }

    /// Supprime pour de bon le filter-chain du micro courant.
    ///
    /// Le miroir de `apply_gate` : relever ce que le filter-chain alimente avant de
    /// le faire disparaitre, puis rebrancher sur le micro brut. Sans cette reprise,
    /// supprimer un gate rendrait le micro muet partout.
    fn remove_gate(self: &Rc<Self>) {
        let Some(w) = self.gate_win.upgrade() else { return };
        let node_name = w.get_node_name().to_string();
        if node_name.is_empty() || !fx::is_created(&node_name) {
            return;
        }
        let dests = fx::snapshot_fx_dests(&node_name);
        let channel = self.chosen_channel(&node_name);
        fx::remove_and_restart(&node_name);
        // Le cache part avec le noeud : sinon le prochain popup afficherait les
        // reglages d'un gate qui n'existe plus.
        self.state.gate_params.borrow_mut().remove(&node_name);
        let _ = w.hide();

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
