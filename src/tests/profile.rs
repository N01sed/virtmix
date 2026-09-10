use super::*;

use std::path::PathBuf;

use serde_json::json;

use crate::config::{MAX_MICS, MAX_OUTPUTS};

fn gate() -> GateParams {
    GateParams {
        enabled: true,
        threshold_db: -38.0,
        ..GateParams::default()
    }
}

fn strip(node: &str, is_source: bool) -> Strip {
    Strip {
        node: node.to_string(),
        is_source,
        volume: 0.8,
        muted: false,
        channel: 0,
        pan: 0,
        stereo: false,
        pos_l: -1.0,
        pos_r: 1.0,
        outputs: vec![false; MAX_OUTPUTS],
        mics: vec![false; MAX_MICS],
        gate: None,
        comp: None,
        eq: None,
    }
}

/// Une tranche avec ses envois, designes comme dans le fichier ("A1", "B2"...).
fn routed(node: &str, is_source: bool, sends: &[&str]) -> Strip {
    let mut s = strip(node, is_source);
    let (outputs, mics) = parse_sends(Some(&json!(sends)));
    s.outputs = outputs;
    s.mics = mics;
    s
}

fn bus(node: &str) -> Bus {
    Bus {
        node: node.to_string(),
        description: node.to_string(),
    }
}

fn profile(buses: &[Bus], strips: &[Strip]) -> Profile {
    Profile {
        slots: Config {
            mics: vec!["micro-virtuel".into()],
            inputs: vec!["micro-usb".into()],
            outputs: vec!["casque".into()],
        },
        engine: Engine {
            rate: 48000,
            quantum: 512,
        },
        buses: buses.to_vec(),
        strips: strips.to_vec(),
        apps: Vec::new(),
    }
}

fn snapshot(p: &Profile) -> Snapshot {
    Snapshot {
        engine: p.engine,
        buses: p.buses.clone(),
        strips: p.strips.clone(),
        apps: p.apps.clone(),
    }
}

// ---- le format ----

fn comp() -> CompParams {
    CompParams {
        enabled: true,
        threshold_db: -22.0,
        ratio: 4.0,
        ..CompParams::default()
    }
}

fn eq() -> EqParams {
    EqParams {
        enabled: true,
        lo_db: -3.0,
        mid_db: 1.5,
        hi_db: 4.0,
    }
}

#[test]
fn aller_retour_complet() {
    // Tout ce que le pupitre porte doit revenir a l'identique : c'est la promesse
    // du fichier partageable.
    let mut micro = routed("alsa_input.usb", true, &["A1", "B1"]);
    micro.channel = 3;
    micro.pan = -1;
    micro.gate = Some(gate());
    micro.comp = Some(comp());
    micro.eq = Some(eq());
    let p = profile(&[bus("sink.musique")], &[routed("sink.musique", false, &["A2"]), micro]);

    let relu = parse(&to_json(&p)).unwrap();
    assert_eq!(relu, p);
}

#[test]
fn les_envois_s_ecrivent_par_etiquette() {
    // Le fichier se lit et se retouche a la main : "A1", pas [true, false, ...].
    // "B1" est le seul envoi micro possible depuis qu'il n'y a qu'un micro virtuel.
    let s = routed("micro", true, &["A3", "B1"]);
    let texte = to_json(&profile(&[], &[s]));
    assert!(texte.contains("\"A3\""), "{texte}");
    assert!(texte.contains("\"B1\""), "{texte}");
}

#[test]
fn une_etiquette_hors_bornes_est_ignoree() {
    // Un profil venu d'une version qui aurait plus d'emplacements, ou une faute de
    // frappe : on garde ce qui a un sens ici, sans rien casser.
    let (outputs, mics) = parse_sends(Some(&json!(["A1", "A9", "B7", "Z1", "", "A"])));
    assert!(outputs[0]);
    assert_eq!(outputs.iter().filter(|x| **x).count(), 1);
    assert!(!mics.iter().any(|x| *x));
}

#[test]
fn un_ancien_fichier_se_relit_sans_rien_perdre() {
    // v1 : les emplacements seuls. Le pupitre est vide, mais les sorties et les
    // micros — la seule chose que ce fichier savait — sont intacts.
    let p = parse(r#"{"mics":["micro-virtuel"],"outputs":["casque","hdmi"]}"#).unwrap();
    assert_eq!(p.slots.outputs, vec!["casque", "hdmi"]);
    assert_eq!(p.slots.mics, vec!["micro-virtuel"]);
    assert!(p.strips.is_empty() && p.buses.is_empty());
    assert_eq!(p.engine, Engine::default());
}

#[test]
fn un_fichier_illisible_n_est_pas_un_profil_vide() {
    // La distinction qui protege le pupitre : `load` met le fichier de cote au
    // lieu de l'ecraser (cf. `load`).
    assert!(parse("pas du json").is_none());
    assert!(parse("{}").is_some());
}

#[test]
fn une_tranche_sans_noeud_est_jetee() {
    // Le `node.name` est l'identifiant : sans lui, la tranche ne designe rien.
    let p = parse(r#"{"strips":[{"volume":0.5},{"node":"micro","volume":0.5}]}"#).unwrap();
    assert_eq!(p.strips.len(), 1);
    assert_eq!(p.strips[0].node, "micro");
}

#[test]
fn les_champs_absents_prennent_un_defaut_utilisable() {
    let p = parse(r#"{"strips":[{"node":"micro","source":true}]}"#).unwrap();
    let s = &p.strips[0];
    assert_eq!(s.volume, 1.0); // pas 0 : un profil tronque ne rend pas muet
    assert!(!s.muted);
    assert_eq!(s.channel, 0);
    assert!(!s.outputs.iter().any(|x| *x));
    assert!(s.gate.is_none());
}

#[test]
fn les_effets_ne_s_ecrivent_que_sur_une_entree() {
    // Un bus n'a pas de chaine d'effets : lui en ecrire une ferait croire a un
    // reglage la ou il n'y en a pas.
    let mut faux = strip("sink.jeux", false);
    faux.gate = Some(gate());
    faux.comp = Some(comp());
    faux.eq = Some(eq());
    let relu = parse(&to_json(&profile(&[], &[faux]))).unwrap();
    assert!(relu.strips[0].gate.is_none());
    assert!(relu.strips[0].comp.is_none());
    assert!(relu.strips[0].eq.is_none());
}

#[test]
fn le_panoramique_centre_ne_s_ecrit_pas() {
    // C'est le defaut, et la grande majorite des tranches n'en ont pas besoin :
    // l'omettre garde le fichier lisible pour qui ne s'en sert jamais.
    let s = strip("micro", true);
    let texte = to_json(&profile(&[], &[s]));
    assert!(!texte.contains("\"pan\""), "{texte}");
}

#[test]
fn un_profil_d_avant_le_panoramique_se_relit_centre() {
    let p = parse(r#"{"strips":[{"node":"micro","source":true,"channel":2}]}"#).unwrap();
    assert_eq!(p.strips[0].pan, 0);
}

#[test]
fn le_mode_stereo_fait_l_aller_retour_et_s_omet_si_faux() {
    let mut avec = strip("micro", true);
    avec.stereo = true;
    avec.pos_l = -0.5;
    avec.pos_r = 0.75;
    let texte = to_json(&profile(&[], &[avec.clone()]));
    assert!(texte.contains("\"stereo\": true"), "{texte}");
    let relu = parse(&texte).unwrap().strips[0].clone();
    assert!(relu.stereo);
    assert_eq!(relu.pos_l, -0.5);
    assert_eq!(relu.pos_r, 0.75);

    let sans = strip("micro2", true);
    let texte2 = to_json(&profile(&[], &[sans]));
    assert!(!texte2.contains("\"stereo\""), "{texte2}");
    assert!(!texte2.contains("\"posL\""), "{texte2}");
}

#[test]
fn un_profil_d_avant_le_positionnement_stereo_se_relit_gauche_droite() {
    // Sans "posL"/"posR", -1/+1 : l'ancien panoramique dur "gauche a gauche,
    // droite a droite" reste le defaut si `stereo` a ete pose a la main.
    let p = parse(r#"{"strips":[{"node":"micro","source":true,"stereo":true}]}"#).unwrap();
    assert_eq!(p.strips[0].pos_l, -1.0);
    assert_eq!(p.strips[0].pos_r, 1.0);
}

#[test]
fn un_profil_d_avant_l_eq_se_relit() {
    // La section `eq` est absente des fichiers ecrits avant elle : elle vaut "pas
    // d'eq", et le reste de la chaine reste intact.
    let p = parse(
        r#"{"strips":[{"node":"micro","source":true,
             "gate":{"enabled":true,"threshold":-38},
             "comp":{"enabled":true,"ratio":4}}]}"#,
    )
    .unwrap();
    assert!(p.strips[0].eq.is_none());
    assert!(p.strips[0].comp.is_some_and(|c| c.enabled));
}

#[test]
fn un_profil_d_avant_le_compresseur_se_relit() {
    // La section `comp` est absente des fichiers ecrits jusqu'ici : elle vaut
    // "pas de compresseur", et le gate reste intact.
    let p = parse(
        r#"{"strips":[{"node":"micro","source":true,
             "gate":{"enabled":true,"threshold":-38}}]}"#,
    )
    .unwrap();
    assert!(p.strips[0].comp.is_none());
    assert!(p.strips[0].gate.is_some_and(|g| g.enabled));
}

#[test]
fn un_volume_aberrant_est_borne() {
    // Le fichier se retouche a la main, et `wpctl` s'arrete a 1.5.
    let p = parse(r#"{"strips":[{"node":"a","volume":9.0},{"node":"b","volume":-2.0}]}"#).unwrap();
    assert_eq!(p.strips[0].volume, 1.5);
    assert_eq!(p.strips[1].volume, 0.0);
}

// ---- la fusion ----

#[test]
fn un_peripherique_absent_garde_ses_reglages() {
    // LE point de la config dure : debrancher un micro USB une journee ne doit
    // pas coûter son canal, son gate et ses envois. Meme regle que pour une
    // sortie absente.
    let mut micro = routed("alsa_input.usb", true, &["A1", "B1"]);
    micro.channel = 4;
    micro.gate = Some(gate());
    let garde = profile(&[], &[micro.clone()]);

    // Le micro n'est plus la : le releve ne contient que le bus.
    let live = snapshot(&profile(&[], &[strip("sink.musique", false)]));
    let fusionne = merge(&garde, &live);

    assert!(fusionne.strips.contains(&micro));
    assert_eq!(fusionne.strips.len(), 2);
}

#[test]
fn un_reglage_change_ecrase_l_ancien() {
    let avant = profile(&[], &[routed("micro", true, &["A1"])]);
    let apres = snapshot(&profile(&[], &[routed("micro", true, &["A2", "B1"])]));
    let fusionne = merge(&avant, &apres);
    assert_eq!(fusionne.strips.len(), 1);
    assert_eq!(fusionne.strips[0], apres.strips[0]);
}

#[test]
fn un_bus_retire_emmene_sa_tranche() {
    // Les bus sont fabriques par l'appli : un bus absent est un bus supprime, pas
    // un bus debranche. Garder sa tranche laisserait un reglage fantome de plus a
    // chaque bus cree puis jete.
    let avant = profile(
        &[bus("sink.jeux"), bus("sink.musique")],
        &[strip("sink.jeux", false), strip("sink.musique", false)],
    );
    let apres = snapshot(&profile(&[bus("sink.musique")], &[strip("sink.musique", false)]));
    let fusionne = merge(&avant, &apres);

    assert_eq!(fusionne.buses, vec![bus("sink.musique")]);
    assert_eq!(fusionne.strips.len(), 1);
    assert_eq!(fusionne.strips[0].node, "sink.musique");
}

#[test]
fn les_emplacements_ne_viennent_jamais_du_releve() {
    // Les sorties et les micros se reglent dans ⚙, pas dans le graphe : le releve
    // n'a rien a en dire, et ne doit pas pouvoir les effacer.
    let garde = profile(&[], &[]);
    let fusionne = merge(&garde, &Snapshot::default());
    assert_eq!(fusionne.slots, garde.slots);
}

#[test]
fn le_moteur_suit_le_releve() {
    let garde = profile(&[], &[]);
    let live = Snapshot {
        engine: Engine { rate: 96000, quantum: 128 },
        ..Snapshot::default()
    };
    assert_eq!(merge(&garde, &live).engine, live.engine);
}

#[test]
fn une_application_connue_est_mise_a_jour_les_autres_conservees() {
    let garde = Profile {
        apps: vec![
            AppRoute { app: "Firefox".into(), bus: "sink.musique".into() },
            AppRoute { app: "Discord".into(), bus: "sink.voix".into() },
        ],
        ..profile(&[], &[])
    };
    // Firefox a change de bus ; Discord n'est pas lance aujourd'hui.
    let live = Snapshot {
        apps: vec![AppRoute { app: "Firefox".into(), bus: "sink.jeux".into() }],
        ..Snapshot::default()
    };

    let fusionne = merge(&garde, &live);
    assert_eq!(fusionne.apps[0].bus, "sink.jeux");
    assert_eq!(fusionne.apps[1].bus, "sink.voix");
}

#[test]
fn ajuster_les_emplacements_au_materiel_n_est_pas_une_modification() {
    // Le fichier conserve 2 sorties ; `config::resolve` en rend 5 au démarrage
    // (les emplacements sont fixes). Comparer les `Profile` ferait donc passer
    // CHAQUE lancement pour une modification à enregistrer — d'où la comparaison
    // sur le document écrit, où `to_json` retire les emplacements libres de fin.
    let lu = parse(r#"{"outputs":["casque","hdmi"],"mics":["micro-virtuel"]}"#).unwrap();
    let mut ajuste = lu.clone();
    ajuste.slots.outputs.resize(MAX_OUTPUTS, String::new());
    ajuste.slots.mics.resize(MAX_MICS, String::new());

    assert_ne!(ajuste, lu); // les deux états diffèrent...
    assert_eq!(to_json(&ajuste), to_json(&lu)); // ...mais s'écrivent pareil.
}

#[test]
fn un_releve_identique_ne_change_rien() {
    // Ce qui permet de relever toutes les 2 secondes sans user le disque.
    let p = profile(&[bus("sink.jeux")], &[strip("sink.jeux", false)]);
    assert_eq!(merge(&p, &snapshot(&p)), p);
}

#[test]
fn le_volume_est_arrondi_au_millieme() {
    // La precision que `audio::set_volume` ecrit reellement. Sans cet arrondi, le
    // bruit de conversion d'un fader ferait voir un changement a chaque releve.
    assert_eq!(round_volume(0.7412345), 0.741);
    assert_eq!(round_volume(1.0), 1.0);
}

#[test]
fn le_volume_s_ecrit_lisiblement() {
    // Un fader a 70 % doit donner "0.7" dans le fichier, pas les 17 decimales du
    // flottant simple precision le plus proche.
    let mut s = strip("sink.jeux", false);
    s.volume = 0.7;
    let texte = to_json(&profile(&[], &[s.clone()]));
    assert!(texte.contains("\"volume\": 0.7\n"), "{texte}");
    // Et la relecture redonne exactement ce qui a ete releve.
    assert_eq!(parse(&texte).unwrap().strips[0].volume, s.volume);
}

// ---- le chemin ----

#[test]
fn le_tilde_est_developpe() {
    // `HOME` est lu, jamais ecrit : le modifier ici toucherait les autres tests,
    // qui tournent dans le meme processus.
    let home = std::env::var("HOME").unwrap_or_default();
    assert_eq!(expand("~/profil.json"), PathBuf::from(&home).join("profil.json"));
    assert_eq!(expand("/tmp/profil.json"), PathBuf::from("/tmp/profil.json"));
    // Un "~" qui n'est pas en tete de chemin n'en est pas un.
    assert_eq!(expand("profils/~x.json"), PathBuf::from("profils/~x.json"));
    // Les espaces autour d'un chemin tape a la main sont sans consequence.
    assert_eq!(expand("  /tmp/p.json  "), PathBuf::from("/tmp/p.json"));
}

// ---- Le ménage des réglages hors ligne ----

#[test]
fn oublier_une_tranche_emmene_ses_applications() {
    // Le bus supprimé laissait aussi les applications qui y jouaient : les garder
    // ferait réapparaître un routage vers un nœud qui n'existe plus.
    let p = Profile {
        strips: vec![strip("sink.jeux", false), strip("micro", true)],
        apps: vec![
            AppRoute { app: "Steam".into(), bus: "sink.jeux".into() },
            AppRoute { app: "Firefox".into(), bus: "sink.musique".into() },
        ],
        ..profile(&[], &[])
    };
    // Sur le profil lui-même, jamais sur l'état vivant : ces tests tournent en
    // parallèle et se marchaient dessus par le `static PROFILE`.
    let mut p = p;

    // `sink.jeux` n'est plus là ; `micro` si.
    assert_eq!(
        p.absent_strips(&["micro".to_string()]),
        vec!["sink.jeux".to_string()]
    );
    p.forget_strips(&["sink.jeux".to_string()]);

    assert_eq!(p.strips.len(), 1);
    assert_eq!(p.strips[0].node, "micro");
    assert_eq!(p.apps.len(), 1);
    assert_eq!(p.apps[0].app, "Firefox");
}

#[test]
fn rien_n_est_hors_ligne_quand_tout_est_la() {
    let p = Profile {
        strips: vec![strip("micro", true)],
        ..profile(&[], &[])
    };
    assert!(p.absent_strips(&["micro".to_string()]).is_empty());
}
