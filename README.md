# Keysette

[![Build and test](https://github.com/cnmoro/keysette/actions/workflows/build.yml/badge.svg)](https://github.com/cnmoro/keysette/actions/workflows/build.yml)

A Rust lo-fi player that follows your typing. Start writing and the beat gradually picks up. Pause to think and it eases back to 64 BPM. A stray keypress leaves the tempo alone. The player and all instruments fit in a single executable.

![Keysette playing Last Steps at 105 BPM](docs/keysette.png)

**Version 0.2** brings a new composer and instrument bank. The same seed will sound different from version 0.1. Keep the earlier binary if you want its original compositions.

## Play

Grab the artifact for your system from a [successful build](https://github.com/cnmoro/keysette/actions/workflows/build.yml), or build from source. Unpack the ZIP. On Linux and macOS, also extract the inner archive with `tar -xzf keysette.tar.gz`.

| Platform | Playback | Typing input |
| --- | --- | --- |
| Windows x64 | Run `keysette.exe`. Native WASAPI and Win32. | Background Raw Input, with held-key repeats and standalone modifiers filtered out. |
| macOS on Apple Silicon | Run `./keysette` in Terminal. The CI binary bundles SDL2 and uses Core Audio. | The Core Graphics hardware key-down counter. Only the count is queried. |
| Linux x64 | Run `./keysette`. Install your distro's SDL2 runtime, such as `libsdl2-2.0-0` on Debian. | System-wide on X11. Wayland defaults to the Keysette window unless you select a readable keyboard device. |

**Follow typing** turns input on and off. **Next mix** queues a transition on the next bar. The orange button pauses both playback and input. With the window focused, F8 toggles playback, F9 queues a mix, and F10 toggles typing. **Copy seed** puts the current track's 32 hex digits on the clipboard. Paste them after `--seed` to play it again.

The player works offline. It sends only onset timing to the audio engine. No typed text, key history, telemetry, or recordings are saved. On Windows and X11 the listener briefly checks which keys are down. The clipboard changes only when you click **Copy seed**. Start with `--fixed` to leave the listener off.

### Wayland

Wayland usually restricts ordinary keyboard events to the focused window. For background timing, you can select a physical keyboard your account already has permission to read. Replace the sample path with your own.

```sh
KEYSETTE_INPUT_DEVICE=/dev/input/by-id/your-keyboard-event-kbd ./keysette
```

This uses read access to the chosen device and counts key-down events, ignoring repeats. The footer displays which input is active. If the keyboard is unavailable, the app falls back to focused input on Wayland. Avoid running the player as root.

## Build

Use current stable Rust and Cargo. The Windows build needs the standard Rust linker toolchain. On Debian or Ubuntu install `build-essential pkg-config libsdl2-dev`. On macOS install the Xcode command line tools and CMake for bundled SDL2.

```sh
# Windows or Linux
cargo build --release --locked

# Apple Silicon, with SDL2 linked into the executable
cargo build --release --locked --features bundle-sdl
```

The binary is in `target/release`. Use the same feature flag for the commands below on macOS unless you have a linkable system SDL2.

```sh
cargo run --release -- --seed "last train" --min 60 --max 110 --length 180
cargo run --release -- --seed raindrop --render demo.wav --demo --seconds 36 --length 15
```

| Option | Default | Effect |
| --- | --- | --- |
| `--seed TEXT` | Fresh on launch | Any phrase, or a copied hex seed |
| `--length N` | 150 | Seconds until the next transition is cued, from 12 to 86400 |
| `--min N`, `--max N` | 64, 118 | Resting and top BPM, each from 45 to 160 |
| `--volume N` | 55 | Output gain from 0 to 100 |
| `--fixed` | Off | Start without a keyboard listener |
| `--render FILE` | Off | Create a new stereo 48 kHz, 16-bit WAV without opening the listener, window, or audio device |
| `--seconds N` | 32 | WAV duration, from 1 to 21600 seconds |
| `--credits` | Off | Display instrument sources, changes and licenses |
| `--demo` | Off | Drive a render with a repeating 32-second pattern of simulated typing and rests |

## How the music works

### Typing and tempo

The first three presses establish timing without changing the beat. After at least 300 ms, Keysette estimates the pace using up to six recent gaps, rejecting extremes and giving the last pair some weight. Confidence builds as typing continues. A short pause between words leaves the groove alone. A sustained pause gradually releases the tempo. The music can rise by at most 14 BPM per second and fall by at most 11.5.

In the controller test at 65–118 BPM, a burst of 10 presses per second gives about 65 BPM after half a second, 71 after one second, 85 after two, and 99 after three. These figures describe the controller, independent of sound-device latency. A continuous beat clock drives both decks. Playing faster leaves the instruments in tune.

### Writing a track

1. [Harmony](src/score/harmony.rs) builds two eight-bar progressions in related keys. It searches inversions and open voicings, penalizes large jumps, and separates close dissonances in the lower register.
2. [Melody](src/score/melody.rs) sketches a call and response, brings the opening rhythm back and shortens the final answer. Dynamic programming picks pitches across the full phrase to balance contour, voice movement and chord tones.
3. [The rhythm section](src/score/groove.rs) shares a two-bar accent pattern. Bass pickups anticipate chord changes. Keys alternate between rolled chords, shorter offbeats and broken chords. The [arranger](src/score.rs) varies density, leaves rests and revisits themes.
4. [The instrument bank](src/bank.rs) contains 32 individual notes and drum hits. The engine decodes them once before playback. Both decks share the same samples, with synthesized bass and pads, tape drift, kick ducking, stereo reflections and a shared reverb.
5. [The mixer](src/engine.rs) waits for a downbeat after the timer or a manual cue. The incoming percussion joins first. On the second bar the bass changes hands and the new track plays its opening phrase. Both decks follow one tempo throughout the eight-beat transition.

A phrase maps to a 128-bit seed. An odd increment in the upper 120 bits gives the automatic sequence at least 2¹²⁰ distinct seed positions before it can repeat. The low byte keeps the next pitch collection the same or a fourth or fifth away. Reproducing a live performance also requires the same tempo input and mix cues.

## Instrument credits

The electric piano uses modified [jRhodes3d](https://github.com/sfzinstruments/jlearman.jRhodes3d) samples by Jeffrey Learman under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Grand piano, concert harp and jazz drum recordings are from the Versilian Community Sample Library and Virtuosity Drums under CC0. Samples were edited, level-matched, resampled and compressed. See [full credits and license links](assets/CREDITS.md), also included in the executable via `--credits`. To rebuild the optional sound bank, run `python3 tools/pack.py` with FFmpeg on PATH. Cargo uses the existing bank and requires neither Python nor FFmpeg.

## Test

`cargo test --release --locked` checks tempo changes, timing across a mix, deterministic rendering, arrangement diversity, pitch bounds and output levels. On a machine with a playback device, add `-- --include-ignored` to exercise the audio backend silently and render a player preview. GitHub Actions builds each platform, tests the shared engine and renders a WAV that crosses a song boundary.

### Implementation references

[Lofi Generator](https://lofigenerator.com/) was a listening reference. [NonStop Lofi Vibe Generator](https://github.com/AryanNanda17/NonStop-Lofi-Vibe-Generator) provided inspiration for melody continuation. Keysette uses its own local Rust composer. Platform integrations use [Windows Raw Input](https://learn.microsoft.com/en-us/windows/win32/inputdev/using-raw-input), [WASAPI](https://learn.microsoft.com/en-us/windows/win32/coreaudio/wasapi), [Core Graphics event counters](https://developer.apple.com/documentation/coregraphics/cgeventsource) and the [Wayland keyboard focus model](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_keyboard).
