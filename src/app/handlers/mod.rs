//! Branchement des callbacks des fenetres.
//!
//! Chacun fait la meme chose : appliquer l'action au graphe, puis resynchroniser
//! l'affichage. Le routage lui-meme est dans `routing`. Un module par zone de
//! l'ecran, parce que c'est ainsi qu'on les cherche.

mod settings;
mod strips;
mod tray;

use std::rc::Rc;

use super::App;

pub(super) fn wire(app: &Rc<App>) {
    let Some(ui) = app.ui.upgrade() else { return };
    let Some(tray) = app.tray.upgrade() else { return };

    tray::wire(app, &ui, &tray);
    strips::wire(app, &ui);
    settings::wire(app, &ui);
}
