# Future Wars

A 2D top-down real-time strategy game with a flow economy, written in Rust with
[macroquad](https://macroquad.rs). Build a base, raise an army, destroy the enemy
Overseer and protect your own. Press F1 in the game for the controls.

![A base on the Continent map](docs/screenshots/base.png)

| | |
|---|---|
| ![An attack on a base beside the Channel](docs/screenshots/battle.png) | ![Setting up a network game](docs/screenshots/host.png) |

## Play

Download the file for your system from the
[latest release](../../releases/latest):

- **Linux**: unpack the .tar.gz and run future-wars. It needs a graphical session and ALSA.
- **Windows**: unpack the .zip and run future-wars.exe. The download is not signed, so
  SmartScreen may ask you to confirm ("More info", then "Run anyway").
- **macOS**: unpack the .zip and open Future Wars. The app is not notarised, so the first
  time, right-click it and choose Open (or allow it under System Settings, Privacy & Security).

## Playing over a network

Two to four people can play, one on each computer, against each other or together
against computer players. All of them need the same version of the game.

1. One player chooses **Host a network game**, picks a map, how many computer
   players take part and the teams, and presses Host game.
   The game shows the address to give to the others, and how many have joined.
2. The others choose **Join a network game**, type that address and connect.
3. When everybody is in, the host presses Enter and the match starts.
   The host plays blue; the others are red, purple and yellow in the order they joined,
   and computer players take the colours after them.

The host chooses the teams:

- **Free for all**: everyone against everyone.
- **Vs computers**: all the people on one team against all the computer players.
- **Two teams**: the left of the map (blue and purple) against the right (red and yellow).

Team-mates cannot hurt each other, see what each other see, and win together.

A player whose Overseer is destroyed is out and can keep watching; so is a player
who leaves. The last team standing wins. If the host leaves, the match ends.

On a home network this works as it is. Over the internet the host has to forward
TCP port 7777 on their router to their computer and give the others their public
address. Saving, pausing and changing speed are for single-player games only.

Alone, you can fight one to three computer opponents (Single player, Enemies).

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
