#!/usr/bin/env bash
# Cree (ou reprend) la release GitHub d'un tag et y attache un fichier.
#
# POURQUOI PAS UNE ACTION : c'est trois appels a l'API, et une action de plus
# serait un tiers a epingler, a relire et a suivre pour le meme resultat.
#
# Rejouable : une release qui existe deja est reprise, un fichier du meme nom est
# remplace. Un workflow relance ne doit pas echouer sur son propre passage
# precedent.
#
# Usage :  publier-release.sh <tag> <fichier>
set -euo pipefail

tag="${1:?tag attendu}"
fichier="${2:?fichier attendu}"
nom="$(basename "$fichier")"
api="https://api.github.com/repos/$GITHUB_REPOSITORY"

appel() {
  curl --silent --show-error --fail-with-body \
    -H "Authorization: Bearer $GITHUB_TOKEN" \
    -H "Accept: application/vnd.github+json" "$@"
}

id="$(appel "$api/releases/tags/$tag" || true)"
id="$(printf '%s' "$id" | jq -r '.id // empty')"

if [ -z "$id" ]; then
  echo ">> creation de la release $tag"
  id="$(appel -X POST "$api/releases" \
    -d "$(jq -n --arg t "$tag" \
      '{tag_name: $t, name: $t, generate_release_notes: true}')" \
    | jq -r '.id')"
else
  echo ">> release $tag deja presente (id $id)"
fi

[ -n "$id" ] && [ "$id" != "null" ] || { echo "release introuvable" >&2; exit 1; }

# GitHub refuse deux fichiers du meme nom sur une release, sans message clair.
ancien="$(appel "$api/releases/$id/assets" | jq -r --arg n "$nom" \
  '.[] | select(.name == $n) | .id')"
if [ -n "$ancien" ]; then
  echo ">> remplacement de $nom"
  appel -X DELETE "$api/releases/assets/$ancien" >/dev/null
fi

echo ">> envoi de $nom ($(du -h "$fichier" | cut -f1))"
appel -X POST \
  -H "Content-Type: application/vnd.debian.binary-package" \
  --data-binary "@$fichier" \
  "https://uploads.github.com/repos/$GITHUB_REPOSITORY/releases/$id/assets?name=$nom" \
  | jq -r '"publie : " + .browser_download_url'
