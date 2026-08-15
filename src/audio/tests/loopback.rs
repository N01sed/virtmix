use super::*;

const PW_DUMP: &str = include_str!("../../../tests/fixtures/pw-dump-buses.json");

#[test]
fn seuls_nos_bus_sont_supprimables() {
    // Capture reelle : 5 bus declares dans la conf utilisateur (portes par le
    // demon), 2 sinks materiels (wireplumber), et un seul bus lance par l'appli.
    let buses = parse_owned_buses(PW_DUMP);
    assert_eq!(buses.keys().collect::<Vec<_>>(), vec!["sink.essai-virtmix"]);
}

#[test]
fn les_bus_de_la_conf_utilisateur_sont_intouchables() {
    // Le cas qui compte : ils ressemblent en tout point aux notres (meme
    // prefixe, meme media.class), mais leur processus est le demon audio.
    let buses = parse_owned_buses(PW_DUMP);
    for nom in ["sink.jeux", "sink.discord", "sink.musique", "sink.systeme"] {
        assert!(!buses.contains_key(nom), "{nom} ne doit pas etre supprimable");
    }
    // Et surtout : la sortie A1 elle-meme, dont l'arret couperait tout le son.
    assert!(!buses.contains_key("iD14_Stereo"));
}

#[test]
fn le_cote_lecture_du_loopback_n_est_pas_un_bus() {
    // `playback.sink.essai-virtmix` appartient au meme processus, mais ce n'est
    // pas lui qu'on affiche : le retenir ferait apparaitre le bus deux fois.
    assert!(!parse_owned_buses(PW_DUMP).contains_key("playback.sink.essai-virtmix"));
}

#[test]
fn le_pid_retenu_est_celui_du_processus_loopback() {
    let buses = parse_owned_buses(PW_DUMP);
    let pid = buses["sink.essai-virtmix"];
    // Pas celui du demon, qui porte tous les autres sinks de la capture.
    assert_ne!(pid, 2268);
    assert!(pid > 0);
}

#[test]
fn sortie_illisible_ne_donne_aucun_bus() {
    // pw-dump absent ou tronque : aucun bus supprimable, donc aucun kill.
    assert!(parse_owned_buses("").is_empty());
    assert!(parse_owned_buses("pas du json").is_empty());
    assert!(parse_owned_buses("{}").is_empty());
}

#[test]
fn slugify_cas_courants() {
    assert_eq!(slugify("Musique"), "musique");
    assert_eq!(slugify("Jeux Videos"), "jeux-videos");
    assert_eq!(slugify("  Discord  "), "discord");
}

#[test]
fn slugify_non_ascii_et_ponctuation() {
    // Chaque caractere non alphanumerique ASCII devient un '-' (un seul, meme
    // pour un accentue : on itere sur les chars, pas sur les octets UTF-8),
    // puis les '-' de bord sont retires.
    assert_eq!(slugify("Systeme/Media"), "systeme-media");
    assert_eq!(slugify("Café Bar"), "caf--bar");
    assert_eq!(slugify("Café"), "caf"); // '-' final retire
    assert_eq!(slugify("---"), "");
}

#[test]
fn slugify_stable_sur_un_node_name_pipewire() {
    // C'est ce qui nomme le fichier de conf du gate : il doit rester identique
    // d'un lancement a l'autre, sinon un gate deja cree n'est plus reconnu.
    assert_eq!(
        slugify("alsa_input.usb-Audient_Audient_iD14-00.pro-input-0"),
        "alsa-input-usb-audient-audient-id14-00-pro-input-0"
    );
}

#[test]
fn un_nom_de_bus_a_deux_mots_est_quote() {
    // LE bug attrape en cliquant : sans guillemets, "Musique de fond" devient trois
    // cles dans le dictionnaire SPA-JSON, `pw-loopback` refuse de demarrer, et
    // "+ BUS" ne fait rien du tout — sans le moindre message.
    assert_eq!(quote("Musique de fond"), "\"Musique de fond\"");
    assert_eq!(quote("Jeux"), "\"Jeux\"");
}

#[test]
fn un_nom_ne_peut_pas_refermer_la_chaine() {
    // Le champ accepte n'importe quoi : un guillemet dans le nom ne doit pas
    // pouvoir sortir de la valeur et injecter d'autres proprietes.
    assert_eq!(quote(r#"a" node.name=pirate"#), r#""a\" node.name=pirate""#);
    assert_eq!(quote(r"chemin\retour"), r#""chemin\\retour""#);
    // Les caracteres de controle (un saut de ligne colle depuis ailleurs) sautent.
    assert_eq!(quote("deux\nlignes"), "\"deuxlignes\"");
}

#[test]
fn le_slug_reste_un_identifiant_sur() {
    // Le node.name, lui, n'a pas besoin de guillemets : il est reduit a [a-z0-9-],
    // donc il ne peut rien refermer ni rien injecter.
    assert_eq!(slugify("Musique de fond"), "musique-de-fond");
    // Un caractere ecarte donne un tiret, sans fusionner les suites : "a--node..."
    // et non "a-node...". Ce n'est pas joli, mais c'est le comportement en place —
    // le changer renommerait le nœud de bus deja crees, et leur routage designe ce
    // nom. Ce qui compte ici est qu'il ne reste aucun caractere dangereux.
    let slug = slugify(r#"a" node.name=pirate"#);
    assert_eq!(slug, "a--node-name-pirate");
    assert!(slug.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'));
}
