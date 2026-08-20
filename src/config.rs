//! Ce que VirtMix cible sur CETTE machine : sorties A1..An, entrees IN 1..3 et le
//! micro virtuel, regles depuis le panneau ⚙.
//!
//! Trois invariants : les emplacements sont FIXES (A2 reste A2 meme si A1 est
//! vide), un peripherique absent n'est jamais efface (un casque Bluetooth eteint
//! reviendra), et le nom du micro virtuel ne bouge jamais tout seul.
//!
//! **Ce module ne lit ni n'ecrit d'etat.** Il porte les types, les constantes et
//! les regles ; l'etat vivant appartient a `profile`, qui les applique. C'est ce
//! qui rend `resolve` testable sans machine et sans verrou global.

use serde_json::Value;

/// Cree par `audio::vmic` s'il n'existe pas.
pub const DEFAULT_MIC: &str = "micro-virtuel";

/// Fixe, pour que « A2 » garde son sens d'une session a l'autre.
pub const MAX_OUTPUTS: usize = 5;

/// Un seul, et son nom n'est pas un choix : c'est LA sortie de l'application, pas
/// un peripherique parmi d'autres. Les emplacements B1..B3 d'autrefois etaient une
/// mauvaise lecture du cahier des charges ; ce sont les entrees (`MAX_INPUTS`).
pub const MAX_MICS: usize = 1;

/// Le pendant des sorties : la rangee ne montre que les entrees choisies. Sans ca
/// tout ce que la machine expose s'y retrouvait, et laissait croire que la table
/// l'utilise.
///
/// « IN » et non « B » : la lettre B designe une DESTINATION, une entree est un
/// point de depart.
pub const MAX_INPUTS: usize = 3;

/// Un peripherique que la machine expose. Declare ici et non dans `audio` : c'est
/// la forme dont `resolve` a besoin, et `audio` la remplit — la dependance va de
/// l'infrastructure vers la regle, jamais l'inverse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// `node.name` — l'identifiant stable, celui qu'on ecrit dans la config.
    pub name: String,
    /// Libelle lisible, celui du menu deroulant.
    pub description: String,
}

/// Ce que la machine expose, releve d'un coup. Regroupe pour que la signature de
/// `resolve` reste lisible : six arguments separes finiraient par etre intervertis.
pub struct Hardware {
    pub outputs: Vec<Device>,
    pub default_output: String,
    pub inputs: Vec<Device>,
    pub default_input: String,
}

/// Les noeuds cibles, tels qu'ils sont conserves sur disque. `"" = emplacement
/// libre`, et l'ordre est celui des boutons.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    /// Toujours `DEFAULT_MIC` apres `resolve` : ce n'est plus un reglage. Reste une
    /// liste parce que tout le cablage raisonne en emplacements.
    pub mics: Vec<String>,
    /// Une entree absente d'ici n'a pas de tranche.
    pub inputs: Vec<String>,
    /// La premiere recoit les bus crees par `create_bus` et sert de repere a
    /// `is_bus`.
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

    /// La sortie principale, ou retombent les bus crees par l'appli.
    pub fn a1(&self) -> String {
        self.output(0)
    }

    /// `""` si l'emplacement est libre ou hors bornes — sans danger : `set_link`
    /// ignore alors la demande, ce qui dispense les appelants de retester.
    pub fn output(&self, i: usize) -> String {
        self.outputs.get(i).cloned().unwrap_or_default()
    }

    pub fn input(&self, i: usize) -> String {
        self.inputs.get(i).cloned().unwrap_or_default()
    }

    pub fn mic(&self, i: usize) -> String {
        self.mics.get(i).cloned().unwrap_or_default()
    }

    /// Un sink cree par `create_bus`, ou la sortie A1 elle-meme, qui se pilote comme
    /// un bus avec son propre fader.
    ///
    /// A1 vide ne designe rien : un nœud sans `node.name` — le moteur le rend alors
    /// vide — passerait sinon pour la sortie principale.
    pub fn is_bus(&self, node_name: &str) -> bool {
        let a1 = self.a1();
        node_name.starts_with("sink.") || (!a1.is_empty() && node_name == a1)
    }

    /// Affecte un peripherique a l'emplacement `i` ("" = liberer). Le resultat peut
    /// differer de ce qui est demande : deux emplacements vers la meme destination,
    /// et couper l'un couperait l'autre.
    ///
    /// Le re-cablage revient a l'appelant, qui seul sait quels strips sont envoyes ou.
    pub fn with_output(&self, i: usize, name: &str) -> Config {
        let mut cfg = self.clone();
        if i < MAX_OUTPUTS {
            pad(&mut cfg.outputs, MAX_OUTPUTS);
            cfg.outputs[i] = retenu(&cfg.outputs, i, name);
        }
        cfg
    }

    /// Meme regle de non-doublon : deux emplacements sur la meme entree donneraient
    /// deux tranches pour un seul micro.
    ///
    /// Le re-cablage revient a l'appelant : liberer un emplacement doit couper les
    /// envois de la tranche qui disparait, sans quoi ses liens lui survivraient.
    pub fn with_input(&self, i: usize, name: &str) -> Config {
        let mut cfg = self.clone();
        if i < MAX_INPUTS {
            pad(&mut cfg.inputs, MAX_INPUTS);
            cfg.inputs[i] = retenu(&cfg.inputs, i, name);
        }
        cfg
    }
}

/// Le nom retenu pour l'emplacement `i` : vide si un autre emplacement le porte deja.
fn retenu(slots: &[String], i: usize, name: &str) -> String {
    let deja_pris = !name.is_empty()
        && slots.iter().enumerate().any(|(j, n)| j != i && n == name);
    if deja_pris {
        String::new()
    } else {
        name.to_string()
    }
}

/// Complete ou tronque une liste d'emplacements a `len`.
fn pad(slots: &mut Vec<String>, len: usize) {
    slots.resize(len, String::new());
}

/// Seule la premiere occurrence d'un nom non vide survit.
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

/// Ajuste des emplacements au materiel present. Sans I/O : c'est la regle de choix,
/// et elle est testee comme telle.
///
/// `deja_reglees` sert UNIQUEMENT a la premiere ouverture d'un profil anterieur aux
/// emplacements d'entree : sans elles, la mise a jour viderait la section SOURCES
/// d'une installation qui marchait.
pub fn resolve(stored: &Config, hw: &Hardware, deja_reglees: &[String]) -> Config {
    let exists = |name: &str| hw.outputs.iter().any(|d| d.name == name);

    let mut outputs = stored.outputs.clone();
    pad(&mut outputs, MAX_OUTPUTS);
    dedup(&mut outputs);

    // Un nom absent reste en place : on n'intervient que si PLUS AUCUNE sortie
    // configuree n'est utilisable.
    if !outputs.iter().any(|n| !n.is_empty() && exists(n)) {
        let secours = [hw.default_output.as_str()]
            .into_iter()
            .find(|n| !n.is_empty() && exists(n))
            .map(str::to_string)
            .or_else(|| hw.outputs.first().map(|d| d.name.clone()));
        // Dans le premier emplacement LIBRE : remplacer un choix delibere serait
        // pire que de laisser corriger dans ⚙.
        if let (Some(n), Some(libre)) = (secours, outputs.iter().position(String::is_empty)) {
            outputs[libre] = n;
        }
    }

    // Un seul micro virtuel, toujours le meme nom : un profil qui en nommait un
    // autre voit le sien remplace, `vmic::ensure_all` fera le menage.
    let mics = vec![DEFAULT_MIC.to_string()];

    let mut inputs = stored.inputs.clone();
    pad(&mut inputs, MAX_INPUTS);
    dedup(&mut inputs);
    // Comme pour les sorties, et seulement si AUCUNE entree n'est declaree : le
    // cas d'un profil anterieur aux emplacements, et celui d'une machine neuve.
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

/// Accepte les anciennes formes (`a1`/`a2`, `mic` singulier) pour ne pas perdre
/// les reglages d'une installation existante. L'ecriture appartient au profil : le
/// fichier est un tout.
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
        // Absente d'un profil anterieur aux emplacements d'entree : `resolve` la
        // remplit avec les entrees deja reglees.
        inputs: list("inputs").unwrap_or_default(),
        outputs: list("outputs").unwrap_or_else(|| vec![field("a1"), field("a2")]),
    }
}

#[cfg(test)]
#[path = "tests/config.rs"]
mod tests;
