# VirtMix

Table de mixage virtuelle pour PipeWire, façon Voicemeeter : une tranche par
entrée, des bus virtuels, et **un micro virtuel** que Discord ou OBS voient comme
une entrée normale.

![La console VirtMix](assets/screenshot.png)

**La rangée ne montre que ce que tu as déclaré.** Les entrées **IN 1..3** et les
sorties **A1..A5** se choisissent dans ⚙ ; tout le reste de ce que la machine
expose — profils inutilisés d'une carte, boucles noyau, plomberie Bluetooth — reste
en dehors. La fenêtre se dimensionne sur la rangée : sa largeur, c'est le nombre de
tranches, et brancher un périphérique l'élargit toute seule.

Chaque tranche porte son fader, son mute, ses envois vers les sorties **A1..A5** et
vers le micro virtuel (**B**), et un bouton **REC** qui l'enregistre — seule, dans
son propre fichier `.wav`, indépendamment des autres. Ce qui s'enregistre est
exactement ce que le VU-mètre montre déjà : le canal choisi pour une entrée, le
monitor pour un bus ou une sortie. Les fichiers atterrissent dans `~/Music/VirtMix/`,
nommés d'après la tranche et l'heure de départ. Les envois sont indépendants : une
même tranche peut sortir en même temps sur l'interface audio, sur un casque
Bluetooth et dans Discord. Les entrées ont en plus un sélecteur de canal — utile
sur une carte multicanal, le VU-mètre montre toujours le canal envoyé — et un
**panoramique dur** (G/C/D) : où le signal atterrit dans le champ stéréo d'une
destination, utile pour composer une image stéréo sur le micro virtuel (un micro
à gauche, un autre à droite) plutôt que les entendre tous centrés. Sur une source
qui expose une vraie paire de canaux (ligne stéréo, micros XY), le bouton **ST**
capte les deux ensemble au lieu d'un seul, et chacun se place ensuite sur son
propre curseur continu (-1 gauche à +1 droite) — incompatible avec la chaîne
d'effets, qui reste mono. Puis une **chaîne d'effets** (bouton **FX**) : un
**noise gate**, un **compresseur** puis un **EQ 3 bandes**, dans cet ordre — le
gate coupe le silence, le compresseur nivelle ce qui reste, l'EQ façonne la
tonalité. L'EQ se pilote d'un geste par un pad XY (tilt chaud/brillant, presence
fin/plein) plutôt que par trois sliders. Les trois viennent de `swh-plugins`,
déjà requis, et se règlent en direct sans coupure.

Une sortie, elle, n'a pas d'envois : elle **est** la destination. Sa tranche montre
son fader, son mute et son bouton REC, rien d'autre.

- **⚙** — tout ce qui se règle : les sorties A1..A5, les entrées IN 1..3,
  l'échantillonnage, la taille de buffer, l'export/import de la configuration, la
  **création de bus** et la matrice applications × bus.
- **⟳** — relit tout (les périphériques, eux, apparaissent seuls).

![Le panneau de réglages](assets/screenshot-settings.png)

**Le micro virtuel n'est pas un réglage.** Il n'y en a qu'un, il s'appelle
`micro-virtuel`, et c'est la sortie de l'application — sa raison d'être. Les
applications mémorisent ce nom : le rendre modifiable reviendrait à pouvoir les
couper toutes d'un coup. ⚙ le rappelle, en lecture seule.

Fermer la fenêtre **range** VirtMix dans la zone de notification, comme Voicemeeter :
l'appli continue de tourner, le câblage reste en place. Un clic sur l'icône rouvre la
console ; c'est **clic droit → Fermer VirtMix** qui quitte pour de bon. Le menu de
l'icône permet aussi d'enregistrer la config sans rouvrir la fenêtre.

Rangée, elle ne coûte rien : rafraîchissements et VU-mètres sont suspendus, y compris
les flux de mesure côté PipeWire (mesuré : 14 % d'un cœur ouverte, 0,4 % rangée).

**Une seule instance à la fois** : relancer VirtMix alors qu'il tourne déjà ne crée
pas un second mixeur, ça fait revenir la console — utile justement quand elle est
rangée et qu'on reclique sur l'icône du bureau.

Tout cela — jusqu'au câblage — est conservé dans un fichier et **réappliqué au
démarrage** : la table se remonte seule, et se partage. Voir
[Configuration](#configuration).

---

## Prérequis

VirtMix ne remplace pas PipeWire, il le pilote. Il lui faut donc le serveur et ses
outils de référence. **Ce qui manque est dit au démarrage** : une fenêtre nomme le
paquet s'il manque l'essentiel, un bandeau et des commandes grisées si seule une
fonction est concernée.

**Sur Debian/Ubuntu et Fedora, il n'y a rien à faire à la main** : l'installeur
constate ce qui manque et propose la commande qui l'installe (voir ci-dessous).
Le tableau est là pour les autres distributions, et pour savoir ce qu'on installe.

| Il fournit | Debian / Ubuntu | Fedora | Arch |
|---|---|---|---|
| le serveur audio | `pipewire` `wireplumber` | `pipewire` `wireplumber` | `pipewire` `wireplumber` |
| `pactl` | `pulseaudio-utils` | `pulseaudio-utils` | `libpulse` |
| `pw-link`, `pw-cli`, `pw-loopback`, `pw-metadata`, `pw-record` | `pipewire-bin` | `pipewire-utils` | `pipewire` |
| `wpctl` | `wireplumber` | `wireplumber` | `wireplumber` |
| les effets micro (`gate_1410.so`, `sc4m_1916.so`, `dj_eq_1901.so`) | `swh-plugins` | `swh-plugins` | `swh-plugins` |
| **compiler** | `cargo` `build-essential` `pkg-config` `libpipewire-0.3-dev` `libclang-dev` `libfontconfig-dev` `libfreetype-dev` | `cargo` `gcc` `pkgconf-pkg-config` `pipewire-devel` `clang-devel` `fontconfig-devel` `freetype-devel` | `rust` `base-devel` `pipewire` `clang` `fontconfig` `freetype2` |

Seuls les effets micro sont facultatifs : sans eux tout fonctionne, et le bouton **FX**
est grisé plutôt qu'inerte. Ils vivent dans la même chaîne, donc c'est tout ou rien.

Il faut en plus un **service utilisateur**, `filter-chain.service`, que l'installeur
active si besoin (voir ci-dessous). Rien d'autre : pas de groupe à rejoindre, pas de
`sudo` en dehors de l'installation des paquets, pas de démon à part — VirtMix pilote
le PipeWire de ta session.

## Installation

### Depuis le dépôt APT

**Deux commandes, et les mises à jour suivent.** Le paquet est construit sur Debian 12 :
il s'installe de bookworm à trixie, et sur Ubuntu 24.04 et suivantes.

```sh
curl -fsSL https://n01sed.github.io/virtmix-site/virtmix.asc \
  | sudo tee /usr/share/keyrings/virtmix.asc > /dev/null
echo "deb [signed-by=/usr/share/keyrings/virtmix.asc] https://n01sed.github.io/virtmix-site/apt stable main" \
  | sudo tee /etc/apt/sources.list.d/virtmix.list
sudo apt update && sudo apt install virtmix
```

Le dépôt est **signé** : sans la clé, `apt` refuse l'index et ne télécharge rien. La clé
publique et l'index sont servis par le site du projet ; les paquets, eux, viennent des
releases de ce dépôt.

Ce que le paquet ne fait pas : il n'active pas `filter-chain.service` — unité
**utilisateur**, qu'un `postinst` exécuté en root ne saurait pour qui activer — et il ne
pose ni raccourci sur le bureau ni lancement automatique. VirtMix dit au démarrage ce
qui manque.

### Depuis les sources

**Trois commandes, une seule à retenir.** Le script fait tout le reste : vérifier,
installer les prérequis manquants, compiler, installer.

```sh
git clone https://github.com/N01sed/virtmix
cd virtmix-console
./assets/install.sh
```

Il active aussi `filter-chain.service` (unité **utilisateur**, pas de `sudo`) si elle
ne l'est pas. Elle est fournie par PipeWire mais pas activée partout, et c'est elle
qui recrée la chaîne d'effets à l'ouverture de session — sans elle, un micro équipé
d'un gate serait muet au démarrage suivant.

Le script commence par vérifier les prérequis — les vrais : une commande, une
bibliothèque, le plugin LADSPA, et non le nom d'un paquet. Ce qui manque est
listé, avec la commande `apt-get` ou `dnf` correspondante, qu'il propose de lancer
(c'est le seul moment où `sudo` intervient). Puis il compile en release et installe
dans le dossier de l'utilisateur, **sans root** : le binaire dans `~/.local/bin`,
les icônes dans `~/.local/share/icons/hicolor`, une entrée de menu dans
`~/.local/share/applications`, et un raccourci sur le bureau.

```sh
./assets/install.sh --deps       # s'arrêter après les prérequis
./assets/install.sh --skip-deps  # ne rien vérifier, compiler et installer
./assets/install.sh -y           # ne rien demander (pour un script)
./assets/install.sh --uninstall  # retirer l'installation, GARDER les réglages
./assets/install.sh --purge      # tout retirer, réglages compris
```

**`--uninstall` conserve ton pupitre** (sorties, bus, effets, routage) : réinstaller
te le rend intact. C'est **`--purge`** qui efface tout — la configuration, les micros
virtuels et les chaînes d'effets déclarés à PipeWire, les bus en cours — après
confirmation. Il ne touche ni à ta propre configuration PipeWire, ni à ce que
WirePlumber mémorise pour toutes tes applications, ni aux paquets installés.

Sur une distribution qui n'a ni `apt-get` ni `dnf`, le script ne devine pas les
noms de paquets : il affiche ce qui manque et les deux équivalents connus, à toi
de jouer.

Si la compilation se plaint d'une version de Rust trop ancienne — les paquets des
distributions sont parfois en retard —, prends la chaîne officielle
([rustup](https://rustup.rs)) : `rustup default stable`, puis relance
`./assets/install.sh --skip-deps`.

La désinstallation ne touche pas aux réglages (voir ci-dessous) ; elle le rappelle
et donne les commandes pour les effacer aussi.

### Construire un paquet Debian

```sh
cargo install cargo-deb --locked
./assets/paquet.sh              # target/debian/virtmix_<version>_amd64.deb
```

Le paquet est l'équivalent système de ce que fait l'installeur dans le dossier de
l'utilisateur : le binaire dans `/usr/bin`, les icônes dans le thème `hicolor` du
système, l'entrée de menu dans `/usr/share/applications`. Il ne pose ni raccourci sur
le bureau ni lancement automatique — ce sont des choix de session, pas d'installation
— et il n'active pas `filter-chain.service`, une unité **utilisateur** qu'un
`postinst` exécuté en root ne saurait pour qui activer.

**La machine qui compile fixe la compatibilité du paquet.** La version de la glibc
avec laquelle le binaire est lié devient son plancher : construit sur une
distribution récente, il refuse de s'installer sur une plus ancienne. Le paquet
publié est donc construit dans un conteneur `debian:12`.

### Mettre à jour

Le pied du panneau **⚙** porte la version et un bouton **VÉRIFIER LES MISES À JOUR**.
S'il y en a, **METTRE À JOUR** ouvre un terminal qui fait `git pull`, **retire la
version installée, vide le cache de compilation**, puis relance l'installeur. Dans un
terminal, parce que compiler prend des minutes, parle, et peut échouer (sur un dépôt
modifié localement, par exemple). Relance VirtMix ensuite.

La reconstruction est **complète et non incrémentale**, à dessein : si une bibliothèque
du système a changé entre-temps — fontconfig, PipeWire —, réutiliser ce qui a été compilé
contre l'ancienne version donne au mieux une édition de liens qui échoue, au pire un
binaire qui ne démarre pas. Quelques minutes de compilation valent mieux qu'une panne que
personne ne sait diagnostiquer. Les prérequis sont vérifiés au passage : une dépendance
nouvelle est nommée, avec la commande qui l'installe.

L'installeur note le dépôt d'où tu as compilé dans `~/.config/virtmix/source` : sans
ça, le binaire installé n'aurait aucun moyen de retrouver ses sources.

**Installé depuis un paquet, VirtMix ne se met pas à jour lui-même** : le bouton
renvoie vers `apt`, à qui appartient le binaire. Recompiler par-dessus poserait un
second exécutable dans `~/.local/bin`, et lequel des deux démarre dépendrait alors de
l'ordre du `PATH`.

## Configuration

Tout le pupitre tient dans **un seul fichier**, `~/.config/virtmix/config.json` :
les sorties, les entrées, le micro virtuel, le moteur, les bus, et — c'est le point — les
volumes, les canaux, les noise gates et **le routage**. Il est appliqué au
démarrage : VirtMix remonte la table telle qu'elle était, câblage compris.

**Rien ne s'enregistre tout seul.** Le fichier ne change que quand tu cliques sur
**ENREGISTRER LA CONFIG** ; quitter sans enregistrer perd les modifications de la
session. Tant qu'il reste quelque chose à enregistrer, le bouton passe en avant et
la carte affiche « ● non enregistré ».

```json
{
  "version": 2,
  "outputs": ["alsa_output.usb-Audient_iD14", "bluez_output.XX_XX_XX_XX_XX_XX.1"],
  "inputs": ["alsa_input.usb-Audient_iD14"],
  "mics": ["micro-virtuel"],
  "engine": { "rate": 48000, "quantum": 512 },
  "buses": [
    { "node": "sink.musique", "description": "Musique" }
  ],
  "strips": [
    { "node": "sink.musique", "source": false, "volume": 0.8, "muted": false,
      "sends": ["A1"] },
    { "node": "alsa_input.usb-Audient_iD14", "source": true, "volume": 1.0,
      "muted": false, "channel": 2, "sends": ["A1", "B1"],
      "gate": { "enabled": true, "threshold": -42, "attack": 20, "hold": 200,
                "decay": 200, "range": -60, "lf": 80, "hf": 15000 } }
  ],
  "apps": [ { "app": "Firefox", "bus": "sink.musique" } ]
}
```

- `outputs` — les sorties **A1..A5** dans l'ordre des boutons. Ce sont des
  **emplacements fixes** : A2 reste A2 même si A1 est vide, pour qu'un bouton garde
  le même sens d'une session à l'autre. Une chaîne vide = emplacement libre, et le
  bouton correspondant disparaît des tranches.
- `inputs` — les entrées **IN 1..3**, mêmes emplacements fixes. **Une entrée qui n'y
  figure pas n'a pas de tranche** : c'est ce qui garde la rangée propre sur une
  machine qui expose dix sources dont deux servent.
- `mics` — le micro virtuel. Un seul, toujours `micro-virtuel` : ce n'est plus un
  réglage, les applications mémorisent ce nom. S'il n'existe pas sur la machine,
  VirtMix le fabrique ; s'il est déjà déclaré dans ta propre configuration PipeWire,
  c'est la tienne qui fait autorité. La clé reste une liste pour que le fichier garde
  la même forme d'une version à l'autre.
- `engine` — échantillonnage et taille de buffer forcés. `0` = automatique, et
  n'est alors pas imposé au démarrage.
- `buses` — les bus que VirtMix doit **recréer** au lancement. Uniquement les
  siens : un `sink.*` déclaré dans ta propre configuration PipeWire n'y figure pas,
  il serait créé en double.
- `strips` — une par nœud, désignée par son `node.name`. `sends` liste les
  destinations actives par leur étiquette (`"A1"`, `"B1"`), ce qui rend le fichier
  lisible et retouchable à la main. `channel` et `gate` n'existent que sur une
  entrée.
- `apps` — le Bus Mapper : quelle application joue sur quel bus.

**Ce qui est absent n'est jamais effacé.** Débrancher un micro USB une journée ne
coûte ni son canal, ni son gate, ni ses envois : ils l'attendent. C'est la même
règle que pour un casque Bluetooth éteint, marqué « hors ligne » et dont le bouton
reste visible, grisé, jusqu'à son retour. Seuls les bus font exception — VirtMix
les fabrique, donc un bus qui n'est plus là est un bus supprimé.

Le plus simple reste de ne pas éditer ce fichier : le panneau **⚙** propose les
périphériques réellement présents, pour les sorties comme pour les entrées. S'il
devient illisible (une accolade oubliée), VirtMix le met de côté en
`config.json.invalide` plutôt que de l'écraser.

**Mise à jour depuis une version antérieure à 1.2.0** : la clé `inputs` n'existait
pas. Elle est alors remplie toute seule avec les entrées que le pupitre **routait
déjà** — celles portant un envoi actif, donc celles qui servaient vraiment. Rien à
faire à la main, et la section SOURCES ne se vide pas.

### Enregistrer, exporter, importer

Les trois boutons de la carte **CONFIGURATION** du panneau ⚙ :

| | Ce que ça touche |
|---|---|
| **ENREGISTRER LA CONFIG** | écrit `~/.config/virtmix/config.json` — la config appliquée au démarrage. Le seul geste qui la modifie. |
| **EXPORTER UNE COPIE** | écrit le même document au chemin indiqué, pour archiver ou donner. Ne vaut pas enregistrement. |
| **IMPORTER UN PROFIL** | lit un fichier et l'applique **sans rien écrire**. Pour qu'il devienne ta config de démarrage, clique ensuite sur ENREGISTRER. |

Le chemin se tape (`~` accepté) ou se choisit dans le sélecteur du bureau quand la
machine a `zenity` ou `kdialog`.

Un import **remplace tout le pupitre**, d'où la confirmation en deux temps. Un
profil venu d'une autre machine s'applique quand même : les périphériques qu'elle
avait et que tu n'as pas sont conservés en attente, les bus sont recréés, et les
noise gates demandés sont installés.

## Ce que VirtMix écrit hors de son propre dossier

Deux familles de fichiers de configuration PipeWire, parce que ni un micro virtuel
ni un noise gate ne survivent autrement à un redémarrage :

| Fichier | Quand | Ce que c'est |
|---|---|---|
| `~/.config/pipewire/pipewire.conf.d/60-virtmix-micro-virtuel.conf` | au premier lancement, si la machine n'a pas déjà ce micro virtuel | déclare le micro virtuel pour qu'il revienne à chaque démarrage |
| `~/.config/pipewire/filter-chain.conf.d/virtmix-gate-<micro>.conf` | à la première activation d'un gate sur un micro | le filter-chain LADSPA de ce micro |

Ils portent tous les deux le préfixe `virtmix` et ne sont jamais écrits ailleurs.

Poser un effet **active et redémarre `filter-chain.service`** (service utilisateur,
sans `sudo`) : l'activer garantit que la chaîne revient à l'ouverture de session, le
redémarrage la charge tout de suite — au prix d'un bref silence sur les micros déjà
équipés. La désinstallation ne le désactive pas : d'autres filtres que les nôtres
peuvent en dépendre.

Cocher « Démarrer avec la session » écrit enfin
`~/.config/autostart/virtmix.desktop`, que la désinstallation retire.

Les bus créés par l'appli ne laissent, eux, rien dans la configuration de PipeWire :
ce sont des processus `pw-loopback` qui disparaissent avec la session. Ils sont
inscrits dans le profil et **relancés au démarrage suivant**, avec leur nom, leur
fader et leurs envois.

## Limitations connues

- **Pas de gain par envoi.** Chaque sortie a bien son propre fader — elle apparaît
  comme une tranche —, mais on ne peut pas régler *à quel niveau une tranche donnée
  part vers A1 par rapport à A2*. Baisser la source pour équilibrer le casque
  Bluetooth baisse aussi ce qui va dans la carte son. C'est structurel : un lien
  PipeWire ne porte pas de volume, il faudrait un nœud intermédiaire par couple
  (tranche × sortie).
- **Le micro d'un casque Bluetooth n'a pas de VU-mètre.** Le mesurer forcerait tout
  le casque en HFP mono 16 kHz : la qualité d'écoute s'effondrerait pour afficher
  une barre. Le micro reste utilisable, c'est la mesure qui est retirée.
- **Deux sorties simultanées partagent une horloge.** PipeWire fusionne les
  périphériques d'un même graphe ; un décrochage du lien radio se propage donc aux
  enceintes. C'est structurel, pas un réglage à trouver.
- **Les gates dont le micro a disparu ne sont pas supprimés tout seuls** — une
  interface débranchée est indiscernable d'une interface partie. ⚙ propose le
  ménage.

## Développement

```sh
cargo test      # parsers, résolution de config, bornes du gate, table de routage
cargo run
```

Les tests ne couvrent que du texte et des règles pures ; tout le reste touche au
vrai graphe audio et se vérifie à la main — pourquoi `pw-dump` ment sur le volume,
pourquoi les bornes du gate ne sont pas des Hz, pourquoi un bus n'appartient pas
forcément à l'appli.

## Licence

MIT — voir [LICENSE](LICENSE).
