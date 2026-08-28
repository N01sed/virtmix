use super::*;

const PW_LINK_L: &str = include_str!("../../../tests/fixtures/pw-link-l.txt");

const MIC: &str = "alsa_input.usb-Audient_Audient_iD14-00.pro-input-0";

fn candidates() -> Vec<String> {
    ["micro-virtuel", "iD14_Stereo", "alsa_output.platform-snd_aloop.0.analog-stereo"]
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn les_destinations_du_filter_chain_se_relevent_avant_suppression() {
    // Sur une vraie capture : le micro est gate et n'alimente que le micro
    // virtuel. C'est cette liste qu'il faut rebrancher sur le micro brut apres
    // la suppression — sinon le micro devient muet partout.
    let links = crate::audio::links::parse_graph_links(PW_LINK_L);
    let dests = dests_among(&fx_node(MIC), &links, &candidates());
    assert_eq!(dests, vec!["micro-virtuel".to_string()]);
}

#[test]
fn regarder_le_micro_brut_ne_donnerait_rien() {
    // Le pendant du test precedent, sur un graphe ou tout passe par le gate :
    // le micro brut n'alimente plus personne. C'est pour ca que la suppression
    // interroge `fx.<micro>` et non le micro — sinon elle ne trouverait aucune
    // destination a rebrancher, et le micro deviendrait muet partout.
    let links: std::collections::HashSet<(String, String)> = [
        (fx_node(MIC), "micro-virtuel".to_string()),
        (fx_node(MIC), "iD14_Stereo".to_string()),
    ]
    .into_iter()
    .collect();
    assert!(dests_among(MIC, &links, &candidates()).is_empty());
    assert_eq!(
        dests_among(&fx_node(MIC), &links, &candidates()),
        vec!["micro-virtuel".to_string(), "iD14_Stereo".to_string()]
    );
}

#[test]
fn une_sortie_non_alimentee_n_est_pas_retenue() {
    let links = crate::audio::links::parse_graph_links(PW_LINK_L);
    let dests = dests_among(&fx_node(MIC), &links, &candidates());
    assert!(!dests.contains(&"iD14_Stereo".to_string()));
}
