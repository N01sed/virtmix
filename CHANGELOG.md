# Journal des versions

## 1.3.0

- **Un bouton REC sur chaque tranche.** Enregistrement indépendant, un `.wav` par
  piste dans `~/Music/VirtMix/`, même pour les sorties — capter exactement ce qui
  part vers le matériel. Construit sur `pw-record` : le point de capture est
  identique à celui du VU-mètre (le nœud pour un micro, son monitor pour un bus ou
  une sortie), donc jamais une surprise par rapport à ce qui s'affiche déjà.
  Aucune dépendance nouvelle — `pw-record` vient du même paquet que le reste des
  outils `pw-*` déjà requis.

## 1.2.4

VirtMix s'empaquette, et la chaîne d'effets d'un micro s'étend.

- **Un EQ 3 bandes, piloté par un pad XY.** Grave, médium, aigu — mais réglés d'un
  geste (tilt chaud/brillant, présence fine/pleine) plutôt qu'à coups de trois
  sliders. Portée volontairement asymétrique : le boost plafonne pile à la borne
  réelle du plugin (+6 dB), la coupe va plus loin (18 dB sur le tilt, 15 dB sur la
  présence) — une portée symétrique laissait la moitié de la course du pad sans
  aucun effet côté boost.
- **Un panoramique dur (gauche/centre/droite)** sur les envois d'une entrée : où le
  signal atterrit dans le champ stéréo d'une sortie, utile pour composer une image
  stéréo sur le micro virtuel plutôt que tout entendre centré.
- **La capture d'une vraie paire stéréo (bouton ST).** Une entrée qui expose deux
  canaux (ligne stéréo, micros XY) peut les capter ensemble, chacun placé en continu
  dans le champ stéréo par son propre curseur — plutôt que de n'en garder qu'un. Un
  filter-chain dédié, construit avec les plugins *builtin* `copy`/`mixer` de
  PipeWire : aucune dépendance externe. Incompatible avec le gate/compresseur/EQ,
  qui restent mono.
- **Un paquet Debian.** `./assets/paquet.sh` produit un `.deb` qui pose le binaire
  dans `/usr/bin`, les icônes dans le thème `hicolor` du système et l'entrée de menu
  dans `/usr/share/applications` — l'équivalent système de ce que l'installeur fait
  dans le dossier de l'utilisateur. Les deux voies coexistent sans se marcher dessus.
- **Les dépendances déclarées sont celles qui manquent vraiment.** `dpkg-shlibdeps`
  ne voit que ce que le binaire lie : il trouve la libc, fontconfig, freetype et
  PipeWire, mais **pas** les bibliothèques X11, Wayland et GL — winit les ouvre par
  `dlopen`, essayant Wayland puis retombant sur X11. Sans elles, VirtMix s'arrête au
  démarrage sur un échec qui ne nomme aucun paquet. Elles sont donc listées à la
  main, d'après les chaînes du binaire et non d'après une supposition.
- **`swh-plugins` est recommandé, pas requis** : sans lui, le bouton FX est grisé et
  tout le reste fonctionne. L'exiger imposerait une chaîne LADSPA à qui ne veut que
  le mixeur.
- **Installé par paquet, VirtMix renvoie vers `apt`.** Le bouton de mise à jour
  cherchait un dépôt git à côté du binaire et annonçait « sources not found » à qui
  n'en a jamais eu. Il dit désormais la commande qui convient. La vérification passe
  avant la recherche des sources : un marqueur laissé par une compilation antérieure
  ne doit pas reprendre la main sur le paquet installé.

## 1.2.3

Aucun changement de comportement pour l'utilisateur — nettoyage remonté par l'analyse
SonarQube et durcissement de la CI.

- **Les actions de la CI sont épinglées par empreinte de commit**, et non plus par une
  étiquette mutable (`@stable`, `@v2`) que qui prend la main sur le dépôt d'origine peut
  rediriger vers autre chose, sans qu'une seule ligne change ici. Contrepartie à
  connaître : `dtolnay/rust-toolchain@stable` fige aussi la version de Rust installée
  par la CI — il faudra Dependabot ou Renovate pour la remonter, sinon elle vieillira
  en silence.
- **Quinze fermetures qui ne faisaient qu'appeler une méthode disparaissent**
  (`|s| s.to_string()` devient `ToString::to_string`), remontées par SonarCloud sous la
  règle rust:S1612 — un lint que `clippy` n'active pas par défaut.
- **Deux fonctions repassent sous le seuil de complexité cognitive** en nommant ce que
  des fermetures imbriquées portaient à bout de bras : la boucle d'événements PipeWire
  gagne un type `Watcher`, et l'application du câblage se scinde en une fonction par
  responsabilité (niveaux, envois). Aucun changement de comportement : 180 tests au
  vert, clippy propre avec `-D warnings`.
- Le dossier `.claude` (outils locaux, pas du code du projet) est désormais ignoré par
  git.

## 1.2.2

- **La mise à jour recompile de zéro.** Elle retirait l'ancienne version et
  reconstruisait par-dessus le cache de `cargo` : les artefacts restaient liés aux
  bibliothèques du système telles qu'elles étaient à la compilation précédente. Si
  fontconfig ou PipeWire avaient changé entre-temps, l'édition de liens échouait — ou
  pire, le binaire obtenu ne démarrait pas. Le binaire installé et le cache sont
  désormais retirés avant reconstruction.
- **La mise à jour vérifie les prérequis.** Elle les sautait, si bien qu'une dépendance
  ajoutée depuis la dernière installation se manifestait par un échec au fond de `cargo`
  qui ne nommait aucun paquet. Le terminal est justement là pour poser la question.

## 1.2.1

- **Le VU-mètre suit le canal choisi.** Le flux de mesure se connectait au nœud en
  autoconnect : PipeWire le câblait sur les deux premiers ports, et il y restait. Un
  micro passé sur le canal 3 envoyait donc bien ce canal à sa destination, mais son
  VU montrait toujours le canal 1. Changer de canal coupait le son — parce que rien
  n'est branché sur les autres entrées de la carte — pendant que le seul indicateur
  disponible continuait de bouger et disait le contraire. Le VU montre désormais ce
  que la tranche envoie.

## 1.2.0

La table déclare ses entrées, et ne produit plus qu'un micro.

### Un seul micro virtuel

- **Il n'y en a plus qu'un, et son nom n'est plus un réglage.** Les trois micros
  virtuels configurables dans les paramètres étaient une mauvaise lecture du cahier
  des charges : VirtMix ne produit qu'une chose, sa sortie — celle que Discord et OBS
  voient comme un micro. C'est la fonction du projet, pas un périphérique parmi
  d'autres. Les applications mémorisent ce nom ; le laisser modifiable, c'était
  laisser les couper toutes d'un coup. Le panneau ⚙ le montre désormais en lecture
  seule.
- Une configuration PipeWire posée à la main sous ce nom continue de faire autorité :
  l'appli ne crée le nœud que s'il n'existe pas.

### Des emplacements d'entrée IN 1–3

- **Les trois emplacements libérés deviennent des entrées matérielles**, le pendant
  exact des sorties A1–A5. Étiquetés « IN 1–3 » et non « B1–B3 » : la lettre B désigne
  une destination, une entrée est un point de départ.
- **La rangée ne montre que les entrées déclarées.** Ce que la machine expose par
  ailleurs — profils inutilisés d'une carte son, boucle noyau que rien n'alimente,
  micro d'un casque qu'on n'utilise pas — n'encombre plus la table. C'est un choix
  fait dans les réglages, pas une devinette sur le niveau d'un VU-mètre.
- **Libérer un emplacement coupe les envois de l'entrée qui s'en va.** Sans ça elle
  continuerait d'alimenter la table depuis nulle part : plus de tranche pour la
  couper, et un son dont on ne trouve plus la source.
- Le menu des entrées écarte lui aussi le nœud interne d'un casque Bluetooth :
  le proposer revenait à offrir une entrée qui ne portera jamais rien.

### Mise à jour depuis 1.1.x

`config.json` gagne une section `inputs`. **Rien à faire à la main.** Un fichier qui
ne la porte pas est repris à partir des entrées que le pupitre routait déjà — celles
sur lesquelles un envoi était actif, donc celles qu'on utilisait vraiment. Les micros
virtuels B2 et B3 d'un ancien fichier sont ignorés, comme l'a toujours été une
étiquette d'envoi hors bornes.

## 1.1.2

Ce que la rangée montre, et ce qu'elle ne doit pas montrer.

- **Les micros virtuels apparaissent enfin.** La console promet une section
  « VIRTUAL MICS » depuis la refonte, et elle ne pouvait rien contenir : le registre
  n'admettait que `media.class` valant exactement `Audio/Sink` ou `Audio/Source`, or
  un micro virtuel se déclare en `Audio/Source/Virtual` — c'est même ce qui le
  distingue d'un puits de son. Le nœud existait, les applications le voyaient, la
  console n'avait pas de tranche pour lui, donc pas de VU-mètre.
- **Un micro virtuel renommé libère son ancien nœud.** Le fichier de conf était bien
  retiré — le micro ne revenait plus au démarrage suivant — mais le module chargé
  survivait jusqu'au prochain redémarrage de PipeWire. Il restait dans la liste des
  micros de toutes les applications, sous un nom que plus rien n'alimente : on le
  choisissait dans Discord, on parlait, et rien ne se passait.
- **Un casque Bluetooth n'est plus pris pour une entrée matérielle.** Un casque
  connecté en A2DP — lecture seule — fait quand même apparaître un nœud
  `bluez_input.<MAC>` : ce n'est pas son micro, c'est le nœud interne qui porte sa
  sortie. Il devenait une entrée de plus, avec un VU-mètre qui ne pouvait rien
  montrer. Le vrai micro d'un casque n'existe qu'en profil HSP/HFP et reste, lui,
  affiché.
- **La tranche d'un micro virtuel cassait l'alignement de la rangée.** Le texte qui
  nomme le micro tel que les applications le voient n'avait pas de hauteur réservée :
  il la prenait au fader, et remontait les commandes de cette seule tranche.

## 1.1.1

Correction d'affichage et de routage sur la rangée de sorties.

- **Une sortie n'a plus d'envois.** Depuis A1, on pouvait s'envoyer sur A2 et sur B1.
  La sortie principale est vue comme un bus par le moteur — c'est ce qui lui donne son
  fader et sa colonne dans le Bus Mapper — et elle héritait à ce titre de la grille
  d'envois des bus. Or les bus qui l'alimentent envoient déjà sur B1 en amont : le même
  son arrivait deux fois dans le micro virtuel, par deux chemins de longueurs
  différentes, ce qui ne le rend pas plus fort mais le déforme. A2 ne l'a jamais
  proposé ; A1 non plus, désormais. Une tranche de sortie montre MUTE seul — elle EST
  la destination.
- **Les périphériques sans emplacement ne s'affichent plus.** Une carte expose souvent
  plusieurs profils, et un seul est branché en A1..A5 ; les autres n'ont pas d'envois,
  ne reçoivent rien de la table, et leur fader n'est que le volume matériel de la
  carte. Posés à côté des vraies sorties, ils laissaient croire qu'on choisit sa sortie
  en cliquant dans la rangée, alors qu'elle se choisit dans les réglages. La nature
  « DEVICE » disparaît donc de l'écran : une tranche de sortie porte toujours sa lettre.

## 1.1.0

Version d'interface. VirtMix 1.0 était une table de mixage qui marchait dans une
fenêtre qui, elle, ne disait rien de ce qu'elle contenait. Ce lot refait l'écran.

### Une seule fenêtre, un seul système graphique

- **Refonte complète de l'interface** d'après les maquettes « Signal Rack » : noirs
  purs pensés OLED, IBM Plex Mono embarquée (l'appli ne dépend plus de ce qui est
  installé sur la machine), aucun arrondi, quatre couleurs signal — une couleur, un
  sens.
- **Plus de widgets standard** hors `ScrollView` : fader, VU segmenté, menus, champs,
  cases d'envoi et boutons sont maison. Le thème Fluent apportait arrondis, dégradés
  et ombres, soit les trois choses que le système graphique interdit.
- **Les réglages deviennent une page à onglets** (matériel, bus mapper) au lieu d'un
  volet qui repoussait les tranches hors de la fenêtre. « Démarrer avec la session »
  y est désormais accessible, en plus du menu du tray.
- **La fenêtre FX détachée devient un tiroir** de la fenêtre principale. Hors
  préflight, l'application n'a plus qu'une seule fenêtre.
- **Les volumes s'affichent en dB** (l'échelle wpctl étant cubique, `60·log10(v)`), et
  les emplacements d'envoi libres gardent leur case au lieu de disparaître.

### La fenêtre se dimensionne sur sa rangée de tranches

- **La largeur suit le nombre de colonnes, en direct.** Une console matérielle n'a pas
  de bord vide : sa largeur, c'est le nombre de tranches. Brancher un périphérique
  élargit la fenêtre, le débrancher la resserre. Jusqu'ici elle s'ouvrait à 1260 px
  quoi qu'elle contienne — les dernières sorties étaient hors champ, et il fallait
  l'élargir à la main pour les atteindre.
- **Au-delà de l'écran, la rangée défile** au lieu de pousser la fenêtre hors du
  bureau.
- **Le fond gris a disparu.** Élargir la fenêtre au-delà des tranches étalait la
  couleur des filets de séparation sur le vide. Cette couleur appartient aux filets ;
  le vide est noir.
- Les mesures de la rangée (largeur de tranche, filet, écart de section) vivent
  désormais en un seul endroit : la fenêtre et la tranche ne peuvent plus diverger.

### Divers

- **L'interface passe en anglais** — messages d'état, préflight, menu du tray.

## 1.0.1

Correction seule, aucun changement de comportement.

- **`fontconfig` et `freetype` manquaient aux prérequis.** Sur une machine qui ne
  les avait pas, la compilation s'arrêtait au fond de `cargo` sur une panique de
  `yeslogic-fontconfig-sys` — un message qui ne nomme aucun paquet. L'installeur
  les vérifie désormais et propose de les installer, comme le reste.
- **L'adresse du dépôt était fausse** dans `Cargo.toml` et dans la commande
  `git clone` du README : elles pointaient vers l'ancien emplacement du projet.
  Suivre le README ne clonait donc pas ce dépôt.

## 1.0.0

Première version publiée. Jusqu'ici, VirtMix ne conservait que ses cibles — les
sorties A1..A5 et les micros virtuels B1..B3 — et tout le reste mourait avec la
session. Ce lot fait de la table un **outil qu'on retrouve** au lancement suivant.

### Configuration dure

- **Tout le pupitre tient dans un fichier** (`~/.config/virtmix/config.json`) :
  sorties, micros virtuels, moteur, bus, et surtout **volumes, canaux, effets et
  routage**. Il est appliqué au démarrage — la table se remonte seule, câblage
  compris.
- **Rien ne s'enregistre tout seul.** Le fichier ne change que sur **ENREGISTRER** ;
  quitter sans enregistrer perd les modifications de la session. Un témoin
  « ● non enregistré » signale ce qui reste à conserver.
- **Export / import** de profils nommés, à archiver ou à partager. Un profil venu
  d'une autre machine s'applique quand même : les périphériques absents sont gardés
  en attente, les bus recréés, les effets installés.
- **Les bus créés par l'appli sont relancés au démarrage**, avec leur nom, leur
  fader et leurs envois.
- **L'entrée d'un noise gate est recâblée au démarrage.** Sa conf déclare
  `node.autoconnect = false` : jusqu'ici un micro gaté revenait « actif » et
  parfaitement muet tant qu'on ne touchait pas un bouton.
- Un fichier illisible est mis de côté (`config.json.invalide`) au lieu d'être
  écrasé.
- Ménage proposé des réglages gardés pour des périphériques qui ne reviendront
  pas — avec confirmation, comme pour les gates orphelins.

### Zone de notification

- **Fermer la fenêtre range VirtMix** au lieu de quitter, façon Voicemeeter. Un clic
  sur l'icône rouvre la console ; **clic droit → Fermer VirtMix** quitte pour de bon.
- Le menu permet d'enregistrer la configuration sans rouvrir la fenêtre, et de
  cocher **« Démarrer avec la session »** (jamais activé d'office).
- **Rangée, l'appli ne coûte rien** : rafraîchissements et flux de mesure PipeWire
  suspendus — 14 % d'un cœur ouverte, 0,4 % rangée.
- **Une seule instance à la fois.** Relancer VirtMix fait revenir la console au lieu
  d'ouvrir un second mixeur.

### Effets

- **Compresseur** (SC4 mono) ajouté à la chaîne des micros, après le noise gate :
  le gate coupe le silence, le compresseur nivelle ce qui reste. Six réglages,
  appliqués en direct, conservés dans le profil. Aucun paquet supplémentaire — il
  vient de `swh-plugins`, déjà requis.
- Les chaînes créées par les versions précédentes sont mises à niveau
  automatiquement, sans changer le son : le compresseur ajouté est neutre tant qu'on
  ne l'active pas.
- Le bouton de tranche devient **FX** et s'allume dès qu'un des deux effets tourne.
- **Le seuil du compresseur descend à −60 dB**, là où le plugin n'en déclare que
  −30. Ces bornes sont consultatives et celle-ci est trop prudente : à −30, un micro
  un peu discret ne franchit jamais le seuil et le compresseur reste sans effet.
  Vérifié par mesure directe du plugin.

### Mise à jour

- **Bouton de mise à jour** au pied du panneau ⚙ : la version, une vérification du
  dépôt distant (sur un thread, la fenêtre ne fige pas), et l'installation de la
  mise à jour dans un terminal — compiler prend des minutes et peut échouer, ça se
  regarde. L'installeur note le dépôt d'origine pour rendre ça possible.

### Ligne de commande

- `--tray` (démarrer rangé), `--help`, `--version`. Un argument inconnu est signalé
  au lieu d'être ignoré.

### Interface

- **La création de bus rejoint ⚙**, au-dessus de la matrice qui montre les bus en
  colonnes. La barre du haut ne porte plus que les deux commandes qui ne sont pas
  des réglages : ouvrir le volet, et relire.

### Corrections

- **Un nom de bus à deux mots ne créait rien.** La description n'était pas entre
  guillemets : « Musique de fond » devenait trois clés dans le dictionnaire de
  propriétés, `pw-loopback` refusait de démarrer, et le bouton **+ BUS** ne faisait
  rien — sans le moindre message.
- **`install.sh --purge`** : désinstallation complète — l'installation, la
  configuration, les micros virtuels et les chaînes d'effets déclarés à PipeWire,
  les bus en cours et le micro virtuel chargé dans la session. Ne touche ni à la
  configuration PipeWire de l'utilisateur, ni à l'état de WirePlumber, ni aux
  paquets. `--uninstall` continue, lui, de conserver les réglages.
- La désinstallation retire le lancement automatique. Le laisser derrière faisait
  échouer l'ouverture de session sur un binaire supprimé, à chaque session.
- Le compresseur figure dans les prérequis : sans son plugin, la chaîne entière est
  indisponible, et l'appli le dit plutôt que de laisser un bouton sans effet.
- `README` : la limitation « pas de gain par sortie » était fausse (chaque sortie a
  sa propre tranche). Ce qui manque réellement est le gain **par envoi**.
