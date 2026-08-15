//! Ce que la machine doit fournir pour que VirtMix serve a quelque chose.
//!
//! `audio::cmd` ignore deliberement tous les resultats — un outil absent produit
//! donc un bouton inerte, et c'est ce silence que ce module supprime. Deux
//! niveaux : **fatal** (une fenetre nomme le paquet, plutot qu'une fenetre
//! principale vide) et **degrade** (un bandeau, et les commandes concernees
//! grisees). Le verdict (`Report::of`) est pur ; la detection (`check`) est mince.

use std::path::Path;

use crate::fx;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Rien ne fonctionne sans lui.
    Fatal,
    /// Une fonction disparait, l'appli reste utilisable.
    Degraded,
}

/// Ce dont l'appli a besoin, et ce qu'on perd sans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Requirement {
    /// L'outil ou le fichier cherche — aussi la cle utilisee par le reste du code.
    pub what: &'static str,
    /// Le paquet qui le fournit, nomme comme sur Debian/Ubuntu (cf. README).
    pub package: &'static str,
    /// Ce que l'utilisateur perd. Redige pour etre lu tel quel a l'ecran.
    pub loses: &'static str,
    pub level: Level,
}

/// Les prerequis, dans l'ordre ou ils sont annonces.
pub const REQUIREMENTS: &[Requirement] = &[
    Requirement {
        what: "pipewire",
        package: "pipewire",
        loses: "le serveur audio ne repond pas — rien ne peut fonctionner",
        level: Level::Fatal,
    },
    Requirement {
        what: "pactl",
        package: "pulseaudio-utils",
        loses: "ni liste des peripheriques ni liste des applications",
        level: Level::Fatal,
    },
    Requirement {
        what: "pw-link",
        package: "pipewire-bin",
        loses: "aucun cablage possible : les boutons de routage n'auraient aucun effet",
        level: Level::Fatal,
    },
    Requirement {
        what: "wpctl",
        package: "wireplumber",
        loses: "plus de reglage de volume ni de mute",
        level: Level::Fatal,
    },
    Requirement {
        what: "pw-loopback",
        package: "pipewire-bin",
        loses: "creation de bus impossible",
        level: Level::Degraded,
    },
    Requirement {
        what: "pw-cli",
        package: "pipewire-bin",
        loses: "les reglages du noise gate ne s'appliquent pas",
        level: Level::Degraded,
    },
    Requirement {
        what: "pw-metadata",
        package: "pipewire-bin",
        loses: "echantillonnage et taille de buffer non modifiables",
        level: Level::Degraded,
    },
    Requirement {
        what: fx::PLUGIN_FILE,
        package: "swh-plugins",
        loses: "noise gate indisponible",
        level: Level::Degraded,
    },
    // Le compresseur vit dans la MEME chaine que le gate : sa conf declare les deux
    // plugins, et le service refuse de la charger si l'un des fichiers manque. Il
    // manque donc les deux effets, pas seulement celui-la — d'ou un prerequis a
    // part, plutot qu'un bouton qui s'allume sans rien faire.
    Requirement {
        what: fx::COMP_PLUGIN_FILE,
        package: "swh-plugins",
        loses: "compresseur indisponible",
        level: Level::Degraded,
    },
];

/// Ce qui manque, et ce que l'appli peut encore faire.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Les prerequis absents, dans l'ordre de `REQUIREMENTS`.
    pub missing: Vec<Requirement>,
}

impl Report {
    /// Le verdict a partir des constats. **Pur** : c'est la partie qui se trompe.
    pub fn of(present: impl Fn(&str) -> bool) -> Self {
        Report {
            missing: REQUIREMENTS
                .iter()
                .filter(|r| !present(r.what))
                .copied()
                .collect(),
        }
    }

    fn lacks(&self, what: &str) -> bool {
        self.missing.iter().any(|r| r.what == what)
    }

    /// Manque-t-il de quoi ouvrir la fenetre principale ?
    pub fn is_fatal(&self) -> bool {
        self.missing.iter().any(|r| r.level == Level::Fatal)
    }

    /// Peut-on poser une chaine d'effets sur un micro ?
    ///
    /// Il faut les DEUX plugins — ils sont declares dans la meme conf, et il suffit
    /// qu'un fichier manque pour que le service refuse de la charger — et `pw-cli`
    /// pour les regler : un effet qu'on ne peut pas regler serait pire que rien.
    pub fn fx_available(&self) -> bool {
        !self.lacks(fx::PLUGIN_FILE) && !self.lacks(fx::COMP_PLUGIN_FILE) && !self.lacks("pw-cli")
    }

    /// Peut-on creer un bus ? C'est `pw-loopback` qui le porte.
    pub fn bus_available(&self) -> bool {
        !self.lacks("pw-loopback")
    }

    /// Peut-on toucher aux reglages du moteur (echantillonnage, buffer) ?
    pub fn engine_tunable(&self) -> bool {
        !self.lacks("pw-metadata")
    }

    /// Le texte de la fenetre fatale. Les paquets sont dedoublonnes : trois outils
    /// du meme paquet ne donnent pas trois lignes d'installation.
    pub fn fatal_text(&self) -> String {
        let mut lignes: Vec<String> = Vec::new();
        for r in self.missing.iter().filter(|r| r.level == Level::Fatal) {
            lignes.push(format!("• {} — {}", r.what, r.loses));
        }
        let paquets = self.packages(Level::Fatal);
        format!(
            "VirtMix ne peut pas demarrer : il manque de quoi parler a PipeWire.\n\n\
             {}\n\n\
             Sur Debian / Ubuntu :\n    sudo apt install {}\n\n\
             (Voir le README pour les autres distributions.)",
            lignes.join("\n"),
            paquets.join(" ")
        )
    }

    /// Le bandeau du mode degrade. Vide = rien a signaler, l'UI le masque.
    pub fn banner(&self) -> String {
        let manques: Vec<&Requirement> = self
            .missing
            .iter()
            .filter(|r| r.level == Level::Degraded)
            .collect();
        if manques.is_empty() {
            return String::new();
        }
        let quoi: Vec<&str> = manques.iter().map(|r| r.loses).collect();
        format!(
            "⚠ {} — installer : {}",
            quoi.join(" · "),
            self.packages(Level::Degraded).join(" ")
        )
    }

    /// Les paquets a installer pour un niveau, sans doublon et dans l'ordre.
    fn packages(&self, level: Level) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = Vec::new();
        for r in self.missing.iter().filter(|r| r.level == level) {
            if !v.contains(&r.package) {
                v.push(r.package);
            }
        }
        v
    }
}

/// Le verdict pour la machine courante. La seule fonction qui touche au systeme.
pub fn check() -> Report {
    let pipewire_ok = server_reachable();
    Report::of(|what| match what {
        "pipewire" => pipewire_ok,
        // Les plugins des effets ne sont pas des executables : ils se cherchent
        // dans les repertoires LADSPA, pas dans $PATH. Les chercher la donnerait
        // "absent" pour un plugin parfaitement installe — et un bandeau qui ment.
        w if w.ends_with(".so") => fx::plugin_path_of(w).is_some(),
        prog => in_path(prog),
    })
}

/// Un executable de ce nom est-il lancable ?
pub(crate) fn in_path(prog: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|d| is_exec(&d.join(prog)))
}

#[cfg(unix)]
fn is_exec(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Le serveur audio repond-il ? Le socket `$XDG_RUNTIME_DIR/pipewire-0` suffit, et
/// son absence est exactement le cas « PipeWire arrete » qu'on veut nommer.
fn server_reachable() -> bool {
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") else {
        // Sans XDG_RUNTIME_DIR on ne sait pas ou regarder : ne pas conclure a une
        // panne sur une ignorance.
        return true;
    };
    Path::new(&dir).join("pipewire-0").exists()
}

#[cfg(test)]
#[path = "tests/preflight.rs"]
mod tests;
