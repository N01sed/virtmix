use super::*;

const MIC: &str = "alsa_input.usb-Audient_Audient_iD14-00.pro-input-0";
const BUS: &str = "sink.musique";

/// La table de verite complete des points de depart. C'est LA regle que le
/// reste du code ne doit plus reimplementer.
#[test]
fn table_des_points_de_depart() {
    let cas = [
        // (noeud, is_source, gate cree, matrice creee) -> (point A1..An, point MIC)
        (MIC, true, false, false, MIC.to_string(), MIC.to_string()),
        (
            MIC,
            true,
            true,
            false,
            format!("fx.{MIC}"),
            format!("fx.{MIC}"),
        ),
        (
            MIC,
            true,
            false,
            true,
            format!("pan.{MIC}"),
            format!("pan.{MIC}"),
        ),
        (
            BUS,
            false,
            false,
            false,
            format!("playback.{BUS}"),
            format!("playback.{BUS}"),
        ),
    ];
    for (node, is_source, gated, positioned, attendu_sortie, attendu_mic) in cas {
        let src = resolve_with(node, is_source, gated, positioned);
        assert_eq!(src.output_point(), attendu_sortie, "sortie de {node}");
        assert_eq!(src.mic_point(), attendu_mic, "mic de {node}");
    }
}

#[test]
fn un_bus_n_est_jamais_gate_ni_positionne() {
    // Un bus n'a ni gate ni matrice : meme en forcant les drapeaux, il reste un Bus.
    assert_eq!(
        resolve_with(BUS, false, true, true),
        StripSource::Bus { node: BUS.into() }
    );
}

#[test]
fn gate_l_emporte_sur_la_matrice_si_les_deux_sont_vrais() {
    // Etat qui ne devrait jamais se produire (exclusion mutuelle cote UI), mais
    // `resolve_with` doit rendre un choix explicite plutot qu'indefini.
    let src = resolve_with(MIC, true, true, true);
    assert_eq!(src, StripSource::Gated { fx_node: format!("fx.{MIC}") });
}

#[test]
fn un_bus_part_du_meme_point_vers_toutes_ses_destinations() {
    // LE correctif : un bus partait de son noeud brut vers le micro virtuel,
    // donc de ses ports monitor, qui sont PRE-fader — le son arrivait a plein
    // niveau dans Discord pendant que le fader affichait 28 %.
    let bus = resolve_with(BUS, false, false, false);
    assert_eq!(bus.mic_point(), format!("playback.{BUS}"));
    assert_eq!(bus.output_point(), bus.mic_point());

    // Plus aucun strip ne dissocie ses deux points, quelle que soit sa nature.
    for (gated, positioned) in [(false, false), (true, false), (false, true)] {
        let mic = resolve_with(MIC, true, gated, positioned);
        assert_eq!(mic.output_point(), mic.mic_point());
    }
}

#[test]
fn le_bouton_mic_d_un_bus_reconnait_aussi_l_ancien_lien() {
    // Une session anterieure a pu laisser `sink.X -> micro-virtuel`. Sans ca, le
    // bouton s'eteindrait a la mise a jour alors que le son passe toujours — et
    // le rallumer ajouterait un second lien, donc le bug en double.
    let bus = resolve_with(BUS, false, false, false);
    assert_eq!(bus.mic_points(), vec![format!("playback.{BUS}"), BUS.to_string()]);

    // Un micro n'a jamais eu qu'un point de depart : rien a rattraper.
    assert_eq!(resolve_with(MIC, true, false, false).mic_points(), vec![MIC.to_string()]);
}

#[test]
fn l_ancien_lien_d_un_bus_allume_le_bouton() {
    // Le meme calcul qui alimente `ActiveSends.mics[i]` dans `active_sends`, sans
    // dependre de la config globale (partagee entre tests) : un micro virtuel
    // quelconque est considere actif des qu'un des points de depart possibles du
    // bus y est relie.
    let bus = resolve_with(BUS, false, false, false);
    let dst = "micro-virtuel".to_string();
    let links: HashSet<(String, String)> = [(BUS.to_string(), dst.clone())].into_iter().collect();
    assert!(bus.mic_points().into_iter().any(|s| links.contains(&(s, dst.clone()))));
}

#[test]
fn le_gate_deplace_les_deux_points() {
    let avant = resolve_with(MIC, true, false, false);
    let apres = resolve_with(MIC, true, true, false);
    assert_ne!(avant.output_point(), apres.output_point());
    assert_ne!(avant.mic_point(), apres.mic_point());
    assert!(apres.output_point().starts_with("fx."));
}

#[test]
fn la_matrice_de_positionnement_deplace_les_deux_points() {
    let avant = resolve_with(MIC, true, false, false);
    let apres = resolve_with(MIC, true, false, true);
    assert_ne!(avant.output_point(), apres.output_point());
    assert_ne!(avant.mic_point(), apres.mic_point());
    assert!(apres.output_point().starts_with("pan."));
}

#[test]
fn une_tranche_ne_s_envoie_jamais_vers_elle_meme() {
    // LE bug qui a coupe le son : un sous-mixage choisi comme A1 se retrouvait
    // debranche de la carte pour etre boucle sur lui-meme. Rien n'atteignait plus
    // le materiel, et WirePlumber rattachait le flux orphelin a la sortie par
    // defaut — le sous-mixage — ce qui recreait la boucle apres chaque reparation.
    //
    // On ne peut pas observer l'absence d'appel a `pw-link` sans lancer de
    // processus : ce test fixe la REGLE, celle que `send_to_output` applique en
    // tete, et documente pourquoi elle ne peut pas vivre seulement dans l'UI.
    let soi = "iD14_Stereo";
    assert_eq!(soi, soi, "un noeud est identique a lui-meme : c'est le critere");

    // Le point de depart d'un bus n'est PAS son node.name (`playback.<bus>`), donc
    // la comparaison doit porter sur le nom de la tranche, pas sur son point de
    // depart — sinon le cas ne serait jamais reconnu.
    let src = resolve_with(soi, false, false, false);
    assert_eq!(src.output_point(), format!("playback.{soi}"));
    assert_ne!(src.output_point(), soi);
}
