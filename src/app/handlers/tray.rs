//! La zone de notification, et ce que devient la fermeture de la fenetre.

use std::rc::Rc;

use slint::ComponentHandle;

use crate::app::App;
use crate::{AppWindow, TrayIcon};

pub(super) fn wire(app: &Rc<App>, ui: &AppWindow, tray: &TrayIcon) {
    // ---- Zone de notification ----

    // La croix ne quitte plus : elle range. `HideWindow` est deja le defaut de
    // Slint, mais c'est ici qu'on veut lire pourquoi fermer ne ferme pas l'appli.
    ui.window().on_close_requested({
        let app = app.clone();
        move || {
            app.hide_to_tray();
            slint::CloseRequestResponse::HideWindow
        }
    });

    tray.on_open({
        let app = app.clone();
        move || app.show_from_tray()
    });

    // Meme geste, demande par une SECONDE invocation : relancer l'appli rangee la
    // fait revenir au lieu d'en demarrer une autre.
    ui.on_show_requested({
        let app = app.clone();
        move || app.show_from_tray()
    });

    tray.on_save({
        let app = app.clone();
        move || app.save_profile()
    });

    // Deux commandes pour un seul reglage — le menu du tray et le pied de la page
    // reglages : chacune ecrit, puis les DEUX affichages sont remis a l'etat lu sur
    // le disque. Sans ca, cocher dans la fenetre laisserait le menu dire l'inverse.
    tray.on_toggle_autostart({
        let app = app.clone();
        move || app.toggle_autostart()
    });
    ui.on_toggle_autostart({
        let app = app.clone();
        move || app.toggle_autostart()
    });

    // La seule vraie sortie : la boucle s'arrete, `main` rend la main. Un
    // enregistrement en cours n'a pas de parent pour l'arreter une fois l'appli
    // partie — un `Child` non attendu devient orphelin, pas tue, et continuerait
    // d'ecrire indefiniment dans son fichier sans plus personne pour le savoir.
    tray.on_quit({
        let app = app.clone();
        move || {
            app.stop_all_recordings();
            let _ = slint::quit_event_loop();
        }
    });
}

impl App {
    /// Puis remet les deux affichages sur l'etat REELLEMENT obtenu : si le fichier
    /// n'a pas pu etre ecrit, la case ne doit pas rester cochee pour rien.
    fn toggle_autostart(self: &Rc<Self>) {
        let voulu = self
            .tray
            .upgrade()
            .map(|t| !t.get_autostart())
            .unwrap_or(false);
        crate::autostart::set(voulu);
        let reel = crate::autostart::is_enabled();
        if let Some(t) = self.tray.upgrade() {
            t.set_autostart(reel);
        }
        if let Some(ui) = self.ui.upgrade() {
            ui.set_autostart(reel);
        }
    }
}
