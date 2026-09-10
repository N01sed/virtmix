//! APPLIQUER le profil au graphe : faire exister, puis cabler.
//!
//! Deux temps, parce qu'on ne peut pas cabler sur des noeuds qui n'existent pas
//! encore — un bus met une seconde a apparaitre, un filter-chain demande un
//! redemarrage de service.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use crate::app::App;
use crate::audio;
use crate::config;
use crate::fx;
use crate::panmix;
use crate::profile::{self, AppRoute, Profile};
use crate::routing;

/// Cadence a laquelle on regarde si PipeWire a fini d'annoncer ses noeuds.
const SETTLE_MS: u64 = 500;

/// Au-dela, on cable avec ce qu'on a. ~6 s : large pour un bus comme pour un
/// redemarrage de `filter-chain.service`.
const SETTLE_TRIES: u32 = 12;

impl App {

    /// Phase 1 : faire EXISTER ce sur quoi on cablera ensuite.
    ///
    /// Rien n'est cree en double : un bus deja porte par un processus vivant, ou une
    /// conf deja sur disque, sont laisses tels quels.
    pub(crate) fn apply_profile(self: &Rc<Self>) {
        let p = profile::current();

        // Le moteur d'abord : le taux d'echantillonnage borne les filtres du gate
        // (cf. `fx::key_bounds`), et `pw-metadata` ne touche a aucun lien.
        //
        // `0` (= Auto) n'est PAS applique : ce serait forcer l'automatique par-dessus
        // un reglage pose ailleurs, alors que le profil ne demande rien.
        if p.engine.rate > 0 {
            audio::set_rate(p.engine.rate);
        }
        if p.engine.quantum > 0 {
            audio::set_quantum(p.engine.quantum);
        }

        let a1 = p.slots.a1();
        for b in &p.buses {
            if !audio::devices::node_exists(&b.node) {
                audio::create_bus_as(&b.node, &b.description, &a1);
            }
        }

        // Leur conf survit sur disque : en general rien a ecrire ici. C'est un
        // profil IMPORTE qui en demande, et le service n'est relance qu'une fois.
        let mut pose = false;
        for s in &p.strips {
            let voulu = s.gate.is_some_and(|g| g.enabled)
                || s.comp.is_some_and(|c| c.enabled)
                || s.eq.is_some_and(|e| e.enabled);
            // `create_conf` sait aussi METTRE A NIVEAU : une chaine anterieure au
            // compresseur n'a que le gate, il faut la reecrire.
            if voulu && (!fx::is_created(&s.node) || fx::needs_upgrade(&s.node)) {
                pose |= fx::create_conf(&s.node);
            }
            if s.stereo && !panmix::is_created(&s.node) {
                pose |= panmix::create_conf(&s.node);
            }
        }
        if pose {
            fx::restart_service();
        }

        self.wire_when_settled();
    }

    /// Attend que le registry ait fini d'annoncer les noeuds, puis cable.
    ///
    /// Un delai fixe ne suffit pas : le registry se remplit de facon asynchrone, et
    /// cabler trop tot laisse le releve periodique conserver ce demi-etat par-dessus
    /// le profil — autrement dit, un demarrage un peu lent EFFACAIT le routage qu'on
    /// etait en train de remonter.
    ///
    /// Liste non vide ET stable d'un tour a l'autre : le seul signal fiable que
    /// PipeWire a fini de parler.
    fn wire_when_settled(self: &Rc<Self>) {
        let app = self.clone();
        let precedent: RefCell<Vec<String>> = RefCell::new(Vec::new());
        let tours = Cell::new(0u32);

        self.timers.apply.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(SETTLE_MS),
            move || {
                let noeuds: Vec<String> = app
                    .engine
                    .nodes(&app.slots())
                    .iter()
                    .map(|n| n.name.clone())
                    .collect();
                let stable = !noeuds.is_empty() && *precedent.borrow() == noeuds;
                *precedent.borrow_mut() = noeuds.clone();
                tours.set(tours.get() + 1);

                if !stable && tours.get() < SETTLE_TRIES {
                    return;
                }
                app.timers.apply.stop();
                app.finish_apply(!noeuds.is_empty());
            },
        );
    }

    fn finish_apply(&self, registry_repondu: bool) {
        // Rien d'annonce : ne rien cabler, et surtout ne rien relever. Le profil
        // reste intact sur disque, ce qui vaut mieux que de le remplacer par l'etat
        // d'une machine qui ne repond pas.
        if !registry_repondu {
            self.set_status("PipeWire announced no node — profile not applied");
            return;
        }
        self.apply_wiring();
        // Le panneau moteur affiche encore ce que `pw-metadata` disait au demarrage :
        // sans relecture, le premier releve ecraserait la valeur du profil.
        self.refresh_settings();
        self.rebuild();
        // A partir d'ici seulement, l'ecran montre le pupitre : le temoin et
        // l'enregistrement ont un sens.
        self.state.applied.set(true);

        let p = profile::current();
        if !p.strips.is_empty() || !p.buses.is_empty() {
            self.set_status("profile applied");
        }
    }

    /// Phase 2 : volumes, canaux, gates, envois, applications.
    ///
    /// Rien de ce qui est deja juste n'est retouche : chaque geste coute un processus,
    /// et appliquer aveuglement 8 tranches x 8 destinations en couterait deux cents,
    /// soit une seconde de fenetre figee au demarrage. C'est aussi ce qui rend la
    /// fonction idempotente.
    fn apply_wiring(&self) {
        let p = profile::current();
        let slots = self.slots();
        let ids: HashMap<String, u32> = self
            .engine
            .nodes(&slots)
            .iter()
            .map(|n| (n.name.clone(), n.id))
            .collect();
        let links = audio::graph_links();

        for s in &p.strips {
            // Un noeud absent garde son reglage dans le fichier : il n'y a
            // simplement rien a lui appliquer aujourd'hui.
            let Some(&id) = ids.get(&s.node) else { continue };

            self.apply_levels(id, s);

            if s.is_source {
                self.state
                    .mic_channels
                    .borrow_mut()
                    .insert(s.node.clone(), s.channel);
                self.state.mic_pans.borrow_mut().insert(s.node.clone(), s.pan);
                self.apply_gate_of(s);
                self.apply_stereo_of(s);
            }

            // Un noeud sans emplacement (IN 1..3, A1..A5 ou micro) n'a pas de tranche
            // a l'ecran : lui reappliquer ses envois les rendrait actifs sans le
            // moindre bouton pour les couper. Meme regle que celle qui decide si la
            // tranche apparait dans la rangee (`shows_in_rack`).
            if super::super::models::shows_in_rack(
                &s.node,
                s.is_source,
                slots.is_bus(&s.node),
                &slots.outputs,
                &slots.mics,
                &slots.inputs,
            ) {
                self.apply_sends(s, &links, &slots);
            }
        }

        self.apply_app_routes(&p.apps);
    }

    /// Volume et mute d'une tranche, ecrits seulement s'ils different.
    fn apply_levels(&self, id: u32, s: &profile::Strip) {
        // `None` = Props pas encore livrees : on ecrit, plutot que de conclure
        // que la valeur est deja bonne.
        let (volume, muted) = self.engine.volume(id).unwrap_or((-1.0, !s.muted));
        if (volume - s.volume).abs() > 0.005 {
            audio::set_volume(id, s.volume);
        }
        if muted != s.muted {
            audio::set_mute(id, s.muted);
        }
    }

    /// Envois d'une tranche vers les sorties et les micros.
    ///
    /// Les envois ETEINTS comptent autant que les autres : un bus cree avec
    /// `target.object = A1` s'y rebranche tout seul, et sans coupure explicite
    /// un profil qui n'en veut pas ne serait pas respecte.
    fn apply_sends(
        &self,
        s: &profile::Strip,
        links: &HashSet<(String, String)>,
        slots: &config::Config,
    ) {
        let actuel = routing::active_sends(&s.node, s.is_source, links, slots);
        for (i, dst) in slots.outputs.iter().enumerate() {
            let on = s.outputs.get(i).copied().unwrap_or(false);
            if on != actuel.output(i) {
                routing::send_to_output(&s.node, s.is_source, s.channel, s.pan, dst, on);
            }
        }
        for (i, dst) in slots.mics.iter().enumerate() {
            let on = s.mics.get(i).copied().unwrap_or(false);
            if on != actuel.mic(i) {
                routing::send_to_mic(&s.node, s.is_source, s.channel, s.pan, dst, on);
            }
        }
    }

    /// Reglages des effets d'un micro, et RECABLAGE de sa capture.
    ///
    /// La conf declare `node.autoconnect = false` : au demarrage suivant, le service
    /// recree bien `fx.<micro>`, mais son entree n'est reliee a rien. Le micro passe
    /// alors pour « gate actif » tout en etant parfaitement muet.
    fn apply_gate_of(&self, s: &profile::Strip) {
        if s.gate.is_none() && s.comp.is_none() && s.eq.is_none() {
            return;
        }
        if let Some(g) = s.gate {
            self.state.gate_params.borrow_mut().insert(s.node.clone(), g);
        }
        if let Some(c) = s.comp {
            self.state.comp_params.borrow_mut().insert(s.node.clone(), c);
        }
        if let Some(e) = s.eq {
            self.state.eq_params.borrow_mut().insert(s.node.clone(), e);
        }
        if !fx::is_created(&s.node) {
            return;
        }
        if let Some(g) = s.gate {
            fx::set_gate(&s.node, &g);
        }
        // Toujours, meme sans reglage conserve : un profil anterieur au compresseur
        // (ou a l'EQ) n'en a pas, et le nœud tournerait avec les defauts du PLUGIN.
        // Un compresseur/EQ neutre garantit que l'ajouter ne change le son de
        // personne.
        fx::set_comp(&s.node, &s.comp.unwrap_or_default());
        fx::set_eq(&s.node, &s.eq.unwrap_or_default());
        fx::relink_mic_channel(&s.node, s.channel);
    }

    /// Le pendant de `apply_gate_of` pour la matrice de positionnement stereo
    /// (bouton ST) — meme raison de recabler la capture a chaque application.
    fn apply_stereo_of(&self, s: &profile::Strip) {
        if !s.stereo {
            return;
        }
        self.state
            .mic_positions
            .borrow_mut()
            .insert(s.node.clone(), (s.pos_l, s.pos_r));
        if !panmix::is_created(&s.node) {
            return;
        }
        panmix::relink_channel(&s.node, s.channel);
        panmix::set_positions(&s.node, s.pos_l, s.pos_r);
    }

    /// Seulement celles qui jouent : WirePlumber memorise deja le choix d'une
    /// application au lancement, le profil ne fait que le rattraper apres un import
    /// ou sur une machine neuve.
    fn apply_app_routes(&self, routes: &[AppRoute]) {
        if routes.is_empty() {
            return;
        }
        let apps = audio::list_apps();
        for r in routes {
            let Some(a) = apps.iter().find(|a| a.name == r.app) else { continue };
            if a.sink != r.bus {
                audio::move_app(a.index, &r.bus);
            }
        }
    }

    /// N'enregistre rien : un profil importe ne devient la config de demarrage que
    /// si on clique ensuite sur ENREGISTRER, d'ou le temoin qui s'allume aussitot.
    ///
    /// Les emplacements repassent par `config::resolve` : un profil venu d'une autre
    /// machine designe des peripheriques qui n'existent pas ici, et la regle du
    /// casque eteint s'applique — le nom est conserve, le bouton attend le materiel.
    pub(crate) fn import_profile(self: &Rc<Self>, path: &str) {
        let Some(src) = self.chosen_path(path) else { return };
        let p = match profile::import(&src) {
            Ok(p) => p,
            Err(e) => return self.set_status(&e),
        };
        self.adopt(p);
        self.set_status(&format!("importing {}…", src.display()));
    }

    fn adopt(self: &Rc<Self>, p: Profile) {
        // Le releve s'arrete pendant la bascule : entre l'adoption et la fin de
        // l'application, l'ecran montre l'ANCIEN pupitre.
        self.state.applied.set(false);
        profile::adopt(p);
        profile::resolve_slots(
            &audio::devices::hardware(config::DEFAULT_MIC),
            &profile::routed_sources(),
        );
        audio::vmic::ensure_all(&profile::slots().mics);

        self.refresh_outputs();
        self.refresh_mics();
        self.refresh_settings();
        self.apply_profile();
    }
}
