//! Ce que VirtMix cible sur CETTE machine : les sorties A1..An et les micros
//! virtuels B1..Bn, regles depuis le panneau ⚙.
//!
//! Trois invariants : les emplacements sont FIXES (A2 reste A2 meme si A1 est
//! vide), une sortie absente n'est jamais effacee (un casque Bluetooth eteint
//! reviendra), et le nom de B1 ne bouge jamais tout seul — Discord et OBS le
//! memorisent.
//!
//! Ces emplacements sont une SECTION du profil (`crate::profile`), qui porte le
//! reste du pupitre et le fichier. Ce module en garde la regle de choix
//! (`resolve`) et les acces courts dont tout le reste du code se sert.

use serde_json::Value;

use crate::audio::devices::Device;
use crate::profile;

/// Nom du premier micro virtuel, cree par `audio::vmic` s'il n'existe pas.
pub const DEFAULT_MIC: &str = "micro-virtuel";

/// Nombre d'emplacements de sortie (A1..A5) : fixe, pour que "A2" garde son sens
/// d'une session a l'autre.
pub const MAX_OUTPUTS: usize = 5;

/// Nombre d'emplacements de micro virtuel (B1..B3). B1 est toujours actif.
pub const MAX_MICS: usize = 3;

/// Les noeuds cibles, tels qu'ils sont conserves sur disque.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Les micros B1..Bn — ce que Discord et OBS entendent. Longueur `MAX_MICS`
    /// apres `resolve`, B1 jamais vide.
    pub mics: Vec<String>,
    /// Les sorties A1..An dans l'ordre des boutons ; "" = emplacement libre. La
    /// premiere recoit les bus crees par `create_bus` et sert de repere a `is_bus`.
    pub outputs: Vec<String>,
}

impl Config {
    pub(crate) const fn empty() -> Self {
        Config {
            mics: Vec::new(),
            outputs: Vec::new(),
        }
    }
}

/// Les emplacements courants. Il n'y a qu'un seul etat global — celui du profil —
/// pour qu'aucune des deux moities ne puisse mentir a l'autre.
fn read() -> Config {
    profile::slots()
}

/// Le micro de l'emplacement `i` (0 = B1), ou "" s'il est libre / hors bornes.
pub fn mic(i: usize) -> String {
    read().mics.get(i).cloned().unwrap_or_default()
}

/// Tous les micros, emplacements libres compris.
pub fn mics() -> Vec<String> {
    read().mics
}

/// La sortie de l'emplacement `i` (0 = A1), ou "" : `audio::set_link` ignore alors
/// la demande, ce qui dispense les appelants de retester.
pub fn output(i: usize) -> String {
    read().outputs.get(i).cloned().unwrap_or_default()
}

/// Toutes les sorties, emplacements libres compris (donc de longueur `MAX_OUTPUTS`).
pub fn outputs() -> Vec<String> {
    read().outputs
}

/// La sortie principale — celle ou retombent les bus crees par l'appli.
pub fn a1() -> String {
    output(0)
}

/// Etat courant complet (pour remplir les menus deroulants du panneau ⚙).
pub fn current() -> Config {
    read()
}

/// Ajuste les emplacements du profil deja adopte au materiel present. Appele au
/// demarrage, et a chaque import : un profil venu d'une autre machine designe des
/// peripheriques qui n'existent pas forcement ici.
pub fn init(devices: &[Device], default_output: &str) {
    let stored = read();
    let resolved = resolve(&stored, devices, default_output);
    // Ne rien reecrire si rien n'a bouge.
    if resolved != stored {
        profile::set_slots(resolved);
    }
}

/// Affecte un peripherique a l'emplacement `i` ("" = liberer) et renvoie ce qui a
/// REELLEMENT ete retenu. Le re-cablage des liens actifs revient a l'appelant, qui
/// seul sait quels strips sont envoyes ou.
pub fn set_output(i: usize, name: &str) -> Config {
    let mut cfg = read();
    if i >= MAX_OUTPUTS {
        return cfg;
    }
    pad(&mut cfg.outputs, MAX_OUTPUTS);
    // Deux emplacements vers la meme destination : couper l'un couperait l'autre.
    let deja_pris = !name.is_empty() && cfg.outputs.iter().enumerate().any(|(j, n)| j != i && n == name);
    cfg.outputs[i] = if deja_pris {
        String::new()
    } else {
        name.to_string()
    };
    profile::set_slots(cfg.clone());
    cfg
}

/// Nomme (ou vide) l'emplacement de micro `i`. Meme regle de non-doublon ; creer et
/// purger les noeuds reste a l'appelant (`audio::vmic::ensure_all`).
pub fn set_mic(i: usize, name: &str) -> Config {
    let mut cfg = read();
    if i >= MAX_MICS {
        return cfg;
    }
    pad(&mut cfg.mics, MAX_MICS);
    let deja_pris = !name.is_empty() && cfg.mics.iter().enumerate().any(|(j, n)| j != i && n == name);
    cfg.mics[i] = if deja_pris {
        String::new()
    } else {
        name.to_string()
    };
    profile::set_slots(cfg.clone());
    cfg
}

/// Complete (ou tronque) une liste d'emplacements a `len`.
fn pad(slots: &mut Vec<String>, len: usize) {
    slots.resize(len, String::new());
}

/// Retire les doublons : seule la premiere occurrence d'un nom non vide survit.
fn dedup(slots: &mut [String]) {
    let mut vus: Vec<String> = Vec::new();
    for slot in slots {
        if slot.is_empty() {
            continue;
        }
        if vus.contains(slot) {
            slot.clear();
        } else {
            vus.push(slot.clone());
        }
    }
}

/// Ajuste une configuration au materiel present. Sans I/O : c'est la regle de
/// choix, et elle est testee comme telle.
fn resolve(stored: &Config, devices: &[Device], default_output: &str) -> Config {
    let exists = |name: &str| devices.iter().any(|d| d.name == name);

    let mut outputs = stored.outputs.clone();
    pad(&mut outputs, MAX_OUTPUTS);
    dedup(&mut outputs);

    // Un nom absent reste en place. On n'intervient que si PLUS AUCUNE sortie
    // configuree n'est utilisable.
    if !outputs.iter().any(|n| !n.is_empty() && exists(n)) {
        let secours = [default_output]
            .into_iter()
            .find(|n| !n.is_empty() && exists(n))
            .map(str::to_string)
            .or_else(|| devices.first().map(|d| d.name.clone()));
        // Dans le premier emplacement LIBRE : remplacer d'autorite un choix
        // delibere serait pire que de laisser corriger dans ⚙.
        if let (Some(n), Some(libre)) = (secours, outputs.iter().position(String::is_empty)) {
            outputs[libre] = n;
        }
    }

    let mut mics = stored.mics.clone();
    pad(&mut mics, MAX_MICS);
    dedup(&mut mics);
    // B1 n'est jamais vide, et sa valeur n'est JAMAIS remplacee si elle existe.
    if mics[0].is_empty() {
        mics[0] = DEFAULT_MIC.to_string();
    }

    Config { mics, outputs }
}

// ---- lecture du document ----

/// Extrait les emplacements du document JSON, en acceptant les anciennes formes
/// (`a1`/`a2`, `mic` singulier) pour ne pas perdre les reglages d'une installation
/// existante. L'ecriture, elle, appartient au profil : le fichier est un tout.
pub(crate) fn parse_slots(v: &Value) -> Config {
    let field = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let list = |k: &str| {
        v.get(k).and_then(|x| x.as_array()).map(|arr| {
            arr.iter()
                .map(|x| x.as_str().unwrap_or("").to_string())
                .collect::<Vec<String>>()
        })
    };

    Config {
        mics: list("mics").unwrap_or_else(|| vec![field("mic")]),
        outputs: list("outputs").unwrap_or_else(|| vec![field("a1"), field("a2")]),
    }
}

#[cfg(test)]
#[path = "tests/config.rs"]
mod tests;
