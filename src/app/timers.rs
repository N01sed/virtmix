//! Les rafraichissements periodiques.
//!
//! Chacun reconstruit tout si le set affiche a change, sinon se contente de la
//! mise a jour legere. Trois cadences : les VU-metres doivent etre fluides, le
//! reste non.
//!
//! **Ils s'arretent quand la fenetre est rangee dans le tray.** L'appli ne quitte
//! plus a la fermeture : elle continue de tourner, et sans cette coupure elle
//! lancerait indefiniment 4 `pactl` par seconde (le rafraichissement des
//! applications) pour redessiner une fenetre que personne ne regarde.

use std::rc::Rc;
use std::time::Duration;

use super::App;
use crate::audio;

/// Arrete tous les rafraichissements. Rien ne change plus a l'ecran — ce qui est
/// sans consequence, puisqu'il n'y a plus d'ecran.
pub(super) fn stop(app: &Rc<App>) {
    app.timers.meter.stop();
    app.timers.sync.stop();
    app.timers.dirty.stop();
}

pub(super) fn start(app: &Rc<App>) {
    // ~25 fps : VU-metres, et reconstruction si un sink apparait ou disparait.
    app.timers.meter.start(slint::TimerMode::Repeated, Duration::from_millis(40), {
        let app = app.clone();
        move || {
            // Compare des ENSEMBLES, pas des suites : depuis que la rangee est
            // triee par section, l'ordre affiche n'est plus celui du moteur. Sans
            // les deux tris, la comparaison echouerait a chaque image et l'appli
            // reconstruirait tout 25 fois par seconde.
            let mut live = app.visible_node_ids();
            live.sort_unstable();
            let mut shown = app.shown_strip_ids();
            shown.sort_unstable();
            if live != shown {
                app.rebuild();
            }
            app.update_levels();
            // Sans effet des que l'ecran est connu — ce qui arrive a la premiere
            // image suivant l'affichage de la fenetre.
            app.fit_screen();
        }
    });

    // 2 fois par seconde : reconstruction si une appli est apparue/disparue, sinon
    // simple mise a jour. Reflete aussi les changements externes.
    app.timers.sync.start(slint::TimerMode::Repeated, Duration::from_millis(500), {
        let app = app.clone();
        move || {
            let live: Vec<String> = audio::list_apps()
                .iter()
                .map(|a| a.index.to_string())
                .collect();
            if live != app.shown_app_indexes() {
                app.rebuild();
            } else {
                app.sync();
            }
        }
    });

    // Une fois par seconde : le pupitre affiche est-il encore celui du fichier ?
    // Aucune ecriture ici — seulement le temoin « modifications non enregistrees »,
    // qui est tout ce qui reste pour dire a l'utilisateur qu'il lui manque un clic.
    // Le calcul est purement en memoire (aucun appel a PipeWire).
    app.timers.dirty.start(slint::TimerMode::Repeated, Duration::from_secs(1), {
        let app = app.clone();
        move || app.refresh_dirty()
    });
}

impl App {
    /// Met a jour les VU-metres. La racine carree etale le bas de l'echelle ;
    /// la descente est lissee a 15 % par image, la montee reste immediate.
    fn update_levels(&self) {
        use slint::Model;
        let (strips, levels) = (&self.models.strips, &self.models.levels);
        for i in 0..strips.row_count() {
            let Some(s) = strips.row_data(i) else { continue };
            let now = self.engine.level(s.id as u32).sqrt();
            let prev = levels.row_data(i).unwrap_or(0.0);
            levels.set_row_data(i, if now >= prev { now } else { prev * 0.85 });
        }
    }
}
