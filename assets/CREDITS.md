# Art credits

Everything in `assets/` comes from Creative Commons Zero (CC0) sources.

Sprites (`sprites/`, `terrain/`, `fx/`):

- **Kenney** (https://kenney.nl), *Top-down Tanks Redux*: vehicles, barrels, the gun turret, grass and rocky
  ground tiles, explosion and smoke frames, bullets, shells, rockets and their exhaust flame, the wind turbine rotor
- **Kenney**, *RTS Sci-fi*: structures, mechs, water tiles, boulders, metal deposits
- **Kenney**, *Space Shooter Redux*: aircraft, laser beams and impact flares
- **Lowder**, *Sea Warfare Set* (https://opengameart.org/content/sea-warfare-set-ships-and-more):
  ship hulls and deck guns

Sound effects in `assets/sounds/` come from two more CC0 packs by Kenney,
*Sci-Fi Sounds* and *Interface Sounds*, trimmed and normalised by
`tools/prepare_sounds.py <sci-fi-sounds-dir> <interface-sounds-dir> assets/sounds`.

Music, both by **Emma_MA**, CC0, re-encoded from WAV to Ogg Vorbis (`ffmpeg -i <wav> -c:a libvorbis -q:a 4`):

- *Determined Pursuit (epic orchestra loop)*, https://opengameart.org/content/determined-pursuit-epic-orchestra-loop
- *QaziJamJam*, https://opengameart.org/sites/default/files/QaziJamJam.wav

The sprites were cropped, combined and recoloured per team by
`tools/prepare_sprites.py`. To regenerate, download and unpack the four packs, then:

    python3 tools/prepare_sprites.py <tanks-pack-dir> <rts-pack-dir> assets/sprites <space-pack-dir> <sea-pack-dir>
