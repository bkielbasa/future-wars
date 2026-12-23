#!/usr/bin/env python3
"""Builds assets/sprites/*.png from two CC0 packs by Kenney (kenney.nl):

  * "Top-down Tanks Redux"  -> vehicles and the gun turret
  * "RTS Sci-fi"            -> structures

Usage: prepare_sprites.py <tanks-pack-dir> <rts-pack-dir> <out-dir> <space-pack-dir> <sea-pack-dir>

The last two are Kenney's "Space Shooter Redux" (aircraft, laser beams) and
Lowder's "Sea Warfare Set" (ships), both CC0.

<out-dir> is assets/sprites; terrain tiles go to the sibling assets/terrain
and explosion frames to assets/fx.

Every sprite is written for team 0 (blue) and team 1 (red) from the packs.
Teams 2 (purple) and 3 (yellow) are then made from the blue set by turning
its blues to the new colour; that step alone can be re-run without the packs:

    prepare_sprites.py --teams <assets-dir>

Vehicle art faces +y (down); a "top" image rotates around its own centre.
"""
import colorsys
import os
import sys

from PIL import Image, ImageDraw

TEAM_HUES = [205 / 360, 8 / 360]
# Sides beyond the first two: (hue, saturation scale, brightness scale).
EXTRA_TEAMS = {2: (278 / 360, 0.85, 1.0), 3: (47 / 360, 1.0, 1.12)}


def recolor(img, hue, mode):
    """mode 'shift': move only the coloured accents to the team hue.
    mode 'paint': colour everything that is not a dark outline.
    mode 'pale': like paint, but washed out towards white.
    mode None: leave untouched."""
    if mode is None:
        return img.copy()
    out = img.copy()
    px = out.load()
    for y in range(out.height):
        for x in range(out.width):
            r, g, b, a = px[x, y]
            if a == 0:
                continue
            h, s, v = colorsys.rgb_to_hsv(r / 255, g / 255, b / 255)
            if mode == "shift":
                if s < 0.3 or v < 0.25:
                    continue
                h = hue
            elif mode == "pale":
                if v < 0.27:
                    continue
                h, s, v = hue, 0.3, min(1.0, 0.5 + v * 0.55)
            else:
                if v < 0.27:
                    continue
                h, s, v = hue, max(s, 0.5) * 1.1, min(1.0, 0.25 + v * 0.8)
            r, g, b = colorsys.hsv_to_rgb(h, min(s, 1.0), v)
            px[x, y] = (int(r * 255), int(g * 255), int(b * 255), a)
    return out


def scaled(img, k):
    return img.resize((max(1, round(img.width * k)), max(1, round(img.height * k))), Image.LANCZOS)


def turret(parts, size):
    """Composes a square image whose centre is the rotation pivot.
    parts: (image, dx, dy) with (dx, dy) the offset of the part's top-centre
    from the pivot (use dy = -h/2 to centre a part)."""
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    c = size // 2
    for img, dx, dy in parts:
        canvas.alpha_composite(img, (round(c + dx - img.width / 2), round(c + dy)))
    return canvas


def trim(img, hue):
    """Paints a team-coloured band across the back of a hull (the top of the art)."""
    out = img.copy()
    px = out.load()
    r, g, b = (int(c * 255) for c in colorsys.hsv_to_rgb(hue, 0.8, 0.95))
    y0 = round(out.height * 0.12)
    for y in range(y0, y0 + max(3, round(out.height * 0.14))):
        for x in range(round(out.width * 0.22), round(out.width * 0.78)):
            if px[x, y][3] > 200:
                px[x, y] = (r, g, b, 255)
    return out


def launcher():
    """A boxy rocket rack seen from above: white case, dark outline, red warheads."""
    w, h = 26, 24
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rectangle((0, 0, w - 1, h - 1), fill=(236, 238, 240, 255), outline=(45, 48, 54, 255))
    d.line((w // 2, 1, w // 2, h - 2), fill=(150, 155, 162, 255))
    for cx in (4, 9, 16, 21):
        d.rectangle((cx - 1, h - 9, cx + 1, h - 3), fill=(214, 60, 48, 255))
        d.rectangle((cx - 1, 3, cx + 1, 8), fill=(120, 126, 134, 255))
    return im


def tone(img, mul, desaturate=0.0):
    """Multiplies RGB per channel after optionally pulling it toward grey."""
    out = img.copy()
    px = out.load()
    for y in range(out.height):
        for x in range(out.width):
            r, g, b, a = px[x, y]
            grey = (r + g + b) / 3
            c = [(v + (grey - v) * desaturate) * m for v, m in zip((r, g, b), mul)]
            px[x, y] = tuple(min(255, int(v)) for v in c) + (a,)
    return out


def terrain_and_fx(tanks, rts, out):
    """32 px ground tiles, boulders for rocky ground, and explosion frames."""
    t = lambda n: Image.open(os.path.join(tanks, "PNG", "Default size", n + ".png")).convert("RGBA")
    r = lambda kind, n: Image.open(
        os.path.join(rts, "PNG", "Default size", kind, "scifi%s_%02d.png" % (kind, n))
    ).convert("RGBA")
    terrain = os.path.join(os.path.dirname(os.path.normpath(out)), "terrain")
    fx = os.path.join(os.path.dirname(os.path.normpath(out)), "fx")
    os.makedirs(terrain, exist_ok=True)
    os.makedirs(fx, exist_ok=True)
    small = lambda im: im.resize((32, 32), Image.LANCZOS)
    for i in range(2):
        tone(small(t("tileGrass%d" % (i + 1))), (0.8, 0.8, 0.8)).save(os.path.join(terrain, "grass_%d.png" % i))
        tone(small(r("Tile", 13 + i)), (0.36, 0.62, 0.92)).save(os.path.join(terrain, "water_%d.png" % i))
        tone(small(t("tileSand%d" % (i + 1))), (0.56, 0.54, 0.52), 0.8).save(os.path.join(terrain, "rock_%d.png" % i))
    for i, n in enumerate([4, 5, 6]):
        b = r("Environment", n)
        b = b.crop(b.getbbox())
        k = min(0.8, 30 / max(b.size))
        scaled(b, k).save(os.path.join(terrain, "boulder_%d.png" % i))
    for i in range(5):
        t("explosion%d" % (i + 1)).save(os.path.join(fx, "explosion_%d.png" % i))
        t("explosionSmoke%d" % (i + 1)).save(os.path.join(fx, "smoke_%d.png" % i))
    # Metal deposit: the ore boulder with glints, kept apart from the plain boulders.
    ore = r("Environment", 8)
    scaled(ore.crop(ore.getbbox()), 0.85).save(os.path.join(terrain, "deposit.png"))
    # Projectiles face up (-y). Team 0 is blue, team 1 red.
    for team, colour in enumerate(["Blue", "Red"]):
        t("bullet%s1" % colour).save(os.path.join(fx, "bullet_%d.png" % team))
        t("bullet%s3" % colour).save(os.path.join(fx, "rocket_%d.png" % team))
    t("bulletDark2").save(os.path.join(fx, "shell.png"))
    t("shotOrange").save(os.path.join(fx, "flame.png"))


def rehue(img, hue, sat, val):
    """Turns everything blue in a team-0 sprite to another team's colour."""
    out = img.convert("RGBA")
    px = out.load()
    for y in range(out.height):
        for x in range(out.width):
            r, g, b, a = px[x, y]
            if a == 0:
                continue
            h, s, v = colorsys.rgb_to_hsv(r / 255, g / 255, b / 255)
            if s < 0.12 or abs(h - TEAM_HUES[0]) > 32 / 360:
                continue
            r, g, b = colorsys.hsv_to_rgb(hue, min(1.0, s * sat), min(1.0, v * val))
            px[x, y] = (int(r * 255), int(g * 255), int(b * 255), a)
    return out


def derive_teams(assets):
    """Writes the _2 and _3 files next to every _0 sprite and projectile."""
    for sub in ("sprites", "fx"):
        folder = os.path.join(assets, sub)
        for name in sorted(os.listdir(folder)):
            if not name.endswith("_0.png") or not os.path.exists(os.path.join(folder, name[:-6] + "_1.png")):
                continue
            src = Image.open(os.path.join(folder, name))
            for team, (hue, sat, val) in EXTRA_TEAMS.items():
                # Solar panels are blue for everybody.
                img = src.convert("RGBA") if name.startswith("solar_") else rehue(src, hue, sat, val)
                img.save(os.path.join(folder, "%s_%d.png" % (name[:-6], team)))


def main():
    if sys.argv[1:2] == ["--teams"]:
        derive_teams(sys.argv[2])
        return
    tanks, rts, out, space, sea = sys.argv[1:6]
    os.makedirs(out, exist_ok=True)
    terrain_and_fx(tanks, rts, out)
    t = lambda n: Image.open(os.path.join(tanks, "PNG", "Default size", n + ".png")).convert("RGBA")
    s = lambda n: Image.open(os.path.join(rts, "PNG", "Default size", "Structure", "scifiStructure_%02d.png" % n)).convert("RGBA")
    crop = lambda im: im.crop(im.getbbox())
    centred = lambda im: (im, 0, -im.height / 2)

    for team, hue in enumerate(TEAM_HUES):
        sh = lambda im: recolor(im, hue, "shift")
        pa = lambda im: recolor(im, hue, "paint")
        save = lambda im, name: im.save(os.path.join(out, "%s_%d.png" % (name, team)))
        hub = pa(t("barrelRust_top"))

        # Vehicles: body + rotating top. Each class gets its own outline, its own
        # shade of the team colour and its own kind of turret, so they can be told
        # apart at a glance even when small.
        save(pa(t("tankBody_huge")), "commander_body")
        save(turret([(scaled(t("tankDark_barrel1"), 1.5), 0, -4), centred(hub)], 96), "commander_top")

        # Fabricator: construction yellow, a team-coloured crate and a crane arm.
        save(trim(tone(t("tankBody_sand"), (1.0, 0.84, 0.36)), hue), "builder_body")
        arm = t("fenceYellow").transpose(Image.ROTATE_90)
        arm = arm.resize((9, 34), Image.LANCZOS)
        save(turret([(arm, 0, 2), centred(scaled(pa(t("crateMetal")), 0.8))], 80), "builder_top")

        # Gnat: a slim, pale dart with a needle gun.
        slim = t("tankBody_red")
        slim = slim.resize((round(slim.width * 0.72), slim.height), Image.LANCZOS)
        save(recolor(slim, hue, "pale"), "scout_body")
        save(turret([(t("tankDark_barrel2"), 0, -2), centred(scaled(t("barrelBlack_top"), 0.3))], 56), "scout_top")

        # Lancer: the plain tank, full team colour, round grey turret.
        save(pa(t("tankBody_blue")), "light_body")
        save(turret([(t("tankDark_barrel1"), 0, -2), centred(scaled(t("barrelRust_top"), 0.62))], 64), "light_top")

        # Bastion: broad gunmetal hull with team shoulders and twin heavy guns.
        wide = t("tankBody_bigRed")
        wide = wide.resize((round(wide.width * 1.12), wide.height), Image.LANCZOS)
        save(sh(wide), "heavy_body")
        gun = scaled(t("tankDark_barrel1"), 1.15)
        save(turret([(gun, -8, -2), (gun, 8, -2), centred(scaled(hub, 0.95))], 80), "heavy_top")

        # Thunderhead: long grey carriage, team-coloured breech, a gun longer than the hull.
        save(trim(t("tankBody_darkLarge"), hue), "artillery_body")
        long_gun = t("tankDark_barrel3").resize((12, 62), Image.LANCZOS)
        save(turret([(long_gun, 0, -14), centred(scaled(hub, 0.85))], 112), "artillery_top")

        # Stinger: a white launcher box with six red warheads.
        save(pa(t("tankBody_green")), "rocket_body")
        save(turret([centred(launcher())], 56), "rocket_top")

        # Gun turret structure: fixed base + rotating top.
        save(scaled(t("crateMetal"), 2.0), "turret_body")
        save(turret([(scaled(t("tankDark_barrel1"), 1.7), 0, -4), centred(scaled(hub, 1.25))], 96), "turret_top")

        # Mechs stand upright (drawn unrotated), from the RTS pack's robots.
        u = lambda n: Image.open(os.path.join(rts, "PNG", "Default size", "Unit", "scifiUnit_%02d.png" % n)).convert("RGBA")
        save(crop(sh(u(3))), "mech_body")
        save(crop(sh(u(4))), "heavymech_body")

        # Aircraft and ships face up in their packs; ours face down.
        flip = lambda im: im.transpose(Image.ROTATE_180)
        colour = ["blue", "red"][team]
        plane = lambda n: Image.open(os.path.join(space, "PNG", "playerShip%d_%s.png" % (n, colour))).convert("RGBA")
        save(flip(plane(1)), "fighter_body")
        save(flip(plane(3)), "bomber_body")
        ship = lambda d, n: Image.open(os.path.join(sea, d, n + ".png")).convert("RGBA")
        save(flip(pa(crop(ship("PatrolBoat", "ShipPatrolHull")))), "gunboat_body")
        small_gun = scaled(flip(crop(ship("Destroyer", "WeaponDestroyerStandardGun"))), 0.6)
        save(turret([(small_gun, 0, -4)], 32), "gunboat_top")
        save(flip(sh(crop(ship("Battleship", "ShipBattleshipHull")))), "battleship_body")
        big_gun = flip(crop(ship("Battleship", "WeaponBattleshipStandardGun")))
        save(turret([(big_gun, 0, -12)], 96), "battleship_top")
        # The barge is the rescue ship's hull, made beamier so it reads as a carrier of things.
        barge = crop(ship("Rescue Ship", "ShipRescue"))
        save(flip(sh(barge.resize((round(barge.width * 1.6), barge.height), Image.LANCZOS))), "transport_body")

        # Advanced structures.
        save(crop(sh(s(7))), "lab_body")
        save(crop(sh(s(16))), "lasertower_body")
        save(crop(pa(s(2))), "airfield_body")
        save(crop(sh(s(6))), "shipyard_body")
        save(crop(sh(s(4))), "lance_body")

        # Laser beam (drawn stretched from muzzle to target) and its impact flare.
        fx_dir = os.path.join(os.path.dirname(os.path.normpath(out)), "fx")
        beam_colour = ["Blue", "Red"][team]
        laser = lambda n: Image.open(os.path.join(space, "PNG", "Lasers", "laser%s%02d.png" % (beam_colour, n))).convert("RGBA")
        laser(14).save(os.path.join(fx_dir, "laser_%d.png" % team))
        laser(8).save(os.path.join(fx_dir, "flare_%d.png" % team))

        # Structures (solar keeps its blue panels on both sides).
        save(crop(sh(s(9))), "extractor_body")
        save(crop(s(8)), "solar_body")
        save(crop(sh(s(14))), "wind_body")
        # Rotor: the crossed metal bars, brightened, with a team-coloured hub.
        rotor = tone(t("barricadeMetal"), (1.45, 1.45, 1.45))
        save(turret([centred(rotor), centred(scaled(hub, 0.3))], 32), "wind_top")
        save(crop(sh(s(11))), "storage_body")
        save(crop(sh(s(3))), "factory_body")
        save(crop(sh(s(13))), "radar_body")


    derive_teams(os.path.dirname(os.path.normpath(out)))


if __name__ == "__main__":
    main()
