use crate::audio;
use std::path::{Path, PathBuf};
use std::process::Command;

/// La bibliotheque LADSPA qui porte le gate (paquet `swh-plugins`).
pub const PLUGIN_FILE: &str = "gate_1410.so";

/// Celle qui porte le compresseur — **la version MONO de SC4**.
///
/// `sc4_1882` est stereo : le brancher dans une chaine mono (nos filter-chains le
/// sont, cf. `build_conf`) laisserait une entree et une sortie dans le vide. Meme
/// paquet que le gate, donc rien de plus a installer.
pub const COMP_PLUGIN_FILE: &str = "sc4m_1916.so";

/// Ou chercher les plugins LADSPA quand `$LADSPA_PATH` ne dit rien.
///
/// Le chemin etait ecrit en dur (`/usr/lib/ladspa`), et il est FAUX sur la moitie
/// des distributions : une Debian multiarch recente les met dans
/// `/usr/lib/<triplet>/ladspa`, Fedora dans `/usr/lib64/ladspa`. Le gate y devenait
/// un bouton qui s'allume sans rien faire.
const LADSPA_DIRS: &[&str] = &[
    "/usr/lib/ladspa",
    "/usr/lib/x86_64-linux-gnu/ladspa",
    "/usr/lib/aarch64-linux-gnu/ladspa",
    "/usr/lib64/ladspa",
    "/usr/local/lib/ladspa",
];

/// Ou se trouve un plugin LADSPA sur CETTE machine, ou `None` s'il n'y est pas.
///
/// `None` n'est pas une erreur : c'est un effet indisponible, que `preflight`
/// signale et que l'UI grise. Le reste de l'appli fonctionne sans.
pub fn plugin_path_of(file: &str) -> Option<PathBuf> {
    first_existing(&search_dirs(), file, |p| p.exists())
}

/// Le plugin du gate. Raccourci historique, garde parce que `preflight` en fait la
/// question de reference : les deux effets viennent du meme paquet.
pub fn plugin_path() -> Option<PathBuf> {
    plugin_path_of(PLUGIN_FILE)
}

/// `$LADSPA_PATH` d'abord — c'est la variable que le standard LADSPA definit, et
/// la seule facon pour un utilisateur de designer une installation hors des
/// chemins systeme — puis les emplacements usuels.
fn search_dirs() -> Vec<PathBuf> {
    let env = std::env::var("LADSPA_PATH").unwrap_or_default();
    env.split(':')
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .chain(LADSPA_DIRS.iter().map(PathBuf::from))
        .collect()
}

/// Le premier `dir/file` qui existe. Le predicat d'existence est injecte : c'est
/// l'ordre de recherche qui se trompe, pas l'acces disque, et c'est donc lui qu'on
/// teste.
fn first_existing(
    dirs: &[PathBuf],
    file: &str,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    dirs.iter()
        .map(|d| d.join(file))
        .find(|p| exists(p))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GateParams {
    pub enabled: bool,
    pub threshold_db: f32, // -60..0, seuil d'ouverture
    pub attack_ms: f32,    // 2..500, vitesse d'ouverture
    pub hold_ms: f32,      // 2..4000, maintien ouvert apres passage sous le seuil
    pub decay_ms: f32,     // 2..4000, vitesse de fermeture
    pub range_db: f32,     // -90..0, attenuation appliquee porte fermee
    pub lf_hz: f32,        // passe-haut sur le signal de DETECTION
    pub hf_hz: f32,        // passe-bas sur le signal de detection
}

impl Default for GateParams {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_db: -40.0,
            attack_ms: 20.0,
            hold_ms: 200.0,
            decay_ms: 200.0,
            range_db: -60.0,
            lf_hz: 80.0,
            hf_hz: 15_000.0,
        }
    }
}

/// Jusqu'ou le seuil du compresseur peut descendre.
///
/// **Plus bas que ce que le plugin DECLARE** (-30 dB), et c'est delibere. Les
/// bornes LADSPA sont consultatives : le filter-chain de PipeWire ne les applique
/// pas, et SC4 calcule juste bien en dessous. Verifie en pilotant le plugin hors
/// PipeWire, signal sinusoidal, taux 4:1 :
///
/// | signal | seuil | sortie attendue | sortie mesuree |
/// |---|---|---|---|
/// | -20 dB | -60 dB | -50 dB | **-50,1 dB** |
/// | -40 dB | -60 dB | -55 dB | **-55,2 dB** |
///
/// A -30 dB, un micro un peu discret ne franchit jamais le seuil : le compresseur
/// est actif et ne fait rien, ce qui est exactement le genre de commande inerte que
/// ce projet s'interdit.
pub const COMP_THRESHOLD_MIN: f32 = -60.0;

/// Reglages du compresseur (SC4 mono).
///
/// Les bornes en commentaire sont celles que le plugin DECLARE, relevees dans son
/// descripteur LADSPA. Contrairement au gate, aucune n'est une fraction du taux
/// d'echantillonnage : il n'y a pas ici de piege equivalent a `key_bounds`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompParams {
    pub enabled: bool,
    pub threshold_db: f32, // COMP_THRESHOLD_MIN..0, au-dessus de quoi on compresse
    pub ratio: f32,        // 1..20, 1 = aucune compression
    pub attack_ms: f32,    // 1.5..400
    pub release_ms: f32,   // 2..800
    pub knee_db: f32,      // 1..10, douceur du coude
    pub makeup_db: f32,    // 0..24, gain de rattrapage
}

impl Default for CompParams {
    /// Un reglage de voix : compression douce, coude progressif, rattrapage modere.
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_db: -18.0,
            ratio: 3.0,
            attack_ms: 10.0,
            release_ms: 150.0,
            knee_db: 3.0,
            makeup_db: 6.0,
        }
    }
}

/// Bornes reelles des deux filtres de detection, en Hz.
///
/// **Le piege du plugin.** `gate_1410` declare ces deux ports avec
/// `LADSPA_HINT_SAMPLE_RATE` : les bornes annoncees (0,0007..0,1 et 0,005..0,49)
/// sont des FRACTIONS du taux d'echantillonnage, pas des Hz. Le filter-chain de
/// PipeWire les prend telles quelles pour initialiser les ports, ce qui donne un
/// passe-bas de detection a **0,49 Hz** : le detecteur ne voit plus aucun son, la
/// porte ne s'ouvre jamais, et le micro reste muet quoi qu'on dise. C'est pour ca
/// que ces deux valeurs doivent etre ecrites explicitement, jamais laissees au
/// defaut du plugin.
pub fn key_bounds(rate: i32) -> (f32, f32, f32, f32) {
    let sr = if rate > 0 { rate as f32 } else { 48_000.0 };
    (
        0.0007 * sr, // LF min
        0.1 * sr,    // LF max
        0.005 * sr,  // HF min
        0.49 * sr,   // HF max
    )
}

/// En dessous de quoi une valeur lue n'est pas une frequence audio mais la
/// fraction brute laissee par le filter-chain — donc un port jamais regle.
const HZ_PLANCHER: f32 = 20.0;

/// Ramene les deux filtres de detection dans les bornes reelles du plugin.
///
/// Ces bornes bougent avec le taux d'echantillonnage : a 192 kHz le coupe-bas ne
/// descend pas sous 134 Hz, alors qu'a 44,1 kHz il descend a 31 Hz. Aucun defaut
/// fixe n'est donc valable partout — on borne au moment d'ecrire, plutot que de
/// faire dependre les defauts d'un reglage moteur qui peut changer apres coup.
fn clamp_key(p: &GateParams, rate: i32) -> (f32, f32) {
    let (lf_min, lf_max, hf_min, hf_max) = key_bounds(rate);
    (
        p.lf_hz.clamp(lf_min, lf_max),
        p.hf_hz.clamp(hf_min, hf_max),
    )
}

/// Noeud de sortie du filter-chain d'un micro (mono, une fois le gate cree pour lui).
pub fn fx_node(node_name: &str) -> String {
    format!("fx.{node_name}")
}

fn capture_node(node_name: &str) -> String {
    format!("capture.fx.{node_name}")
}

fn conf_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join(".config/pipewire/filter-chain.conf.d")
}

fn conf_path(node_name: &str) -> PathBuf {
    conf_dir().join(format!("virtmix-gate-{}.conf", audio::slugify(node_name)))
}

/// Le filter-chain de ce micro a-t-il deja ete cree (fichier de conf present) ?
pub fn is_created(node_name: &str) -> bool {
    conf_path(node_name).exists()
}

/// Le fragment de conf du filter-chain : la CHAINE d'effets du micro.
///
/// Deux plugins en serie, dans l'ordre qui a un sens : **gate puis compresseur**.
/// L'inverse remonterait le bruit de fond entre les phrases avant que le gate ne le
/// coupe, et le gate deciderait sur un signal deja nivele — son seuil n'aurait plus
/// de rapport avec ce qu'on entend.
///
/// Les deux sont toujours ecrits, meme inutilises : chacun se neutralise par ses
/// propres reglages (bypass pour le gate, ratio 1:1 pour le compresseur), ce qui
/// evite de redemarrer le service pour en activer un.
///
/// `inputs` / `outputs` sont explicites plutot que deduits des ports libres : la
/// chaine a deux nœuds, autant nommer ses extremites.
///
/// Les chemins des plugins sont des PARAMETRES : ils dependent de la machine
/// (cf. `plugin_path_of`), pas de ce fichier.
fn build_conf(node_name: &str, gate: &Path, comp: &Path) -> String {
    let gate = gate.display();
    let comp = comp.display();
    format!(
        r#"context.modules = [
    {{ name = libpipewire-module-filter-chain
        args = {{
            node.description = "fx.{node_name}"
            media.name = "fx.{node_name}"
            filter.graph = {{
                nodes = [
                    {{
                        type = ladspa
                        name = gate
                        plugin = {gate}
                        label = gate
                    }}
                    {{
                        type = ladspa
                        name = comp
                        plugin = {comp}
                        label = sc4m
                    }}
                ]
                links = [
                    {{ output = "gate:Output" input = "comp:Input" }}
                ]
                inputs = [ "gate:Input" ]
                outputs = [ "comp:Output" ]
            }}
            capture.props = {{
                node.name = "capture.fx.{node_name}"
                node.passive = true
                node.autoconnect = false
                audio.channels = 1
            }}
            playback.props = {{
                node.name = "fx.{node_name}"
                node.autoconnect = false
                audio.channels = 1
            }}
        }}
    }}
]
"#
    )
}

/// Ecrit la conf du filter-chain de ce micro (si pas deja fait) et redemarre le
/// service partage pour la charger. Ne touche a aucun lien existant : c'est
/// `finish_setup`, appele apres coup, qui migre le routage vers le nouveau noeud.
///
/// Renvoie `false` si le plugin LADSPA est introuvable : ecrire une conf qui pointe
/// vers un fichier absent ne donnerait pas un gate en panne mais un filter-chain que
/// le service refuse de charger — et le micro perdrait ses envois pour rien.
/// L'UI grise deja la commande dans ce cas (`preflight`) ; ceci est le garde-fou.
pub fn create_and_restart(node_name: &str) -> bool {
    if is_created(node_name) && !needs_upgrade(node_name) {
        return true;
    }
    if !create_conf(node_name) {
        return false;
    }
    restart_service();
    true
}

/// Ecrit la conf d'un gate, sans redemarrer. Renvoie `true` si un fichier a
/// vraiment ete pose.
///
/// Separe du redemarrage pour l'application d'un profil : un profil importe peut
/// demander plusieurs gates d'un coup, et le service ne doit etre relance qu'une
/// fois — chaque relance coupe brievement TOUS les micros equipes.
pub fn create_conf(node_name: &str) -> bool {
    if is_created(node_name) && !needs_upgrade(node_name) {
        return false;
    }
    // Les DEUX plugins doivent etre la : une conf qui pointe vers un fichier absent
    // n'est pas un effet en panne, c'est un filter-chain que le service refuse de
    // charger — et le micro perdrait ses envois pour rien.
    let (Some(gate), Some(comp)) = (plugin_path(), plugin_path_of(COMP_PLUGIN_FILE)) else {
        return false;
    };
    let _ = std::fs::create_dir_all(conf_dir());
    std::fs::write(conf_path(node_name), build_conf(node_name, &gate, &comp)).is_ok()
}

/// Cette chaine date-t-elle d'avant le compresseur ?
///
/// Les confs ecrites par les versions precedentes n'ont que le gate. Elles sont
/// reecrites en place : le fichier est entierement genere par l'appli, il ne
/// contient aucun choix de l'utilisateur (les reglages, eux, vivent dans le nœud et
/// dans le profil).
pub fn needs_upgrade(node_name: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(conf_path(node_name)) else {
        return false;
    };
    !text.contains("name = comp")
}

/// Recharge les confs de filter-chain posees sur disque, en s'assurant d'abord que
/// le service reviendra au prochain demarrage.
///
/// **`enable` n'est pas une precaution decorative.** L'unite existe partout ou
/// PipeWire est installe, mais elle n'est activee par defaut sur aucune
/// distribution de facon garantie (chez Debian c'est un lien pose par le paquet ;
/// ailleurs, souvent rien). Sans elle, `fx.<micro>` ne renait pas a l'ouverture de
/// session — et comme le routage d'un micro equipe passe PAR ce nœud, le micro
/// devient MUET, avec une conf pourtant intacte et un bouton FX allume.
///
/// Idempotent : `enable` sur une unite deja active ne fait rien.
pub fn restart_service() {
    let _ = Command::new("systemctl")
        .args(["--user", "enable", "filter-chain.service"])
        .status();
    let _ = Command::new("systemctl")
        .args(["--user", "restart", "filter-chain.service"])
        .status();
}

/// Destinations actuellement actives pour ce micro (avant creation du filter-chain),
/// a rappeler apres pour les migrer vers `fx.<node_name>`.
pub fn snapshot_dests(node_name: &str) -> Vec<String> {
    dests_of(node_name)
}

/// Destinations actuellement alimentees par le filter-chain d'un micro. Le pendant
/// de `snapshot_dests` pour la suppression : ce sont elles qu'il faudra rebrancher
/// sur le micro brut une fois le gate parti.
pub fn snapshot_fx_dests(node_name: &str) -> Vec<String> {
    dests_of(&fx_node(node_name))
}

/// Les destinations de l'appli (A1..An, B1..Bn) actuellement alimentees par un
/// noeud. Un emplacement libre n'en est pas une.
fn dests_of(src_node: &str) -> Vec<String> {
    let candidates: Vec<String> = audio::mics()
        .into_iter()
        .chain(audio::outputs())
        .filter(|d| !d.is_empty())
        .collect();
    dests_among(src_node, &audio::graph_links(), &candidates)
}

/// Celles de `candidates` que `src_node` alimente reellement, dans l'ordre donne.
fn dests_among(
    src_node: &str,
    links: &std::collections::HashSet<(String, String)>,
    candidates: &[String],
) -> Vec<String> {
    candidates
        .iter()
        .filter(|dst| links.contains(&(src_node.to_string(), (*dst).clone())))
        .cloned()
        .collect()
}

/// Cable la capture (canal choisi du micro -> entree mono du filter-chain) et migre
/// les destinations actives (captees par `snapshot_dests` avant la creation) du micro
/// brut vers `fx.<node_name>`. A appeler une seule fois, apres le redemarrage du
/// service (le temps qu'il recharge la conf).
pub fn finish_setup(node_name: &str, channel: i32, active_dests: &[String]) {
    let cap = capture_node(node_name);
    let fxn = fx_node(node_name);
    link_channel_into(node_name, channel, &cap);
    for dst in active_dests {
        audio::set_link(node_name, dst, false);
        audio::route_fx_mono(&fxn, dst, true);
    }
}

/// Supprime le filter-chain d'un micro : sa conf part du disque et le service
/// partage est relance, ce qui fait disparaitre `fx.<micro>` et, avec lui, tous
/// les liens qui en partaient.
///
/// C'est la seule facon de revenir en arriere. Desactiver le gate, lui, reste un
/// simple bypass : instantane, sans coupure, on peut comparer avec et sans en une
/// seconde. Supprimer coute un redemarrage du service (bref glitch sur les autres
/// micros equipes) — les deux gestes n'ont pas le meme prix, ils restent distincts.
pub fn remove_and_restart(node_name: &str) {
    let path = conf_path(node_name);
    if !path.exists() {
        return;
    }
    let _ = std::fs::remove_file(path);
    restart_service();
}

/// Rebranche le micro brut sur les destinations que le filter-chain alimentait
/// (relevees par `snapshot_fx_dests` AVANT sa suppression). Le pendant exact de
/// `finish_setup` : sans lui, supprimer un gate rendrait le micro muet partout.
pub fn finish_removal(node_name: &str, channel: i32, dests: &[String]) {
    for dst in dests {
        audio::route_to_output(node_name, true, channel, dst, true);
    }
}

/// Les gates dont le micro n'existe plus (interface debranchee pour de bon,
/// peripherique retire) : leur conf est toujours sur disque, et
/// `filter-chain.service` continue de creer un noeud `fx.<micro>` que plus rien
/// n'alimente.
///
/// Renvoie les `node.name` concernes. On ne les supprime PAS tout seuls : une
/// interface USB momentanement debranchee est indiscernable d'une disparue, et
/// perdre ses reglages au premier redemarrage sans elle serait pire que le
/// desordre. C'est donc a l'utilisateur de le demander.
pub fn orphan_gates(present_sources: &[String]) -> Vec<String> {
    gate_confs()
        .into_iter()
        .map(|(_, mic)| mic)
        .filter(|mic| !present_sources.contains(mic))
        .collect()
}

/// Supprime les confs de gate listees et relance le service une seule fois.
/// Aucun rebranchement a faire : par definition, ces micros ne sont pas la.
pub fn remove_gates(node_names: &[String]) {
    let mut removed = false;
    for name in node_names {
        removed |= std::fs::remove_file(conf_path(name)).is_ok();
    }
    if removed {
        restart_service();
    }
}

/// Les confs de gate presentes sur disque : (chemin, node.name du micro).
///
/// Le nom du fichier ne porte qu'un slug, et `slugify` n'est pas inversible (deux
/// micros differents peuvent donner le meme) : le nom du micro se relit donc dans
/// le CONTENU de la conf, ou il figure en toutes lettres.
fn gate_confs() -> Vec<(PathBuf, String)> {
    let Ok(entries) = std::fs::read_dir(conf_dir()) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("virtmix-gate-") && n.ends_with(".conf"))
        })
        .filter_map(|p| {
            let text = std::fs::read_to_string(&p).ok()?;
            Some((p, mic_of_conf(&text)?))
        })
        .collect()
}

/// Le micro auquel appartient un fragment de conf, lu sur sa ligne
/// `node.name = "fx.<micro>"`.
fn mic_of_conf(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find_map(|l| l.strip_prefix("node.name = \"fx."))
        .and_then(|rest| rest.strip_suffix('"'))
        .map(str::to_string)
}

/// Changement de canal du micro apres coup : ne recable que la capture (les
/// destinations pointent deja durablement sur `fx.<node_name>`, rien d'autre a
/// toucher en aval).
pub fn relink_mic_channel(node_name: &str, channel: i32) {
    let cap = capture_node(node_name);
    audio::set_link(node_name, &cap, false);
    link_channel_into(node_name, channel, &cap);
}

/// Relie le port de sortie `channel` du micro (repli sur le premier) a l'unique
/// port d'entree mono de `dst_node` (la capture du filter-chain).
fn link_channel_into(node_name: &str, channel: i32, dst_node: &str) {
    let srcs = audio::node_ports("-o", node_name);
    let dsts = audio::node_ports("-i", dst_node);
    let src = srcs.get(channel.max(0) as usize).or_else(|| srcs.first());
    if let (Some(src), Some(dst)) = (src, dsts.first()) {
        audio::set_link(src, dst, true);
    }
}

/// Applique les reglages du gate en direct (pas de coupure audio, pas de
/// redemarrage) via les ports de controle exposes par le plugin LADSPA sur le
/// noeud de capture. Gate desactive = bypass (`Output select` = 1.0), pas de
/// demontage du noeud.
pub fn set_gate(node_name: &str, p: &GateParams) {
    let (lf, hf) = clamp_key(p, audio::effective_rate());
    set_ports(
        node_name,
        "gate",
        &[
            (
                "Output select (-1 = key listen, 0 = gate, 1 = bypass)",
                if p.enabled { 0.0 } else { 1.0 },
            ),
            ("Threshold (dB)", p.threshold_db),
            ("Attack (ms)", p.attack_ms),
            ("Hold (ms)", p.hold_ms),
            ("Decay (ms)", p.decay_ms),
            ("Range (dB)", p.range_db),
            ("LF key filter (Hz)", lf),
            ("HF key filter (Hz)", hf),
        ],
    );
}

/// N'ecrit que les deux filtres de detection.
///
/// Appele des qu'on decouvre un gate, sans condition : c'est la reparation des
/// gates crees avant que l'appli sache que le defaut du plugin est inutilisable.
/// Un gate laisse au defaut est definitivement muet (cf. `key_bounds`) ; deux
/// ecritures au premier affichage sont un prix negligeable a cote.
pub fn set_key_filters(node_name: &str, p: &GateParams) {
    let (lf, hf) = clamp_key(p, audio::effective_rate());
    set_ports(
        node_name,
        "gate",
        &[("LF key filter (Hz)", lf), ("HF key filter (Hz)", hf)],
    );
}

/// Applique les reglages du compresseur en direct, comme pour le gate.
///
/// **SC4 n'a pas de port de bypass.** Coupe, on l'annule par ses propres reglages :
/// ratio 1:1 (aucune reduction, quel que soit le seuil) et rattrapage a 0 dB. Le
/// signal traverse le plugin sans etre touche — c'est un vrai bypass, sans
/// demontage du noeud ni redemarrage du service.
pub fn set_comp(node_name: &str, p: &CompParams) {
    let (ratio, makeup) = if p.enabled {
        (p.ratio.clamp(1.0, 20.0), p.makeup_db.clamp(0.0, 24.0))
    } else {
        (1.0, 0.0)
    };
    set_ports(
        node_name,
        "comp",
        &[
            // 0 = detection RMS : plus douce que le peak sur de la voix, et c'est
            // le defaut du plugin.
            ("RMS/peak", 0.0),
            ("Attack time (ms)", p.attack_ms.clamp(1.5, 400.0)),
            ("Release time (ms)", p.release_ms.clamp(2.0, 800.0)),
            ("Threshold level (dB)", p.threshold_db.clamp(COMP_THRESHOLD_MIN, 0.0)),
            ("Ratio (1:n)", ratio),
            ("Knee radius (dB)", p.knee_db.clamp(1.0, 10.0)),
            ("Makeup gain (dB)", makeup),
        ],
    );
}

/// Ecrit une serie de ports de controle sur le noeud de capture du filter-chain.
/// L'id est resolu une seule fois : il change a chaque (re)creation du noeud.
/// `plugin` est le nom du nœud dans le graphe (`gate` ou `comp`).
fn set_ports(node_name: &str, plugin: &str, ports: &[(&str, f32)]) {
    let Some(id) = find_node_id(&capture_node(node_name)) else { return };
    for (port, val) in ports {
        let _ = Command::new("pw-cli")
            .arg("set-param")
            .arg(id.to_string())
            .arg("Props")
            .arg(format!("{{ params = [ \"{plugin}:{port}\" {val} ] }}"))
            .status();
    }
}

/// Relit les reglages reellement appliques au gate d'un micro.
///
/// Le filter-chain survit a l'appli (son fichier de conf est sur disque, le service
/// le recharge au demarrage) : au lancement suivant, le noeud tourne toujours avec
/// SES valeurs, que l'appli ne connait pas. Plutot que de les persister de notre
/// cote — et risquer de mentir si le noeud a change entre-temps —, on les relit :
/// le noeud est la seule source de verite.
///
/// `None` si le gate n'existe pas (encore) ou si sa sortie est illisible.
pub fn read_gate(node_name: &str) -> Option<GateParams> {
    parse_gate(&dump_props(node_name)?)
}

/// Meme chose pour le compresseur. `None` si la chaine n'existe pas encore, ou si
/// elle date d'avant le compresseur (ses ports n'y figurent pas).
pub fn read_comp(node_name: &str) -> Option<CompParams> {
    parse_comp(&dump_props(node_name)?)
}

/// Les `Props` du noeud de capture d'un filter-chain, telles que `pw-cli` les rend.
fn dump_props(node_name: &str) -> Option<String> {
    let id = find_node_id(&capture_node(node_name))?;
    let out = Command::new("pw-cli")
        .args(["enum-params", &id.to_string(), "Props"])
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Extrait les reglages du gate de la sortie de `pw-cli enum-params <id> Props`.
/// Les ports de controle LADSPA y apparaissent par paires de lignes :
/// `String "gate:<port>"` puis `Float <valeur>` (ou `Int` pour Output select).
fn parse_gate(text: &str) -> Option<GateParams> {
    let found = parse_ports(text, "gate");
    if found.is_empty() {
        return None;
    }
    let get = |name: &str| {
        found
            .iter()
            .find(|(p, _)| p.starts_with(name))
            .map(|(_, v)| *v)
    };
    let d = GateParams::default();
    // Une frequence sous le plancher audible n'a pas ete reglee : c'est la fraction
    // brute laissee par le filter-chain. On la remplace par le defaut plutot que de
    // la relire et de la reecrire telle quelle — sinon un gate deja cree resterait
    // muet a jamais.
    let hz = |name: &str, defaut: f32| match get(name) {
        Some(v) if v >= HZ_PLANCHER => v,
        _ => defaut,
    };
    Some(GateParams {
        // Output select : 0 = gate actif, 1 = bypass (cf. `set_gate`).
        enabled: get("Output select").map(|v| v < 0.5).unwrap_or(d.enabled),
        threshold_db: get("Threshold").unwrap_or(d.threshold_db),
        attack_ms: get("Attack").unwrap_or(d.attack_ms),
        hold_ms: get("Hold").unwrap_or(d.hold_ms),
        decay_ms: get("Decay").unwrap_or(d.decay_ms),
        range_db: get("Range").unwrap_or(d.range_db),
        lf_hz: hz("LF key filter", d.lf_hz),
        hf_hz: hz("HF key filter", d.hf_hz),
    })
}

/// Les ports de controle d'un plugin de la chaine, dans la sortie de
/// `pw-cli enum-params <id> Props`. Ils y apparaissent par paires de lignes :
/// `String "<plugin>:<port>"` puis `Float <valeur>` (ou `Int`).
fn parse_ports(text: &str, plugin: &str) -> Vec<(String, f32)> {
    let prefixe = format!("String \"{plugin}:");
    let mut port: Option<String> = None;
    let mut found: Vec<(String, f32)> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix(&prefixe) {
            port = rest.strip_suffix('"').map(|s| s.to_string());
        } else if t.starts_with("String \"") {
            // Un port d'un AUTRE plugin de la chaine : sa valeur suit, il ne faut
            // surtout pas l'attribuer au port precedent.
            port = None;
        } else if let Some(p) = port.take() {
            // La ligne qui suit immediatement le nom du port porte sa valeur.
            if let Some(v) = t
                .strip_prefix("Float ")
                .or_else(|| t.strip_prefix("Int "))
                .and_then(|v| v.trim().parse::<f32>().ok())
            {
                found.push((p, v));
            }
        }
    }
    found
}

/// Extrait les reglages du compresseur. `None` si ses ports n'apparaissent pas —
/// une chaine d'avant le compresseur, ou pas de chaine du tout.
fn parse_comp(text: &str) -> Option<CompParams> {
    let found = parse_ports(text, "comp");
    if found.is_empty() {
        return None;
    }
    let d = CompParams::default();
    let get = |name: &str, defaut: f32| {
        found
            .iter()
            .find(|(p, _)| p.starts_with(name))
            .map_or(defaut, |(_, v)| *v)
    };
    let ratio = get("Ratio", d.ratio);
    Some(CompParams {
        // Pas de port de bypass : un ratio de 1:1 EST l'etat coupe (cf. `set_comp`).
        enabled: ratio > 1.001,
        threshold_db: get("Threshold level", d.threshold_db),
        ratio,
        attack_ms: get("Attack time", d.attack_ms),
        release_ms: get("Release time", d.release_ms),
        knee_db: get("Knee radius", d.knee_db),
        makeup_db: get("Makeup gain", d.makeup_db),
    })
}

/// Resout l'id PipeWire courant d'un noeud par son node.name (via `pw-dump` ; les ids
/// changent a chaque (re)creation du noeud, on ne peut pas les mettre en cache).
fn find_node_id(name: &str) -> Option<u32> {
    let out = Command::new("pw-dump").output().ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    v.as_array()?.iter().find_map(|o| {
        if o.get("type")?.as_str()? != "PipeWire:Interface:Node" {
            return None;
        }
        let props = o.get("info")?.get("props")?;
        if props.get("node.name")?.as_str()? == name {
            o.get("id")?.as_u64().map(|x| x as u32)
        } else {
            None
        }
    })
}

#[cfg(test)]
#[path = "tests/fx.rs"]
mod tests;
