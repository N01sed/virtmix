//! La matrice de positionnement stereo d'un micro : capter DEUX canaux ensemble
//! (`channel` et `channel + 1`) et placer chacun, en continu, dans le champ
//! stereo d'une destination — plutot que le panoramique DUR (`routing::change_pan`),
//! qui ne fait que choisir un port parmi deux pour une source MONO.
//!
//! Un filter-chain PipeWire distinct de celui du gate/comp/eq (`fx::`), construit
//! avec les plugins BUILTIN `copy` et `mixer` — aucune dependance externe, ils
//! font partie de PipeWire lui-meme. Verifie en direct sur cette machine avant
//! d'ecrire ce module (cf. Worklog du coffre) : le `mixer` porte huit paires
//! d'entrees/gains, on n'en utilise que deux, et ses gains sont bien LINEAIRES
//! (defaut 1.0, pas de dB) — d'ou la loi de panoramique lineaire ci-dessous.
//!
//! Incompatible avec la chaine d'effets (`fx::`), qui est mono : les deux se
//! desactivent mutuellement cote UI (`ui/strip.slint`).

use std::path::PathBuf;
use std::process::Command;

use crate::audio;

/// Le nœud de sortie de la matrice — deux canaux, prets a etre routes comme
/// n'importe quel bus stereo (`audio::set_link` simple, PipeWire assortit les
/// ports lui-meme).
pub fn pan_node(node_name: &str) -> String {
    format!("pan.{node_name}")
}

fn capture_node(node_name: &str) -> String {
    format!("capture.pan.{node_name}")
}

fn conf_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join(".config/pipewire/filter-chain.conf.d")
}

fn conf_path(node_name: &str) -> PathBuf {
    conf_dir().join(format!("virtmix-pan-{}.conf", audio::slugify(node_name)))
}

/// La matrice de ce micro a-t-elle deja ete creee (fichier de conf present) ?
pub fn is_created(node_name: &str) -> bool {
    conf_path(node_name).exists()
}

/// `copyL`/`copyR` dupliquent chaque canal capte vers les deux mixeurs de sortie
/// (`filter.graph` n'autorise un port d'ENTREE du graphe qu'a un seul lien direct,
/// d'ou le besoin du `copy`). `mixL`/`mixR` portent chacun deux gains
/// independants (`Gain 1` = canal gauche capte, `Gain 2` = canal droit capte) :
/// c'est sur ces quatre gains que `set_positions` ecrit.
fn build_conf(node_name: &str) -> String {
    format!(
        r#"context.modules = [
    {{ name = libpipewire-module-filter-chain
        args = {{
            node.description = "pan.{node_name}"
            media.name = "pan.{node_name}"
            filter.graph = {{
                nodes = [
                    {{ type = builtin name = copyL label = copy }}
                    {{ type = builtin name = copyR label = copy }}
                    {{ type = builtin name = mixL label = mixer }}
                    {{ type = builtin name = mixR label = mixer }}
                ]
                links = [
                    {{ output = "copyL:Out" input = "mixL:In 1" }}
                    {{ output = "copyR:Out" input = "mixL:In 2" }}
                    {{ output = "copyL:Out" input = "mixR:In 1" }}
                    {{ output = "copyR:Out" input = "mixR:In 2" }}
                ]
                inputs = [ "copyL:In" "copyR:In" ]
                outputs = [ "mixL:Out" "mixR:Out" ]
            }}
            capture.props = {{
                node.name = "capture.pan.{node_name}"
                node.passive = true
                node.autoconnect = false
                audio.channels = 2
            }}
            playback.props = {{
                node.name = "pan.{node_name}"
                node.autoconnect = false
                audio.channels = 2
            }}
        }}
    }}
]
"#
    )
}

/// Aucun plugin externe a verifier — `copy`/`mixer` sont BUILTIN, toujours la
/// avec `libpipewire-module-filter-chain`. A la difference de `fx::create_conf`,
/// rien ne peut donc manquer.
pub fn create_conf(node_name: &str) -> bool {
    if is_created(node_name) {
        return false;
    }
    let _ = std::fs::create_dir_all(conf_dir());
    std::fs::write(conf_path(node_name), build_conf(node_name)).is_ok()
}

pub fn create_and_restart(node_name: &str) -> bool {
    if is_created(node_name) {
        return true;
    }
    if !create_conf(node_name) {
        return false;
    }
    crate::fx::restart_service();
    true
}

pub fn remove_and_restart(node_name: &str) {
    let path = conf_path(node_name);
    if !path.exists() {
        return;
    }
    let _ = std::fs::remove_file(path);
    crate::fx::restart_service();
}

/// Cable la capture (les deux canaux bruts vers les deux entrees de la matrice)
/// et migre les destinations relevees vers `pan.<node_name>` — lien noeud a
/// noeud simple, la sortie de la matrice est deja un vrai flux stereo.
pub fn finish_setup(node_name: &str, channel: i32, active_dests: &[String]) {
    let cap = capture_node(node_name);
    let pan = pan_node(node_name);
    link_stereo_into(node_name, channel, &cap);
    for dst in active_dests {
        audio::set_link(node_name, dst, false);
        audio::set_link(&pan, dst, true);
    }
}

/// Le pendant : rebranche les destinations sur le micro brut, en panoramique DUR
/// centre (le comportement le plus proche de ce que la matrice offrait par
/// defaut) plutot que de les laisser muettes.
pub fn finish_removal(node_name: &str, channel: i32, dests: &[String]) {
    for dst in dests {
        audio::route_to_output(node_name, true, channel, 0, dst, true);
    }
}

/// Ne recable que la capture : les destinations pointent deja durablement sur
/// `pan.<node_name>`. Pendant de `fx::relink_mic_channel`.
pub fn relink_channel(node_name: &str, channel: i32) {
    let cap = capture_node(node_name);
    audio::set_link(node_name, &cap, false);
    link_stereo_into(node_name, channel, &cap);
}

/// Les DEUX canaux bruts (`channel` et son voisin) vers les deux entrees de la
/// capture — meme selection que `link_stereo_channel` (bouton ST, panoramique
/// dur), mais vers une capture a deux ports nommes plutot qu'une destination
/// quelconque.
fn link_stereo_into(node_name: &str, channel: i32, cap_node: &str) {
    let srcs = audio::node_ports("-o", node_name);
    let dsts = audio::node_ports("-i", cap_node);
    let Some((gauche, droite)) = audio::stereo_sources(&srcs, channel) else { return };
    if let Some(d0) = dsts.first() {
        audio::set_link(gauche, d0, true);
    }
    if let Some(d1) = dsts.get(1) {
        audio::set_link(droite, d1, true);
    }
}

/// Position de chaque canal capte dans le champ stereo, -1 (gauche) a +1
/// (droite). Loi de panoramique LINEAIRE (pas a puissance constante) : le
/// `mixer` builtin de PipeWire a des gains lineaires, pas des dB — inutile
/// d'ajouter une conversion que rien ne justifie ici. `-1/+1` (defaut) reproduit
/// exactement l'ancien panoramique dur "gauche a gauche, droite a droite".
pub fn set_positions(node_name: &str, pos_l: f32, pos_r: f32) {
    let (pos_l, pos_r) = (pos_l.clamp(-1.0, 1.0), pos_r.clamp(-1.0, 1.0));
    set_ports(
        node_name,
        &[
            ("mixL:Gain 1", (1.0 - pos_l) / 2.0),
            ("mixL:Gain 2", (1.0 - pos_r) / 2.0),
            ("mixR:Gain 1", (1.0 + pos_l) / 2.0),
            ("mixR:Gain 2", (1.0 + pos_r) / 2.0),
        ],
    );
}

fn set_ports(node_name: &str, params: &[(&str, f32)]) {
    let Some(id) = audio::find_node_id(&capture_node(node_name)) else { return };
    for (port, val) in params {
        let _ = Command::new("pw-cli")
            .arg("set-param")
            .arg(id.to_string())
            .arg("Props")
            .arg(format!("{{ params = [ \"{port}\" {val} ] }}"))
            .status();
    }
}

/// Le filter-chain survit a l'appli : au lancement suivant, il tourne avec SES
/// valeurs. `None` si le noeud n'existe pas encore, ou si ses ports n'y sont pas
/// (chaine incomplete).
pub fn read_positions(node_name: &str) -> Option<(f32, f32)> {
    let id = audio::find_node_id(&capture_node(node_name))?;
    let out = Command::new("pw-cli")
        .args(["enum-params", &id.to_string(), "Props"])
        .output()
        .ok()?;
    parse_positions(&String::from_utf8_lossy(&out.stdout))
}

/// Inverse de `set_positions`. Chaque position se retrouve sur DEUX gains
/// (`mixL`/`mixR`, colonne `Gain 1` ou `Gain 2`) ; l'ecart entre eux redonne la
/// position exacte quand les deux ont ete ecrits ensemble (`gR - gL`), et reste
/// une approximation raisonnable si un profil a ete retouche a la main.
fn parse_positions(text: &str) -> Option<(f32, f32)> {
    let g = |key: &str| value_of(text, key);
    let pos_l = g("mixR:Gain 1")? - g("mixL:Gain 1")?;
    let pos_r = g("mixR:Gain 2")? - g("mixL:Gain 2")?;
    Some((pos_l.clamp(-1.0, 1.0), pos_r.clamp(-1.0, 1.0)))
}

/// La valeur d'un port de controle nomme, dans une sortie `pw-cli enum-params`
/// (paire de lignes `String "<port>"` puis `Float <valeur>`).
fn value_of(text: &str, key: &str) -> Option<f32> {
    let marker = format!("String \"{key}\"");
    let mut lines = text.lines().map(str::trim);
    while let Some(l) = lines.next() {
        if l == marker {
            let v = lines.next()?;
            return v
                .strip_prefix("Float ")
                .or_else(|| v.strip_prefix("Int "))?
                .trim()
                .parse()
                .ok();
        }
    }
    None
}

#[cfg(test)]
#[path = "tests/panmix.rs"]
mod tests;
