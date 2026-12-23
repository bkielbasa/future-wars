# Future Wars

A 2D top-down real-time strategy game with a flow economy, written in Rust with
[macroquad](https://macroquad.rs). Build a base, raise an army, destroy the enemy
Overseer and protect your own. Press F1 in the game for the controls.

## Play

Download the file for your system from the
[latest release](../../releases/latest):

- **Linux**: unpack the .tar.gz and run future-wars. It needs a graphical session and ALSA.
- **Windows**: unpack the .zip and run future-wars.exe. The download is not signed, so
  SmartScreen may ask you to confirm ("More info", then "Run anyway").
- **macOS**: unpack the .zip and open Future Wars. The app is not notarised, so the first
  time, right-click it and choose Open (or allow it under System Settings, Privacy & Security).

## Build from source

    cargo run --release

On Linux, install the ALSA development package first (libasound2-dev on Debian and
Ubuntu, alsa-lib-devel on Fedora). Run the tests with cargo test.

## Releasing

Create a release on GitHub (for example with the tag v0.2.0). The Release workflow
builds the game for Linux, Windows and macOS and attaches the three downloads to that
release a few minutes later. To try the build without releasing, run the workflow by
hand from the Actions tab; the files are then kept as workflow artifacts.

## Credits

All art, sound and music come from CC0 sources, listed in
[assets/CREDITS.md](assets/CREDITS.md).
