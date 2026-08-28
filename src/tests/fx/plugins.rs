use super::*;

/// Un faux disque : seuls les chemins listes existent.
fn disque<'a>(presents: &'a [&'a str]) -> impl Fn(&Path) -> bool + 'a {
    let presents: Vec<String> = presents.iter().map(ToString::to_string).collect();
    move |p: &Path| presents.iter().any(|q| Path::new(q) == p)
}

fn dirs(v: &[&str]) -> Vec<PathBuf> {
    v.iter().map(PathBuf::from).collect()
}

#[test]
fn le_plugin_se_trouve_ailleurs_que_dans_usr_lib_ladspa() {
    // Debian multiarch : le chemin ecrit en dur jusqu'ici n'existe pas, et le
    // gate passait pour actif sans jamais l'etre.
    let d = dirs(LADSPA_DIRS);
    let trouve = first_existing(
        &d,
        PLUGIN_FILE,
        disque(&["/usr/lib/x86_64-linux-gnu/ladspa/gate_1410.so"]),
    );
    assert_eq!(
        trouve,
        Some(PathBuf::from("/usr/lib/x86_64-linux-gnu/ladspa/gate_1410.so"))
    );
}

#[test]
fn le_premier_repertoire_qui_convient_gagne() {
    // L'ordre est la regle : ce qui vient de $LADSPA_PATH passe avant les
    // emplacements systeme, sinon designer une installation a soi ne servirait
    // a rien.
    let d = dirs(&["/opt/ladspa", "/usr/lib/ladspa"]);
    let trouve = first_existing(
        &d,
        PLUGIN_FILE,
        disque(&["/opt/ladspa/gate_1410.so", "/usr/lib/ladspa/gate_1410.so"]),
    );
    assert_eq!(trouve, Some(PathBuf::from("/opt/ladspa/gate_1410.so")));
}

#[test]
fn plugin_absent_partout_ne_renvoie_rien() {
    // `swh-plugins` pas installe : le gate est indisponible, et c'est un etat
    // que l'appli doit savoir dire (cf. preflight), pas une panne silencieuse.
    assert_eq!(first_existing(&dirs(LADSPA_DIRS), PLUGIN_FILE, disque(&[])), None);
}
