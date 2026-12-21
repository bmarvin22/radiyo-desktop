<p align="center">
  <img src="assets/branding/app-icon.png" width="120" alt="Radiyo app icon">
</p>

<h1 align="center">Radiyo</h1>

<p align="center"><strong>Live radio for the desktop.</strong><br>
A native radio player for macOS, Windows and Linux, written in pure Rust with GPUI.</p>

<p align="center">
  <img alt="License: Apache 2.0" src="https://img.shields.io/badge/license-Apache--2.0-4e7832">
  <img alt="Platforms: macOS, Windows, Linux" src="https://img.shields.io/badge/platforms-macOS%20%7C%20Windows%20%7C%20Linux-4e7832">
  <img alt="Rust 2024 edition" src="https://img.shields.io/badge/Rust-2024%20edition-181a19">
  <img alt="UI: GPUI 0.3" src="https://img.shields.io/badge/UI-GPUI%200.3-181a19">
</p>

| Dark theme | Light theme |
| :---: | :---: |
| ![Radiyo Discover screen in the dark theme](docs/screenshots/app.png) | ![Radiyo Discover screen in the light theme](docs/screenshots/app-light.png) |

[What is Radiyo?](#what-is-radiyo) · [Features](#features) · [Screens](#screens) · [Install](#install) · [Build from source](#build-from-source) · [How it works](#how-it-works) · [Keyboard shortcuts](#keyboard-shortcuts) · [Settings](#settings) · [Your data and privacy](#your-data-and-privacy) · [Good to know](#good-to-know) · [Project layout](#project-layout) · [Docs](#docs) · [License](#license)

## What is Radiyo?

Radiyo is a desktop app for listening to live public radio from around the world. It
searches the free Radio Browser directory, adds a curated catalogue of 256 East and
Central African stations that travel inside the app, and plays each stream straight from
the broadcaster.

The whole app is one Rust binary. There is no Electron, no web view and no JavaScript
runtime. GPUI draws every screen; rodio and Symphonia decode and play the audio; the
Inter and JetBrains Mono fonts and all icons are bundled. Radiyo also draws its own
title bar and window buttons on every system, so the window keeps its own look on
macOS, Windows and Linux.

## Features

### Find and play

- **Discover** opens on the last station you played, then shows 48 popular stations, ten
  genre chips, a country card and a short recently played list.
- **Browse** puts ten curated genres (Jazz, Classical, Ambient, Electronic, Rock, Pop,
  Hip-hop, News, Chillout and Blues) next to a searchable country list with live station
  counts.
- **Genre and country pages** load 60 stations at a time and fetch more as you scroll.
  Sort by plays or A–Z, start one station, or press **Play all** to play the list as a
  queue.
- **Search** opens with <kbd>⌘K</kbd> on macOS or <kbd>Ctrl</kbd>+<kbd>K</kbd> elsewhere.
  It searches Radio Browser and the curated list together and shows the first seven
  matches; <kbd>Enter</kbd> plays the first one.
- The **Countries** page shows countries with playable stations, with counts, region
  names and a search box (up to 40 rows at a time).
- Every station you start lands in **Recently played** (the last 30) and in the player
  bar at the bottom of the window.

### Saved stations and own streams

- Press the heart on any station, or <kbd>⌘S</kbd> / <kbd>Ctrl</kbd>+<kbd>S</kbd>, to save
  or remove it. Saved stations are stored as full snapshots, so the list is always
  available, even without a network connection.
- **Add station** takes a direct stream URL and an optional name. Radiyo opens the URL
  once before saving, so a dead link never lands in Saved. Custom stations appear under
  Saved with the genre "Custom".
- The **Saved** page also has a Library card with links to Recently played and Saved,
  and a shortcut to clear listening history.

### Player, sleep timer and recording

- The **player bar** shows artwork, the station name and live meter, previous / play /
  next buttons, quality, Save, Record, Sleep, a ten-step volume control and a Details
  button. Previous and next move through the queue of the list you started from.
- The **station page** shows the cover, full transport, facts (country, city, genre,
  codec, bitrate), tags, the next stations in the queue, a **Copy URL** button and a
  **Homepage** button when the station lists a website.
- The **sleep timer** starts from the Sleep button in the player bar, using the default
  set in Settings (15, 30, 45 or 60 minutes; default 30). Click it again to cancel. When
  the time runs out, playback stops.
- **Recording** writes the decoded audio to a 16-bit PCM WAV file in your Music folder.
  Use the Record button for one session, or turn on **Record sessions** to record every
  station you start. Recordings are saved as `station-name-<unix time>.wav`.
- **Reliability:** a dropped stream is reconnected with growing waits of 1, 4 and 16
  seconds. The player status reads Ready, Connecting, Live, Paused, Reconnecting or
  Stream unavailable.
- **Background playback:** when it is off, playback pauses as soon as the window loses
  focus and resumes when it comes back. A pause you made yourself stays.
- **Resume last station** loads the last station into the player bar at launch.
  **Volume on launch** remembers the volume level between launches (80% by default).

### Look and feel

- **Themes:** System, Light and Dark, with a quick switch at the bottom of the sidebar.
- **Accents:** seven colours — Sage (default), Lime, Mint, Sky, Violet, Amber and Rose.
- **Liquid Glass (macOS):** a translucent window with the desktop blurred behind it,
  on by default and switchable in Settings.
- **Station art:** Radiyo tries the curated cover first, then the station's favicon, and
  falls back to a generated cover with the station's initials and a colour taken from
  its id. Artwork is resized to 256 px and cached on disk. **Station logos** turns
  network artwork off.
- **Type:** bundled Inter for the interface and JetBrains Mono for numbers.
- **Window:** opens at 1440 × 900, with a minimum of 980 × 620.

### Window chrome

- **macOS:** round close, minimise and zoom buttons on the left, like the system
  controls; the native title bar is hidden. The green button zooms the window.
- **Windows:** flat minimise, maximise/restore and close buttons on the right, drawn by
  the app.
- **Linux:** Radiyo asks for client-side decorations and follows the desktop's button
  layout: buttons stay on the side the desktop chooses, with window resize grips around
  the edges. Without a system layout, it puts minimise, maximise and close on the right.
  On a desktop that cannot provide client-side decorations, Radiyo hides its own bar and
  keeps the native window frame.
- On every platform the title bar can be dragged and double-clicked to maximise (zoom on
  macOS).

## Screens

| Screen | What you find there |
| --- | --- |
| **Discover** | Last played card, 48 popular stations, genre chips, top countries and recently played |
| **Browse** | Genre list beside a searchable country list |
| **Genre / Country** | Paged station table, sorted by plays or A–Z, with Play all and Try again on error |
| **Countries** | Country table with station counts, region names and search |
| **Search** | Overlay palette opened with ⌘K / Ctrl+K; first seven matches, Enter plays the first |
| **Station** | Large cover, transport, facts, tags, Up next queue, Copy URL and Homepage |
| **Saved** | Saved stations table, an Add station card and the Library card |
| **Add station** | Dialog for a stream URL and station name with a one-time stream check |
| **Recently played** | Last 30 stations with relative time and Clear listening history |
| **Settings** | Playback, appearance, recording, library and about cards |
| **Privacy policy / Terms & conditions** | Plain-language pages on what Radiyo stores, sends and shows |

## Install

Prebuilt **1.0.0** packages live in `dist/`:

| Platform | File | How to run |
| --- | --- | --- |
| macOS 13 or later (Apple Silicon) | `dist/Radiyo.app` | Open the app, or drag it into Applications |
| Windows x86_64 | `dist/radiyo-1.0.0-windows-x86_64.zip` | Unzip and run `radiyo.exe` |
| Linux x86_64 (Debian / Ubuntu) | `dist/radiyo_1.0.0_amd64.deb` | `sudo apt install ./dist/radiyo_1.0.0_amd64.deb`, then run `radiyo` |
| Linux x86_64 (any distro) | `dist/radiyo-1.0.0-linux-x86_64.tar.gz` | Extract, install `radiyo` on your PATH, run `./install-desktop.sh`, then run `radiyo` |

**macOS.** The bundled app is an arm64 build for Apple Silicon (macOS 13 or later); on
an Intel Mac, build it from source. It is ad-hoc signed and not notarised. If Gatekeeper
blocks a copy you downloaded, right-click the app and choose **Open** once. After a
build you can also run `sh packaging/macos/install-app.sh` to copy it to `/Applications`.

**Windows.** The zip contains one file, `radiyo.exe`. It starts without a console
window and embeds its own icon.

**Linux.** The `.deb` installs the program, a menu entry and icons, and pulls in the
X11, xkbcommon and ALSA libraries it needs. For the tarball:

```sh
tar -xzf radiyo-1.0.0-linux-x86_64.tar.gz
cd radiyo-1.0.0-linux-x86_64
sudo install -m 755 radiyo /usr/local/bin/radiyo
./install-desktop.sh
radiyo
```

The tarball needs an X11 or Wayland desktop and ALSA. `install-desktop.sh` adds the
menu entry, icon and window class for your user. The Windows and Linux packages are
not code-signed.

## Build from source

You need a Rust toolchain with Edition 2024 support (Rust 1.85 or newer).

```sh
cargo run --release      # build and start the app
cargo build --release    # release binary only
cargo test               # unit tests; tests that need the network are ignored
cargo test -- --ignored  # run only the live network tests
```

Platform notes:

- **macOS:** install the Xcode Command Line Tools. The app renders with Metal.
- **Windows:** use the MSVC Rust toolchain with Visual Studio Build Tools and the
  Windows SDK. GPUI's build script compiles its Direct3D shaders with `fxc.exe` from the
  Windows SDK, and `build.rs` uses `winresource` to embed the icon and product name in
  `radiyo.exe`.
- **Linux:** install the Wayland, X11/xcb, xkbcommon, fontconfig, FreeType, ALSA,
  OpenSSL and EGL/Vulkan development packages. `packaging/linux/docker/Dockerfile`
  lists every package the build needs.

The first build compiles GPUI and its renderer and takes several minutes. Later builds
are incremental.

### Packaging scripts

| Target | Command | Result |
| --- | --- | --- |
| macOS app bundle | `cargo build --release && sh packaging/macos/make-app.sh` | `dist/Radiyo.app`, ad-hoc signed |
| macOS install | `sh packaging/macos/install-app.sh` | Copies `dist/Radiyo.app` to `/Applications`; restarts the app if it was running |
| Windows zip | `sh packaging/windows/build.sh` | `dist/radiyo-<version>-windows-x86_64.zip` |
| Linux package and tarball | `sh packaging/linux/build-deb.sh` | `dist/radiyo_<version>_amd64.deb` and `dist/radiyo-<version>-linux-x86_64.tar.gz` |

The Windows and Linux scripts build from a Mac. They need colima and Docker:

- **Windows:** also needs `zip` and the `x86_64-pc-windows-gnu` Rust target. GPUI embeds
  16 precompiled Direct3D shaders; the script runs Microsoft's `fxc.exe` under Wine in a
  Linux container and caches the shaders in `target/win-shaders/`.
- **Linux:** also needs `dpkg-deb`. The compile runs in an amd64 container and reuses
  the `radiyo-build-target` Docker volume, so a second run only compiles what changed.
  `build-deb.sh` builds the tarball with `packaging/linux/build-tarball.sh` so both
  hold the same stripped binary.

## How it works

| Crate | Role |
| --- | --- |
| `gpui` 0.3, `gpui_platform` 0.3 | Windows, input, layout and rendering |
| `rodio` 0.23, `symphonia` 0.5 | Audio output and stream decoding |
| `ureq` 2.12 | HTTP for Radio Browser, streams and artwork |
| `image` 0.25 | Artwork decoding and thumbnails |
| `serde`, `serde_json` | API payloads and local JSON files |
| `objc2`, `objc2-app-kit`, `objc2-foundation` (macOS) | Dock icon at startup |
| `winresource` (build) | Windows icon and product metadata |

### Audio and playback

One dedicated audio thread owns the output device. The UI sends commands and reads a
small snapshot of the player state. A stream is opened with `ureq` and decoded with
Symphonia; rodio plays the decoded samples.

- **Codecs:** MP3, OGG Vorbis, FLAC and WAV/PCM play. AAC has no pure-Rust decoder, so
  AAC streams are left out of station lists, and adding an AAC URL shows a clear
  message instead of saving it.
- **Reconnects:** when a stream drops, Radiyo waits 1, 4 and 16 seconds between
  reconnect attempts. If the stream still does not hold, the station shows as
  unavailable.
- **No seeking:** live radio has no position, so there is no seek bar. Pause and resume
  work on the running stream.
- **Recording:** the decoder writes 16-bit PCM WAV files to the recordings folder.
  WAV is uncompressed, so recordings are large.

### Catalogue and artwork

- **Radio Browser** (`de2`, `de1` and `nl1` hosts, with automatic failover) supplies
  station lists, search, genres, countries and play counts. When a directory station
  starts, Radiyo reports its id back to Radio Browser so play counts stay accurate.
- **Curated list:** `assets/data/east-central-africa.json` holds 256 stations in 29
  countries across East and Central Africa. It is compiled into the binary and merged
  into the countries list and search results.
- **Genres:** ten curated tags; their station counts come from Radio Browser.
- **Artwork:** for stations in the curated German and Rwandan sets, Radiyo first looks
  up a cover in the
  [radiyo-artwork](https://github.com/bmarvin22/radiyo-artwork) repository through the
  jsDelivr CDN. Otherwise it tries the station's favicon, then draws a generated cover
  from the station's initials and id. A single worker thread fetches and decodes
  artwork, caps downloads at 2 MB, scales images to 256 px and stores them in
  `art-cache`.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| <kbd>Space</kbd> | Play or pause (when you are not typing in a field) |
| <kbd>⌘K</kbd> / <kbd>Ctrl</kbd>+<kbd>K</kbd> | Open search |
| <kbd>⌘S</kbd> / <kbd>Ctrl</kbd>+<kbd>S</kbd> | Save or remove the current station |
| <kbd>⌘←</kbd> / <kbd>Ctrl</kbd>+<kbd>←</kbd> | Previous station in the queue |
| <kbd>⌘→</kbd> / <kbd>Ctrl</kbd>+<kbd>→</kbd> | Next station in the queue |
| <kbd>⌘[</kbd> / <kbd>Ctrl</kbd>+<kbd>[</kbd> | Go back |
| <kbd>↑</kbd> / <kbd>↓</kbd> | Scroll the page |
| <kbd>Page Up</kbd> / <kbd>Page Down</kbd> | Scroll one page |
| <kbd>Enter</kbd> | Play the first search result, or add the station in the Add station dialog |
| <kbd>Esc</kbd> | Close search, a dialog or the now-playing panel; leave a text field |
| <kbd>Backspace</kbd> | Delete the last character in a text field |

## Settings

| Group | Setting | Default | What it does |
| --- | --- | --- | --- |
| Playback | Background playback | On | Keep the stream running while the window is in the background. When off, playback pauses while away and resumes when the window returns. |
| Playback | Resume last station | Off | Load the last station into the player bar at launch. |
| Playback | Volume on launch | On | Remember the volume level between launches. The default level is 80%. |
| Playback | Sleep timer default | 30 min | Length used by the Sleep button in the player bar: 15, 30, 45 or 60 minutes. |
| Appearance | Theme | System | System, Light or Dark. |
| Appearance | Accent | Sage | Button, link and active-row colour: Sage, Lime, Mint, Sky, Violet, Amber or Rose. |
| Appearance | Liquid Glass (macOS only) | On | Translucent window with the desktop blurred behind it. |
| Appearance | Station logos | On | Load station logos. When off, Radiyo uses generated covers only. |
| Recording | Record sessions | Off | Write a WAV file every time a station starts. |
| Recording | Folder | — | Shows the recordings folder, with **Open recordings folder** and **Clear station art cache**. |
| Library | Recently played / Saved stations | — | Jump to either page, with **Clear listening history** and **Clear saved stations** (both ask first). |
| About | Station data | radio-browser.info | The public directory that supplies stations, genres, countries and play counts. |
| About | Version | 1.0.0 · Rust + GPUI | The app version shown in Settings. |
| About | Privacy policy / Terms & conditions | — | Two in-app pages: what Radiyo stores, sends and shows, and the terms for using streamed radio. |
| About | Reset settings | — | Restores the default preferences, theme and accent. Saved stations and history stay. |

## Your data and privacy

Radiyo keeps your library on your computer. Settings and stations live in:

| OS | Settings and library | Recordings |
| --- | --- | --- |
| macOS | `~/Library/Application Support/radiyo/` | `~/Music/Radiyo/` |
| Windows | `%APPDATA%\radiyo\` | `%USERPROFILE%\Music\Radiyo\` |
| Linux | `$XDG_CONFIG_HOME/radiyo/` (usually `~/.config/radiyo/`) | `$XDG_MUSIC_DIR/Radiyo/` (usually `~/Music/Radiyo/`) |

Files in the settings folder:

| File | Contents |
| --- | --- |
| `prefs.json` | Playback, appearance and recording switches, volume and sleep default |
| `appearance.json` | Theme and accent |
| `saved.json` | Saved stations and custom stations |
| `history.json` | Last 30 played stations with timestamps |
| `last.json` | Last station played, used by Resume last station |
| `art-cache/` | Downloaded covers and logos, one file per URL |

Network requests:

| When | Where | What |
| --- | --- | --- |
| Loading lists, genres, countries or search | Radio Browser (`*.api.radio-browser.info`) | Public station details and counts |
| A station starts | Radio Browser | Station id for the play count (directory stations only) |
| Playing a station | The broadcaster's stream URL | The audio stream; the broadcaster can see your IP address, as with any stream player |
| Showing logo art | jsDelivr CDN or the station's favicon URL | The station image; skipped when Station logos is off |

Radiyo has no accounts, no analytics and no tracking. Saved stations, history and
preferences never leave your computer.

## Good to know

- **Streams belong to broadcasters.** A stream can stop, move or change format at any
  time. The in-app Terms & conditions page describes the rules for using streamed radio.
- **Packages in `dist/` are the existing 1.0.0 builds.** Rebuild them with the packaging
  scripts after you change the source.

## Project layout

```text
radiyo-desktop/
├── Cargo.toml, Cargo.lock       Rust package, pinned dependencies
├── build.rs                     Windows icon and product metadata
├── src/
│   ├── main.rs                  Startup, window options, fonts, Dock icon
│   ├── app.rs                   State, routes, playback control, search, library
│   ├── ui.rs                    Every screen, title bar, widgets and key handling
│   ├── audio.rs                 Audio thread, decoder, retries, WAV recording
│   ├── data.rs                  Radio Browser client, curated list, stream check
│   ├── cdn.rs                   Curated cover-art lookup
│   ├── art.rs                   Artwork fetch, decode and cache worker
│   ├── model.rs                 Station, Genre and Country types
│   ├── storage.rs               JSON files and platform folders
│   └── theme.rs                 Palettes, accents, fonts, generated covers
├── assets/
│   ├── branding/                App icons (PNG, ICO)
│   ├── data/                    Curated stations and cover-art map
│   └── fonts/                   Inter and JetBrains Mono
├── packaging/
│   ├── macos/                   App bundle and install scripts
│   ├── windows/                 Cross-build script for the Windows zip
│   └── linux/                   Debian package, tarball, desktop entry, icons, Dockerfile
├── docs/                        Design plan, screenshots and UI mockups
├── dist/                        Current 1.0.0 packages
└── LICENSE                      Apache License 2.0
```

## Docs

- [`docs/screenshots/`](docs/screenshots) — real app screenshots in dark and light themes
- [`docs/mockups/mockups.html`](docs/mockups/mockups.html) — clickable design prototype
  with mockups for every screen
- [`docs/DESKTOP_PLAN.md`](docs/DESKTOP_PLAN.md) — the historical plan from the start of
  the rewrite, kept for reference

## License

The source code in this repository is licensed under the
[Apache License 2.0](LICENSE). Station names, logos and streams belong to their
broadcasters. Curated cover art comes from
[bmarvin22/radiyo-artwork](https://github.com/bmarvin22/radiyo-artwork).
