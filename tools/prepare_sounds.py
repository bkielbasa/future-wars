#!/usr/bin/env python3
"""Builds assets/sounds/*.wav from two CC0 packs by Kenney (kenney.nl):
"Sci-Fi Sounds" and "Interface Sounds". Needs ffmpeg.

Usage: prepare_sounds.py <sci-fi-sounds-dir> <interface-sounds-dir> <out-dir>

Each clip becomes mono 22.05 kHz 16-bit WAV, peak-normalised, optionally
trimmed with a short fade-out.
"""
import os
import re
import subprocess
import sys

# name -> (pack, source file, max seconds or None)
CLIPS = {
    "shot_light_0": ("sfx", "laserSmall_000", None),
    "shot_light_1": ("sfx", "laserSmall_001", None),
    "shot_light_2": ("sfx", "laserSmall_003", None),
    "shot_heavy_0": ("sfx", "laserLarge_000", None),
    "shot_heavy_1": ("sfx", "laserLarge_001", None),
    "shot_artillery": ("sfx", "lowFrequency_explosion_001", None),
    "shot_rocket": ("sfx", "thrusterFire_000", 0.7),
    "shot_laser_0": ("sfx", "laserRetro_000", None),
    "shot_laser_1": ("sfx", "laserRetro_002", None),
    "hit_0": ("sfx", "impactMetal_000", 0.4),
    "hit_1": ("sfx", "impactMetal_002", 0.4),
    "explosion_0": ("sfx", "explosionCrunch_000", None),
    "explosion_1": ("sfx", "explosionCrunch_001", None),
    "explosion_2": ("sfx", "explosionCrunch_002", None),
    "big_explosion": ("sfx", "explosionCrunch_004", None),
    "build_done": ("ui", "confirmation_002", None),
    "unit_ready": ("ui", "confirmation_001", None),
    "click": ("ui", "click_001", None),
    "order": ("ui", "drop_001", None),
    "error": ("ui", "error_004", None),
    "victory": ("ui", "confirmation_004", None),
    "defeat": ("ui", "error_008", None),
    "alert": ("sfx", "computerNoise_001", 0.7),
}


def peak_db(path):
    out = subprocess.run(
        ["ffmpeg", "-hide_banner", "-i", path, "-af", "volumedetect", "-f", "null", "-"],
        capture_output=True, text=True,
    ).stderr
    m = re.search(r"max_volume: (-?[0-9.]+) dB", out)
    return float(m.group(1)) if m else 0.0


def main():
    packs = {"sfx": sys.argv[1], "ui": sys.argv[2]}
    out = sys.argv[3]
    os.makedirs(out, exist_ok=True)
    for name, (pack, src, limit) in CLIPS.items():
        path = os.path.join(packs[pack], "Audio", src + ".ogg")
        filters = ["volume=%.2fdB" % (-3.0 - peak_db(path))]
        args = ["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-i", path]
        if limit:
            args += ["-t", str(limit)]
            filters.append("afade=t=out:st=%.2f:d=0.15" % (limit - 0.15))
        args += ["-af", ",".join(filters), "-ac", "1", "-ar", "22050", "-c:a", "pcm_s16le", os.path.join(out, name + ".wav")]
        subprocess.run(args, check=True)


if __name__ == "__main__":
    main()
