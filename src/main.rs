//! VirtMix — table de mixage virtuelle pour PipeWire, facon Voicemeeter.
//!
//! Ce fichier ne fait que demarrer : backend Slint, fenetres, puis `app::App`.
//! Le reste vit dans `app` (modeles, callbacks, timers), `routing` (d'ou part le
//! signal d'un strip), `audio` (tout ce qui parle a PipeWire), `fx` (noise gate),
//! `profile` (la configuration dure : tout le pupitre, dans un fichier),
//! `config` (sorties et micros choisis) et `preflight` (ce que la machine doit
//! fournir).

mod app;
mod audio;
mod autostart;
mod config;
mod fx;
mod instance;
mod preflight;
mod profile;
mod routing;
mod update;

slint::include_modules!();


const ICON_RGBA: &[u8] = include_bytes!("../assets/icon-128.rgba");
const ICON_SIZE: u32 = 128;

/// Les arguments reconnus. Volontairement minuscule : VirtMix se pilote a l'ecran,
/// la ligne de commande ne sert qu'a dire COMMENT il demarre.
enum Args {
    /// Demarrage normal, fenetre ouverte.
    Normal,
    /// `--tray` : demarrer range dans la zone de notification (ce que pose le
    /// lancement automatique).
    Tray,
    /// `--help` / `--version`, ou un argument inconnu : on a deja tout dit sur la
    /// sortie standard, il n'y a plus qu'a sortir.
    Done,
}

/// Lit les arguments. Un argument inconnu n'est PAS ignore en silence : le lancer
/// depuis un `.desktop` mal ecrit donnerait sinon une appli qui demarre en faisant
/// autre chose que ce qu'on croit.
fn parse_args(args: &[String]) -> Args {
    match args.iter().map(String::as_str).find(|a| a.starts_with('-')) {
        None => Args::Normal,
        Some("--tray") => Args::Tray,
        Some("--version" | "-V") => {
            println!("virtmix {}", env!("CARGO_PKG_VERSION"));
            Args::Done
        }
        Some("--help" | "-h") => {
            print!("{HELP}");
            Args::Done
        }
        Some(autre) => {
            eprintln!("virtmix : argument inconnu « {autre} »\n");
            print!("{HELP}");
            Args::Done
        }
    }
}

const HELP: &str = "\
VirtMix — table de mixage virtuelle pour PipeWire.

Usage : virtmix [OPTION]

  --tray        demarrer range dans la zone de notification, sans ouvrir la
                fenetre. Le pupitre est quand meme remonte (bus, volumes,
                effets, routage). C'est ce qu'utilise « Demarrer avec la
                session ».
  -h, --help    afficher ceci
  -V, --version afficher la version

Tout le reste se regle dans l'application. La configuration vit dans
~/.config/virtmix/config.json et ne s'ecrit que sur ENREGISTRER.
";

fn main() -> Result<(), slint::PlatformError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = parse_args(&args);
    if let Args::Done = mode {
        return Ok(());
    }

    // Un seul VirtMix a la fois, et AVANT tout le reste : une seconde invocation ne
    // doit toucher ni au graphe audio, ni au profil, ni meme ouvrir une fenetre.
    // Elle se contente de faire revenir la console deja lancee.
    let Some(lock) = instance::claim() else {
        return Ok(());
    };

    use slint::winit_030::winit;
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .with_winit_window_attributes_hook(move |attrs| {
            let icon = winit::window::Icon::from_rgba(ICON_RGBA.to_vec(), ICON_SIZE, ICON_SIZE).ok();
            attrs.with_window_icon(icon)
        })
        .select()?;

    // Sans PipeWire ni les outils de base, la fenetre principale serait un panneau
    // vide et muet qu'on prendrait pour un plantage : on dit ce qui manque et on
    // s'arrete la.
    let checks = preflight::check();
    if checks.is_fatal() {
        return show_preflight(&checks);
    }

    // La config enregistree est reprise avant toute chose : c'est elle qui porte
    // les emplacements A/B, et donc les noms dont depend tout le reste
    // (classification des noeuds, cablage). Le pupitre lui-meme — bus, volumes,
    // gates, routage — sera remonte par `App::start`, une fois les fenetres pretes.
    // C'est la seule lecture du fichier ; les ecritures attendent ENREGISTRER.
    profile::init_from_disk();
    config::init(&audio::devices::outputs(), &audio::devices::default_output());
    audio::vmic::ensure_all(&config::mics());

    let ui = AppWindow::new()?;
    let gate_win = GateWindow::new()?;
    gate_win.hide()?; // cachee tant qu'on n'a pas clique sur "GATE" d'un micro

    // L'icone de la zone de notification, façon Voicemeeter : fermer la fenetre
    // range la console au lieu de quitter. C'est elle qui maintient alors la boucle
    // d'evenements en vie, et son menu qui porte la vraie sortie.
    //
    // Elle doit rester POSSEDEE ici : l'icone disparait du bureau des que la
    // derniere reference tombe.
    let tray = TrayIcon::new()?;
    let tray_ok = tray.show().is_ok();
    tray.set_autostart(autostart::is_enabled());

    // Les fenetres restent possedees ici : l'App n'en garde que des Weak.
    let _app = app::App::start(&ui, &gate_win, &tray, &checks);

    // Le verrou passe a l'ecoute : les invocations suivantes rappelleront la console.
    instance::listen(lock, ui.as_weak());

    // `--tray` (ce que pose le lancement automatique) : demarrer range. Le pupitre
    // se remonte, sans fenetre qui s'ouvre a chaque ouverture de session.
    //
    // Seulement si l'icone a bien ete posee : sans elle, une fenetre cachee serait
    // une appli qui tourne sans aucun moyen de la rappeler.
    if tray_ok && matches!(mode, Args::Tray) {
        return slint::run_event_loop();
    }

    ui.run()
}

/// Le cas fatal : une fenetre qui nomme ce qui manque. Elle remplace l'appli.
fn show_preflight(checks: &preflight::Report) -> Result<(), slint::PlatformError> {
    let w = PreflightWindow::new()?;
    w.set_message(checks.fatal_text().into());
    w.on_quit({
        let w = w.as_weak();
        move || {
            if let Some(w) = w.upgrade() {
                let _ = w.hide();
            }
        }
    });
    w.run()
}
