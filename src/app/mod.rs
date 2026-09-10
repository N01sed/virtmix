//! L'application : ce qui relie les fenetres Slint au moteur audio.
//!
//! Un seul `App`, partage par `Rc`, porte ce qui doit survivre a la boucle
//! d'evenements : modeles, etat propre a l'appli, timers. Il ne garde que des
//! `Weak` vers les fenetres, possedees par `main` — pas de cycle.
//!
//! `models` construit et rafraichit l'affichage, `handlers` branche les callbacks,
//! `timers` cadence le tout, `slots` traduit entre le materiel et les emplacements
//! choisis dans ⚙ (sorties, entrees, micro, gate/comp).

mod handlers;
mod models;
mod persist;
mod slots;
mod timers;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::audio;
use crate::config::{Config, Device};
use crate::fx;
use crate::{AppWindow, MatrixRow, Strip, TrayIcon};

/// `0` = "Auto".
const RATE_OPTS: [i32; 6] = [0, 44100, 48000, 88200, 96000, 192000];
const BUF_OPTS: [i32; 7] = [0, 64, 128, 256, 512, 1024, 2048];

struct Models {
    strips: Rc<VecModel<Strip>>,
    levels: Rc<VecModel<f32>>,
    /// Le canal DROIT, seulement peuple pour une tranche en mode stereo (bouton
    /// ST) — egal a `levels` sinon (meme canal duplique, cf. `meter_channel`).
    levels_r: Rc<VecModel<f32>>,
    matrix: Rc<VecModel<MatrixRow>>, // lignes = applications
    cols: Rc<VecModel<SharedString>>, // colonnes = bus
}

/// L'etat qui n'existe que dans l'appli, et que les modeles ne portent pas.
#[derive(Default)]
struct State {
    /// node.name des bus, dans l'ordre des colonnes de la matrice.
    col_nodes: RefCell<Vec<String>>,
    /// Canal choisi pour chaque micro, conserve entre deux reconstructions.
    mic_channels: RefCell<HashMap<String, i32>>,
    /// Panoramique choisi pour chaque micro (-1 gauche, 0 centre, 1 droite),
    /// meme raison de vivre que `mic_channels`.
    mic_pans: RefCell<HashMap<String, i32>>,
    /// Position de chaque canal capte (bouton ST), -1..1, quand la matrice de
    /// positionnement est active. Pas de cache pour le bouton lui-meme : sa
    /// chaine survit sur disque, `panmix::is_created` fait foi (meme principe
    /// que `fx::is_created` pour le gate) ; seules ses VALEURS, lues par
    /// `pw-cli`, meritent d'etre memorisees entre deux reconstructions.
    mic_positions: RefCell<HashMap<String, (f32, f32)>>,
    /// Traduisent l'index choisi dans un menu en `node.name`.
    outputs: RefCell<Vec<Device>>,
    inputs: RefCell<Vec<Device>>,
    /// Reglages des effets par micro. La chaine, elle, survit sur disque, et le
    /// profil conserve ces valeurs d'une session a l'autre.
    gate_params: RefCell<HashMap<String, fx::GateParams>>,
    comp_params: RefCell<HashMap<String, fx::CompParams>>,
    eq_params: RefCell<HashMap<String, fx::EqParams>>,
    /// La largeur de l'ecran ne se lit qu'une fois la fenetre POSEE par le systeme
    /// (cf. `fit_screen`) : le drapeau evite de la redemander a chaque image.
    screen_known: Cell<bool>,
    /// Tant que le profil n'est pas applique, ni le temoin de modifications ni
    /// l'enregistrement ne valent quoi que ce soit : l'ecran ne montre pas encore le
    /// pupitre qu'on est en train de remonter.
    applied: Cell<bool>,
    /// Un `pw-record` en cours par tranche (node.name), avec le fichier qu'il
    /// ecrit. Tenu ici et non sur disque : contrairement a un bus ou un
    /// filter-chain, un enregistrement n'a aucun sens a retrouver au demarrage
    /// suivant — il s'arrete avec la session qui l'a lance, volontairement.
    recordings: RefCell<HashMap<String, (std::process::Child, std::path::PathBuf)>>,
    /// Coalesce les appels `pw-cli` du pad XY de l'EQ pendant un drag (~25 Hz) —
    /// sans ca, la cadence brute de la souris sature/lague. `None` = pas de drag
    /// en cours, ou pas encore de premier point.
    eq_drag_last: Cell<Option<std::time::Instant>>,
}

/// Les timers, gardes en vie ici pour toute la duree de l'application.
#[derive(Default)]
struct Timers {
    /// VU-metres, ~25 fps.
    meter: slint::Timer,
    /// Etats des strips et de la matrice, 2 fois par seconde.
    sync: slint::Timer,
    /// Le temps que `pw-loopback` apparaisse.
    new_bus: slint::Timer,
    /// Entre les deux phases de l'application d'un profil.
    apply: slint::Timer,
    /// Le pupitre affiche est-il encore celui du fichier ?
    dirty: slint::Timer,
    /// Apres la creation d'un filter-chain. Un par micro : activer un 2e gate ne
    /// doit pas annuler le cablage en cours du premier.
    gate: RefCell<HashMap<String, slint::Timer>>,
    /// Le pendant de `gate`, pour la matrice de positionnement stereo (bouton
    /// ST) — timer distinct plutot que partage, ces deux chaines pouvant en
    /// theorie etre activees/desactivees coup sur coup independamment.
    pan: RefCell<HashMap<String, slint::Timer>>,
}

pub struct App {
    ui: slint::Weak<AppWindow>,
    /// Elle survit a la fenetre : tant qu'elle est visible, la boucle d'evenements
    /// tourne.
    tray: slint::Weak<TrayIcon>,
    engine: audio::PwEngine,
    models: Models,
    state: State,
    timers: Timers,
}

impl App {
    pub fn start(
        ui: &AppWindow,
        tray: &TrayIcon,
        checks: &crate::preflight::Report,
    ) -> Rc<Self> {
        let app = Rc::new(App {
            ui: ui.as_weak(),
            tray: tray.as_weak(),
            engine: audio::PwEngine::new(),
            models: Models {
                strips: Rc::new(VecModel::default()),
                levels: Rc::new(VecModel::default()),
                levels_r: Rc::new(VecModel::default()),
                matrix: Rc::new(VecModel::default()),
                cols: Rc::new(VecModel::default()),
            },
            state: State::default(),
            timers: Timers::default(),
        });

        ui.set_strips(ModelRc::from(app.models.strips.clone()));
        ui.set_levels(ModelRc::from(app.models.levels.clone()));
        ui.set_levels_r(ModelRc::from(app.models.levels_r.clone()));
        ui.set_matrix_rows(ModelRc::from(app.models.matrix.clone()));
        ui.set_matrix_cols(ModelRc::from(app.models.cols.clone()));

        ui.set_rate_options(options_model(&RATE_OPTS));
        ui.set_buffer_options(options_model(&BUF_OPTS));

        // Une fois pour toutes : installer un paquet en cours de session ne se voit
        // qu'au prochain demarrage, et c'est assez tot.
        ui.set_warning(checks.banner().into());
        ui.set_fx_available(checks.fx_available());
        ui.set_bus_available(checks.bus_available());
        ui.set_engine_tunable(checks.engine_tunable());
        ui.set_recording_available(checks.recording_available());

        // Le champ d'export et le selecteur graphique font partie du pupitre, meme
        // quand ce dernier n'existe pas sur cette machine.
        ui.set_profile_path(persist::default_export_path().into());
        ui.set_file_picker(persist::file_picker().is_some());
        ui.set_app_version(env!("CARGO_PKG_VERSION").into());

        app.refresh_settings();
        app.refresh_outputs();
        app.refresh_inputs();
        app.refresh_mics();

        app.rebuild();
        handlers::wire(&app);
        timers::start(&app);
        // Derniere etape du demarrage : tout ce que l'application du profil touche
        // existe desormais.
        app.apply_profile();
        app
    }

    fn refresh_settings(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let ri = RATE_OPTS.iter().position(|&v| v == audio::forced_rate());
        let qi = BUF_OPTS.iter().position(|&v| v == audio::forced_quantum());
        ui.set_rate_index(ri.unwrap_or(0) as i32);
        ui.set_buffer_index(qi.unwrap_or(0) as i32);
        ui.set_eff_rate(audio::effective_rate());
        ui.set_eff_quantum(audio::effective_quantum());
    }

    /// Transmet a la fenetre la largeur de l'ecran qui la porte.
    ///
    /// La fenetre se dimensionne sur sa rangee, qui peut etre plus large que le
    /// bureau : sans cette borne, une carte a huit sorties pousserait ses derniers
    /// boutons hors de l'ecran. Au-dela, la rangee DEFILE.
    ///
    /// Une seule fois : la fenetre native n'existe pas avant que le systeme ne l'ait
    /// posee, et un bureau ne change pas de taille en cours de session.
    pub(super) fn fit_screen(self: &Rc<Self>) {
        if self.state.screen_known.get() {
            return;
        }
        let Some(ui) = self.ui.upgrade() else { return };
        use slint::winit_030::WinitWindowAccessor;
        let width = ui.window().with_winit_window(|w| {
            w.current_monitor().map(|m| {
                // Moniteur en pixels physiques, fenetre en pixels logiques.
                m.size().width as f32 / w.scale_factor() as f32
            })
        });
        let Some(Some(width)) = width else { return };
        // Une marge : la fenetre a des bords, et le bureau une barre de taches.
        ui.set_screen_width(width - 80.0);
        self.state.screen_known.set(true);
    }

    /// Range la console dans la zone de notification.
    ///
    /// L'appli continue de tourner — l'icone du tray maintient la boucle — mais plus
    /// rien ne l'anime : sans quoi une fenetre invisible interrogerait PipeWire deux
    /// fois par seconde.
    ///
    /// La fenetre n'est PAS cachee ici : l'appelant repond `HideWindow` et c'est
    /// Slint qui la retire. La cacher en plus reviendrait a la detruire au milieu du
    /// traitement de son propre evenement de fermeture.
    pub(super) fn hide_to_tray(self: &Rc<Self>) {
        // Le tiroir FX se referme avec la console : le retrouver ouvert au retour
        // n'aurait pas de sens.
        if let Some(w) = self.ui.upgrade() {
            w.set_fx_open(false);
        }
        timers::stop(self);
        // Arreter les timers ne suffit pas : les flux de mesure continuent de
        // traiter de l'audio sur le thread temps reel (cf. `set_metering`).
        self.engine.set_metering(false);
    }

    /// Rappelle la console depuis la zone de notification.
    pub(super) fn show_from_tray(self: &Rc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let _ = ui.show();
        self.engine.set_metering(true);
        // L'affichage a vieilli : les rafraichissements etaient a l'arret, le
        // graphe a continue.
        timers::start(self);
        self.rebuild();
    }

    /// Les emplacements courants. Un seul point de lecture de l'etat vivant pour
    /// toute la couche applicative : les regles, elles, les recoivent en argument.
    pub(super) fn slots(&self) -> Config {
        crate::profile::slots()
    }
}

/// La valeur 0 s'affiche "Auto".
fn options_model(values: &[i32]) -> ModelRc<SharedString> {
    let labels: Vec<SharedString> = values
        .iter()
        .map(|&v| {
            if v == 0 {
                SharedString::from("Auto")
            } else {
                SharedString::from(v.to_string())
            }
        })
        .collect();
    ModelRc::from(Rc::new(VecModel::from(labels)))
}
