---
name: transposer-miroir
description: "Transpose une version de virtmix-console vers son miroir N01sed/virtmix, hébergé sur un compte GitHub séparé, en garantissant que ce dépôt ne montre qu'un seul contributeur. Utilise ce skill dès qu'il s'agit de mettre le miroir à jour, de lui passer une nouvelle version, de le synchroniser sur main, ou de publier une release côté N01sed — et même quand la demande est vague ('mets le repo de noise à jour', 'monte le miroir en 1.3', 'resynchronise l'autre dépôt'). Le piège central n'est pas visible dans la demande : une fusion d'historiques ou un trailer de commit fait apparaître un second contributeur, ce qui est précisément ce que ce miroir ne doit jamais avoir."
---

# Transposer une version vers le miroir

Le miroir `N01sed/virtmix` porte la même application que `ogb4n/virtmix-console`, sur un
**autre compte GitHub**. Les deux dépôts n'ont aucun ancêtre commun et ne doivent jamais
en avoir.

L'exigence qui gouverne tout : **le miroir ne montre qu'un seul contributeur.** Ce n'est
pas une préférence esthétique — c'est la raison d'être de la séparation des comptes. Un
dépôt qui affiche `ogb4n` et `N01sed` côte à côte annule ce que la séparation protège.

## Les deux façons de tout casser

Elles sont contre-intuitives, et toutes deux ont déjà été commises.

**Une fusion importe la paternité.** `git merge --allow-unrelated-histories` semble être
l'outil naturel : il réunit les deux dépôts et rend les mises à jour suivantes triviales.
Mais un merge **conserve l'auteur de chaque commit repris** — quarante commits `ogb4n`
atterrissent dans le miroir, et la page du dépôt affiche deux contributeurs. C'est
irréversible sans réécriture d'historique.

D'où la méthode : **on copie l'arbre, jamais l'historique.** Un commit unique, signé du
compte du miroir, dont le message dit d'où vient le contenu.

**Un trailer `Co-Authored-By` crée un contributeur.** GitHub compte les co-auteurs
déclarés dans le message de commit comme des contributeurs à part entière. Sur ce dépôt,
**aucun commit ne porte de trailer** — ni `Co-Authored-By`, ni rien d'équivalent. C'est la
seule exception connue à l'habitude d'en ajouter.

## La procédure

Le script `scripts/transposer.sh` fait la copie et remet en place ce qui appartient au
miroir. Lis-le avant de t'en servir : il est court, et c'est lui qui documente la liste
exacte des points à rattraper.

Le déclencheur habituel est **une pull request mergée dans `main`** côté dépôt principal.
Rien ne se transpose depuis une branche de travail : la source est toujours `main`.

```sh
# 1. amener la branche main LOCALE du dépôt principal à jour
git -C /home/winpeas/Documents/dev/virtmix-console fetch origin main:main

# 2. partir d'un miroir propre
git -C /home/winpeas/Documents/dev/alt/virtmix reset --hard HEAD

# 3. transposer
bash /home/winpeas/Documents/dev/virtmix-console/.Codex/skills/transposer-miroir/scripts/transposer.sh main

# 4. vérifier avant de figer
cd /home/winpeas/Documents/dev/alt/virtmix && cargo test && bash -n assets/install.sh

# 5. commit unique, SANS trailer — et tag SEULEMENT si la version a bougé
git config user.email                       # doit répondre github@taskforce141.org
git add -A && git commit -m "release: v<version>

<ce que la version apporte, et ce qui reste propre au miroir>"
git tag -a v<version> -m "v<version>"

# 6. publier — le miroir s'empile, jamais de --force
git push origin main --follow-tags

# 7. la seule vérification qui compte
gh api repos/N01sed/virtmix/contributors --jq '.[] | "\(.login) \(.contributions)"'
```

L'étape 1 **échoue si `main` est la branche courante** du dépôt principal : git refuse de
tirer dans une branche checkoutée. Dans ce cas, `git pull --ff-only` à la place. C'est le
cas fréquent juste après avoir mergé une PR depuis l'interface de GitHub.

Rien n'est à commiter côté dépôt principal : la transposition ne le modifie pas.

L'étape 7 n'est pas décorative : c'est le seul moyen de savoir ce que GitHub a réellement
enregistré. La barre latérale du dépôt est servie depuis un cache et peut afficher un état
périmé pendant des heures — elle ne prouve rien, ni dans un sens ni dans l'autre.

## Versions et tags — un tag par version publiée, pas par commit

**Le numéro de version ne se décide pas ici.** Le script copie `Cargo.toml` tel quel — il
n'y réécrit que l'adresse du dépôt, jamais le champ `version`. Le miroir hérite donc du
numéro que `main` porte au moment de la transposition. Il n'y a rien à « créer » côté
miroir pour déclencher une transposition : on transpose l'état de `main`, point.

Une bosse de version dans le dépôt principal ne *déclenche* donc rien — elle décide
seulement si la transposition qui suivra portera un tag.

Ce n'est **pas** un tag à chaque poussée. L'historique du miroir le montre : six commits
sur `main`, quatre tags.

| Commit | Tag | Pourquoi |
|---|---|---|
| `c207b0f` | `v1.0.0` | version publiée |
| `e187beb` | — | correctif d'une URL d'installation, entre deux versions |
| `78eaef3` | `v1.0.1` | version publiée |
| `7b77c6b` | — | transposition reprise le jour même, remplacée par la suivante |
| `2850619` | `v1.2.1` | version publiée |
| `a40bd9f` | `v1.2.2` | version publiée |

Ce qui porte un tag, c'est ce que `version` de `Cargo.toml` annonce au moment du commit —
et **rien d'autre**. Un correctif qui ne change pas la version ne tague pas ; deux
transpositions qui aboutissent à la même version n'ont qu'un tag, sur la dernière.

Le miroir **ne suit pas non plus toutes les versions de l'amont** : il est passé de
`1.0.1` à `1.2.1` sans jamais publier de `1.1.x`. Transposer n'oblige pas à publier chaque
version intermédiaire — on transpose un état de `main`, et on lui donne le numéro que
`Cargo.toml` porte.

`1.0.1` est **la seule exception connue** à « le miroir porte le numéro de l'amont » :
cette version n'a jamais existé côté principal, elle a été faite dans le miroir. C'est
pour elle que le script rattrape encore une section de CHANGELOG absente en face.

**Les tags ne vivent que dans le miroir.** Le dépôt principal n'a **aucun tag ni aucune
release** — le versionnage y tient dans `Cargo.toml` et le CHANGELOG. Ne pas chercher un
tag amont à recopier : il n'y en a pas. Le miroir n'a pas non plus de *release* GitHub,
seulement des tags annotés.

Concrètement, à l'étape 5 de la procédure :

- **la version a bougé** → commit `release: v<version>` **+** tag annoté `v<version>`, et
  le push se fait avec `--follow-tags` ;
- **la version n'a pas bougé** → commit seul, message décrivant le correctif, `git push`
  sans tag.

Les tags sont **annotés** (`git tag -a`), jamais légers : ils portent le nom du taggeur, ce
qui est le seul moyen de vérifier après coup qu'ils viennent bien de `N01sed`. Tous sont
poussés — un tag qui reste local ne sert à rien à ceux qui clonent.

## Le miroir ne se pousse que depuis N01sed

**Aucun commit et aucun push ne part de ce dépôt sous un autre compte que `N01sed`.** Pas
même un correctif d'une ligne, pas même « juste pour dépanner ». Un seul commit signé
`ogb4n` suffit à inscrire un second contributeur dans la page du dépôt, et rien ne l'en
retire sans réécriture d'historique — c'est-à-dire sans casser le `git pull --ff-only` de
tous les clones existants.

Deux mécanismes distincts s'en chargent, et **il faut les deux** : l'un décide de qui
*signe*, l'autre de qui *pousse*.

| | Mécanisme | Où |
|---|---|---|
| Paternité | `includeIf "gitdir:~/Documents/dev/alt/"` → `~/.gitconfig-alt` (`Nø1se <github@taskforce141.org>`) | `~/.gitconfig` |
| Transport | remote `origin` sur l'alias SSH `github-noise`, clé `~/.ssh/id_noise` | `~/.ssh/config` |

Aucun des deux n'est réglé dans le dépôt lui-même : `git config --local user.email` n'y
renvoie **rien**. La bonne identité vient entièrement de l'emplacement du répertoire.

**Le piège en découle directement.** L'identité globale est `ogb4n
<doniban.pro@gmail.com>`, et c'est elle qui s'applique dès qu'un clone du miroir sort de
`~/Documents/dev/alt/`. Un clone dans `/tmp`, dans un worktree ailleurs, ou dans un
répertoire déplacé commite en `ogb4n` **sans un mot d'avertissement**. Le miroir vit à
`~/Documents/dev/alt/virtmix` et n'en bouge pas.

Le contrôle tient en une commande, à passer dans le miroir **avant** de commiter :

```sh
git config user.email    # doit répondre : github@taskforce141.org
```

Et après coup, sur ce qui a réellement été écrit :

```sh
git log main --format='%an <%ae> | %cn <%ce>' | sort -u   # une seule ligne, Nø1se
```

`%cn`/`%ce` compte autant que `%an`/`%ae` : GitHub attribue la contribution au
*committer*, pas seulement à l'auteur. Les deux doivent être `Nø1se`.

Il n'existe pas de garde-fou côté serveur : GitHub accepte un push dont les commits
portent une autre adresse. La vérification est la seule protection.

## Ce qui appartient au miroir, et que la copie écrase

Le script les remet, mais il faut savoir pourquoi chacun est là :

| Ce qui est rattrapé | Pourquoi |
|---|---|
| `repository` dans `Cargo.toml`, `git clone` du README | pointent vers `N01sed/virtmix` |
| section `1.0.1` du CHANGELOG | version propre au miroir, le dépôt principal ne l'a jamais eue |
| prérequis `fontconfig` / `freetype` (`install.sh`, tableau du README) | le miroir les avait avant l'amont. **Inerte depuis que le principal les a adoptés** — le script teste et saute |
| `sonar-project.properties`, `build.yml` | **supprimés** : ils portent `ogb4n_virtmix-console` et l'organisation `ogb4n-1`. Copiés ici, ils plantent l'identité d'un autre compte et envoient les scans vers un projet SonarCloud qui n'est pas le sien |

Les étapes de rattrapage se **sautent d'elles-mêmes** quand le dépôt principal adopte le
correctif concerné — le script teste avant d'agir. C'est voulu : un rattrapage qui
persisterait après coup finirait par écraser une version meilleure venue d'amont.

## Les pièges de manipulation

Chacun a coûté un aller-retour :

- **`git fetch origin main` ne bouge pas la branche `main` locale**, seulement
  `origin/main`. Le script tire la branche locale : sans `main:main`, il transpose une
  version périmée sans rien signaler.
- **`git checkout <ref> -- .` ajoute et met à jour, mais ne supprime rien.** Les fichiers
  que la source a retirés survivent. Sur un module Rust scindé en répertoire, `src/fx.rs`
  et `src/fx/` coexistent alors et la compilation échoue en **E0761**. Le script compare
  `git ls-files` à `git ls-tree -r FETCH_HEAD` et retire la différence.
- **`git checkout -- .` ne nettoie que l'arbre, pas l'index.** Après un passage du script,
  c'est `git reset --hard` qu'il faut pour repartir propre.
- **`git rm` refuse un fichier fraîchement indexé** par la copie : il lui faut `-f`.
- **`git log --all --format='%an'` fait apparaître `ogb4n` même sur un miroir sain** — il
  inclut les refs de suivi du remote local ajouté pour la copie. La question pertinente est
  `git log main`.

## Ne jamais réécrire l'historique du miroir

Le bouton de mise à jour de l'application fait `git pull --ff-only` dans le clone de
l'utilisateur. Un historique réécrit casse ce pull chez tous ceux qui ont déjà cloné, et
l'échec ne dit pas pourquoi. Les transpositions successives s'**empilent** : un commit de
plus à chaque version, jamais un `push --force`.

Si une transposition doit être annulée, elle l'est par un `revert` ou par un nouveau commit
correctif — pas par une réécriture.

## Ce qui n'est délibérément pas touché

`LICENSE` porte `Copyright (c) 2026 ogb4n` dans le miroir, et c'est antérieur à toute
transposition. C'est une mention de droit d'auteur, pas un artefact de contribution : elle
ne relève pas de ce skill et se change sur décision explicite.
