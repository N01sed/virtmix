use super::*;

fn fichiers(v: &[&str]) -> Vec<String> {
    v.iter().map(ToString::to_string).collect()
}

#[test]
fn la_conf_d_un_ancien_micro_est_retiree() {
    // La limitation n°1 : changer `mic` laissait les deux confs, donc deux
    // micros virtuels au demarrage suivant.
    let f = fichiers(&["60-virtmix-ancien.conf", "60-virtmix-nouveau.conf"]);
    assert_eq!(
        stale_confs(&f, &fichiers(&["60-virtmix-nouveau.conf"])),
        vec!["60-virtmix-ancien.conf"]
    );
}

#[test]
fn la_conf_du_micro_courant_ne_l_est_jamais() {
    let f = fichiers(&["60-virtmix-courant.conf"]);
    assert!(stale_confs(&f, &fichiers(&["60-virtmix-courant.conf"])).is_empty());
}

#[test]
fn plusieurs_micros_configures_sont_tous_gardes() {
    // B1, B2, B3 actifs en meme temps : aucun des trois n'est jete.
    let f = fichiers(&[
        "60-virtmix-b1.conf",
        "60-virtmix-b2.conf",
        "60-virtmix-b3.conf",
        "60-virtmix-orphelin.conf",
    ]);
    let garder = fichiers(&["60-virtmix-b1.conf", "60-virtmix-b2.conf", "60-virtmix-b3.conf"]);
    assert_eq!(stale_confs(&f, &garder), vec!["60-virtmix-orphelin.conf"]);
}

#[test]
fn on_ne_touche_a_rien_qui_ne_soit_a_nous() {
    // On supprime dans `~/.config/pipewire/pipewire.conf.d`, un repertoire ou
    // l'utilisateur met ses propres confs. Le prefixe est le seul titre de
    // propriete dont on dispose.
    let f = fichiers(&[
        "10-mon-sink.conf",
        "60-autre-appli-bidule.conf",
        "virtmix-note.txt",
        "60-virtmix-ancien.conf.bak",
        "60-virtmix-ancien.conf",
    ]);
    assert_eq!(
        stale_confs(&f, &fichiers(&["60-virtmix-courant.conf"])),
        vec!["60-virtmix-ancien.conf"]
    );
}

#[test]
fn la_conf_porte_le_nom_demande() {
    let conf = build_conf("mon-micro", "Mon Micro");
    assert!(conf.contains("node.name        = \"mon-micro\""));
    assert!(conf.contains("media.class      = \"Audio/Source/Virtual\""));
}

// ------------------------------------------------- decharger un micro orphelin

/// Le format de `pactl list short modules` : id, nom du module, arguments, tabules.
fn listing(lignes: &[&str]) -> String {
    lignes.join("\n")
}

const NOTRE_DESC: &str = "sink_properties=node.description=\"Micro Virtuel (VirtMix)\"";

#[test]
fn un_micro_virtuel_renomme_libere_son_ancien_noeud() {
    // Le defaut signale : B1 s'appelait `loopback`, il s'appelle maintenant
    // `micro-virtuel`. L'ancien noeud restait charge et continuait d'apparaitre
    // dans la liste des micros de toutes les applications — sans que rien ne
    // l'alimente.
    let l = listing(&[
        &format!("536870918\tmodule-null-sink\tmedia.class=Audio/Source/Virtual sink_name=loopback channel_map=front-left,front-right {NOTRE_DESC}"),
        &format!("536870920\tmodule-null-sink\tmedia.class=Audio/Source/Virtual sink_name=micro-virtuel channel_map=front-left,front-right {NOTRE_DESC}"),
    ]);
    assert_eq!(stale_modules(&l, &["micro-virtuel"]), vec!["536870918"]);
}

#[test]
fn on_ne_decharge_que_ce_que_l_appli_a_charge() {
    // `unload-module` casse le son de qui s'en sert. Notre description est le seul
    // titre de propriete dont on dispose : un null-sink pose a la main, ou par une
    // autre application, ne nous regarde pas — meme s'il est en Source/Virtual et
    // meme si son nom ne figure dans aucun emplacement.
    let l = listing(&[
        "536870915\tmodule-stream-restore\t",
        "536870916\tmodule-null-sink\tmedia.class=Audio/Source/Virtual sink_name=obs-virtual channel_map=front-left,front-right",
        "536870917\tmodule-null-sink\tsink_name=mon-puits-a-moi",
        &format!("536870919\tmodule-loopback\tsink_name=orphelin {NOTRE_DESC}"),
    ]);
    assert!(stale_modules(&l, &[]).is_empty());
}

#[test]
fn tous_les_emplacements_configures_sont_gardes() {
    let l = listing(&[
        &format!("1\tmodule-null-sink\tsink_name=b1 {NOTRE_DESC}"),
        &format!("2\tmodule-null-sink\tsink_name=b2 {NOTRE_DESC}"),
        &format!("3\tmodule-null-sink\tsink_name=vieux-b3 {NOTRE_DESC}"),
    ]);
    assert_eq!(stale_modules(&l, &["b1", "b2"]), vec!["3"]);
}

#[test]
fn un_listing_illisible_ne_decharge_rien() {
    // Regle de `cmd` : une sortie vide ou tronquee vaut l'etat neutre. Ici le
    // neutre, c'est ne rien defaire.
    assert!(stale_modules("", &[]).is_empty());
    assert!(stale_modules("536870918\tmodule-null-sink", &[]).is_empty());
}
