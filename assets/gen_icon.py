#!/usr/bin/env python3
"""Genere l'icone VirtMix (quatre VU-metres + un pic ambre) en PNG via PIL, avec
supersampling. Meme dessin que icon.svg, qui reprend celui de la vitrine
(virtmix_vitrine/public/favicon.svg) : c'est desormais le seul logo du projet,
identique sur le site et dans l'application."""
from PIL import Image, ImageDraw

BG    = (0x00, 0x00, 0x00)
GREEN = (0x2e, 0xe8, 0x6c)  # --sig-green / Palette.green
AMBER = (0xff, 0xb0, 0x20)  # --sig-amber / Palette.amber

S = 4          # supersampling
SIZE = 256     # taille finale
W = SIZE * S

img = Image.new("RGBA", (W, W), (0, 0, 0, 0))
d = ImageDraw.Draw(img)

# --- fond carre arrondi ---
r_bg = 44 * S
d.rounded_rectangle([0, 0, W, W], radius=r_bg, fill=BG)

# --- cinq barres, mise a l'echelle 8x du viewBox 32x32 du favicon ---
bars = [
    # (x, y, largeur, hauteur, couleur)
    (40,  128, 32, 88,  GREEN),
    (96,  72,  32, 144, GREEN),
    (152, 40,  32, 32,  AMBER),  # pic tenu, au-dessus du reste du metre
    (152, 88,  32, 128, GREEN),
    (208, 160, 8,  56,  GREEN),
]
for x, y, w, h, col in bars:
    d.rectangle([x * S, y * S, (x + w) * S, (y + h) * S], fill=col)

# --- downscale ---
out = img.resize((SIZE, SIZE), Image.LANCZOS)
out.save("/home/winpeas/Documents/dev/virtmix-console/assets/icon.png")
# RGBA brut 128x128 (non premultiplie) embarque dans le binaire : c'est l'icone de
# fenetre posee via winit (_NET_WM_ICON). 128 = net en HiDPI et sous la limite d'une
# requete X11 (~256 Ko). Pas de decodeur PNG cote Rust ainsi.
with open("/home/winpeas/Documents/dev/virtmix-console/assets/icon-128.rgba", "wb") as f:
    f.write(img.resize((128, 128), Image.LANCZOS).convert("RGBA").tobytes())
for sz in (128, 64, 48, 32):
    img.resize((sz, sz), Image.LANCZOS).save(
        f"/home/winpeas/Documents/dev/virtmix-console/assets/icon-{sz}.png")
print("icones generees")
