//! Ce que la machine doit fournir pour que VirtMix serve a quelque chose.
//!
//! `audio::cmd` ignore deliberement tous les resultats : un outil absent produit un
//! bouton inerte, et c'est ce silence que ce module supprime. Deux niveaux — fatal
//! (une fenetre nomme le paquet) et degrade (un bandeau, commandes grisees).

use std::path::Path;

use crate::fx;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Rien ne fonctionne sans lui.
    Fatal,
    /// Une fonction disparait, l'appli reste utilisable.
    Degraded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Requirement {
    /// L'outil ou le fichier cherche — aussi la cle utilisee par le reste du code.
    pub what: &'static str,
    /// Nomme comme sur Debian/Ubuntu (cf. README).
    pub package: &'static str,
    /// Redige pour etre lu tel quel a l'ecran.
    pub loses: &'static str,
    pub level: Level,
}

/// Dans l'ordre ou ils sont annonces.
pub const REQUIREMENTS: &[Requirement] = &[
    Requirement {
        what: "pipewire",
        package: "pipewire",
        loses: "the audio server is not answering — nothing can work",
        level: Level::Fatal,
    },
    Requirement {
        what: "pactl",
        package: "pulseaudio-utils",
        loses: "no device list, no application list",
        level: Level::Fatal,
    },
    Requirement {
        what: "pw-link",
        package: "pipewire-bin",
        loses: "no wiring possible: the routing buttons would do nothing",
        level: Level::Fatal,
    },
    Requirement {
        what: "wpctl",
        package: "wireplumber",
        loses: "no volume and no mute control",
        level: Level::Fatal,
    },
    Requirement {
        what: "pw-loopback",
        package: "pipewire-bin",
        loses: "bus creation unavailable",
        level: Level::Degraded,
    },
    Requirement {
        what: "pw-cli",
        package: "pipewire-bin",
        loses: "noise gate settings would not apply",
        level: Level::Degraded,
    },
    Requirement {
        what: "pw-metadata",
        package: "pipewire-bin",
        loses: "sample rate and buffer size not adjustable",
        level: Level::Degraded,
    },
    Requirement {
        what: "pw-record",
        package: "pipewire-bin",
        loses: "per-track recording (REC button) unavailable",
        level: Level::Degraded,
    },
    Requirement {
        what: fx::PLUGIN_FILE,
        package: "swh-plugins",
        loses: "noise gate unavailable",
        level: Level::Degraded,
    },
    // Meme chaine que le gate : le service refuse de charger la conf si l'un des
    // trois fichiers manque, et ce sont donc les TROIS effets qui disparaissent.
    Requirement {
        what: fx::COMP_PLUGIN_FILE,
        package: "swh-plugins",
        loses: "compressor unavailable",
        level: Level::Degraded,
    },
    Requirement {
        what: fx::EQ_PLUGIN_FILE,
        package: "swh-plugins",
        loses: "voice EQ unavailable",
        level: Level::Degraded,
    },
];

/// Ce qui manque, et ce que l'appli peut encore faire.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Dans l'ordre de `REQUIREMENTS`.
    pub missing: Vec<Requirement>,
}

impl Report {
    /// Le verdict a partir des constats. Pur : c'est la partie qui se trompe.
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

    /// Les TROIS plugins, declares dans la meme conf, et `pw-cli` pour les regler :
    /// un effet qu'on ne peut pas regler serait pire que rien.
    pub fn fx_available(&self) -> bool {
        !self.lacks(fx::PLUGIN_FILE)
            && !self.lacks(fx::COMP_PLUGIN_FILE)
            && !self.lacks(fx::EQ_PLUGIN_FILE)
            && !self.lacks("pw-cli")
    }

    pub fn bus_available(&self) -> bool {
        !self.lacks("pw-loopback")
    }

    pub fn engine_tunable(&self) -> bool {
        !self.lacks("pw-metadata")
    }

    pub fn recording_available(&self) -> bool {
        !self.lacks("pw-record")
    }

    /// Les paquets sont dedoublonnes : trois outils du meme paquet ne donnent pas
    /// trois lignes d'installation.
    pub fn fatal_text(&self) -> String {
        let mut lignes: Vec<String> = Vec::new();
        for r in self.missing.iter().filter(|r| r.level == Level::Fatal) {
            lignes.push(format!("• {} — {}", r.what, r.loses));
        }
        let paquets = self.packages(Level::Fatal);
        format!(
            "VirtMix cannot start: what it needs to talk to PipeWire is missing.\n\n\
             {}\n\n\
             On Debian / Ubuntu:\n    sudo apt install {}\n\n\
             (See the README for other distributions.)",
            lignes.join("\n"),
            paquets.join(" ")
        )
    }

    /// Vide = rien a signaler, l'UI le masque.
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
            "⚠ {} — install: {}",
            quoi.join(" · "),
            self.packages(Level::Degraded).join(" ")
        )
    }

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

/// La seule fonction qui touche au systeme.
pub fn check() -> Report {
    let pipewire_ok = server_reachable();
    Report::of(|what| match what {
        "pipewire" => pipewire_ok,
        // Les plugins ne sont pas des executables : les chercher dans $PATH
        // donnerait "absent" pour un plugin parfaitement installe.
        w if w.ends_with(".so") => fx::plugin_path_of(w).is_some(),
        prog => in_path(prog),
    })
}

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

/// Le socket `$XDG_RUNTIME_DIR/pipewire-0` suffit, et son absence est exactement le
/// cas « PipeWire arrete » qu'on veut nommer.
fn server_reachable() -> bool {
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") else {
        // On ne sait pas ou regarder : ne pas conclure a une panne sur une
        // ignorance.
        return true;
    };
    Path::new(&dir).join("pipewire-0").exists()
}

#[cfg(test)]
#[path = "tests/preflight.rs"]
mod tests;
