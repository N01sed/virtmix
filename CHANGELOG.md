# Journal des versions

## 1.0.1

Correction seule, aucun changement de comportement.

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
