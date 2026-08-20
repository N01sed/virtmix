//! Le profil vivant : le RELEVER depuis ce qui est a l'ecran, et l'APPLIQUER au
//! graphe PipeWire.
//!
//! Les deux sens du meme pont. `crate::profile` tient le document ; ce module est
//! le seul endroit qui le confronte au materiel.
//!
//! **Rien ne s'ecrit tout seul.** Le fichier ne change que sur ENREGISTRER
//! (`save_profile`). Le releve, lui, tourne quand meme une fois par seconde — non
//! pour conserver, mais pour dire a l'ecran qu'il reste quelque chose a enregistrer
//! (`refresh_dirty`). C'est le seul filet qui remplace la sauvegarde automatique.
//!
//! **Le relevé se prend sur les modeles Slint, pas sur le graphe.** Ce qui
//! s'affiche est deja le resultat d'une lecture du graphe (`models::sync`, deux
//! fois par seconde) : le reprendre couterait une seconde salve de `pw-link` pour
//! le meme resultat. Ce qu'on voit est donc, litteralement, ce qui sera conserve.
//!
//! **L'application se fait en deux temps.** Un bus est un processus `pw-loopback`
//! qui met un instant a apparaitre, un filter-chain demande un redemarrage de
//! service : on ne peut pas cabler sur des noeuds qui n'existent pas encore. La
//! premiere phase fait exister, la seconde cable.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use slint::Model;

use super::App;
use crate::audio;
use crate::config;
use crate::fx;
use crate::profile::{self, AppRoute, Bus, Engine, Profile, Snapshot};
use crate::routing;

/// Cadence a laquelle on regarde si PipeWire a fini d'annoncer ses noeuds.
const SETTLE_MS: u64 = 500;

/// Au-dela, on cable avec ce qu'on a. ~6 s : large pour un bus (`pw-loopback` met
/// une seconde a apparaitre) comme pour un redemarrage de `filter-chain.service`.
const SETTLE_TRIES: u32 = 12;

/// Chemin propose pour l'export tant que l'utilisateur n'en a pas choisi un.
pub(super) fn default_export_path() -> String {
    "~/virtmix-profil.json".to_string()
}

impl App {
    // ---- appliquer ----

    /// Remonte le pupitre decrit par le profil. Phase 1 : faire EXISTER ce sur quoi
    /// on cablera ensuite.
    ///
    /// Rien n'est cree en double : un bus deja porte par un processus vivant, ou un
    /// filter-chain dont la conf est deja sur disque (le cas normal d'un simple
    /// redemarrage de l'appli), sont laisses tels quels.
    pub(super) fn apply_profile(self: &Rc<Self>) {
        let p = profile::current();

        // Le moteur d'abord : `pw-metadata` ne touche a aucun lien, et le taux
        // d'echantillonnage borne les filtres du gate (cf. `fx::key_bounds`).
        //
        // `0` (= Auto) n'est PAS applique : ce serait forcer l'automatique par-dessus
        // un reglage pose ailleurs, alors que le profil ne demande rien. Ces valeurs
        // ne survivent de toute facon pas a un redemarrage de PipeWire.
        if p.engine.rate > 0 {
            audio::set_rate(p.engine.rate);
        }
        if p.engine.quantum > 0 {
            audio::set_quantum(p.engine.quantum);
        }

        for b in &p.buses {
            if !audio::devices::node_exists(&b.node) {
                audio::create_bus_as(&b.node, &b.description);
            }
        }

        // Les gates : leur conf survit sur disque, il n'y a donc en general rien a
        // ecrire ici. C'est un profil IMPORTE qui en demande — et alors le service
        // n'est relance qu'une fois pour tous.
        let mut pose = false;
        for s in &p.strips {
            let voulu = s.gate.is_some_and(|g| g.enabled) || s.comp.is_some_and(|c| c.enabled);
            // `create_conf` sait aussi METTRE A NIVEAU : une chaine ecrite avant que
            // le compresseur n'existe n'a que le gate, et il faut la reecrire pour
            // que ses ports apparaissent.
            if voulu && (!fx::is_created(&s.node) || fx::needs_upgrade(&s.node)) {
                pose |= fx::create_conf(&s.node);
            }
        }
        if pose {
            fx::restart_service();
        }

        self.wire_when_settled();
    }

    /// Attend que le registry ait fini d'annoncer les noeuds, puis cable.
    ///
    /// **Un simple delai fixe ne suffit pas.** Le registry PipeWire se remplit de
    /// facon asynchrone, et un bus qu'on vient de creer met une seconde a
    /// apparaitre : cabler trop tot ne saute pas seulement quelques tranches, il
    /// laisse le releve periodique conserver ce demi-etat par-dessus le profil —
    /// autrement dit, un demarrage un peu lent EFFACAIT le routage qu'on etait en
    /// train de remonter. C'est le contraire meme d'une configuration dure.
    ///
    /// On attend donc que la liste des noeuds soit non vide ET stable d'un tour a
    /// l'autre, ce qui est le seul signal fiable que PipeWire a fini de parler.
    fn wire_when_settled(self: &Rc<Self>) {
        let app = self.clone();
        let precedent: RefCell<Vec<String>> = RefCell::new(Vec::new());
        let tours = Cell::new(0u32);

        self.timers.apply.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(SETTLE_MS),
            move || {
                let noeuds: Vec<String> =
                    app.engine.nodes().iter().map(|n| n.name.clone()).collect();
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

    /// Le cablage proprement dit, une fois les noeuds connus.
    fn finish_apply(&self, registry_repondu: bool) {
        // PipeWire n'a rien annonce du tout : ne rien cabler, et surtout ne rien
        // relever. Le profil reste intact sur disque, ce qui vaut infiniment mieux
        // que de le remplacer par l'etat d'une machine qui ne repond pas.
        if !registry_repondu {
            self.set_status("PipeWire announced no node — profile not applied");
            return;
        }
        self.apply_wiring();
        // Le panneau moteur affiche encore ce que `pw-metadata` disait au
        // demarrage : le relire ici, sans quoi le premier releve reconserverait
        // l'ancienne valeur par-dessus celle du profil.
        self.refresh_settings();
        self.rebuild();
        // A partir d'ici seulement, l'ecran montre le pupitre : le temoin de
        // modifications et l'enregistrement ont un sens (cf. `refresh_dirty`).
        self.state.applied.set(true);

        let p = profile::current();
        if !p.strips.is_empty() || !p.buses.is_empty() {
            self.set_status("profile applied");
        }
    }

    /// Phase 2 : volumes, canaux, gates, envois, applications. Idempotente — la
    /// rejouer ne fait que reecrire les memes valeurs.
    ///
    /// **Rien de ce qui est deja juste n'est retouche.** Chaque geste ici coute un
    /// processus (`wpctl`, `pw-link`), et appliquer aveuglement 8 tranches x 8
    /// destinations en couterait deux cents — une seconde de fenetre figee au
    /// demarrage. On releve donc l'etat du graphe une fois, et on ne fait que la
    /// difference. C'est aussi ce qui rend la fonction rejouable sans effet de bord.
    fn apply_wiring(&self) {
        let p = profile::current();
        let ids: HashMap<String, u32> = self
            .engine
            .nodes()
            .iter()
            .map(|n| (n.name.clone(), n.id))
            .collect();
        let (outputs, mics) = (audio::outputs(), audio::mics());
        let links = audio::graph_links();

        for s in &p.strips {
            // Un noeud absent garde son reglage dans le fichier (cf. `profile`) ;
            // il n'y a simplement rien a lui appliquer aujourd'hui.
            let Some(&id) = ids.get(&s.node) else { continue };

            // `None` = le registry n'a pas encore livre les Props de ce noeud : on
            // ecrit, plutot que de conclure que la valeur est deja bonne.
            let (volume, muted) = self.engine.volume(id).unwrap_or((-1.0, !s.muted));
            if (volume - s.volume).abs() > 0.005 {
                audio::set_volume(id, s.volume);
            }
            if muted != s.muted {
                audio::set_mute(id, s.muted);
            }

            if s.is_source {
                self.state
                    .mic_channels
                    .borrow_mut()
                    .insert(s.node.clone(), s.channel);
                self.apply_gate_of(s);
            }

            // Le routage. Les envois ETEINTS comptent autant que les autres : un
            // bus vient d'etre cree avec `target.object` = A1, et son loopback s'y
            // est rebranche tout seul. Sans coupure explicite, un profil qui dit
            // "this bus has no send to A1" ne serait pas respecte.
            let actuel = routing::active_sends(&s.node, s.is_source, &links);
            for (i, dst) in outputs.iter().enumerate() {
                let on = s.outputs.get(i).copied().unwrap_or(false);
                if on != actuel.output(i) {
                    routing::send_to_output(&s.node, s.is_source, s.channel, dst, on);
                }
            }
            for (i, dst) in mics.iter().enumerate() {
                let on = s.mics.get(i).copied().unwrap_or(false);
                if on != actuel.mic(i) {
                    routing::send_to_mic(&s.node, s.is_source, s.channel, dst, on);
                }
            }
        }

        self.apply_app_routes(&p.apps);
    }

    /// Reglages du gate d'un micro, et — le point qui manquait — RECABLAGE de sa
    /// capture.
    ///
    /// La conf d'un filter-chain declare `node.autoconnect = false` : au demarrage
    /// suivant, `filter-chain.service` recree bien `fx.<micro>`, mais son entree
    /// n'est reliee a rien. Le micro passait donc pour "gate actif" tout en etant
    /// parfaitement muet, jusqu'a ce que l'utilisateur touche a un bouton. C'est
    /// exactement ce que la config dure doit supprimer.
    fn apply_gate_of(&self, s: &profile::Strip) {
        if s.gate.is_none() && s.comp.is_none() {
            return;
        }
        if let Some(g) = s.gate {
            self.state.gate_params.borrow_mut().insert(s.node.clone(), g);
        }
        if let Some(c) = s.comp {
            self.state.comp_params.borrow_mut().insert(s.node.clone(), c);
        }
        if !fx::is_created(&s.node) {
            return;
        }
        if let Some(g) = s.gate {
            fx::set_gate(&s.node, &g);
        }
        // Toujours, meme sans reglage conserve : un profil d'avant le compresseur
        // n'en a pas, et le nœud tournerait alors avec les defauts du PLUGIN. Ecrire
        // un compresseur neutre (ratio 1:1) garantit qu'ajouter cet effet a la
        // chaine ne change pas le son de qui ne l'a pas demande.
        fx::set_comp(&s.node, &s.comp.unwrap_or_default());
        fx::relink_mic_channel(&s.node, s.channel);
    }

    /// Renvoie chaque application connue sur son bus, si elle joue en ce moment.
    /// Les autres seront prises telles quelles : WirePlumber memorise deja le choix
    /// d'une application au lancement, le profil ne fait que le rattraper apres un
    /// import ou sur une machine neuve.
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

    // ---- relever ----

    /// L'etat courant du pupitre, tel que l'ecran le montre.
    pub(super) fn capture(&self) -> Snapshot {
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

    /// Les tranches, une par noeud affiche.
    fn capture_strips(&self) -> Vec<profile::Strip> {
        let gates = self.state.gate_params.borrow();
        let comps = self.state.comp_params.borrow();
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
                    outputs: s.routed_to_outputs.iter().collect(),
                    mics: s.routed_to_mics.iter().collect(),
                    // Le cache des reglages est rempli par `build_strip` pour tout
                    // micro dont le filter-chain existe : un micro qui n'y figure
                    // pas n'a pas de chaine d'effets.
                    gate: s.is_source.then(|| gates.get(&node).copied()).flatten(),
                    comp: s.is_source.then(|| comps.get(&node).copied()).flatten(),
                    node,
                }
            })
            .collect()
    }

    /// Les bus a recreer : ceux que l'appli PORTE (`removable`), pas les sinks
    /// declares dans la conf PipeWire de l'utilisateur — les recreer au demarrage
    /// en ferait des doublons.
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

    /// Les applications et leur bus, relus dans la matrice du Bus Mapper.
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

    /// L'echantillonnage choisi dans le panneau moteur (0 = Auto).
    fn selected_rate(&self) -> i32 {
        let Some(ui) = self.ui.upgrade() else { return 0 };
        super::RATE_OPTS
            .get(ui.get_rate_index().max(0) as usize)
            .copied()
            .unwrap_or(0)
    }

    /// La taille de buffer choisie dans le panneau moteur (0 = Auto).
    fn selected_quantum(&self) -> i32 {
        let Some(ui) = self.ui.upgrade() else { return 0 };
        super::BUF_OPTS
            .get(ui.get_buffer_index().max(0) as usize)
            .copied()
            .unwrap_or(0)
    }

    // ---- enregistrer ----

    /// ENREGISTRER : ecrit le pupitre courant dans la config de demarrage.
    ///
    /// Le SEUL geste qui touche `~/.config/virtmix/config.json`. Rien ne se
    /// conserve tout seul : quitter sans cliquer perd les modifications de la
    /// session, et c'est le comportement demande.
    pub(super) fn save_profile(&self) {
        // Avant la fin de l'application du profil, l'ecran ne montre pas encore le
        // pupitre : enregistrer maintenant conserverait un demi-etat par-dessus la
        // config qu'on est en train de remonter.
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
    /// La liste des nœuds presents vient du GRAPHE, pas de l'affichage. La rangee
    /// ne montre plus tout ce qui existe — un sink materiel sans emplacement n'y a
    /// pas sa place (cf. `shows_in_rack`) — et le lire a travers elle reviendrait a
    /// proposer d'oublier les reglages d'un peripherique pourtant branche.
    pub(super) fn absent_strips(&self) -> Vec<String> {
        let presents: Vec<String> = self
            .engine
            .nodes()
            .iter()
            .map(|n| n.name.clone())
            .collect();
        profile::absent_strips(&presents)
    }

    /// Oublie ces tranches. La liste est RECALCULEE au clic et non reprise de
    /// l'affichage : un peripherique a pu revenir entre-temps, et c'est justement
    /// celui qu'il ne faut pas jeter.
    pub(super) fn purge_absent_strips(&self) {
        let absents = self.absent_strips();
        profile::forget_strips(&absents);
        self.refresh_orphans();
        self.refresh_dirty();
        self.set_status(&format!("{} setting(s) dropped — save to keep it", absents.len()));
    }

    /// Met a jour le temoin « modifications non enregistrees ».
    ///
    /// Puisque plus rien ne s'ecrit tout seul, c'est la seule chose qui dise a
    /// l'utilisateur qu'il lui reste un geste a faire. La question posee est
    /// exactement « le fichier changerait-il ? » (cf. `profile::differs`).
    pub(super) fn refresh_dirty(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        // Tant que le pupitre n'est pas remonte, l'ecart avec le fichier n'est pas
        // une modification de l'utilisateur : c'est l'application en cours.
        let modifie = self.state.applied.get() && profile::differs(&self.capture());
        ui.set_profile_dirty(modifie);
        // Le meme etat dans le menu du tray : range, c'est le seul endroit ou
        // l'utilisateur peut encore le voir — et le seul depuis lequel il peut
        // enregistrer avant de fermer.
        if let Some(tray) = self.tray.upgrade() {
            tray.set_dirty(modifie);
        }
    }

    // ---- exporter / importer ----

    /// Ecrit le pupitre courant dans un fichier a part, a donner ou a garder.
    /// Ne vaut PAS enregistrement : la config de demarrage n'est pas touchee.
    pub(super) fn export_profile(&self, path: &str) {
        let Some(dest) = self.chosen_path(path) else { return };
        match profile::export(&dest, &self.capture()) {
            Ok(()) => self.set_status(&format!("exported to {}", dest.display())),
            Err(e) => self.set_status(&e),
        }
    }

    /// Remplace le pupitre par celui d'un fichier, et l'applique. **N'enregistre
    /// rien** : un profil importe ne devient la config de demarrage que si on
    /// clique ensuite sur ENREGISTRER — d'ou le temoin qui s'allume aussitot.
    ///
    /// Les emplacements sont d'abord repasses par `config::resolve` : un profil
    /// venu d'une autre machine designe des peripheriques qui n'existent pas ici,
    /// et c'est la meme regle que pour un casque Bluetooth eteint qui s'applique —
    /// le nom est conserve, le bouton attend le materiel.
    pub(super) fn import_profile(self: &Rc<Self>, path: &str) {
        let Some(src) = self.chosen_path(path) else { return };
        let p = match profile::import(&src) {
            Ok(p) => p,
            Err(e) => return self.set_status(&e),
        };
        self.adopt(p);
        self.set_status(&format!("importing {}…", src.display()));
    }

    /// Prend un profil et remonte tout ce qui en decoule.
    fn adopt(self: &Rc<Self>, p: Profile) {
        // Le releve s'arrete pendant la bascule : entre l'adoption et la fin de
        // l'application, l'ecran montre l'ANCIEN pupitre.
        self.state.applied.set(false);
        profile::adopt(p);
        config::init(&audio::hardware(), &profile::routed_sources());
        audio::vmic::ensure_all(&config::mics());

        self.refresh_outputs();
        self.refresh_mics();
        self.refresh_settings();
        self.apply_profile();
    }

    /// Le chemin saisi, `~` developpe. Vide = rien a faire, et on le dit.
    fn chosen_path(&self, path: &str) -> Option<PathBuf> {
        if path.trim().is_empty() {
            self.set_status("enter a file path");
            return None;
        }
        Some(profile::expand(path))
    }

    /// Le message d'etat de la carte CONFIGURATION.
    pub(super) fn set_status(&self, message: &str) {
        if let Some(ui) = self.ui.upgrade() {
            ui.set_profile_status(message.into());
        }
    }
}

/// Un selecteur de fichier graphique, s'il y en a un sur cette machine.
///
/// Ni Slint ni le projet n'en fournissent, et en ajouter un ferait entrer une
/// dependance GUI entiere pour deux boutons. On emprunte donc celui du bureau,
/// comme le reste de l'appli emprunte `pactl` et `pw-link` — et quand il n'y en a
/// pas, le champ de chemin reste, lui, toujours utilisable.
pub(super) fn file_picker() -> Option<&'static str> {
    ["zenity", "kdialog"]
        .into_iter()
        .find(|p| crate::preflight::in_path(p))
}

/// Ouvre le selecteur et renvoie le chemin choisi. `save` distingue "enregistrer
/// sous" de "ouvrir" : le premier accepte un fichier qui n'existe pas encore.
///
/// Bloque la boucle d'evenements le temps du dialogue — c'est ce qu'on attend
/// d'une fenetre modale de choix de fichier.
pub(super) fn pick_file(save: bool, suggestion: &str) -> Option<String> {
    let prog = file_picker()?;
    let depart = profile::expand(suggestion);
    let depart = depart.to_string_lossy();

    let args: Vec<String> = match prog {
        "zenity" => {
            let mut a = vec![
                "--file-selection".into(),
                "--title=Profil VirtMix".into(),
                format!("--filename={depart}"),
            ];
            if save {
                a.push("--save".into());
            }
            a
        }
        _ => vec![
            if save { "--getsavefilename" } else { "--getopenfilename" }.into(),
            depart.into_owned(),
            "*.json".into(),
        ],
    };

    // Un dialogue annule sort en erreur avec une sortie vide, ce qui donne deja
    // "nothing selected".
    let out = std::process::Command::new(prog)
        .args(&args)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let choix = out.trim().to_string();
    (!choix.is_empty()).then_some(choix)
}
