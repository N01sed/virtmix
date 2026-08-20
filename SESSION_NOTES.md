# VirtMix — notes de reprise

Ce que le code ne dit pas tout seul. L'historique git est désormais la source de
vérité pour « qui a changé quoi » ; ce fichier ne garde que le *pourquoi*.

## Le projet

Table de mixage virtuelle pour PipeWire, façon Voicemeeter. Rust + Slint pour
l'UI, `pipewire-rs` pour le cœur natif, et un shell-out vers les outils de
référence (`wpctl`, `pw-link`, `pactl`, `pw-loopback`, `pw-metadata`, `pw-cli`)
pour les actions ponctuelles.

## Arborescence

```
src/
  main.rs        démarrage seul : instance, preflight, backend Slint, fenêtres, App
  instance.rs    un seul VirtMix à la fois (socket abstrait + rappel de la fenêtre)
  profile.rs     LA config dure : tout le pupitre dans un fichier (+ export/import)
  config.rs      micros virtuels B1..Bn + les sorties A1..An : une section du profil
  preflight.rs   les prérequis de la machine : fatal / dégradé
  app/
    mod.rs       struct App (modèles, état, timers), partagée par Rc
    models.rs    rebuild (structurel) / sync (léger)
    handlers.rs  callbacks des 2 fenêtres + apply_gate / remove_gate / change_output
    persist.rs   relève le pupitre depuis l'écran, et l'applique au graphe
    timers.rs    VU-mètres 40 ms, états 500 ms, témoin « non enregistré » 1 s
  routing.rs     d'où part le signal d'un strip, et comment l'envoyer
  fx.rs          noise gate des micros (filter-chain LADSPA)
  audio/
    mod.rs       ré-exports
    cmd.rs       le seul endroit qui lance un processus
    engine.rs    thread PipeWire natif : registry live + métering
    volume.rs    wpctl        links.rs     pw-link
    apps.rs      pactl        settings.rs  pw-metadata + systemctl
    loopback.rs  pw-loopback  devices.rs   sorties disponibles (pactl)
    vmic.rs      micros virtuels : crée ceux qui manquent, purge les autres
ui/
  theme.slint    Palette      widgets.slint  FlatButton, ToggleBar, VuMeter,
  types.slint    structs                     GateRow, SettingsCard
  strip.slint    StripView (une tranche)     matrix.slint   Bus Mapper (carte de ⚙)
  appwindow.slint  gate.slint                (les 2 fenêtres)
  preflight.slint  la fenêtre qui remplace l'appli quand elle ne peut pas tourner
tests/fixtures/  vraies sorties des outils, capturées sur la machine
```

`build.rs` ne compile que `ui/appwindow.slint`, qui ré-exporte les autres fenêtres
et les structs.

## Les deux ou trois choses non évidentes

### Le point de départ d'un lien dépend de trois facteurs

C'est le piège central du projet, et la raison d'être de `routing.rs`. Selon la
nature du strip **et** la destination, le lien ne part pas du même nœud :

| strip | vers une sortie A1..An | vers un micro virtuel B1..Bn |
|---|---|---|
| micro sans gate | le nœud brut | le nœud brut |
| micro avec gate | `fx.<micro>` | `fx.<micro>` |
| bus | `playback.<bus>` | `playback.<bus>` |

La destination ne change plus le point de départ — mais elle l'a changé, et c'est
ce qui a produit le bug ci-dessous. Cette table est encodée une seule fois, dans
`StripSource`, et testée (`routing.rs`, `table_des_points_de_depart`).

### Les ports monitor d'un sink sont PRE-fader

Le piège le plus coûteux du projet, parce qu'il ne s'entend pas depuis la machine
qui l'émet : un bus envoyé dans le micro virtuel partait de son nœud brut, donc de
ses ports `monitor_*`, et arrivait **à plein niveau** chez les interlocuteurs
pendant que le fader affichait 28 %.

PipeWire tient **deux** tableaux de volume par nœud, et `wpctl` n'en écrit qu'un :

```
channelVolumes = 0.021485      ← le fader (0.28³, échelle cubique)
monitorVolumes = 1.000000      ← les ports monitor, intacts
monitor.channel-volumes = false
```

`monitor.channel-volumes = true` fait suivre le second au premier, mais c'est une
propriété lue **à la construction du nœud** : l'écrire à chaud via `pw-cli
set-param` est accepté sans effet rétroactif, et de toute façon les bus d'un
utilisateur viennent de SA conf, qu'on ne réécrit pas. (`vmic.rs` la pose sur le
micro virtuel, qui est le seul nœud que l'appli déclare elle-même.)

La parade est donc dans le routage : partir de `playback.<bus>`, qui lit **après**
le volume, exactement comme le fait déjà l'envoi vers une sortie. Mesuré sur
`sink.musique`, fader à 28 %, tonalité d'entrée à −12 dBFS :

| point de départ | niveau mesuré |
|---|---|
| `sink.musique` (monitor) | **−11,2 dBFS** — le fader ne l'atteint pas |
| `playback.sink.musique` | −38,8 dBFS |

Deux conséquences à connaître :

- **Tout ce que l'appli affiche comme un bus n'est pas un loopback.** La sortie
  principale s'affiche ainsi pour avoir son fader, et une sortie matérielle n'a pas
  de `playback.*`. `links::post_fader_node` retombe alors sur le nœud brut : le
  monitor, même pré-fader, vaut mieux que pas de son du tout.
- **Un lien laissé par une version précédente doit être reconnu.** `mic_points`
  rend les deux points de départ possibles pour lire l'état du bouton, et
  `route_bus_to_mic` coupe l'ancien dès qu'on touche au bouton — sans quoi le
  rallumer donnerait deux liens, donc le bug en double.

**Attention avec `pw-cli set-param <id> Props`** : écrire un seul champ **remet les
autres à leur défaut**. Un `{ monitorVolumes = [...] }` isolé a remis
`channelVolumes` à 1.0 en pleine session. Pour lire, `enum-params` ; pour écrire un
volume, `wpctl`.

### Le volume : `pw-dump` ment, et l'échelle n'est pas linéaire

Deux pièges distincts, qui se combinent pour donner des mesures incohérentes.

- **`pw-dump` renvoie des `Props` périmés.** Il affichait `channelVolumes = 1.0`
  pendant que `wpctl get-volume` disait 0.40. Seul `pw-cli enum-params <id> Props`
  interroge le nœud en direct. C'est ce qui a d'abord fait croire que le volume ne
  vivait pas dans les `Props` du nœud. Vaut aussi pour les ports de contrôle LADSPA
  (`fx::read_gate` passe donc par `enum-params`).
- **L'échelle est cubique** : `channelVolumes = (volume wpctl)³`. Vérifié sur trois
  points (0.25 → 0.015625, 0.6 → 0.216, 0.8 → 0.512, écart ≤ 3e-17). Lire depuis le
  registry impose donc `cbrt()` pour rester dans la même échelle que les faders et
  que `audio::set_volume`, qui écrit toujours via `wpctl`. Lecture et écriture
  passent volontairement par des chemins différents (registry / wpctl) : c'est
  cette conversion qui les réconcilie.

### Le noise gate

- **Le piège qui rendait le gate muet.** `gate_1410` déclare ses deux ports
  « key filter » avec `LADSPA_HINT_SAMPLE_RATE` : les bornes annoncées
  (`0.0007..0.1` et `0.005..0.49`) sont des **fractions du taux d'échantillonnage**,
  pas des Hz. Le filter-chain de PipeWire les prend telles quelles pour initialiser
  les ports → passe-bas de détection à **0,49 Hz** → le détecteur ne voit plus
  aucun son → la porte ne s'ouvre jamais, quel que soit le seuil. Mesuré : gate
  actif, seuil −70 dB, sortie **silence totale** ; le même signal avec HF = 23520 Hz
  (0,49 × 48000) ressort à −35,3 dBFS.
  Conséquence : ces deux ports doivent être **écrits explicitement**, jamais laissés
  au défaut du plugin. `set_key_filters` le fait dès qu'un gate est découvert, ce
  qui répare aussi les gates créés avant. La fixture `pw-cli-gate-props.txt` porte
  les valeurs cassées : c'est le test de non-régression.
  Les bornes bougent avec le taux (à 192 kHz le coupe-bas ne descend pas sous
  134 Hz) : aucun défaut fixe n'est valable partout, d'où le bornage à l'écriture
  plutôt qu'un défaut dépendant d'un réglage moteur qui peut changer après coup.
- Nécessite le paquet **`swh-plugins`** (fournit `gate_1410.so`), dont le chemin
  n'est PAS le même partout : il se cherche (`fx::plugin_path`), il ne se suppose
  pas. Absent = gate indisponible et dit comme tel, cf. `preflight`.
- Un `filter-chain.service` systemd utilisateur existe déjà (fourni par le paquet
  `pipewire`). Il charge `~/.config/pipewire/filter-chain.conf.d/*.conf`
  **au démarrage seulement**. Créer un gate = écrire le fragment de conf +
  `systemctl --user restart filter-chain.service`.
- Lancer `pipewire -c <fichier.conf>` en standalone **échoue** (`can't find
  protocol 'PipeWire:Protocol:Native'`) : un fragment ne suffit pas, il manque
  les modules de base. Passer par le service est le bon mécanisme.
- **Une fois le nœud créé, tous les réglages s'appliquent en direct**, sans
  redémarrage ni coupure audio, via
  `pw-cli set-param <id_du_nœud_de_CAPTURE> Props '{ params = [ "gate:<port>" <val> ] }'`.
  C'est le point le moins évident : les ports de contrôle LADSPA sont exposés sur
  le nœud de **capture**, pas celui de lecture.
- Gate désactivé = bypass via `"gate:Output select (...)"` = `1.0`. Le nœud n'est
  jamais démonté.
- Création **paresseuse** : le filter-chain n'apparaît qu'à la première activation
  réelle.
- **Couper ≠ supprimer, et c'est voulu.** « GATE COUPÉ » est un bypass : instantané,
  sans coupure, on compare avec et sans en une seconde. « ✕ SUPPRIMER LE GATE »
  retire vraiment le nœud — au prix d'un redémarrage du service. Les deux gestes
  n'ont pas le même coût, ils restent distincts.
- La suppression est le **miroir exact** de la première activation : on relève les
  destinations que `fx.<micro>` alimente (`snapshot_fx_dests`) **avant** de le
  faire disparaître, puis on les rebranche sur le micro brut (`finish_removal`).
  Sans cette reprise, supprimer un gate rendrait le micro muet partout — tous ses
  envois partaient de `fx.<micro>`.
- **Les gates orphelins ne sont jamais supprimés automatiquement.** Une interface
  USB momentanément débranchée est indiscernable d'une disparue ; perdre ses
  réglages au premier démarrage sans elle serait pire que le désordre. L'appli les
  compte et propose le ménage dans ⚙, c'est tout. Le compte vient de `pactl` et
  non du registry natif : celui-ci se remplit de façon asynchrone, et une liste
  vide au premier `rebuild` ferait passer TOUS les micros pour disparus.
- Le nom du fichier de conf ne porte qu'un **slug**, et `slugify` n'est pas
  inversible : le `node.name` du micro se relit dans le **contenu** de la conf
  (`node.name = "fx.<micro>"`).
- `node.autoconnect = false` sur `capture.props` **et** `playback.props` est
  indispensable : sans lui, WirePlumber relie automatiquement tout flux de capture
  sans cible à la source par défaut du système (le micro virtuel), ce qui crée une
  **boucle de feedback**. `node.passive = true` ne suffit pas — cette propriété
  concerne le maintien du graphe actif, pas l'auto-connexion. (Bug rencontré et
  corrigé ; voir l'historique git.)

### Échouer en silence est la panne la plus coûteuse

`audio/cmd.rs` ignore délibérément tous les résultats. C'est la bonne règle — une
commande audio ratée ne doit pas faire tomber le GUI — mais la contrepartie est
qu'un outil absent produit un **bouton inerte et pas un mot**. Sur la machine de
l'auteur tout est installé ; ailleurs, l'appli s'ouvrait et ne faisait rien.

Trois endroits produisaient ce symptôme, par trois chemins différents :

- **le chemin du plugin LADSPA écrit en dur** (`/usr/lib/ladspa/gate_1410.so`) —
  faux sur une Debian multiarch récente (`/usr/lib/<triplet>/ladspa`) comme sur
  Fedora (`/usr/lib64/ladspa`). `fx::plugin_path` parcourt `$LADSPA_PATH` puis les
  emplacements usuels ; l'ordre de recherche est testé avec un prédicat d'existence
  injecté, parce que c'est lui qui se trompe, pas l'accès disque ;
- **les outils absents**, que rien ne signalait ;
- **`expect` sur le thread PipeWire**, qui tuait le thread sans un mot.

`preflight` répond aux deux derniers, en deux niveaux :

| Manque | Conséquence | Niveau |
|---|---|---|
| socket PipeWire, `pactl`, `pw-link`, `wpctl` | rien ne fonctionne | fatal |
| `pw-loopback` | pas de création de bus | dégradé |
| `pw-cli`, `pw-metadata` | ni réglage du gate ni du moteur | dégradé |
| `gate_1410.so` | noise gate indisponible | dégradé |

- **Fatal** = `PreflightWindow` **à la place** de l'application, avec le paquet à
  installer. Une fenêtre principale vide passe pour un plantage ; une phrase et une
  commande `apt install` transforment ça en une minute de travail.
- **Dégradé** = un bandeau, et les commandes concernées grisées (`enabled` de
  `ToggleBar` et de `FlatButton`).
- **Le verdict est pur** (`Report::of` prend un prédicat) et testé ; la détection se
  réduit à un parcours de `$PATH` et deux `exists`. C'est le partage habituel du
  projet : la règle qui se trompe est testable, l'accès au système est mince.
- **`gate_available` exige le plugin ET `pw-cli`.** Un gate qu'on peut créer mais
  pas régler serait exactement le bouton inerte qu'on cherche à supprimer.
- Le drapeau `Shared::down` du moteur ne se lève qu'en cas d'**échec**, jamais en
  attente de connexion : un état initial « pas encore connecté » ferait clignoter
  une erreur à chaque démarrage normal. Il est relu à chaque `sync`, y compris à la
  sortie de `mainloop.run()` — si le serveur part en cours de session, l'écran est
  figé et faux, et c'est le seul cas où l'affichage ment.

### Un casque Bluetooth ne supporte pas d'être mesuré

Poser un VU-mètre sur un micro, c'est ouvrir un stream de capture dessus. Sur un
périphérique Bluetooth, cela réclame le transport SCO : BlueZ bascule la carte de
A2DP (stéréo 48 kHz) vers HFP `headset-head-unit` — **mono 16 kHz**. La qualité
d'**écoute** s'effondre parce qu'on voulait afficher une barre.

Mesuré, AirPods Pro connectés :

| virtmix | `bluez_output` |
|---|---|
| en marche (avant correctif) | `s16le 1ch 16000Hz`, profil `headset-head-unit` |
| arrêté | `s16le 2ch 48000Hz` |
| en marche (après correctif) | `s16le 2ch 48000Hz`, profil `a2dp-sink-sbc_xq` |

Le lien coupable était visible tel quel dans `pw-link -l` :
`bluez_input.<MAC>:capture_MONO -> virtmix.meter.<id>`.

- `bluez5.autoswitch-profile = false` côté WirePlumber **ne protège pas** : ce
  réglage empêche la bascule *automatique*, pas celle que l'on réclame soi-même.
  Le correctif doit être dans l'appli (`engine::meterable`).
- Le noeud reste un strip : utiliser ce micro délibérément est un choix légitime,
  et la bascule en HFP est alors assumée. Ce qui ne l'est pas, c'est de la
  déclencher pour dessiner un VU.
- **Le nom est le seul discriminant disponible.** Le noeud exposé par WirePlumber
  (`bluez_input.<MAC>`, `Audio/Source`) ne porte ni `device.api` ni
  `api.bluez5.profile` : ces propriétés ne vivent que sur le noeud SCO interne
  qu'il enrobe (`bluez_input_internal.*`, `Audio/Source/Internal`, jamais un strip).

### Deux sorties simultanées ne restent pas dans deux domaines d'horloge

Dès qu'un bus alimente une deuxième sortie, PipeWire **fusionne** les deux
périphériques dans un seul groupe d'ordonnancement. Vérifié sur AirPods + Audient
avec les trois montages possibles — lien direct, `pw-loopback` interposé,
`pw-loopback` avec `node.async = true` : résultat identique à chaque fois.

```
seul :    R 189  256 48000  bluez_output...            ← driver
relié :   R  91  512 48000  alsa_input.usb-Audient...
          R 189    0     0   + bluez_output...         ← devenu suiveur
```

C'est structurel (un graphe connexe n'a qu'un driver), donc inutile de chercher le
réglage qui l'éviterait. Conséquence à connaître : **un décrochage du lien radio se
propage à tout le graphe**, enceintes comprises. La parade est de fiabiliser le
lien (codec, `node.latency`), pas de changer le montage.

Bonne nouvelle en revanche : la sortie simultanée ne demande **aucune plomberie
spéciale**, un `pw-link` par destination suffit — `route_to_output` sait déjà le
faire pour n'importe quelle destination.

### S'adapter à n'importe quelle machine

`~/.config/virtmix/config.json` porte les micros virtuels et les sorties : `mics`
(`MAX_MICS` = 3 emplacements, B1..B3) et `outputs` (`MAX_OUTPUTS` = 5 emplacements,
A1..A5). Rien n'est compilé en dur ; le fichier est créé au premier lancement.
Les anciennes formes (`a1` / `a2`, `mic` singulier) sont encore relues, et
réécrites au format tableau au premier démarrage.

- **Les emplacements sont fixes, ils ne se compactent pas.** A2 reste A2 même si A1
  est vide. Sinon vider une sortie décalerait toutes les suivantes, et les boutons
  d'un strip changeraient de destination sous les doigts de l'utilisateur.
- **Une sortie absente n'est jamais oubliée.** C'est ce qui a changé avec les
  casques Bluetooth : un périphérique appairé est déconnecté la plupart du temps, et
  effacer son nom à chaque démarrage rendait le réglage inutilisable. Même arbitrage
  que pour les gates orphelins. Le bouton reste visible mais grisé (`OutputSlot.
  present`), et ⚙ affiche « hors ligne » — le réglage n'a pas l'air perdu.
  Seul garde-fou : si **aucune** sortie configurée n'est présente, on en installe une
  qui l'est, dans le premier emplacement **libre**. S'il n'y en a pas, on ne touche
  à rien : quatre choix délibérés valent mieux qu'un remplacement d'autorité.
- **Un même périphérique ne peut pas occuper deux emplacements** (`set_output`) :
  couper l'un couperait l'autre, et les deux s'allumeraient ensemble. C'est
  l'ancienne règle « A2 ne peut pas valoir A1 », généralisée.
- **Changer de sortie déplace les envois existants** (`change_output`). Sans ça,
  changer de casque éteindrait tous les boutons : les liens continueraient de
  pointer sur l'ancien périphérique. On relève qui envoie où **avant** de toucher
  à la config — `active_sends` la consulte.
- **`is_bus` est recalculé à la lecture** (`PwEngine::nodes()`), pas au moment où
  le nœud apparaît : il dépend de la sortie principale, que l'utilisateur peut
  changer en cours de route.
- **Un emplacement vide est un état normal**, pas une erreur : le garde-fou est dans
  `audio::set_link`, qui ignore un nom vide. Les strips masquent alors le bouton
  correspondant.
- **La sortie principale (A1) n'a plus rien de spécial pour le routage** — tous les
  emplacements se valent. Elle en garde deux usages, et deux seulement : c'est là
  que retombent les bus créés par `create_bus`, et c'est le repère de `is_bus`.
- **Chaque micro virtuel configuré est fabriqué par l'appli** s'il manque
  (`audio::vmic::ensure_all`) : `pactl load-module module-null-sink
  media.class=Audio/Source/Virtual` pour la session en cours, **plus** une conf
  dans `pipewire.conf.d` pour qu'il revienne au prochain démarrage — les
  applications mémorisent le micro choisi, il doit garder le même nom. Si le nœud
  existe déjà, on ne touche à rien.
- **B1 ne bouge jamais tout seul.** `config::resolve` ne réattribue `DEFAULT_MIC`
  qu'à un emplacement B1 VIDE ; une valeur déjà mémorisée n'est jamais remplacée
  d'autorité, même par le défaut — c'est le même risque que renommer A1, mais plus
  grave : Discord et OBS retrouvent leur micro par son nom exact. B2/B3 sont vides
  par défaut (facultatifs), et l'utilisateur peut renommer n'importe quel
  emplacement (y compris B1) depuis ⚙ — c'est un choix explicite, pas quelque chose
  que l'appli ferait d'elle-même.
- **`ensure_all` purge les confs orphelines en une passe** (`vmic::purge_stale_confs`
  prend la liste ENTIÈRE des micros actifs) : vider ou renommer B2 doit retirer sa
  conf sans toucher à celle de B1 ou B3, encore actifs.
- **Les sinks `sink.*` ne sont pas proposés comme sortie** : ce sont nos propres
  bus, les router vers eux est le rôle du Bus Mapper.
- **La liste des périphériques est relue à chaque `rebuild`, mais n'est appliquée
  que si elle a changé** (`refresh_outputs_if_changed`). Les deux moitiés comptent :
  un casque arrive par définition en cours de session, donc attendre ⟳ n'était pas
  tenable ; mais réécrire les modèles des combos à chaque reconstruction refermerait
  un menu ouvert sous le curseur. La comparaison sur `Vec<Device>` tranche — quand
  elle est vraie, refaire les menus est justement ce qu'on attend.
- **Un strip ne propose pas de s'envoyer vers lui-même** (`Strip.output-self`). La
  sortie principale s'affiche comme un bus, pour son fader ; sans ça elle montrait un
  bouton A1 sans effet audible (PipeWire refuse la boucle) mais qui restait allumé.

### Ce que PipeWire laisse faire sur un flux d'application

Mesuré le 19/08/2026, avant d'engager les tranches d'application (fader, mute, VU et
envois A/B par application). La question qui décidait de tout : **WirePlumber possède
le routage des flux — laisse-t-il un lien posé à la main ?**

Oui, et solidement. `pw-link "<node du flux>" <sink>` ajoute une destination **sans
retirer** celle que WirePlumber a posée : le flux sort alors sur les deux. Ce lien
supplémentaire survit à

- un `pactl move-sink-input` — c'est-à-dire au Bus Mapper qui déplace l'application
  d'un bus à l'autre ; le lien de politique suit le nouveau bus, le lien manuel reste ;
- un flux gelé puis repris (`SIGSTOP`/`SIGCONT` sur le lecteur).

Il disparaît évidemment avec le nœud quand l'application se ferme : c'est à l'appli de
le reposer quand le flux réapparaît.

**Le fader d'un flux s'applique AVANT l'envoi**, et sur la même échelle cubique que
partout ailleurs. Sur un 1 kHz stable : 100 % → −9,25 dBFS, 50 % → −27,31 dBFS, soit
−18,06 dB d'écart quand `20·log10(0,5³)` en prédit −18,06. Un fader par application a
donc bien le sens attendu, y compris sur ses envois.

**Un VU par application est mesurable** : `pw-record --target "<node du flux>"` rend le
signal du flux, ce qui est le mécanisme que `spawn_meter` utilise déjà pour les autres
nœuds.

**L'identité d'un flux ne tient pas à son index.** Après fermeture et relance de la
même application : index pulse 391466 → 392615, `object.serial` 391465 → 392614, mais
`node.name` et `application.name` inchangés. PulseAudio lui-même mémorise par nom
d'application (`module-stream-restore.id = "sink-input-by-application-name:…"`). La clé
de persistance des réglages par application est donc `application.name` — avec une
réserve : ce n'est pas toujours le nom de l'application. Discord expose
`application.name = "WEBRTC VoiceEngine"` et `application.process.binary = "Discord"`.

**Piège de méthode** : ne rien mesurer sur de la musique. Deux relevés du même flux à
volume identique ont donné −33 puis −18 dBFS — le programme varie plus que ce qu'on
cherche à mesurer. Signal stable obligatoire.

Non vérifié : la tenue sur plusieurs heures, et ce que devient le lien manuel si
WirePlumber recharge sa politique (`systemctl --user restart wireplumber`).

**Et pourtant, l'appli ne fait pas de tranche par application.** Tout ce qui précède
marche ; le modèle, lui, ne tient pas. Une application joue **dans** un bus : le bus
porte déjà son signal. Donner à l'application ses propres envois crée un second chemin
vers la même destination — allumer A2 sur Spotify ET sur le bus Musique fait arriver le
même son deux fois sur A2, avec le doublement de niveau et le filtrage en peigne que
deux trajets de latences différentes produisent. Les deux modèles sont exclusifs : la
tranche est l'application, ou la tranche est le bus. VirtMix retient le bus, et le Bus
Mapper décide dans lequel joue chaque application.

Si le besoin revient, il faudra une exclusion mutuelle : un envoi direct d'une
application retire son signal du bus, ou l'inverse. Essayé et retiré le 19/08/2026.

### Un bus n'appartient pas forcément à l'appli

Retirer un bus, c'est arrêter le processus qui le porte — ses deux nœuds et tous
leurs liens partent avec lui. Encore faut-il que ce processus soit à nous.

Les `sink.*` déclarés dans `~/.config/pipewire/pipewire.conf.d/` sont chargés
**dans le démon** : ils ressemblent en tout point aux nôtres (même préfixe, même
`media.class`), mais leur « processus » est PipeWire lui-même. Les arrêter
couperait tout le son de la machine.

La discrimination se fait en remontant `node → client.id → Client` et en exigeant
`application.process.binary == "pw-loopback"` :

| bus | binaire du client |
|---|---|
| `sink.jeux`, `iD14_Stereo`… (conf utilisateur) | `pipewire` |
| sinks matériels | `wireplumber` |
| bus créé par l'appli | `pw-loopback` |

`owned_buses()` est à la fois la liste affichée (bouton « ✕ RETIRER ») et le
garde-fou : la suppression ne peut tuer que ce qu'elle renvoie, donc jamais le
démon audio. C'est testé sur une vraie capture contenant les trois cas
(`pw-dump-buses.json`).

Un bus ainsi créé ne survit pas à la fermeture de session — contrairement à un
gate, dont la conf est sur disque. C'est voulu : un bus est un objet de travail.

### Lire les vraies bornes d'un plugin LADSPA

Le bug du gate venait de bornes mal interprétées : il faut pouvoir les vérifier.
`analyseplugin` (paquet `ladspa-sdk`) le fait, mais il n'est pas installé ici. À
défaut, une trentaine de lignes de `ctypes` suffisent — le descripteur LADSPA est
une simple structure C :

```
UniqueID(u64) Label(ptr) Properties(i32) Name Maker Copyright
PortCount(u64) PortDescriptors(*i32) PortNames(**char) PortRangeHints(*{i32,f32,f32})
```

Ce qu'il faut regarder dans `HintDescriptor` : `0x8` = **SAMPLE_RATE** (les bornes
sont des fractions du taux, c'est le piège du gate), `0x10` = LOGARITHMIC,
`0x20` = INTEGER, et le champ de défaut sur `0x3C0` (`0x40` MINIMUM, `0x140`
MAXIMUM…). Ne jamais supposer qu'un port « (Hz) » contient des Hz.

### La config dure : deux pièges, tous les deux silencieux

Le profil (`profile.rs`) conserve tout le pupitre — bus, volumes, canaux, gates,
**routage** — et le réapplique au démarrage (`app/persist.rs`). Deux choses que la
première version faisait mal, et dont aucune ne se voyait sans mesurer.

**1. L'entrée d'un filter-chain ne se rebranche pas toute seule.** Sa conf déclare
`node.autoconnect = false` : au démarrage suivant, `filter-chain.service` recrée
bien `fx.<micro>`, mais `capture.fx.<micro>` n'est reliée à rien. Le micro affichait
donc « gate actif » en étant parfaitement muet, jusqu'à ce qu'on touche un bouton.
D'où le `fx::relink_mic_channel` dans l'application du profil — c'est le seul geste
qui ne se déduit d'aucun état visible.

**2. Le registry PipeWire se remplit de façon asynchrone.** Câbler après un délai
fixe marche neuf fois sur dix ; la dixième, un nœud n'est pas encore annoncé, sa
tranche est sautée — puis le relevé périodique conserve ce demi-état **par-dessus le
profil**. Autrement dit, un démarrage un peu lent *effaçait* le routage qu'on était
en train de remonter. On attend donc que la liste des nœuds soit non vide **et
stable d'un tour à l'autre** (`wire_when_settled`), et si PipeWire ne répond pas du
tout, on ne relève rien : le fichier reste intact plutôt que d'être remplacé par
l'état d'une machine muette. Règle générale : `applied` garde le relevé, jamais
l'inverse.

Le reste découle de deux invariants, testés dans `merge` : **ce qui est absent n'est
jamais effacé** (un micro USB débranché garde canal, gate et envois — même règle que
pour une sortie absente), **sauf les bus**, que l'appli fabrique elle-même et dont
la disparition est donc une suppression.

**3. « Modifié » se compare au FICHIER, pas à l'état vivant.** Il n'y a pas de
sauvegarde automatique : seul ENREGISTRER écrit. Il faut donc un témoin, et le
piège est le critère. Comparer les `Profile` en mémoire fait passer *chaque
démarrage* pour une modification, parce que `config::resolve` complète les
emplacements (2 → 5) alors que le fichier les stocke tronqués. On compare donc les
**documents écrits** (`to_json`), ce qui pose la seule question qui vaille : « le
fichier changerait-il ? ». D'où `SAVED`, gardé en JSON et non en `Profile`.

### La zone de notification

`SystemTrayIcon` est **natif dans Slint ≥ 1.17** (backend `ksni` sur Linux, feature
`system-tray` activée par défaut) : aucune dépendance à ajouter, et surtout pas de
GTK. C'est un composant de premier niveau — pas de fenêtre, exactement un `Menu`
enfant — et **tant qu'il est visible il maintient la boucle d'événements**, ce qui
est précisément ce qui permet à l'appli de survivre à la fermeture de sa fenêtre.

Deux choses à savoir :

- **Ne pas cacher la fenêtre soi-même dans `on_close_requested`.** Répondre
  `HideWindow` suffit : c'est Slint qui la retire. L'appeler en plus revient à la
  manipuler au milieu du traitement de son propre événement.
- **Arrêter les timers en se rangeant.** L'appli ne quitte plus : sans ça, elle
  continuerait indéfiniment à lancer 4 `pactl` par seconde (rafraîchissement des
  applications) pour animer une fenêtre que personne ne regarde.
- **Et suspendre les VU-mètres**, ce qui n'est pas la même chose. Arrêter les timers
  arrête l'affichage, pas la mesure : un flux de metering est un flux de *capture*,
  que PipeWire programme à chaque quantum sur son thread temps réel tant qu'il est
  actif. Les timers coupés, `data-loop.0` tournait toujours à ~6 % d'un cœur. Comme
  les objets pw ne sont pas `Send`, on ne peut pas toucher aux streams depuis le
  GUI : l'ordre passe par un `pw::channel` dont le récepteur est greffé sur la
  boucle PipeWire, et c'est elle qui appelle `set_active(false)`. Le drapeau est
  aussi lu à l'apparition d'un nœud — un périphérique branché pendant que la console
  est rangée ne doit pas repartir un flux actif. Mesuré : **71 → 2 ticks/5 s**.

**Une seule instance** (`instance.rs`), conséquence directe du tray : la console est
invisible, on reclique sur l'icône du bureau, et deux VirtMix se disputent le même
pupitre. Le verrou est un socket du **namespace abstrait** de Linux, pas un fichier :
le noyau libère l'adresse à la mort du processus, donc pas de verrou périmé à
détecter, pas de PID à valider, rien à nettoyer après un `kill -9` — les trois pièges
habituels de l'exercice. Le même socket sert d'IPC : être contacté veut dire
« quelqu'un a relancé VirtMix », et la console se remontre. Le nom inclut
`XDG_RUNTIME_DIR`, car le namespace abstrait est partagé par toute la machine et non
par utilisateur.

Piège de VÉRIFICATION, pas de code : `xdotool windowclose` **détruit** la fenêtre X
(`XDestroyWindow`) au lieu d'envoyer `WM_DELETE_WINDOW`. winit se retrouve alors avec
un drawable mort et panique sur un `GetGeometry` non vérifié — ce qui ressemble
exactement à un bug de l'appli, et n'en est pas un. Pour tester la croix, activer la
fenêtre puis `xdotool key alt+F4`, et laisser le gestionnaire de fenêtres faire son
travail. Vérifier la visibilité avec `xwininfo | grep IsViewable` : `xdotool search`
trouve encore la fenêtre cachée, Slint la démappe sans la détruire.

### La chaîne d'effets : deux plugins dans un seul filter-chain

`fx.rs` porte maintenant **gate → compresseur** (SC4 mono), pas un seul plugin. Ce
qu'il faut savoir avant d'en ajouter un troisième :

- **La version MONO du compresseur** (`sc4m_1916`, pas `sc4_1882`). Nos filter-chains
  sont mono (`audio.channels = 1`) ; le stéréo laisserait une entrée et une sortie
  dans le vide. Même paquet que le gate, donc rien de plus à installer.
- **L'ordre a un sens.** Le gate d'abord : l'inverse remonterait le bruit de fond
  entre les phrases avant qu'il soit coupé, et le gate déciderait sur un signal déjà
  nivelé — son seuil n'aurait plus de rapport avec ce qu'on entend.
- **SC4 n'a pas de port de bypass.** Ratio 1:1 + rattrapage 0 dB *est* l'état coupé,
  à l'écriture comme à la relecture (`parse_comp` en déduit `enabled`).
- **Les deux plugins sont toujours écrits**, même inutilisés : chacun se neutralise
  par ses propres réglages, ce qui évite un redémarrage de service pour en activer un.
- **Les confs d'avant le compresseur doivent être réécrites** (`needs_upgrade`). Cette
  réécriture redémarre le service, donc détruit et recrée `fx.<micro>` : il faut
  reprendre le chemin complet de création (relever les destinations *depuis
  `fx.<micro>`* cette fois, puis recâbler), sinon le micro devient muet.
- **Un nœud fraîchement (re)créé part aux défauts du PLUGIN.** D'où l'écriture
  systématique d'un compresseur neutre quand le profil n'en porte pas : ajouter cet
  effet à la chaîne ne doit pas changer le son de qui ne l'a pas demandé.
- Contrairement au gate, **aucun port de SC4 n'est une fraction du taux
  d'échantillonnage** : pas de piège équivalent à `key_bounds` ici.
- **Le seuil descend à -60 dB, alors que le plugin en déclare -30.** Les bornes
  LADSPA sont *consultatives* : le filter-chain de PipeWire ne les applique pas
  (écrire -80 se relit -80), et SC4 calcule juste bien en dessous. Mesuré en
  pilotant le plugin hors PipeWire par ctypes, sinus, 4:1 — signal -20 / seuil -60
  donne -50,1 dB là où la théorie dit -50 ; signal -40 / seuil -60 donne -55,2 pour
  -55 attendu. À -30, un micro un peu discret ne franchit jamais le seuil : le
  compresseur est actif et ne fait rien. La borne vit dans `COMP_THRESHOLD_MIN`, et
  l'UI la reçoit de l'appli plutôt que de la recopier.

C'est le symétrique du piège du gate : là, les bornes déclarées devaient être prises
au sérieux (ce sont des fractions) ; ici, elles sont juste trop prudentes. Dans les
deux cas la leçon est la même — **mesurer le plugin, ne pas croire son descripteur**.

Les ports se relisent tous dans la même sortie `pw-cli enum-params` ; `parse_ports`
filtre sur le préfixe (`gate:` / `comp:`) et remet à zéro dès qu'il croise un port
d'un autre plugin, sans quoi une valeur serait attribuée au mauvais effet.

### Les propriétés PipeWire sont un dictionnaire, pas une ligne de commande

`--capture-props` / `--playback-props` de `pw-loopback` reçoivent du SPA-JSON. Une
valeur contenant une espace **doit être entre guillemets** : sans eux, « Musique de
fond » devient trois clés, `pw-loopback` refuse de démarrer, et le bouton « + BUS »
ne fait rien du tout — pas de message, juste un processus zombie. Le bug a vécu
longtemps parce que tous les bus de test tenaient en un mot.

Le `node.name`, lui, n'a pas besoin de guillemets : `slugify` le réduit à
`[a-z0-9-]`, donc il ne peut rien refermer. C'est la description qui est libre, et
c'est elle qu'il faut échapper (guillemets, antislashs, caractères de contrôle).

### Divers

- Le nom du canal d'un micro est choisi **à la capture** du filter-chain : changer
  de canal après coup ne recâble que l'entrée, pas les routages en aval.
- Redémarrer `filter-chain.service` recharge TOUS les filter-chains → bref glitch
  sur les micros déjà équipés, pas seulement le nouveau. Acceptable vu la
  fréquence d'usage.
- **Curseurs logarithmiques** (`GateRow.logarithmic`) dès que la plage couvre
  plusieurs décades : 2–4000 ms, 240–23520 Hz. En linéaire, tout ce qui sert tient
  dans le premier dixième de la course.
- Les réglages DSP ne s'appliquent qu'au **relâchement** du curseur (`released`),
  pas à chaque pixel : un glissement ne déclenche pas cent `pw-cli set-param`.
- Les parsers de sortie d'outils sont séparés de l'I/O (`parse_*`) et testés sur
  de vraies captures. Avec la résolution de config, les bornes du gate et la table
  de routage, c'est tout ce que les tests couvrent — et c'est le filet qui a permis
  la restructuration.

## Limitations connues

1. **Pas de gain par sortie.** Voicemeeter en a un sur chaque A1/A2/A3 ; ici la
   seule compensation possible est en amont, ce qui déséquilibre les autres
   sorties. Ça se voit dès qu'une carte son et un casque Bluetooth n'ont pas le
   même niveau — c'est-à-dire toujours. (Prochain chantier : faire de chaque sortie
   un bus, comme le décrit `PLAN_POTATO.md`, lot 2.)
2. **Le mode dégradé est figé au démarrage.** Installer `swh-plugins` pendant que
   l'appli tourne ne dégrise pas le bouton GATE : `preflight` ne passe qu'une fois.
   Relire à chaque `sync` coûterait un parcours de `$PATH` deux fois par seconde
   pour un événement qui arrive une fois dans la vie d'une installation.
3. **`pactl` et `pw-link` tournent toujours 2 fois par seconde** dans `sync` (le
   volume, lui, passe désormais par le registry natif). C'est le prochain
   gisement si le coût CPU redevient un sujet.

Résolu depuis : le micro virtuel unique. `config.mic` est devenu `config.mics`
(B1..B3, cf. « S'adapter à n'importe quelle machine ») ; B1 garde le comportement
d'avant (créé et jamais renommé tout seul), B2/B3 sont facultatifs et se nomment
depuis ⚙. A5 est arrivé au même moment (`MAX_OUTPUTS` 4 → 5) : la généralisation
A1..An n'a rien demandé de plus qu'une constante.

## Vérifications manuelles

Les tests ne couvrent que du texte et des règles pures — tout le reste touche au
vrai graphe audio. Après une modification qui touche au routage :

- fader + mute sur un bus et sur un micro ;
- chaque sortie sur un bus, puis sur un micro (indépendantes les unes des autres) ;
- **plusieurs sorties allumées en même temps** sur le même strip : le son doit
  sortir sur toutes, et en couper une ne doit pas toucher aux autres — c'est le
  comportement Voicemeeter qui a motivé la généralisation ;
- → MIC sur un bus, puis sur un micro ;
- **le fader d'un bus doit s'entendre DANS le micro virtuel** : → MIC allumé, baisser
  le fader à 30 % et enregistrer `micro-virtuel` (ou demander à quelqu'un sur
  Discord). C'est la vérification qui manquait — le niveau côté micro virtuel n'a
  jamais été comparé à celui de la sortie ;
- changement de canal d'un micro, **avec et sans gate actif** ;
- activation d'un gate sur un micro qui a déjà des envois actifs : ils doivent
  être migrés vers `fx.<micro>` et rester audibles ;
- **suppression de ce même gate** : les envois doivent revenir sur le micro brut
  et rester audibles (c'est le chemin inverse, et le plus facile à casser) ;
- création d'un bus, puis Bus Mapper pour y router une application ;
- **retrait de ce bus** : il disparaît de la rangée sans laisser de nœud ni de lien,
  et le bouton « ✕ RETIRER » ne doit apparaître sur AUCUN bus venant de la conf
  PipeWire de l'utilisateur ;
- **changement d'une sortie dans ⚙** : tout ce qui y était envoyé doit suivre
  (les boutons restent allumés, le son sort du nouveau périphérique) ;
- **un emplacement mis sur « aucune »** : ses boutons disparaissent des strips, les
  liens vers l'ancien périphérique sont coupés, et les AUTRES emplacements ne
  bougent pas de place ;
- **casque Bluetooth éteint puis rallumé** : son emplacement reste configuré, le
  bouton passe grisé puis redevient actif **sans toucher à ⟳**, et le nom ne
  disparaît pas de ⚙ ;
- **un menu de ⚙ ouvert pendant qu'une application démarre ou s'arrête** : il ne
  doit pas se refermer (c'est ce que la comparaison de `refresh_outputs_if_changed`
  protège) ;
- **renommage d'un micro virtuel dans ⚙ (B1, B2 ou B3)**, puis redémarrage : il ne
  doit rester QU'UN `60-virtmix-*.conf` par emplacement encore configuré dans
  `~/.config/pipewire/pipewire.conf.d/`, aucun pour un emplacement vidé, et aucun
  fichier qui ne porte pas ce préfixe ne doit avoir bougé ;
- **activer B2 puis B3 depuis ⚙** : chacun crée son propre micro virtuel sans
  toucher à B1 ni aux confs des autres, et un strip peut envoyer vers les trois à
  la fois, indépendamment ;
- **A5** : cinquième sortie configurable dans ⚙, bouton A5 sur les strips comme
  A1..A4 ;
- `pw-link -l` au repos avant/après : le graphe doit être identique, et l'appli
  ne doit laisser aucun lien `virtmix.*` derrière elle en se fermant.

### Ce qui ne se vérifie que sur une session propre

Un utilisateur sans `~/.config/virtmix`, sans micro virtuel, sans `swh-plugins`.
Une VM, ou un second compte sur la machine — plus rapide, et suffisant. C'est le
seul test qui prouve que l'appli ne suppose plus la machine de son auteur :

1. sans `swh-plugins` : l'appli démarre, le bandeau le dit, le bouton GATE est
   grisé — et un `PATH` amputé de `pw-loopback` grise « + BUS » de même ;
2. PipeWire arrêté (`systemctl --user stop pipewire.socket pipewire`) : la fenêtre
   de prérequis s'affiche, pas une fenêtre vide ;
3. premier lancement nominal : la config se crée, le micro virtuel aussi, une
   sortie est choisie toute seule ;
4. `install.sh` puis `install.sh --uninstall` : rien ne reste des cinq
   emplacements, et les fichiers de réglages sont toujours là.

**Le gate ouvre-t-il vraiment ?** La vérification qui manquait, et sans laquelle
un gate muet passe pour un réglage mal compris. Elle ne demande pas de parler :

```sh
MIC=<node.name du micro>
pw-record --target "fx.$MIC" --channels 1 --format s16 /tmp/a.wav   # ^C après 3 s
pw-record --target "$MIC"    --channels 1 --format s16 /tmp/b.wav
```

Gate actif et seuil au minimum (−70 dB), les deux pics doivent être du même ordre.
Un `fx` à zéro pendant que le micro brut donne du signal = porte fermée en
permanence. C'est exactement la signature du bug des filtres de détection.
