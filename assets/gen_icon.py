#!/usr/bin/env python3
"""Genere l'icone VirtMix (console de mixage) en PNG via PIL, avec supersampling."""
from PIL import Image, ImageDraw

# --- Palette reprise de ui/appwindow.slint ---
BG_TOP   = (0x1c, 0x1d, 0x20)
BG_BOT   = (0x0a, 0x0b, 0x0d)
BEVEL    = (0x35, 0x38, 0x3e)
WELL     = (0x07, 0x08, 0x0a)
CAP      = (0xe7, 0xe9, 0xec)
CAP_EDGE = (0x82, 0x87, 0x8e)
A1 = (0xc9, 0x7a, 0x1a)  # orange  (casque)
A2 = (0x2f, 0x7f, 0xb8)  # bleu    (cable virtuel)
MIC = (0x2f, 0x8f, 0x4e) # vert    (micro)

S = 4          # supersampling
SIZE = 256     # taille finale
W = SIZE * S

img = Image.new("RGBA", (W, W), (0, 0, 0, 0))
d = ImageDraw.Draw(img)

def rr(box, radius, fill):
    d.rounded_rectangle(box, radius=radius, fill=fill)

# --- fond degrade (vertical) dans un carre arrondi ---
r_bg = 46 * S
margin = 6 * S
grad = Image.new("RGBA", (W, W), (0, 0, 0, 0))
gd = ImageDraw.Draw(grad)
for y in range(W):
    t = y / (W - 1)
    col = tuple(int(BG_TOP[i] + (BG_BOT[i] - BG_TOP[i]) * t) for i in range(3)) + (255,)
    gd.line([(0, y), (W, y)], fill=col)
mask = Image.new("L", (W, W), 0)
ImageDraw.Draw(mask).rounded_rectangle([margin, margin, W - margin, W - margin],
                                       radius=r_bg, fill=255)
img.paste(grad, (0, 0), mask)

# --- bordure biseautee ---
d.rounded_rectangle([margin, margin, W - margin, W - margin], radius=r_bg,
                    outline=BEVEL, width=2 * S)

# --- trois channel strips (faders verticaux) ---
channels = [
    # (couleur, hauteur relative du cap : 0 = bas, 1 = haut)
    (A1,  0.30),
    (MIC, 0.62),
    (A2,  0.46),
]
n = len(channels)
top = 58 * S
bot = 210 * S
well_w = 14 * S
cap_w = 40 * S
cap_h = 18 * S
# repartition horizontale
gap = 30 * S
total = n * cap_w + (n - 1) * gap
x0 = (W - total) // 2

for i, (col, level) in enumerate(channels):
    cx = x0 + i * (cap_w + gap) + cap_w // 2
    # well (rail sombre)
    rr([cx - well_w // 2, top, cx + well_w // 2, bot], radius=well_w // 2, fill=WELL)
    # position du cap
    cap_y = int(bot - (bot - top) * level)
    # portion coloree (du cap vers le bas)
    rr([cx - well_w // 2, cap_y, cx + well_w // 2, bot], radius=well_w // 2, fill=col)
    # lueur du cap
    rr([cx - cap_w // 2 - 2 * S, cap_y - cap_h // 2 - 2 * S,
        cx + cap_w // 2 + 2 * S, cap_y + cap_h // 2 + 2 * S],
       radius=6 * S, fill=tuple(min(255, c + 20) for c in col) + (60,))
    # cap (poignee claire)
    rr([cx - cap_w // 2, cap_y - cap_h // 2, cx + cap_w // 2, cap_y + cap_h // 2],
       radius=5 * S, fill=CAP)
    # rainure centrale du cap
    d.rectangle([cx - cap_w // 2 + 6 * S, cap_y - 1 * S,
                 cx + cap_w // 2 - 6 * S, cap_y + 1 * S], fill=CAP_EDGE)

# --- downscale ---
out = img.resize((SIZE, SIZE), Image.LANCZOS)
out.save("/home/winpeas/Desktop/ClaudeJourney/virtmix/assets/icon.png")
# RGBA brut 128x128 (non premultiplie) embarque dans le binaire : c'est l'icone de
# fenetre posee via winit (_NET_WM_ICON). 128 = net en HiDPI et sous la limite d'une
# requete X11 (~256 Ko). Pas de decodeur PNG cote Rust ainsi.
with open("/home/winpeas/Desktop/ClaudeJourney/virtmix/assets/icon-128.rgba", "wb") as f:
    f.write(img.resize((128, 128), Image.LANCZOS).convert("RGBA").tobytes())
for sz in (128, 64, 48, 32):
    img.resize((sz, sz), Image.LANCZOS).save(
        f"/home/winpeas/Desktop/ClaudeJourney/virtmix/assets/icon-{sz}.png")
print("icones generees")
