# Keysette

[![Build and test](https://github.com/cnmoro/keysette/actions/workflows/build.yml/badge.svg)](https://github.com/cnmoro/keysette/actions/workflows/build.yml)

A tiny Rust lo-fi player that follows your typing. Open it, start writing, and the beat picks up. Pause to think and the groove eases back to 64 BPM. The music keeps playing until you stop it.

![Keysette playing Last Steps at 105 BPM](docs/keysette.png)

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
| `--demo` | Off | Drive a render with a repeating 32-second pattern of simulated typing and rests |

## How the music works

- **Feel.** The controller blends the median of three inter-key intervals with the newest interval. Larger changes receive more weight. A missed expected stroke starts an exponential release. The tempo updates every 32 audio frames and advances a continuous beat clock. Instrument pitch stays independent of BPM.
- **Composition.** Separate seeded streams choose the harmony, voicings, drum syncopation, motifs and timbres. Chord inversions minimize voice movement. Two-bar melodies return with variations, with different arrangements for sparse sections, bridges and turnarounds.
- **Sound.** The synth builds keys, leads, pads, bass and percussion at playback time. The mix adds tape drift, kick ducking, filtered echoes, a four-line feedback reverb and soft saturation. There are no sample packs or network services.
- **Transitions.** The timer cues the next bar. Two decks then run for eight beats on one clock, including during typing changes. High percussion comes in first. The backbeat changes between snares. The first deck gives up the bass before the second deck's downbeat. The harmonies crossfade into the same reverb. Each new track starts its timer at the start of the overlap.
- **Seeds.** A phrase maps to a 128-bit seed. An odd stride in the upper 120 bits gives the automatic sequence at least 2¹²⁰ distinct seed positions before it can repeat. The low byte keeps the new pitch collection the same or a fourth or fifth away. The sequence is effectively endless, with a finite state space. A seed reproduces the composition. Reproducing a live performance also requires the same tempo input and mix cues.

## Test

`cargo test --release --locked` checks tempo changes, timing across a mix, deterministic rendering, arrangement diversity, pitch bounds and output levels. On a machine with a playback device, add `-- --include-ignored` to exercise the audio backend silently and render a player preview. GitHub Actions builds each platform, tests the shared engine and renders a WAV that crosses a song boundary.

### Implementation references

The controller uses an adaptive smoothing strategy inspired by the [1€ filter](https://gery.casiez.net/1euro/). Platform integrations use [Windows Raw Input](https://learn.microsoft.com/en-us/windows/win32/inputdev/using-raw-input), [WASAPI](https://learn.microsoft.com/en-us/windows/win32/coreaudio/wasapi), [Core Graphics event counters](https://developer.apple.com/documentation/coregraphics/cgeventsource) and the [Wayland keyboard focus model](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_keyboard).
