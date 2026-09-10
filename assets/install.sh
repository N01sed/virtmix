#!/usr/bin/env bash
# Installe VirtMix pour l'utilisateur courant (aucun root pour l'installation
# elle-meme) : paquets manquants, puis binaire + icones (theme hicolor) + entree
# de menu + raccourci bureau.
#
#   ./install.sh              verifie les prerequis, propose de les installer,
#                             puis compile et installe
#   ./install.sh --deps       s'arrete apres les prerequis
#   ./install.sh --skip-deps  ne verifie rien, compile et installe directement
#   ./install.sh -y           n'attend aucune confirmation (sudo peut en demander une)
#   ./install.sh --uninstall  retire tout ce que l'installation a pose
#
# L'installeur pose des fichiers a cinq endroits : il doit savoir les reprendre.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "$here")"

bindir="$HOME/.local/bin"
appdir="$HOME/.local/share/applications"
icons="$HOME/.local/share/icons/hicolor"
desktop_dir="$(xdg-user-dir DESKTOP 2>/dev/null || echo "$HOME/Desktop")"
# Ou l'appli pose son entree quand on coche "Demarrer avec la session" dans le menu
# de l'icone. Ce n'est pas nous qui l'ecrivons, mais c'est a nous de la retirer.
autostart_dir="${XDG_CONFIG_HOME:-$HOME/.config}/autostart"
sizes=(32 48 64 128 256)

avec_deps=1     # --skip-deps : sauter la verification des prerequis
deps_seules=0   # --deps      : s'arreter apres
sans_question=0 # -y          : ne rien demander

# Rafraichit les caches du bureau. Best effort : leur absence n'est pas une erreur,
# et rien n'en depend fonctionnellement.
refresh_caches() {
  command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -qtf "$icons" 2>/dev/null || true
  command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$appdir" 2>/dev/null || true
  command -v xfdesktop >/dev/null 2>&1 && xfdesktop --reload 2>/dev/null || true
}

# ---------------------------------------------------------------- desinstallation
uninstall() {
  echo ">> Desinstallation de VirtMix..."
  rm -f "$bindir/virtmix"
  rm -f "$appdir/virtmix.desktop"
  rm -f "$desktop_dir/VirtMix.desktop"
  # Le lancement automatique, si l'utilisateur l'a coche depuis l'icone de la zone
  # de notification. Le laisser derriere ferait echouer l'ouverture de session sur
  # un binaire supprime, a chaque session, sans cause visible.
  rm -f "$autostart_dir/virtmix.desktop"
  for sz in "${sizes[@]}"; do
    rm -f "$icons/${sz}x${sz}/apps/virtmix.png"
  done
  rm -f "$icons/scalable/apps/virtmix.svg"
  refresh_caches

  echo
  echo "OK. Binaire, icones, menu, raccourci bureau et lancement automatique retires."
  echo
  echo "Volontairement CONSERVES (ce sont tes reglages, pas l'installation) :"
  echo "  ~/.config/virtmix/                            le pupitre entier"
  echo "  ~/.config/pipewire/filter-chain.conf.d/virtmix-gate-*.conf   effets des micros"
  echo "  ~/.config/pipewire/pipewire.conf.d/60-virtmix-*.conf         micros virtuels"
  echo
  echo "Pour tout effacer, y compris ca : $0 --purge"
}

# ------------------------------------------------------------------------- purge
#
# La desinstallation COMPLETE : l'installation, plus tout ce que l'appli a ecrit ou
# lance. C'est ce qui ne se devine pas — VirtMix pose des fichiers a huit endroits
# et fait vivre des processus, dont deux qui survivent a sa fermeture (les bus, et
# le micro virtuel charge dans le demon).
#
# Rien ici ne touche a ce qui n'est pas a nous : ni la configuration PipeWire de
# l'utilisateur, ni ce que WirePlumber memorise pour TOUTES les applications.
purge() {
  local pw_conf="${XDG_CONFIG_HOME:-$HOME/.config}/pipewire"
  local virtmix_conf="${XDG_CONFIG_HOME:-$HOME/.config}/virtmix"

  if [[ $sans_question -eq 0 ]]; then
    echo "Cette commande efface AUSSI :"
    echo "  - le pupitre conserve ($virtmix_conf/) : sorties, bus, effets, routage"
    echo "  - les micros virtuels et les chaines d'effets declares a PipeWire"
    echo "  - les bus en cours et l'application si elle tourne"
    echo
    echo "Les applications reglees sur le micro virtuel (Discord, OBS) ne le"
    echo "trouveront plus."
    echo
    if [[ ! -t 0 ]]; then
      echo "Pas de terminal interactif : relance avec -y pour confirmer." >&2
      exit 1
    fi
    read -r -p "Tout effacer ? [o/N] " reponse
    case "${reponse:-n}" in
      [oOyY]*) ;;
      *) echo "Rien n'a ete efface."; exit 0 ;;
    esac
  fi

  # 1. L'appli elle-meme, et les bus qu'elle porte. Un bus est un `pw-loopback`
  #    lance par nos soins (`-n sink.<slug>`) : il SURVIT a la fermeture de la
  #    fenetre, il faut donc l'arreter explicitement.
  pkill -x virtmix 2>/dev/null || true
  for pid in $(pgrep -x pw-loopback 2>/dev/null || true); do
    if tr '\0' ' ' < "/proc/$pid/cmdline" 2>/dev/null | grep -q -- '-n sink\.'; then
      kill "$pid" 2>/dev/null || true
    fi
  done

  # 2. Le micro virtuel charge dans la session en cours. Il a ete pose par
  #    `pactl load-module` : sans ce dechargement il reste jusqu'a la deconnexion.
  if command -v pactl >/dev/null 2>&1; then
    while read -r idx _; do
      [[ -n "$idx" ]] && pactl unload-module "$idx" 2>/dev/null || true
    done < <(pactl list short modules 2>/dev/null | grep "virtmix\|micro-virtuel" || true)
  fi

  # 3. Les fichiers de l'installation.
  uninstall

  # 4. Ce que l'appli a ecrit ailleurs. Le prefixe est notre seul titre de
  #    propriete : ces repertoires contiennent aussi les confs de l'utilisateur.
  rm -f "$pw_conf/pipewire.conf.d/60-virtmix-"*.conf
  rm -f "$pw_conf/filter-chain.conf.d/virtmix-gate-"*.conf
  rm -rf "$virtmix_conf"
  rm -f /tmp/virtmix-maj.sh

  # 5. Le service des effets. On ne le desactive QUE s'il ne reste plus aucune
  #    chaine : d'autres filtres que les notres ont pu le mettre en place, et les
  #    couper serait s'autoriser a casser une configuration qu'on n'a pas ecrite.
  if command -v systemctl >/dev/null 2>&1; then
    if compgen -G "$pw_conf/filter-chain.conf.d/*.conf" >/dev/null; then
      systemctl --user restart filter-chain.service 2>/dev/null || true
      echo ">> filter-chain.service conserve : d'autres chaines que les notres y sont."
    else
      systemctl --user disable --now filter-chain.service 2>/dev/null || true
      echo ">> filter-chain.service desactive (plus aucune chaine d'effets)."
    fi
  fi

  echo
  echo "VirtMix a ete entierement retire."
  echo
  echo "Non touches, parce qu'ils ne sont pas a nous :"
  echo "  - ta configuration PipeWire ($pw_conf/, hors fichiers 'virtmix')"
  echo "  - ce que WirePlumber memorise (volumes, sorties par application) :"
  echo "    ${XDG_STATE_HOME:-$HOME/.local/state}/wireplumber/"
  echo "  - les paquets installes (pipewire, swh-plugins...) : ils servent au systeme"
}

usage() {
  cat <<USAGE
usage: $(basename "$0") [--deps | --skip-deps] [-y] [--uninstall]

  (sans option)  verifie les prerequis, propose de les installer, compile, installe
  --deps         s'arrete apres les prerequis
  --skip-deps    ne verifie rien, compile et installe directement
  -y, --yes      n'attend aucune confirmation
  -u, --uninstall  retire l'installation, CONSERVE tes reglages
  -p, --purge      retire tout, y compris les reglages, les micros virtuels et
                   les chaines d'effets declares a PipeWire
USAGE
}

# `--purge` et `-y` peuvent arriver dans n'importe quel ordre : on lit TOUS les
# arguments avant d'agir, sinon `--purge -y` demanderait quand meme confirmation.
action=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    -u|--uninstall) action=uninstall ;;
    -p|--purge)     action=purge ;;
    --deps)      deps_seules=1 ;;
    --skip-deps) avec_deps=0 ;;
    -y|--yes)    sans_question=1 ;;
    -h|--help)   usage; exit 0 ;;
    *)           usage >&2; exit 2 ;;
  esac
  shift
done

case "$action" in
  uninstall) uninstall; exit 0 ;;
  purge)     purge;     exit 0 ;;
esac

# ------------------------------------------------------------------- prerequis
#
# On teste ce dont l'appli a besoin — une commande, une bibliotheque, un plugin —
# et pas le nom d'un paquet : c'est le manque REEL qui doit declencher une
# installation. Un pw-link fourni par un paquet qu'on n'a pas prevu reste un
# pw-link, et il n'y a alors rien a installer.
#
# Deux familles, qui ne se valent pas :
#   - obligatoire : sans ca, l'appli s'ouvre sur une fenetre qui dit ce qui manque
#     (cf. src/preflight.rs) ou ne compile pas ;
#   - facultatif  : une fonction en moins, signalee dans l'UI. Propose quand meme,
#     parce que l'installer maintenant coute une ligne et evite un bouton grise.
manque=()      # descriptions lisibles, dans l'ordre ou on les a constatees
pkgs_apt=()
pkgs_dnf=()
bloquant=0

besoin() { # besoin <description> <paquet-debian> <paquet-fedora> <obligatoire|facultatif>
  manque+=("$1 — $4")
  pkgs_apt+=("$2")
  pkgs_dnf+=("$3")
  [[ "$4" == obligatoire ]] && bloquant=1
  return 0
}

# Un plugin LADSPA n'est pas une commande : on le cherche la ou LADSPA range ses
# greffons — les MEMES repertoires, dans le MEME ordre, que `fx::LADSPA_DIRS` cote
# Rust. Les deux listes doivent rester identiques, sinon l'installeur declare
# absent un plugin que l'appli trouve, ou l'inverse.
plugin_present() {
  local d
  for d in ${2//:/ } /usr/lib/ladspa /usr/lib/x86_64-linux-gnu/ladspa \
           /usr/lib/aarch64-linux-gnu/ladspa /usr/lib64/ladspa /usr/local/lib/ladspa; do
    [[ -e "$d/$1" ]] && return 0
  done
  return 1
}

# Les TROIS plugins comptent, pas seulement le gate. `fx::create_conf` refuse
# d'ecrire la chaine si l'un des trois manque — le service refuserait de la charger
# — donc un poste qui n'aurait que le gate obtient un bouton FX mort, et non une
# chaine amputee de l'eq ou du compresseur.
plugins_presents() {
  local f chemins="${LADSPA_PATH:-}"
  for f in gate_1410.so sc4m_1916.so dj_eq_1901.so; do
    plugin_present "$f" "$chemins" || return 1
  done
  return 0
}

# bindgen (dependance de pipewire-sys) charge libclang a la compilation. Absente,
# le message d'erreur de cargo ne dit pas quel paquet installer.
libclang_presente() {
  # Le cache est lu en entier dans une variable, sans pipe : `grep -q` ferme le
  # tuyau des la premiere ligne trouvee, ldconfig recoit SIGPIPE, et `pipefail`
  # transforme cette trouvaille en echec.
  local cache d
  cache="$({ /sbin/ldconfig -p || ldconfig -p; } 2>/dev/null || true)"
  [[ "$cache" == *libclang* ]] && return 0
  # Sans cache exploitable, on regarde ou les distributions la posent.
  for d in /usr/lib /usr/lib64 /usr/lib/x86_64-linux-gnu /usr/lib/aarch64-linux-gnu; do
    compgen -G "$d/libclang*.so*" >/dev/null && return 0
  done
  return 1
}

verifier_prerequis() {
  # --- ce qu'il faut pour FAIRE TOURNER l'appli ---
  command -v pipewire  >/dev/null 2>&1 || besoin "le serveur PipeWire"            pipewire            pipewire            obligatoire
  command -v wpctl     >/dev/null 2>&1 || besoin "wpctl (volume, mute)"           wireplumber         wireplumber         obligatoire
  command -v pactl     >/dev/null 2>&1 || besoin "pactl (liste des applications)" pulseaudio-utils    pulseaudio-utils    obligatoire
  # Les quatre outils pw-* viennent du meme paquet : un seul test suffit.
  command -v pw-link   >/dev/null 2>&1 || besoin "pw-link, pw-cli, pw-loopback, pw-metadata" pipewire-bin pipewire-utils obligatoire
  plugins_presents                     || besoin "les plugins des effets micro (gate + compresseur + eq)" swh-plugins swh-plugins facultatif

  # --- ce qu'il faut pour la COMPILER ---
  command -v cargo     >/dev/null 2>&1 || besoin "cargo (compilateur Rust)"       cargo               cargo               obligatoire
  command -v cc        >/dev/null 2>&1 || besoin "un compilateur C (edition de liens)" build-essential gcc               obligatoire
  command -v pkg-config >/dev/null 2>&1 || besoin "pkg-config"                    pkg-config          pkgconf-pkg-config  obligatoire
  pkg-config --exists libpipewire-0.3 2>/dev/null \
                                       || besoin "les en-tetes de PipeWire"       libpipewire-0.3-dev pipewire-devel      obligatoire
  libclang_presente                    || besoin "libclang (bindgen)"             libclang-dev        clang-devel         obligatoire
  # Slint dessine son texte avec fontconfig + freetype : le binaire les lie
  # vraiment (`ldd` les montre). Sans elles, la compilation s'arrete au fond de
  # cargo sur une panique de `yeslogic-fontconfig-sys` — un message qui ne nomme
  # aucun paquet, et c'est exactement ce que cet installeur existe pour eviter.
  pkg-config --exists fontconfig 2>/dev/null \
                                       || besoin "fontconfig (rendu du texte)"    libfontconfig-dev   fontconfig-devel    obligatoire
  pkg-config --exists freetype2 2>/dev/null \
                                       || besoin "freetype (rendu du texte)"      libfreetype-dev     freetype-devel      obligatoire
}

gestionnaire() {
  command -v apt-get >/dev/null 2>&1 && { echo apt; return; }
  command -v dnf     >/dev/null 2>&1 && { echo dnf; return; }
  echo inconnu
}

traiter_prerequis() {
  verifier_prerequis
  if [[ ${#manque[@]} -eq 0 ]]; then
    echo ">> prerequis : tout est la."
    return 0
  fi

  echo ">> Il manque :"
  printf '     - %s\n' "${manque[@]}"
  echo

  local pm cmd
  pm="$(gestionnaire)"
  case "$pm" in
    apt) cmd="sudo apt-get install -y ${pkgs_apt[*]}" ;;
    dnf) cmd="sudo dnf install -y ${pkgs_dnf[*]}" ;;
    *)
      # Ni apt ni dnf : on ne devine pas les noms de paquets d'une distribution
      # qu'on ne connait pas. On dit ce qui manque, l'utilisateur sait faire.
      echo "Distribution non reconnue (ni apt ni dnf) : installe l'equivalent de"
      echo "  Debian/Ubuntu : ${pkgs_apt[*]}"
      echo "  Fedora        : ${pkgs_dnf[*]}"
      [[ $bloquant -eq 1 ]] && exit 1
      return 0
      ;;
  esac

  echo "A lancer : $cmd"
  if [[ $sans_question -eq 0 ]]; then
    # Pas de terminal (pipe, script appelant) : on ne bloque pas sur une question
    # que personne ne verra — on rend la commande et on s'arrete.
    if [[ ! -t 0 ]]; then
      echo "Pas de terminal interactif : relance avec -y, ou lance la commande ci-dessus." >&2
      [[ $bloquant -eq 1 ]] && exit 1
      return 0
    fi
    read -r -p "Lancer cette commande maintenant ? [O/n] " reponse
    case "${reponse:-o}" in
      [oOyY]*) ;;
      *) echo "Rien n'a ete installe."; [[ $bloquant -eq 1 ]] && exit 1; return 0 ;;
    esac
  fi

  echo ">> Installation des paquets (sudo)..."
  eval "$cmd"
}

if [[ $avec_deps -eq 1 ]]; then
  traiter_prerequis
fi
if [[ $deps_seules -eq 1 ]]; then
  exit 0
fi

# --- binaire (toujours reinstalle la version release a jour) ---
echo ">> Compilation release..."
(cd "$root" && cargo build --release)
mkdir -p "$bindir"
install -m755 "$root/target/release/virtmix" "$bindir/virtmix"
bin="$bindir/virtmix"
echo ">> binaire   -> $bin"

# --- icones PNG (tailles freedesktop) + SVG scalable ---
for sz in "${sizes[@]}"; do
  src="$here/icon.png"; [[ $sz -ne 256 ]] && src="$here/icon-$sz.png"
  dst="$icons/${sz}x${sz}/apps"; mkdir -p "$dst"
  install -m644 "$src" "$dst/virtmix.png"
done
mkdir -p "$icons/scalable/apps"
install -m644 "$here/icon.svg" "$icons/scalable/apps/virtmix.svg"
echo ">> icones    -> $icons/{32x32,...,256x256,scalable}/apps/virtmix.*"

# --- fichier .desktop ---
# Une seule verite : le gabarit versionne. L'installeur n'y substitue que le chemin
# du binaire, qui est le seul element qui depende de la machine.
gen_desktop() {
  sed "s|@BIN@|$bin|" "$here/virtmix.desktop"
}
mkdir -p "$appdir"
gen_desktop > "$appdir/virtmix.desktop"; chmod 644 "$appdir/virtmix.desktop"
echo ">> menu      -> $appdir/virtmix.desktop"

# raccourci bureau (comme les autres lanceurs) : executable pour etre "de confiance"
if [[ -d "$desktop_dir" ]]; then
  gen_desktop > "$desktop_dir/VirtMix.desktop"; chmod +x "$desktop_dir/VirtMix.desktop"
  echo ">> bureau    -> $desktop_dir/VirtMix.desktop"
fi

# --- d'ou VirtMix a ete compile ---
#
# Le binaire installe n'a aucun lien avec le depot : celui-ci peut etre n'importe
# ou. Sans ce marqueur, le bouton de mise a jour n'aurait rien a mettre a jour.
# Ecrit seulement si on est bien dans un depot git, pour ne pas pointer vers une
# archive decompressee ou le `git pull` echouerait.
if [[ -d "$root/.git" ]]; then
  mkdir -p "${XDG_CONFIG_HOME:-$HOME/.config}/virtmix"
  printf '%s\n' "$root" > "${XDG_CONFIG_HOME:-$HOME/.config}/virtmix/source"
  echo ">> sources   -> $root (pour les mises a jour)"
fi

refresh_caches

# --- le service qui porte les effets des micros ---
#
# `filter-chain.service` est fourni par PipeWire, mais il n'est pas active par
# defaut partout. Sans lui, la chaine gate + compresseur ne renait pas a l'ouverture
# de session : la conf est pourtant la, VirtMix croit le micro equipe, route vers un
# nœud qui n'existe pas — et le micro est MUET. On l'active ici plutot que de
# laisser decouvrir ca apres un redemarrage. Unite utilisateur : pas de sudo.
if systemctl --user list-unit-files filter-chain.service >/dev/null 2>&1; then
  if [[ "$(systemctl --user is-enabled filter-chain.service 2>/dev/null)" != "enabled" ]]; then
    systemctl --user enable --now filter-chain.service >/dev/null 2>&1 \
      && echo ">> service   -> filter-chain.service active (effets des micros)" \
      || echo ">> service   -> filter-chain.service non active : les effets ne survivront pas a la session" >&2
  else
    echo ">> service   -> filter-chain.service deja actif"
  fi
fi

echo
echo "OK. VirtMix installe : menu d'applications, bureau, et lancable via 'virtmix'."
echo "Si l'icone du menu n'apparait pas tout de suite, deconnecte/reconnecte la session"
echo "(ou redemarre le panel : xfce4-panel -r)."
echo "Pour tout retirer : $here/install.sh --uninstall"
