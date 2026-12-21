# Radiyo Desktop — Rust + GPUI rewrite plan

Status: historical plan from the start of the desktop rewrite. The app is built; see the
[README](../README.md) for current features, install steps and build notes.
Source app: `radiyo` (Expo SDK 58 / React Native).
New app: `radiyo-desktop` (pure Rust, GPUI 0.3).

## 1. What the source app does

| Area | Current behaviour (mobile app) |
|---|---|
| Data | Radio Browser API. Server discovery from `all.api.radio-browser.info`, then failover. In-memory cache: 5 min search, 30 min browse, 7 days countries/tags. |
| Catalogue | Curated East/Central African list (256 streams, 28 countries) merged into countries and search. Custom stations by URL use `custom:` ids. |
| Screens | Discover, Browse (genres + countries), Genre list, Country list, Search, Station details, Add station, Recently played, Saved, Settings, Privacy, Terms, player sheet. |
| Playback | One audio session. Tap plays, tap again pauses. Buffering / reconnecting (5 tries, backoff) / failed states. Sleep timer with countdown. Play history (30). Saves click counts to Radio Browser. |
| Library | Saved stations (full snapshots, offline), history, playback prefs, appearance (system/light/dark + 7 accents), all in AsyncStorage. |
| Look | Snow paper `#F9FAF9`, white cards, charcoal text, one sage `#4E7832` accent. Radii 18 cards / 14 controls. Mono numerals. Thin tuning scale and a 3-bar live meter as the signature. |
| States | Empty (Saved), no results (Countries/search), buffering, reconnecting, failed. Skeletons on first load; refresh never clears the last rows. |

## 2. Desktop design: what changes and why

A mouse-and-keyboard window at 1440x900, minimum 1100x700. The mobile tab bar, mini
player and modal sheet are replaced by a three-part desktop shell:

1. **Sidebar (236 px)** — brand, five destinations (Discover, Browse, Saved,
   Recently played, Settings), a saved-station quick list, theme switch at the bottom.
2. **Content area** — one page per destination, with the window title in the page.
   Lists become tables with columns (station, plays, actions) instead of phone rows.
   A top bar holds the global search field and a live status pill.
3. **Player bar (82 px, full width)** — always visible while a station is loaded:
   artwork, name, live meter, prev/play/next, save, sleep timer, volume, details.
   This replaces the mobile mini player *and* the now-playing sheet.
4. **Now playing panel (352 px, right, toggled)** — full artwork, tuning scale,
   status, transport, sleep chips, stream facts. Opens from "Details" in the bar.
   No modal sheet, no grabber, no fake scrubber.

Desktop-only additions (all small, all from the same data):

- **Command palette (⌘K / Ctrl+K)** replaces the mobile search screen: type, arrow
  keys, Enter plays the highlighted station, Esc closes. Results scroll.
- **Keyboard map**: Space play/pause, ⌘/Ctrl+← → previous/next station, ⌘/Ctrl+S save,
  ⌘/Ctrl+K search, Esc closes the panel or palette, Backspace/⌘[ back.
- **Tables with hover** instead of rows that only react to touch. Row action buttons
  appear on hover, so a dense list stays quiet.
- **Two panes for Browse** — genres and countries side by side, not a segmented control.
- **Dialogs** for destructive actions (clear history, clear saved, reset) and for
  Add station, instead of a "tap again" label.
- **Responsive**: the sidebar collapses to icons below 1024 px; the now-playing panel
  becomes a full-height overlay below 900 px wide.
- **Window state** (size, position, split, volume) is saved. Saved data, history,
  prefs and appearance live in the platform config folder as JSON:
  macOS `~/Library/Application Support/dev.radiyo.app/`,
  Windows `%APPDATA%\radiyo\`, Linux `~/.config/radiyo/`.

## 3. Screens to build (mockups in `docs/mockups/`)

| # | Screen | Layout in the desktop app | Replaces |
|---|---|---|---|
| 1 | Discover | Feature card, genre chips, "Popular now" table, country + history rail | home tab |
| 2 | Browse | Genres card + Countries card with search, side by side | browse tab |
| 3 | Genre / Country list | Table: #, art, station, plays, save, play; sort + "Play all" | genre/country routes |
| 4 | Now playing | Right panel with large art, tuning scale, transport, sleep chips, facts | player sheet |
| 5 | Search | ⌘K command palette over the current page | search route |
| 6 | Saved | Table of saved stations + Add station card + library actions | saved tab |
| 7 | Settings | Two-column settings cards: playback, appearance, library, about | settings tab |
| 8 | Station details | Art + transport left, facts + tags centre, up next + actions right | station route |
| 9 | Add station | Modal dialog with URL, name, check result | add-station route |
| 10 | Countries | Searchable table, A–Z, no-results state in place | countries route |
| 11 | Recently played | Table with played-at column and clear action | history route |
| 12 | Legal | Single-column long-form document page | privacy/terms routes |

Shared states: loading skeletons, error with retry, empty, no results, buffering,
reconnecting (n of 5), failed. Toasts for "Saved", "Copied URL", "History cleared".

Mockup files: `docs/mockups/01-discover.png` … (rendered from
`docs/mockups/mockups.html`, which is also clickable as a prototype).

## 4. Rust architecture

Single binary crate, modules by responsibility. GPUI owns views; no other UI toolkit.

```
radiyo-desktop/
  Cargo.toml
  build.rs                # icon/resource metadata per OS (optional)
  assets/
    icons/*.svg           # Lucide-based icon set
    fonts/                # Inter (UI), JetBrains Mono (numbers)
    data/east-central-africa.json
  src/
    main.rs               # Application, window options, menu, keymap, restore state
    app.rs                # App entity: route, playback, search, panel flags
    theme.rs              # palettes, accents, radii, type scale (port of theme/colors.ts)
    state/
      prefs.rs            # playback prefs, appearance, window state
      favorites.rs        # saved stations
      history.rs          # recently played (30)
    data/
      radio_browser.rs    # reqwest client, server discovery, failover, TTL cache
      model.rs            # Station, Genre, Country; codec playability filter
      curated.rs          # include_str! of the curated African list
      artwork.rs          # CDN cover -> bundled cover -> favicon -> generated cover
    audio/
      engine.rs           # decode thread, sink, volume, retry with backoff
      stream.rs           # HTTP stream reader with a rolling buffer
    ui/
      shell.rs            # sidebar + content + player bar + panel
      discover.rs browse.rs genre.rs countries.rs saved.rs settings.rs
      station.rs history.rs legal.rs add_station.rs
      search_palette.rs
      widgets/            # station_row, table, art, live_meter, tuning_scale,
                          # chips, switch, segmented, dialog, toast, skeleton, empty
  docs/                   # this plan, mockups
```

Data flow: `App` is a GPUI entity. Background work runs on `smol`/`tokio` tasks and
sends results back with `cx.spawn` + `Entity::update`; the UI reads `App` state only.
Loading/error/empty states are one small enum per list, same as `use-radio.ts`.
Playback state arrives from the audio thread over a channel and drives the meter,
the status line and the player bar.

## 5. Dependencies (all Rust)

| Crate | Use |
|---|---|
| `gpui` 0.3 | windowing, layout, painting, text, input |
| `serde`, `serde_json` | station snapshots, prefs, API payloads |
| `reqwest` (rustls) | Radio Browser API + artwork download |
| `rodio` + `symphonia` | MP3 / OGG Vorbis / FLAC / WAV decoding, output |
| `stream-download` | HTTP radio stream as `Read`, with reconnect buffer |
| `directories` | per-OS config paths |
| `image` | decode artwork into GPUI `RenderImage` |
| `anyhow`, `thiserror` | errors |
| `chrono` | history timestamps, "2 min ago" |

No Node, no JS, no web view. Fonts and icons are bundled; the only native
requirement is the OS graphics stack (Metal / DirectX 11 / Vulkan or GL).

## 6. Audio plan and its one real limit

Internet radio is mostly MP3, with OGG/AAC for some stations. Pure-Rust decoding
covers MP3, OGG Vorbis, FLAC and WAV through Symphonia. **AAC (ADTS/.m4a) has no
pure-Rust decoder**, so v1 filters AAC streams out of lists (the mobile app already
filters codecs per platform) and shows the codec in details.
If you need AAC too, the plan is an optional `ffmpeg` decode backend behind a feature
flag; it is not pure Rust and needs ffmpeg installed, so it is not in the default build.

Playback features kept from mobile: one session, retry 5× with backoff, 30 s stable
playback resets the counter, reconnect on network return, sleep timer with countdown,
history recording, click counting. Not kept: lock-screen artwork and OS media keys
are replaced by desktop media-key support (macOS Now Playing, Windows SMTC, MPRIS on
Linux) — phase 5, best-effort, may ship as a follow-up.

## 7. Build and release

- `cargo run` on macOS, Windows (MSVC), Linux (Wayland or X11).
- CI: GitHub Actions matrix for the three OSes running `cargo fmt --check`,
  `cargo clippy -D warnings`, `cargo build --release`.
- Packaging (phase 6): `.app` + DMG (macOS, unsigned at first), `.exe` + MSI
  (Windows), AppImage + `.deb` (Linux). Signing/notarisation needs your Apple and
  Windows certificates, so it stays a separate step you approve.

## 8. Milestones

| Phase | Deliverable | Check |
|---|---|---|
| M0 | Crate, window, theme, shell, icons, fonts | window opens on all three OSes |
| M1 | Radio Browser client + cache + curated list + Discover with real data | real stations on screen |
| M2 | Browse, genre/country tables, countries search, command palette | navigation and search work |
| M3 | Audio engine, player bar, now-playing panel, sleep timer, retries | a real stream plays and pauses |
| M4 | Saved, history, settings, add-station, dialogs, JSON persistence | state survives restart |
| M5 | Details, legal, keyboard map, empty/error/skeleton states, dark theme | feature parity with mobile |
| M6 | Packaging, CI, icons, app metadata | installers for the three OSes |

## 9. Risks

- GPUI is pre-1.0 (0.3.0, Dec 2026) and the API moves. We pin an exact version and
  commit `Cargo.lock`, and keep view code thin so an upgrade is contained.
- Audio: AAC excluded as described above. Some stations are plain HTTP; allowed.
- The artwork CDN is the mobile app's repo. We reuse the same maps and URLs, and
  still fall back to the bundled/generated cover when it is unreachable.
- First build compiles GPUI and wgpu: 5–15 minutes once, then incremental.

## 10. Approval checklist

1. Desktop shell: sidebar + content + full-width player bar + optional right panel?
2. Did you want a native menu bar and keyboard shortcuts (plan says yes)?
3. Fonts: bundle Inter + JetBrains Mono, or use the OS UI font?
4. AAC: accept the v1 limit, or add the optional ffmpeg backend?
5. Window size and minimums (1440x900 default, 1100x700 minimum)?
