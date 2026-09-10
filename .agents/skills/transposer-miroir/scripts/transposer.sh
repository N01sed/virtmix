#!/usr/bin/env bash
# Transpose le depot principal (ogb4n/virtmix-console) dans le miroir
# (N01sed/virtmix), sans jamais melanger leurs historiques.
#
# POURQUOI PAS UNE FUSION : `git merge --allow-unrelated-histories` importe les
# commits AVEC leur paternite, et le depot se retrouve avec ogb4n en contributeur.
# On copie donc l'ARBRE, et on en fait un commit unique signe du compte du miroir.
# Pour la meme raison, aucun trailer `Co-Authored-By` n'est ajoute.
#
# Ce que le miroir garde en propre, et que la copie ecrase — c'est toute la raison
# d'etre de ce script :
#   - l'adresse du depot (Cargo.toml, commande `git clone` du README) ;
#   - les prerequis fontconfig/freetype (install.sh + tableau du README) ;
#   - la section 1.0.1 du CHANGELOG, absente du depot principal ;
#   - la section « depuis le depot APT » du README, qui nomme des URL N01sed.
# Et ce qui appartient au compte d'en face, donc retire : `sonar-project.properties`
# et le workflow qui s'en sert.
#
# Les rattrapages se sautent d'eux-memes si le principal a fini par les adopter :
# chacun teste avant d'agir, le script est rejouable tel quel a chaque version.
#
# Il ne commite rien et ne pousse rien : il prepare l'arbre, on relit, on commite.
#
# Usage :  ./transposer.sh [ref]     (defaut : main)
set -euo pipefail

MIROIR=/home/winpeas/Documents/dev/alt/virtmix
PRINCIPAL=/home/winpeas/Documents/dev/virtmix-console
REF="${1:-main}"

cd "$MIROIR"

if [[ -n "$(git status --porcelain)" ]]; then
  echo "L'arbre du miroir n'est pas propre. Commite ou remise avant :" >&2
  git status --short >&2
  exit 1
fi

git remote get-url principal >/dev/null 2>&1 || git remote add principal "$PRINCIPAL"
git fetch --quiet principal "$REF"
echo "source : $(git log --oneline -1 FETCH_HEAD)"

# --- 1. l'arbre du principal remplace celui du miroir -----------------------
git checkout --quiet FETCH_HEAD -- .

# --- 2. ce que la source n'a plus -------------------------------------------
# `git checkout <ref> -- .` AJOUTE et met a jour, mais ne supprime rien : les
# fichiers que la source a retires survivent ici. Avec un module Rust scinde en
# repertoire, `src/fx.rs` et `src/fx/` coexistent et la compilation echoue (E0761).
orphelins=$(comm -23 <(git ls-files | sort) <(git ls-tree -r --name-only FETCH_HEAD | sort))
if [[ -n "$orphelins" ]]; then
  echo "$orphelins" | xargs git rm -f --quiet
  echo "retire : $(echo "$orphelins" | wc -l) fichier(s) que la source n'a plus"
fi

# --- 2 bis. ce qui appartient au compte d'en face ---------------------------
# `sonar-project.properties` porte `ogb4n_virtmix-console` et l'organisation
# `ogb4n-1` : copie ici, elle plante l'identite d'un autre compte dans ce depot et
# envoie les scans vers un projet SonarCloud qui n'est pas le sien. Le workflow qui
# l'utilise part avec elle. `ci.yml` reste : il ne fait que compiler et tester.
for f in sonar-project.properties .github/workflows/build.yml; do
  [[ -e "$f" ]] && git rm -f --quiet "$f" && echo "retire : $f (identite du compte amont)"
done

# --- 3. l'adresse du depot --------------------------------------------------
sed -i 's|https://github.com/ogb4n/virtmix-console|https://github.com/N01sed/virtmix|g' \
  Cargo.toml README.md
echo "remis  : adresses N01sed ($(grep -ho 'N01sed/virtmix' Cargo.toml README.md | wc -l) occurrences)"

# --- 4. les prerequis fontconfig / freetype ---------------------------------
if grep -q fontconfig assets/install.sh; then
  echo "saute  : fontconfig deja dans le principal"
else
  python3 - <<'PY'
import io
p = 'assets/install.sh'
s = io.open(p, encoding='utf-8').read()
ancre = '''  libclang_presente                    || besoin "libclang (bindgen)"             libclang-dev        clang-devel         obligatoire
}'''
ajout = '''  libclang_presente                    || besoin "libclang (bindgen)"             libclang-dev        clang-devel         obligatoire
  # Slint dessine son texte avec fontconfig + freetype : le binaire les lie
  # vraiment (`ldd` les montre). Sans elles, la compilation s'arrete au fond de
  # cargo sur une panique de `yeslogic-fontconfig-sys` — un message qui ne nomme
  # aucun paquet, et c'est exactement ce que cet installeur existe pour eviter.
  pkg-config --exists fontconfig 2>/dev/null \\
                                       || besoin "fontconfig (rendu du texte)"    libfontconfig-dev   fontconfig-devel    obligatoire
  pkg-config --exists freetype2 2>/dev/null \\
                                       || besoin "freetype (rendu du texte)"      libfreetype-dev     freetype-devel      obligatoire
}'''
assert s.count(ancre) == 1, "ancre de install.sh introuvable"
io.open(p, 'w', encoding='utf-8').write(s.replace(ancre, ajout))

p = 'README.md'
s = io.open(p, encoding='utf-8').read()
ancre = '| **compiler** | `cargo` `build-essential` `pkg-config` `libpipewire-0.3-dev` `libclang-dev` |'
ajout = '| **compiler** | `cargo` `build-essential` `pkg-config` `libpipewire-0.3-dev` `libclang-dev` `libfontconfig-dev` `libfreetype-dev` |'
assert s.count(ancre) == 1, "ligne du tableau du README introuvable"
s = s.replace(ancre, ajout)
s = s.replace('`pipewire-devel` `clang-devel` |', '`pipewire-devel` `clang-devel` `fontconfig-devel` `freetype-devel` |', 1)
s = s.replace('`base-devel` `pipewire` `clang` |', '`base-devel` `pipewire` `clang` `fontconfig` `freetype2` |', 1)
io.open(p, 'w', encoding='utf-8').write(s)
PY
  echo "remis  : prerequis fontconfig / freetype"
fi

# --- 5. la section 1.0.1 du journal des versions ----------------------------
if grep -q '^## 1\.0\.1' CHANGELOG.md; then
  echo "saute  : section 1.0.1 deja presente"
else
  python3 - <<'PY'
import io, subprocess
section = subprocess.run(
    ['git', 'show', '78eaef3:CHANGELOG.md'], capture_output=True, text=True, check=True).stdout
deb, fin = section.index('## 1.0.1'), section.index('## 1.0.0')
section = section[deb:fin].rstrip() + '\n\n'
# la version publiee du 1.0.1 ne mentionne pas encore fontconfig : on l'ajoute
if 'fontconfig' not in section:
    section = section.replace(
        "- **L'adresse du dépôt était fausse**",
        "- **`fontconfig` et `freetype` manquaient aux prérequis.** Sur une machine qui ne\n"
        "  les avait pas, la compilation s'arrêtait au fond de `cargo` sur une panique de\n"
        "  `yeslogic-fontconfig-sys` — un message qui ne nomme aucun paquet. L'installeur\n"
        "  les vérifie désormais et propose de les installer, comme le reste.\n"
        "- **L'adresse du dépôt était fausse**", 1)
p = 'CHANGELOG.md'
s = io.open(p, encoding='utf-8').read()
assert s.count('## 1.0.0') == 1, "ancre 1.0.0 du CHANGELOG introuvable"
io.open(p, 'w', encoding='utf-8').write(s.replace('## 1.0.0', section + '## 1.0.0'))
PY
  echo "remis  : section 1.0.1 du CHANGELOG"
fi

# --- 6. la section « depuis le depot APT » du README -------------------------
# Le paquet et le workflow qui le construit viennent du principal — ils sont
# neutres. L'ADRESSE du depot APT, elle, appartient au miroir : l'ecrire dans le
# depot principal relierait les deux comptes.
if grep -q 'virtmix-site/apt' README.md; then
  echo "saute  : section APT deja presente"
else
  python3 - <<'PY'
import io
p = 'README.md'
s = io.open(p, encoding='utf-8').read()

ancre = """## Installation

**Trois commandes, une seule à retenir.**"""
ajout = """## Installation

### Depuis le dépôt APT

**Deux commandes, et les mises à jour suivent.** Le paquet est construit sur Debian 12 :
il s'installe de bookworm à trixie, et sur Ubuntu 24.04 et suivantes.

```sh
curl -fsSL https://n01sed.github.io/virtmix-site/virtmix.asc \\
  | sudo tee /usr/share/keyrings/virtmix.asc > /dev/null
echo "deb [signed-by=/usr/share/keyrings/virtmix.asc] https://n01sed.github.io/virtmix-site/apt stable main" \\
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

**Trois commandes, une seule à retenir.**"""
assert s.count(ancre) == 1, "ancre d'installation du README introuvable"
io.open(p, 'w', encoding='utf-8').write(s.replace(ancre, ajout, 1))
PY
  echo "remis  : section APT du README"
fi

# --- 7. controles -----------------------------------------------------------
bash -n assets/install.sh
grep -q 'N01sed/virtmix' Cargo.toml
grep -q 'N01sed/virtmix' README.md
grep -q fontconfig assets/install.sh
grep -q '^## 1\.0\.1' CHANGELOG.md
grep -q 'virtmix-site/apt' README.md
echo
echo "version : $(grep -m1 '^version' Cargo.toml)"
echo "controles : ok"
echo
git status --short | awk '{print $1}' | sort | uniq -c
echo
echo "Rien n'est commite ni pousse. Pour commiter — SANS trailer Co-Authored-By :"
echo "  git add -A && git commit -m \"release: v<version>\""
