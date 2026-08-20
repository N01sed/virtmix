//! L'etat VIVANT du pupitre, et les gestes qui l'ecrivent.
//!
//! C'est le seul endroit du projet qui porte un etat global. Les regles, elles,
//! recoivent ce dont elles ont besoin en argument.

use std::sync::{PoisonError, RwLock};

use crate::config::{self, Config, Hardware};

use super::file::{path, write_to};
use super::format::to_json;
use super::{merge, Profile, Snapshot};

/// L'etat VIVANT. Les emplacements A/B y font autorite a l'execution.
static PROFILE: RwLock<Profile> = RwLock::new(Profile::empty());

/// Ce que le FICHIER contient, sous sa forme ecrite.
///
/// En JSON et non en `Profile` parce que la question posee a l'ecran est exactement
/// « le fichier changerait-il ? ». `to_json` normalise, et comparer les documents
/// evite de signaler comme modifie ce qui ne s'ecrirait pas differemment : un
/// profil fraichement lu passerait sinon pour modifie des le demarrage.
static SAVED: RwLock<String> = RwLock::new(String::new());

/// Un verrou empoisonne ne doit pas rendre l'appli muette.
pub(super) fn read() -> Profile {
    PROFILE
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

pub(super) fn store(p: Profile) {
    *PROFILE.write().unwrap_or_else(PoisonError::into_inner) = p;
}

pub(super) fn store_saved(json: String) {
    *SAVED.write().unwrap_or_else(PoisonError::into_inner) = json;
}

fn saved() -> String {
    SAVED.read().unwrap_or_else(PoisonError::into_inner).clone()
}

pub fn current() -> Profile {
    read()
}

/// `config` lit ici : un seul etat global, pour qu'aucune des deux moities ne
/// puisse mentir a l'autre.
pub fn slots() -> Config {
    PROFILE
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .slots
        .clone()
}

/// N'ecrit rien : choisir une sortie dans ⚙ est une modification comme une autre,
/// elle attend ENREGISTRER.
pub fn set_slots(cfg: Config) {
    let mut p = read();
    p.slots = cfg;
    store(p);
}

/// Ajuste les emplacements vivants au materiel present, par `config::resolve`. Au
/// demarrage et a chaque import : un profil venu d'une autre machine designe des
/// peripheriques qui n'existent pas forcement ici.
pub fn resolve_slots(hw: &Hardware, deja_reglees: &[String]) {
    let stored = slots();
    let resolved = config::resolve(&stored, hw, deja_reglees);
    // Ne rien reecrire si rien n'a bouge.
    if resolved != stored {
        set_slots(resolved);
    }
}

/// Affecte une sortie et renvoie les emplacements REELLEMENT retenus — la regle du
/// non-doublon peut refuser (cf. `Config::with_output`).
pub fn set_output(i: usize, name: &str) -> Config {
    let cfg = slots().with_output(i, name);
    set_slots(cfg.clone());
    cfg
}

/// Meme chose cote entrees.
pub fn set_input(i: usize, name: &str) -> Config {
    let cfg = slots().with_input(i, name);
    set_slots(cfg.clone());
    cfg
}

/// N'ecrit rien non plus : un profil importe ne devient la config de demarrage que
/// si on l'enregistre.
pub fn adopt(p: Profile) {
    store(p);
}

/// Le geste du bouton ENREGISTRER : le seul chemin par lequel le fichier de
/// demarrage change.
pub fn commit(live: &Snapshot) -> Result<(), String> {
    let p = merge(&read(), live);
    let json = to_json(&p);
    let dest = path().ok_or_else(|| "impossible de situer ~/.config".to_string())?;
    write_to(&dest, &json)?;
    store(p);
    store_saved(json);
    Ok(())
}

/// Ce releve s'ecrirait-il differemment de ce qui est enregistre ? Le calcul est
/// celui de `commit` sans l'ecriture : les deux ne peuvent pas se contredire.
pub fn differs(live: &Snapshot) -> bool {
    to_json(&merge(&read(), live)) != saved()
}

/// Sur l'etat vivant. La regle est `Profile::absent_strips`.
pub fn absent_strips(presents: &[String]) -> Vec<String> {
    read().absent_strips(presents)
}

/// En memoire seulement : comme tout le reste, ca n'atteint le fichier qu'a
/// l'enregistrement.
pub fn forget_strips(nodes: &[String]) {
    let mut p = read();
    p.forget_strips(nodes);
    store(p);
}

/// Sur l'etat vivant. La regle est `Profile::routed_sources`.
pub fn routed_sources() -> Vec<String> {
    read().routed_sources()
}
