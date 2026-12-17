# jazz-comp-trainer

English | [中文](README.zh-CN.md)

A desktop practice app for jazz comping and improvisation, written in Rust. You write a chord chart; it plays it back with swing drums, a walking bass and piano comping, and shows you, chord by chord, the scales and voicings **you** chose.

It is an original app in the same spirit as play-along tools such as iReal Pro, with its own interface, name and charts.

![Screenshot](docs/gui-en.png)

## Features

- **Chord charts**: edit and play them, with tempo, swing, a count-in bar and looping. The chart is drawn as a lead sheet; click a chord to select it.
- **Band**: generated swing drums (ride, hi-hat on 2 and 4, feathered kick, random snare comping), a walking bass (or 2-feel) and piano comping.
- **Metronome** on beats 2 and 4 only, on every beat, or off.
- **Scales, picked by you**: for each chord the app offers candidate scales (the first one is the default) and you choose. The program never derives scales from the key: on a V7 you decide between altered, half-whole, Phrygian dominant, mixolydian and so on. 23 scales are built in, and you can add **custom scales**.
- **Voicings, picked by you**: root position and inversions, rootless A/B, shells (1-3-7 / 1-7-3), drop 2, and **custom voicings** written as scale degrees. 9ths and 13ths follow the chosen scale, so on G7 altered a 9 becomes b9 and a 13 becomes b13.
- **Several scales and voicings per chord**: they are shown side by side; you pick which one the keyboard shows, and the first one drives the accompaniment.
- **Keyboard view**: every note of the current scale is labeled with its degree and colored by role: chord tone, tension, avoid note. The comping voicing is marked with dots. The display switches half a beat before the chord changes.
- **MIDI input**: connect a MIDI keyboard and see the notes you play on the keyboard view, with their role. Tick **Play my keys** to also hear them with the app's piano sound (useful for keyboards without a speaker); the choice is remembered.
- **Autosave**: choices made in the window (scales, voicings, tempo, swing) are saved back to the chart file.

Sound comes from a built-in SoundFont synthesizer (rustysynth); no DAW or plugin is needed.

## Download (Windows)

From [Releases](https://github.com/XiaoxiaoZ/jazz-comp-trainer/releases/latest), download either:

- **Installer**: `jazz-comp-trainer-v0.1.0-windows-x64-setup.exe`. Installs for your user only (no admin rights) into `%LOCALAPPDATA%\Programs\jazz-comp-trainer`, with a Start menu shortcut. Uninstall from Windows Settings → Apps; your charts and custom voicings are kept.
- **Zip**: `jazz-comp-trainer-v0.1.0-windows-x64.zip`. Unzip it anywhere you can write to (e.g. Documents) and double-click `jazz-comp-trainer.exe`.

Both include the SoundFont and the example charts. The program is not code-signed, so Windows SmartScreen may warn when you run it: click "More info" → "Run anyway". Charts, custom voicings and settings are saved in the program's folder.

## Building from source

1. Install Rust (stable).
2. Get the SoundFont, which is not in the repository: GeneralUser GS v2.0.3 by S. Christian Collins, free to use, from [the author's site](https://www.schristiancollins.com/generaluser.php) or [its GitHub repository](https://github.com/mrbumpy409/GeneralUser-GS). Save `GeneralUser-GS.sf2` as `assets/GeneralUser-GS.sf2`.
3. Run it:
   ```
   cargo run --release                              # opens the GUI with the default chart
   cargo run --release -- gui charts/ii-V-I.txt     # opens a given chart
   ```

The interface is available in English and Chinese: the button at the right end of the top bar switches language, and the choice is saved in `settings.txt`.

## The window

- **Top**: play/stop, tempo, swing, metronome (2 and 4 / every beat / off), bass (walking / 2-feel / off), drums, piano, loop, language.
- **Left**: the chart as text. Open, save, or apply your edits.
- **Center**: the current and next chord; the selected scales, each as a row of note names and degrees (e.g. `1 9 b3 11 5 13 b7`) colored by role; the selected voicings; the lead sheet; the keyboard.
  Keyboard colors: orange = chord tone, blue = tension, red = avoid note, black dot = comping voicing, green outline = a key you are playing.
- **Right**: pick scales and voicings for the selected chord (each voicing lists its actual notes); add custom voicings (saved in `voicings.txt`) and custom scales (saved in `scales.txt`).
- **Bottom**: choose and connect a MIDI input device (USB ports, or **Bluetooth** to find a Bluetooth MIDI keyboard such as the EasyPlay without pairing it in Windows first); **Play my keys** plays what you press through the computer (notes and the sustain pedal).

Changes take effect the next time you press play.

## Chart format

```
key: C   tempo: 140   swing: 0.6
Dm7 : dorian : 4 | G7 : altered : 4 | Cmaj7 : lydian : 8
```

Each chord is `chord : scales : beats : voicings`; the last three are optional.

- `%` repeats the previous bar. A bar can hold several chords, which split it evenly.
- Chord symbols: maj7, m7, 7, m7b5, dim7, sus, alt, #11, b9, slash bass, and more.
- Several scales or voicings are separated by commas:
  `Dm7 : dorian, aeolian, minor pentatonic : 4 : rootlessA, guide-3-7-9-13`
- Built-in voicing keywords: `root`, `inv1`, `inv2`, `inv3`, `rootlessA`, `rootlessB`, `shell137`, `shell173`, `drop2`.

Example charts are in `charts/`: four standards (`autumn-leaves`, `blue-bossa`, `fly-me-to-the-moon`, `mack-the-knife`) with a scale and a voicing chosen for every chord, ii-V-I drills in 12 keys (`ii-V-I-rootless-12-keys`, `minor-ii-V-i-12-keys`), and shorter progressions. Open one by typing its path, such as `charts/autumn-leaves.txt`, in the File box and clicking Open.

### Custom voicings

Write degrees from low to high, for example `3 7 9 13`, `b7 9 3 13`, or `1 4 b7 b3 5` (a "So What" voicing).

- 1, 3, 5, 7, 9, 11 and 13 take their actual note from the current chord and chosen scale. The same `3 7 9 13` gives:
  - F C E B on Dm7 dorian
  - B F Ab Eb on G7 altered
  - B F A E on G7 mixolydian
- To fix a note, write an accidental: `b9`, `#9`, `#11`, `b13`, `b3`, `b5`, `#5`, `6`, `b7`, `2`, `4`.

Once saved, a custom voicing can be used on any chord, by name in a chart (`G7 : altered : 4 : guide-3-7-9-13`) or from the list in the window. Three examples are included in `voicings.txt`.

### Several scales and voicings per chord

- All selected scales are listed as rows; click a row and the keyboard shows that scale. Voicings work the same way.
- The accompaniment and bass use the first one (marked ①). "Use for comping" next to any other option moves it to the front.
- If a chart file cannot be read, the error is shown and nothing is saved automatically, so the file is never overwritten by the default chart.

## Command line

```
jazz-comp-trainer                       # GUI
jazz-comp-trainer gui <chart>           # GUI with a chart
jazz-comp-trainer play <chart> [--click 24|all|off] [--2feel] [--no-drums] [--no-bass] [--no-comp]
                               [--choruses N] [--tempo N] [--seed N] [--wav out.wav]
jazz-comp-trainer chart <chart>         # print each chord's scale, note roles, all voicings, walking and 2-feel bass
jazz-comp-trainer ports                 # list MIDI input and output ports
jazz-comp-trainer monitor [port] [secs] # print incoming note on/off
```

Sample renders are in `renders/`.

## Code layout

| File | What it does |
|---|---|
| `src/theory.rs` | Note names, chord symbol parsing, built-in and custom scales, scale candidates per chord, note roles (chord tone / tension / avoid note: a half step above a chord tone, except b9 on a dominant / outside the scale), custom voicing storage |
| `src/chart.rs` | Chart parsing and writing |
| `src/voicing.rs` | Voicing options and custom voicings; extensions resolved from the chosen scale |
| `src/bass.rs` | Walking bass and 2-feel: the root (or slash bass) on beat 1, an approach note into the next root on the last beat, chord and scale tones in between; range E1–G3, no large leaps; deterministic for a given seed |
| `src/arrange.rs` | Drums, piano comping rhythms (Charleston and others), metronome, count-in |
| `src/audio.rs` | rustysynth synthesis with real-time cpal output (events fire sample-accurately in the audio callback); offline WAV rendering |
| `src/gui.rs` | The egui interface |
| `src/ble.rs`, `src/strip.rs`, `device/` | Hardware experiments, see below |

## Hardware experiments

The project started as a practice tool that would light keys on a real keyboard, in layers: chord tones bright, tensions dim, avoid notes off or in a warning color. That part is on hold; the on-screen keyboard does the job for now.

### Cubyfun EasyPlay 2 Pro

- Class-compliant USB MIDI on Windows (port `EASYPLAY2 MIDI`). Keys send Note On/Off on **channel 16** (channel 1 over Bluetooth MIDI), velocity fixed at 127.
- **Its key lights cannot be controlled over USB MIDI.** Incoming notes play a sound but light nothing, on every channel and velocity we tried.
- ⚠️ **Sending a Note On on channel 10 freezes the keyboard** and drops it from USB; it needs a power cycle. Don't send anything on channel 10.
- Its private Bluetooth protocol (frame format and CRC) is documented in [`captures/2026-12-13-private-protocol.md`](captures/2026-12-13-private-protocol.md). No command for lighting individual keys has been found.

### WS2812 LED strip + M5Stack Core

An alternative design: an LED strip along the back edge of a full-size piano, driven by an M5Stack Core over serial. `device/piano_leds.py` is the MicroPython program for the M5, `src/strip.rs` maps keys to LEDs, and `jazz-comp-trainer strip-test` walks through all keys. Written but not yet tested on hardware.

## Notes

- [`captures/`](captures/) holds the Bluetooth captures and protocol notes for the EasyPlay 2 Pro (Chinese originals with English translations).
- The project was first called `jazz-practice`.

## License

[MIT](LICENSE). The SoundFont (GeneralUser GS) is not part of this repository; it is included in the release zip under its own license (`assets/GeneralUser-GS-LICENSE.txt`).
