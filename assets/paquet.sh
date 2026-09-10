#!/usr/bin/env bash
# Construit le paquet Debian de VirtMix (target/debian/virtmix_<version>_<arch>.deb).
#
# Ce script existe pour UNE raison : `assets/virtmix.desktop` est un gabarit ou
# `@BIN@` tient la place du chemin du binaire, et cargo-deb ne sait pas substituer.
# L'installeur par les sources y met `~/.local/bin/virtmix` ; le paquet, lui, pose
# le binaire dans `/usr/bin`.
#
# Le reste — dependances, chemins d'installation, permissions — est declare dans
# `[package.metadata.deb]` de Cargo.toml, pas ici.
#
# A construire dans un conteneur `debian:12` : la glibc de la machine de
# compilation devient le plancher de compatibilite du binaire.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

command -v cargo-deb >/dev/null 2>&1 || {
  echo "cargo-deb est absent :  cargo install cargo-deb --locked" >&2
  exit 1
}

mkdir -p target/paquet
sed 's|@BIN@|/usr/bin/virtmix|' assets/virtmix.desktop > target/paquet/virtmix.desktop

cargo deb "$@"
