# VirtMix — refonte UI « Signal Rack »

Plan de travail de la branche `feat/ui-signal-rack`. Sources : `app-context.md`,
`style-guide.md`, maquettes `VirtMix Mockups.dc.html` (écrans 1a, 1c, 1d, 1e, 1f —
1b rejeté) + `HANDOFF.md`.

Document de travail : à supprimer au merge, une fois ce qui compte reversé dans
`SESSION_NOTES.md`.

---

## 1. Ce qui change, en une phrase

L'UI passe d'un « panneau de rack gris-bleu » (palette `#101113`, std-widgets Slint,
strips 118 px, volumes en %) à un **brutalisme hardware OLED** : noirs purs, IBM Plex
Mono partout, radius 0, quatre couleurs signal seulement, strips 146 px, valeurs en
dB — plus aucune fenêtre secondaire (⚙ et FX deviennent des états de la fenêtre
principale), et **une tranche par application**, faders et envois compris.

## 2. Écart maquettes / code actuel

| Sujet | Aujourd'hui | Cible (maquettes) |
|---|---|---|
| Palette | `#101113`/`#17181b`, accents décoratifs | `#000` pur, 4 couleurs signal sémantiques |
| Typo | police système, 10–12 px | IBM Plex Mono 400–700, échelle 8–14 px, letter-spacing |
| Widgets | `std-widgets` (Slider, LineEdit, ComboBox) | tout maison (rail 2 px, poignée 24×13 bordure blanche) |
| Strip | 118 px, %, boutons A/B empilés, hauteur variable | 146 px, dB, **grilles** A×5 / B×3, gabarit fixe |
| Types de strip | bus / micro / matériel | HW INPUT (vert) · **APP (gris)** · BUS (ambre) · OUTPUT A1–A5 (cyan) · VIRTUAL MIC (cyan) + état offline |
| Groupes | rangée unique, ordre du registry | bandeau `SOURCES` \| écart 5 px \| `BUSES · OUTPUTS · VIRTUAL MICS` |
| Enregistrer | bouton dans une carte de ⚙ | `● UNSAVED` + `SAVE CONFIG` dans la barre du haut |
| ⚙ | volet dépliant au-dessus des strips | **page** plein cadre (`← CONSOLE`, onglets `HARDWARE` / `BUS MAPPER`) |
| FX | `GateWindow`, fenêtre détachée | **drawer** en bas de fenêtre, console assombrie (.35) derrière |
| Bus Mapper | carte du volet, pastilles rondes | onglet de ⚙, cases carrées 12 px, colonne `DEFAULT` |
| Applications | une ligne du Bus Mapper | **une tranche**, fader + mute + envois A/B indépendants |
| Tray | menu natif | maquette 1f **non implémentable telle quelle** (menu natif OS, non stylable) |

## 3. Décisions arrêtées (18/08/2026)

1. **Interface entièrement en anglais.** Les libellés, hints et messages d'état
   passent en anglais. Restent en français : commentaires de code, `README.md`,
   `SESSION_NOTES.md`, messages de commit — c'est la voix du projet.
   *Hypothèse retenue, à contredire si besoin* : `--help` et les messages de la
   ligne de commande restent français eux aussi (ils ne font pas partie de l'écran).
   À reprendre : `ui/appwindow.slint`, `ui/strip.slint`, `ui/gate.slint`,
   `ui/matrix.slint`, `ui/preflight.slint`, `ui/tray.slint`, et côté Rust
   `src/preflight.rs` (texte du rapport), `src/app/persist.rs` et
   `src/app/handlers.rs` (comptes rendus de profil et de création de bus),
   `src/update.rs` (état de mise à jour). Attention : beaucoup de ces chaînes sont
   du français **sans accent** — le grep sur les accents ne les trouve pas, il faut
   une relecture fichier par fichier.
2. ~~**Strips d'application complets, envois compris.**~~ **Abandonné le 19/08/2026,
   après essai.** Implémenté et vérifié en direct, puis retiré : le modèle ne tient
   pas. Une application joue **dans** un bus, donc le bus porte déjà son signal. Si
   l'application et son bus ont chacun un envoi vers A2, le même son y arrive par
   deux chemins — niveau doublé et filtrage en peigne, les deux trajets n'ayant pas
   la même latence. Ce n'est pas un défaut à corriger : c'est le conflit entre deux
   modèles exclusifs (la tranche est l'application, ou la tranche est le bus).
   VirtMix retient le second, et le Bus Mapper reste l'endroit où l'on décide dans
   quel bus joue une application. Le spike S garde toute sa valeur — il dit ce que
   PipeWire autorise — mais sa conclusion est : techniquement possible, jamais
   souhaitable ici.
3. **Tous les réglages FX conservés.** Les 7 du gate (dont coupe-bas / coupe-haut)
   et les 6 du compresseur, dans la grammaire visuelle de 1d (deux colonnes,
   rangées label / valeur / slider) — le drawer sera plus haut que la maquette,
   aucune fonction n'est perdue.
4. *(annexe)* **Suppression d'un bus** : elle quitte le pied de strip pour la liste
   `BUSES` de ⚙, comme en 1c. Confirmation en deux temps conservée.

## 4. Phases

Une phase = un ou deux commits, compilables et lançables à la fin.

### Spike S — viabilité des envois par application — FAIT le 19/08/2026, concluant

Rien dans la phase 5 ne tient si PipeWire/WirePlumber ne laisse pas faire. Quatre
expériences, à la main, notées dans `SESSION_NOTES.md` :

1. `pw-link` des ports `output_FL/FR` d'un stream (Firefox qui joue) vers un
   **second** sink, pendant que WirePlumber garde le premier. Le lien tient-il ?
   Survit-il à une pause / reprise du flux, à un `move-sink-input` ?
2. Le fader `pactl set-sink-input-volume` s'applique-t-il bien **avant** les deux
   liens (c'est ce qui fait qu'un fader d'appli a un sens) ?
3. VU par application : un stream de capture avec `target.object` sur le nœud de
   l'appli donne-t-il un niveau ? (Sinon, repli assumé : pas de VU sur les tranches
   d'application, comme les micros Bluetooth — le projet sait déjà dire ce qu'il ne
   mesure pas.)
4. Ce que devient un envoi quand l'application se ferme puis revient (nouvel index
   pulse, nouveau nœud) : c'est ce qui dicte la clé de persistance.

**Verdict : les quatre expériences passent.** Le lien manuel tient et survit au
changement de bus comme au gel du flux ; le fader s'applique avant l'envoi, sur
l'échelle cubique habituelle ; le VU par flux est mesurable ; la clé de persistance est
`application.name`. La phase 5 se fait donc **en entier**, sans repli. Détail des
mesures dans `SESSION_NOTES.md`, section « Ce que PipeWire laisse faire sur un flux
d'application ».

### Écart assumé : l'échelle typographique

Le style guide donne six niveaux entre 8 et 14 px, calibrés pour une maquette web.
À l'écran, deux essais successifs ont montré le problème : tels quels, les labels
sont illisibles ; remontés **en bloc** (facteur 1,35), ils deviennent lisibles mais
indistincts — six niveaux tassés entre 11 et 15 px ne se différencient plus.

L'échelle retenue garde l'**ordre** des niveaux du guide et en **écarte les
paliers** : micro-labels 10, corps et commandes 11, actions 12, nom de tranche 13,
valeurs dB 16, logo 18. Le secondaire redescend, ce qui doit dominer monte. Un
facteur `Type.scale` reste disponible pour ajuster l'ensemble d'un cran sans
retoucher les rapports.

À reporter dans `style-guide.md` si le site vitrine doit rester cohérent avec
l'application.

### Phase 0 — socle (S)
- `ui/fonts/` : IBM Plex Mono 400/500/600/700 (`.ttf`, OFL) + `LICENSE.txt`,
  importés côté Slint (`import "fonts/IBMPlexMono-Regular.ttf";`, supporté par slint
  1.17), `default-font-family` / `default-font-size` posés sur `Window`. La police
  n'est pas installée sur la machine : elle est **embarquée**, pas supposée présente.
- `ui/theme.slint` réécrit : `Palette` (bg `#000`, panel `#0a0a0a`, meter `#0c0c0c`,
  hover `#161616`, hairline `#1a1a1a`, grid `#1e1e1e`, border `#2a2a2a`, rail
  `#2b2b2b`, texte `#fff`/`#ccc`/`#888`/`#555`/`#3a3a3a`, signal vert `#2EE86C`,
  cyan `#4DD7FF`, ambre `#FFB020`, rouge `#FF4545`) + un global `Type` (tailles et
  letter-spacing des 6 niveaux du style guide).
- **Fin de phase** : l'appli compile et tourne, moche mais noire.

### Phase 1 — primitives (`ui/widgets.slint`) (M)
`Btn` (primaire blanc / secondaire bordé / actif coloré / désactivé), `Tag`, `Dot`
(carré 6 px + label), `SectionLabel`, `Meter` (colonne 9 px, remplissage vert, sommet
ambre au clip, segmentation par rangs de 1 px), `Fader` (vertical, rail 2 px, poignée
24×13 bordure 2 px blanche, drag `TouchArea.moved`), `HSlider` (poignée 8×12, FX),
`Select` (bordure + `▾`, liste en `PopupWindow`), `Field` (`TextInput`, focus =
bordure `#555`), `Check` (carré 9 px), `SendCell` (case de grille : plein coloré /
bordé / pointillé si slot libre).
- `ScrollView` std toléré au début ; passer en `Flickable` + barre maison seulement
  si sa barre jure.
- **Fin de phase** : plus de `std-widgets` hors `ScrollView`.

### Phase 2 — console 1a (L)
- `ui/strip.slint` à 146 px : en-tête (nom 10.5 px + type coloré 8 px), **rangée
  canal de hauteur fixe 29 px même vide** (c'est elle qui aligne tous les faders),
  meter + fader 228 px, valeur dB, `MUTE`/`MUTED`, `FX ● ON`/`FX OFF`, grille A
  (5 cases) puis B (3 cases), hints des strips sans envois (`MASTER FADER / NO
  SENDS`, `SETTINGS KEPT / AWAITING DEVICE`, `SEEN BY APPS AS « micro-virtuel »`),
  état offline à `opacity: .35`.
- **dB** : l'échelle wpctl est cubique (`gain = v³`, cf. SESSION_NOTES) donc
  `dB = 60·log10(v)`, calculable en Slint (`log(v, 10)`), `v ≤ 0.001 → « -∞ dB »`.
  Le fader garde la course wpctl 0..1 (0 dB en haut).
- `ui/appwindow.slint` : barre du haut (`VIRTMIX` · `PIPEWIRE 48000 / 512` ·
  `● UNSAVED` · `SAVE CONFIG` · `⚙` · `⟳`), bandeau de sections, rangée de strips,
  pied de légende (`■ A SENDS` / `■ B SENDS / FX` / `■ CLIP · UNSAVED` / `■ MUTE`
  + version). Bandeaux `engine-down` (rouge) et mode dégradé (ambre) repris dans la
  nouvelle grammaire.
- Le gabarit APP est posé ici ; il ne s'allume qu'en phase 5.
- **Fin de phase** : la console ressemble à 1a avec les données réelles.

### Phase 3 — page réglages 1c + 1e (M/L)
- `show-settings` devient un **changement de page**, en-tête `← CONSOLE` /
  `SETTINGS` / onglets `HARDWARE` · `BUS MAPPER`.
- `HARDWARE` en 4 quadrants (grille 1 px) : `OUTPUTS A1–A5` · `VIRTUAL MICS B1–B3`
  + `ENGINE` · `BUSES` (création + suppression) · `CONFIGURATION`.
- Pied : `VIRTMIX vX.Y.Z`, `CHECK FOR UPDATES`, case `Start with session`
  (l'autostart n'est aujourd'hui accessible que par le tray ; propriété et callback
  existent déjà, il n'y a qu'à les exposer aussi sur `AppWindow`).
- `ui/matrix.slint` : cases **carrées** 12 px, vert plein = actif.
- **Fin de phase** : aucune commande existante n'a disparu (cf. § 6).

### Écarts constatés en phase 3

- **Quadrants non 50/50.** La `GridLayout` de Slint dimensionne ses colonnes sur la
  préférence de leur contenu ; trois approches ont échoué à forcer deux moitiés
  (largeur calculée sur `root.width` — boucle de liaison dépréciée ; minimums égaux ;
  `preferred-width: 0`). Les colonnes sont au moins **cohérentes entre les deux
  rangées** (c'était le vrai défaut : deux `HorizontalLayout` empilées se coupaient à
  des endroits différents). Répartition actuelle ≈ 2/3 – 1/3. À reprendre à froid.
- **Une sortie configurée mais absente affiche « — aucune — »** dans son menu, avec
  la mention `offline` à côté. Son nom n'est pas dans la liste des choix, qui ne
  contient que les périphériques présents ; l'index retombe donc sur 0. Comportement
  hérité, que la maquette 1c corrige en affichant « WH-1000XM5 (offline) » comme
  valeur du menu. À faire : injecter le nom absent dans `output-options`.
- **La liste BUSES montre tous les bus**, pas seulement ceux que l'appli peut
  retirer : la croix n'apparaît que sur les siens. Montrer uniquement les
  supprimables donnait une liste vide sur cette machine — trompeur.

### Phase 4 — drawer FX 1d (M)
- `ui/gate.slint` → `ui/fx.slint`, *drawer* et non plus `Window` : bordure haute
  2 px cyan, en-tête (`FX` · nom du micro · `adjusts live, no dropout` · `✕ CLOSE`),
  deux colonnes `1 · NOISE GATE` (vert, 7 réglages) → `2 · COMPRESSOR` (cyan,
  6 réglages), pied `swh-plugins · gate_1410 → sc4m_1916`. Console assombrie et
  inerte derrière.
- Côté Rust : les propriétés `gate-*` / `comp-*` et leurs callbacks remontent sur
  `AppWindow` (+ `fx-open`, `fx-target`), `GateWindow` et le `Weak<GateWindow>`
  disparaissent — `src/main.rs`, `src/app/mod.rs` (champ `gate_win`),
  `src/app/handlers.rs` (`on_open_gate`, fermeture, rafraîchissements).
- **Fin de phase** : une seule fenêtre dans l'appli (hors preflight).

### État au 19/08/2026

Phases 0 à 4 faites sur `feat/ui-signal-rack` (rien n'est commité) : jetons + police
embarquée, primitives maison, console Signal Rack, réglages en page à onglets, FX en
tiroir. `cargo build`, `cargo clippy -D warnings` et 143 tests au vert.

`GateWindow` a disparu : ses 13 réglages et ses callbacks vivent sur `AppWindow`, le
tiroir les reçoit par liaison bidirectionnelle. L'application n'a plus qu'une seule
fenêtre (hors preflight), ce que demandait la maquette — « aucun popup ».

Reste : le spike S (routage par flux), la phase 5 (tranches d'application), la
phase 6 (preflight, tray, libellés) et la phase 7 (vérification, capture, CHANGELOG).

### Phase 5 — moteur : les applications deviennent des tranches (L, la plus lourde)
Dépend entièrement du spike S.
- `src/routing.rs` : quatrième variante `StripSource::App { node }` — le module est
  déjà « le seul endroit qui connaît cette règle », c'est le bon point d'extension.
  Départ = les ports `output_*` du stream, vers n'importe quelle destination.
- `src/audio/apps.rs` : volume et mute par flux (`pactl set-sink-input-volume` /
  `set-sink-input-mute`), lecture de l'état existant.
- `src/audio/engine.rs` : VU par application (troisième cas de `spawn_meter`) — ou
  absence assumée si le spike le dit.
- **Persistance** : une application va et vient ; ses réglages se retrouvent par
  `application.name` (ou `application.process.binary`), pas par index pulse.
  Nouveau bloc dans `config.json` + réapplication quand le flux réapparaît. C'est
  aussi ce qui permet la ligne grisée « OBS (closed) » de la maquette 1e.
- **Bus Mapper** : le bus reste l'assignation *primaire* (le sink où joue l'appli) ;
  les envois A/B sont des liens **en plus**, indépendants — cohérent avec le reste
  de l'appli. Ajout de la colonne `DEFAULT` (= suivre la sortie par défaut, donc
  aucune assignation explicite).
- Ordre des strips : `SOURCES` = entrées matérielles + applications ; le reste à
  droite.
- **Fin de phase** : la maquette 1a est atteinte, strip DISCORD compris.

### Phase 5 — annulée

Les tranches d'application ont été écrites (moteur, routage, tests) puis **retirées**
sans être commitées, pour la raison ci-dessus (§ 3, décision 2). Le code est revenu à
l'état du commit de refonte. Ce qui reste acquis :

- le spike S et ses mesures, consignés dans `SESSION_NOTES.md` ;
- la certitude qu'un envoi par application est réalisable si le besoin revient, à
  condition d'y ajouter une exclusion mutuelle avec les envois du bus.

Reste éventuellement de cette phase, et sans rapport avec les tranches : la colonne
`DEFAULT` du Bus Mapper (maquette 1e), qui dit « cette application suit la sortie par
défaut ». À décider.

### Phase 6 — finitions — FAITE le 19/08/2026

- `ui/preflight.slint` repris aux nouveaux jetons, et vérifié en vrai : lancer
  l'appli avec un `PATH` vide déclenche le rapport fatal. En-tête `VIRTMIX` +
  étiquette rouge `CANNOT START`, verdict, commande `apt`, bouton `CLOSE`.
- Menu tray aligné sur 1f : `Open console` / `Save config ●` / `☑ Start with
  session` / `Close VirtMix (unsaved changes)`. Sans le `0.4% CPU` de la maquette,
  qui n'est pas mesuré, et sans mise en forme : le menu est natif.
- **Passe finale des libellés.** Tout ce qui s'affiche est en anglais, y compris ce
  qui se construit côté Rust et qu'un grep sur les accents ne trouve pas :
  `preflight.rs` (les conséquences des prérequis manquants, le texte fatal, le
  bandeau), `update.rs` (états de mise à jour et script du terminal), `persist.rs`
  (comptes rendus de profil), `handlers.rs` (création de bus, mise à jour). Un test
  assertait sur les anciens messages : mis à jour.
- Restent en français, comme décidé : commentaires, README, SESSION_NOTES, messages
  de commit, et `--help` — la ligne de commande n'est pas l'écran.

**Ajouté en cours de route : la tranche `DEVICE`.** Un sink matériel qu'aucun
emplacement A1–A5 ne réclame était étiqueté `OUTPUT`, en cyan, exactement comme un
emplacement configuré. Sur cette machine, l'emplacement A1 est un loopback qui
alimente le périphérique physique : les deux tranches voisines montraient donc le
**même signal à deux étapes de la même chaîne**, ce qui se lit comme un son joué en
double. Elles portent maintenant `DEVICE` en gris neutre et le rappel
`HARDWARE VOLUME / NO SENDS` — le fader d'un périphérique est son volume matériel, en
aval de tout le reste.

**Pas fait, et assumé** : un état vide pour la liste `BUSES` des réglages. Sur une
installation neuve elle est vide sous son champ « new bus name… », ce qui se comprend
sans phrase de plus. La matrice, elle, en a un (« no application is playing right
now ») parce qu'une grille vide passe pour une carte cassée.

### Phase 7 — vérification et documentation (S)
`cargo build --all-targets`, `cargo test`, `cargo clippy --all-targets -- -D warnings`
(parité CI) ; checklist manuelle de `SESSION_NOTES.md` (fader/mute bus + micro,
chaque sortie, plusieurs sorties simultanées, → MIC, fader de bus entendu dans le
micro virtuel) ; checks propres à cette branche : 5 sorties configurées,
périphérique débranché en cours de route, témoin `UNSAVED`, FX réglé en direct sans
coupure, `min-width` 720 px, tray → réouverture, **application fermée puis rouverte
qui retrouve son fader et ses envois**. Puis `assets/screenshot.png` refaite, entrée
`CHANGELOG.md`, section « système graphique » et bilan du spike dans
`SESSION_NOTES.md`, suppression de ce fichier.

## 5. Contrat Slint ↔ Rust à modifier

`ui/types.slint` + `src/app/models.rs` :

```
Strip {
  + kind: int           // 0 hw-input · 1 app · 2 bus · 3 output · 4 vmic
  + type-label: string  // "HW INPUT", "APP", "BUS", "OUTPUT A1", "B1 → DISCORD/OBS"
  + present: bool       // false = hors ligne : strip grisé, réglages conservés
  + mic-self: int       // symétrique d'`output-self` : ce strip EST B<n>, ou -1
  + app-index: int      // index pulse du flux (tranches d'application), ou -1
}
```

- `kind`, l'ordre des strips et la clé de persistance d'une application sont des
  **règles pures** : à écrire côté Rust avec tests (`src/tests/`), comme le reste du
  projet.
- **Strips hors ligne** : `rebuild()` ne voit que ce que le registry livre ; une
  sortie configurée mais absente n'a donc pas de strip aujourd'hui. Il faut
  fabriquer un strip fantôme depuis la config (`OutputSlot.present == false`), non
  cliquable. C'est ce que promettent la maquette et `app-context.md`.
- `AppWindow` : + `fx-open`, `fx-target-*`, `gate-*`/`comp-*` (venus de
  `GateWindow`), + `autostart` / `toggle-autostart`, + `settings-tab`. Rien à retirer.

## 6. Où atterrit chaque commande existante

Les maquettes ne montrent pas tout ce que l'appli sait faire. Rien ne doit tomber :

| Commande actuelle | Destination |
|---|---|
| `⟳ refresh` | barre du haut |
| `save-profile` / `profile-dirty` | barre du haut (`SAVE CONFIG` + `● UNSAVED`) **et** carte `CONFIGURATION` |
| `export-profile` / `import-profile` / `browse-profile` / `profile-path` | carte `CONFIGURATION` (+ confirmation d'import en deux temps) |
| `set-rate` / `set-quantum` | quadrant `ENGINE` |
| `restart-engine` / `restart-full` | quadrant `ENGINE`, secondaires ; `restart-full` en rouge, confirmation |
| `purge-gates` / `purge-absent-strips` | bloc `MAINTENANCE` de `CONFIGURATION`, visibles seulement si > 0 |
| `create-bus` / `remove-bus` / `bus-status` | quadrant `BUSES` |
| `check-update` / `apply-update` / `app-version` | pied de la page réglages |
| autostart | pied de la page réglages **et** tray |
| `warning` / `engine-down` / `fx-available` / `bus-available` / `engine-tunable` | bandeaux console + commandes grisées, inchangé |

## 7. Points durs et risques

- **Le seul vrai inconnu, c'est le spike S** : si WirePlumber reprend les liens d'un
  stream, la phase 5 change de forme. À trancher avant la phase 2, pas après.
- **Persistance par application** : un flux n'a pas d'identité stable ; le choix de
  la clé (nom d'appli vs binaire) décide de ce qui « revient » correctement. Deux
  instances de Firefox = un cas à décider explicitement.
- **Le gros du travail UI, ce sont les primitives**, pas la mise en page : `Select`
  et `Field` maison (`PopupWindow`, `TextInput`) coûtent plus cher que tout le reste
  de la phase 1.
- **Police embarquée** : 4 × ~135 Ko dans le binaire (`register_font_from_memory`),
  OFL 1.1 jointe. Les graisses 500 et 600 exposent un second nom de famille
  (`IBM Plex Mono Medium`/`SemiBold`) : vérifier à l'œil, en phase 2, que
  `font-weight: 500/600` ne retombe pas silencieusement sur 400 ou 700.
- **`cargo test` est flaky, indépendamment de cette branche** : `profile.rs` garde
  l'état dans un `static PROFILE: RwLock<Profile>` (process-global) et deux tests
  l'écrivent — `oublier_une_tranche_emmene_ses_applications` et
  `rien_n_est_hors_ligne_quand_tout_est_la`. Lancés en parallèle, le second `adopt()`
  peut atterrir entre le `forget_strips()` et le `current()` du premier :
  `apps.len()` vaut alors 0 au lieu de 1. Vu une fois le 18/08/2026, reproductible
  au hasard des ordonnancements. À ne pas confondre avec une régression de la
  refonte — et à corriger à part.
- **Segmentation des VU** : pas de `repeating-linear-gradient` en Slint → rangs de
  `Rectangle` (≈ 45 par meter). Statiques, mais la règle « rangé dans le tray =
  rafraîchissement suspendu » doit rester vraie (0,4 % d'un cœur).
- **Densité** : 146 px par strip contre 118 px, et les applications ajoutent des
  tranches. À `min-width: 720`, 4 strips visibles — défilement horizontal à garder.
- **Tray non stylable** (menu natif) : 1f ne se rend qu'en libellés.

## 8. Ordre de commits proposé

```
S  notes: ce que PipeWire laisse faire sur un flux d'application (spike)
0  ui: jetons OLED et IBM Plex Mono embarquee
1  ui: primitives maison (fader, meter, select, champ, cases d'envoi)
2  ui: console Signal Rack (strips 146px, dB, grilles A/B, sections)
3  ui: les reglages deviennent une page a onglets
4  ui: le FX vit dans la fenetre, plus dans un popup
5  feat: une tranche par application, envois compris
6  ui: preflight, tray, etats vides, passe finale des libelles
7  docs: capture, CHANGELOG, notes de style
```
