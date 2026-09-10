//! VirtMix — table de mixage virtuelle pour PipeWire, facon Voicemeeter.
//!
//! Ce fichier ne fait que demarrer : backend Slint, fenetres, puis `app::App`.

mod app;
mod audio;
mod autostart;
mod config;
mod fx;
mod instance;
mod panmix;
mod preflight;
mod profile;
mod routing;
mod update;

slint::include_modules!();


const ICON_RGBA: &[u8] = include_bytes!("../assets/icon-128.rgba");
const ICON_SIZE: u32 = 128;

/// Volontairement minuscule : VirtMix se pilote a l'ecran, la ligne de commande ne
/// sert qu'a dire COMMENT il demarre.
enum Args {
    Normal,
    /// Demarrer range dans la zone de notification.
    Tray,
    /// Tout a deja ete dit sur la sortie standard, il n'y a plus qu'a sortir.
    Done,
}

/// Un argument inconnu n'est PAS ignore en silence : un `.desktop` mal ecrit
/// donnerait sinon une appli qui demarre autrement qu'on le croit.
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

    // AVANT tout le reste : une seconde invocation ne doit toucher ni au graphe, ni
    // au profil, ni meme ouvrir une fenetre — seulement rappeler la console.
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
    // vide qu'on prendrait pour un plantage.
    let checks = preflight::check();
    if checks.is_fatal() {
        return show_preflight(&checks);
    }

    // Avant toute chose : la config porte les emplacements, donc les noms dont
    // depend tout le reste — classification des noeuds, cablage. Le pupitre lui-meme
    // sera remonte par `App::start`, une fois les fenetres pretes.
    profile::init_from_disk();
    profile::resolve_slots(
        &audio::devices::hardware(config::DEFAULT_MIC),
        &profile::routed_sources(),
    );
    audio::vmic::ensure_all(&profile::slots().mics);

    let ui = AppWindow::new()?;

    // Fermer la fenetre range la console au lieu de quitter : c'est cette icone qui
    // maintient alors la boucle d'evenements, et son menu qui porte la vraie sortie.
    // Elle doit rester POSSEDEE ici, l'icone disparaissant avec sa derniere
    // reference.
    let tray = TrayIcon::new()?;
    let tray_ok = tray.show().is_ok();
    tray.set_autostart(autostart::is_enabled());
    ui.set_autostart(autostart::is_enabled());

    // Les fenetres restent possedees ici : l'App n'en garde que des Weak.
    let _app = app::App::start(&ui, &tray, &checks);

    // Le verrou passe a l'ecoute : les invocations suivantes rappellent la console.
    instance::listen(lock, ui.as_weak());

    // Le pupitre se remonte, sans fenetre a chaque ouverture de session. Seulement
    // si l'icone a bien ete posee : sans elle, une fenetre cachee serait une appli
    // qui tourne sans aucun moyen de la rappeler.
    if tray_ok && matches!(mode, Args::Tray) {
        return slint::run_event_loop();
    }

    ui.run()
}

/// Une fenetre qui nomme ce qui manque, et remplace l'appli.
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
