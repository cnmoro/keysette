# Keysette

[![Build and test](https://github.com/cnmoro/keysette/actions/workflows/build.yml/badge.svg)](https://github.com/cnmoro/keysette/actions/workflows/build.yml)

A Rust lo-fi player that follows your typing. Start writing and the beat gradually picks up. Pause to think and it eases back to 64 BPM. A stray keypress leaves the tempo alone. The player and all instruments fit in a single executable.

![Keysette playing Last Steps at 105 BPM](docs/keysette.png)

**Version 0.3** eases into tempo changes and keeps note tails, bass swells and melodic echoes in time. It retains the composer and instrument bank from version 0.2. Keep the version 0.1 binary to replay its original compositions.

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

The first three presses establish timing without changing the beat. After at least 300 ms, the [tempo controller](src/tempo.rs) combines a trimmed average of up to six gaps with the median of the last three. A single unusually long or short gap has little influence. As a pause begins, the player stops pushing toward the last typing speed. After 650–900 ms of quiet it gradually eases back to rest.

The controller caps the rise at 7.5 BPM per second and the fall at 5.5, with gentler limits at low tempos. Two smoothing stages round off starts, stops and changes of direction. In the 65–118 BPM test, continuous typing at 10 presses per second gives about 66 BPM after one second, 70 after two, 89 after five and 109 after ten. Device latency is separate.

Both decks use one continuous beat clock. It controls when notes start, how long pitched notes ring and how quickly the bass returns after a kick. Faster passages get shorter keyboard chords and a little more percussion. Quiet repeats of the melody land on swung dotted eighths wherever there is room before the next note or chord. Sample playback speed and room reflections stay independent of the tempo, so a ramp leaves the pitch intact.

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
