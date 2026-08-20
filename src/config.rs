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

/// Nombre de micros virtuels : **un seul**, et son nom n'est pas un choix.
///
/// C'est LA sortie de l'application — la fonction meme du projet — pas un
/// peripherique parmi d'autres. En proposer trois, configurables, etait une
/// mauvaise lecture du cahier des charges : les emplacements B1..B3 devaient etre
/// des ENTREES materielles, et le sont devenus (cf. `MAX_INPUTS`).
pub const MAX_MICS: usize = 1;

/// Nombre d'emplacements d'entree materielle (IN 1..IN 3).
///
/// Le pendant des sorties A1..A5 : la rangee ne montre que les entrees qu'on a
/// choisies. Sans ca, tout ce que la machine expose s'y retrouvait — profils
/// inutilises d'une carte, boucles noyau, plomberie Bluetooth — et laissait croire
/// que la table les utilise.
///
/// Etiquetes « IN 1..3 » et non « B1..B3 » : la lettre B designe une DESTINATION
/// (l'envoi vers le micro virtuel), une entree est un point de depart.
pub const MAX_INPUTS: usize = 3;

/// Les noeuds cibles, tels qu'ils sont conserves sur disque.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Le micro virtuel — ce que Discord et OBS entendent. Longueur `MAX_MICS`
    /// apres `resolve`, et toujours `DEFAULT_MIC` : ce n'est plus un reglage.
    /// Reste une liste parce que tout le cablage raisonne en emplacements.
    pub mics: Vec<String>,
    /// Les entrees materielles IN 1..3, dans l'ordre des emplacements ; "" = libre.
    /// Une entree absente d'ici n'a pas de tranche.
    pub inputs: Vec<String>,
    /// Les sorties A1..An dans l'ordre des boutons ; "" = emplacement libre. La
    /// premiere recoit les bus crees par `create_bus` et sert de repere a `is_bus`.
    pub outputs: Vec<String>,
}

impl Config {
    pub(crate) const fn empty() -> Self {
        Config {
            mics: Vec::new(),
            inputs: Vec::new(),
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

/// L'entree de l'emplacement `i` (0 = IN 1), ou "" s'il est libre / hors bornes.
pub fn input(i: usize) -> String {
    read().inputs.get(i).cloned().unwrap_or_default()
}

/// Toutes les entrees, emplacements libres compris (donc de longueur `MAX_INPUTS`).
pub fn inputs() -> Vec<String> {
    read().inputs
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
pub fn init(hw: &Hardware, deja_reglees: &[String]) {
    let stored = read();
    let resolved = resolve(&stored, hw, deja_reglees);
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

/// Affecte une entree materielle a l'emplacement `i` ("" = liberer) et renvoie ce
/// qui a REELLEMENT ete retenu. Meme regle de non-doublon que les sorties : deux
/// emplacements sur la meme entree donneraient deux tranches pour un seul micro.
///
/// Le re-cablage revient a l'appelant : liberer un emplacement doit couper les
/// envois de la tranche qui disparait, sans quoi ses liens survivraient a son
/// affichage.
pub fn set_input(i: usize, name: &str) -> Config {
    let mut cfg = read();
    if i >= MAX_INPUTS {
        return cfg;
    }
    pad(&mut cfg.inputs, MAX_INPUTS);
    let deja_pris = !name.is_empty() && cfg.inputs.iter().enumerate().any(|(j, n)| j != i && n == name);
    cfg.inputs[i] = if deja_pris {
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

/// Ce que la machine expose, tel que `resolve` en a besoin. Regroupe pour que la
/// signature reste lisible : quatre listes et deux defauts feraient six arguments
/// qu'on finirait par intervertir.
pub struct Hardware {
    pub outputs: Vec<Device>,
    pub default_output: String,
    pub inputs: Vec<Device>,
    pub default_input: String,
}

/// Ajuste une configuration au materiel present. Sans I/O : c'est la regle de
/// choix, et elle est testee comme telle.
///
/// `deja_reglees` : les entrees dont le pupitre conserve deja des reglages. Elles
/// servent UNIQUEMENT a la premiere ouverture d'un profil ecrit avant que les
/// emplacements d'entree n'existent — sans elles, la mise a jour viderait la
/// section SOURCES d'une installation qui marchait.
fn resolve(stored: &Config, hw: &Hardware, deja_reglees: &[String]) -> Config {
    let exists = |name: &str| hw.outputs.iter().any(|d| d.name == name);

    let mut outputs = stored.outputs.clone();
    pad(&mut outputs, MAX_OUTPUTS);
    dedup(&mut outputs);

    // Un nom absent reste en place. On n'intervient que si PLUS AUCUNE sortie
    // configuree n'est utilisable.
    if !outputs.iter().any(|n| !n.is_empty() && exists(n)) {
        let secours = [hw.default_output.as_str()]
            .into_iter()
            .find(|n| !n.is_empty() && exists(n))
            .map(str::to_string)
            .or_else(|| hw.outputs.first().map(|d| d.name.clone()));
        // Dans le premier emplacement LIBRE : remplacer d'autorite un choix
        // delibere serait pire que de laisser corriger dans ⚙.
        if let (Some(n), Some(libre)) = (secours, outputs.iter().position(String::is_empty)) {
            outputs[libre] = n;
        }
    }

    // Le micro virtuel n'est plus un reglage : un seul, toujours le meme nom. Un
    // profil qui en nommait un autre voit donc le sien remplace — `vmic::ensure_all`
    // cree le bon et decharge l'ancien.
    let mics = vec![DEFAULT_MIC.to_string()];

    let mut inputs = stored.inputs.clone();
    pad(&mut inputs, MAX_INPUTS);
    dedup(&mut inputs);
    // Comme pour les sorties : un nom absent reste en place, on n'intervient que
    // si AUCUNE entree n'est declaree. C'est le cas d'un profil anterieur aux
    // emplacements d'entree, et celui d'une machine neuve.
    if inputs.iter().all(String::is_empty) {
        let present = |n: &String| hw.inputs.iter().any(|d| &d.name == n);
        let candidats = deja_reglees
            .iter()
            .filter(|n| !n.is_empty() && present(n))
            .cloned()
            .chain(
                [hw.default_input.clone()]
                    .into_iter()
                    .filter(|n| !n.is_empty() && present(n)),
            )
            .chain(hw.inputs.first().map(|d| d.name.clone()));
        for n in candidats {
            if inputs.contains(&n) {
                continue;
            }
            let Some(libre) = inputs.iter().position(String::is_empty) else { break };
            inputs[libre] = n;
        }
    }

    Config {
        mics,
        inputs,
        outputs,
    }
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
        // Absente d'un profil ecrit avant les emplacements d'entree : `resolve` la
        // remplit alors avec les entrees deja reglees.
        inputs: list("inputs").unwrap_or_default(),
        outputs: list("outputs").unwrap_or_else(|| vec![field("a1"), field("a2")]),
    }
}

#[cfg(test)]
#[path = "tests/config.rs"]
mod tests;
