<h1 align="center">View Bar Spotify</h1>

<p align="center">A now-playing widget that lives inside the <a href="https://github.com/HuhDept/WinRust">WinRust</a> taskbar.</p>

<p align="center"><img src="docs/demo.gif" alt="The widget opening in the taskbar, showing the preview card, changing track, seeking, changing volume and switching styles"></p>

> [!IMPORTANT]
> This is a mod for WinRust, not a standalone app. **[WinRust](https://github.com/HuhDept/WinRust) must be installed.**

## Features

- Appears when music starts and leaves after 30 seconds of silence (adjustable).
- Play, pause, skip, seek, shuffle and repeat.
- Volume control for the player only, not for the whole system.
- Matches your WinRust style, colors and font, or uses a Glass look.
- Takes its accent color from the album art.
- Works on up to four monitors and shrinks when the bar runs out of room.
- Spotify comes first; browsers and other media players show up when it is not playing.
- Optional 3D backdrop: a player on your desktop, behind the windows.

<p align="center"><img src="docs/preview.png" alt="Preview card with album art, track details and playback controls"></p>

| Match the bar | Glass | Compact |
|:---:|:---:|:---:|
| <img src="docs/style-bar.png" width="228" alt="Widget in the bar's own style"> | <img src="docs/style-glass.png" width="228" alt="Widget in the Glass style"> | <img src="docs/style-compact.png" width="228" alt="Widget in compact mode"> |

## Requirements

- [WinRust](https://github.com/HuhDept/WinRust) with **topbar** and **rust-search**. The 3D backdrop also needs **rust-explorer**, which provides the WinRust desktop.
- Windows 11 x64. Windows 10 (version 2004 or later) should work but is untested.

## Install

1. Install WinRust.
2. Download `View-Bar-Spotify.zip` from [Releases](https://github.com/jefimdev/view-bar-spotify/releases) and extract it. Nothing else is needed.
3. Open PowerShell in the extracted folder and run:

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

Do not run it as administrator. The program is not digitally signed, so Windows may show a warning.

WinRust starts the widget every time you sign in. To open or close it yourself, press `Win+R` or use any terminal:

| Command | Result |
|---|---|
| `viewbar` | Open the widget and, if enabled, the backdrop |
| `viewbar off` | Close everything |

To update, also from version 1, download the latest version and run the script again. Your settings are kept.

<details>
<summary>Build it yourself</summary>

Clone this repository and run the same `install.ps1`. Without the ready `app` folder it builds from `src`, which needs [Rust](https://rustup.rs) with the Visual Studio C++ build tools, and an internet connection for a few packages from crates.io. `cargo test` runs the tests, `pack.ps1` makes the release zip and `fx/compilar.sh` rebuilds the effects after a change in `fx/fundo.hlsl` (needs the Windows SDK).

</details>

## Usage

| Action | Result |
|---|---|
| Hover | Open the preview card |
| Scroll | Change the player volume |
| Click the progress line | Seek |
| Click the cover or title | Open the player |
| Drag | Move the widget along the bar |
| Right-click | Settings |

| Shortcut | Result |
|---|---|
| `Ctrl+Alt+S` | Show or hide the widget |
| `Ctrl+Alt+Up` / `Ctrl+Alt+Down` | Player volume |

To change shortcuts, add any of these lines to `%LOCALAPPDATA%\WinRust\spotify-widget\settings.ini` (create the file if it is not there) and restart the widget:

```ini
hotkey_toggle=Ctrl+Alt+S
hotkey_volume_up=Ctrl+Alt+Up
hotkey_volume_down=Ctrl+Alt+Down
# Optional (only registered when explicitly set):
hotkey_backdrop=Ctrl+Alt+B
hotkey_lyrics=Ctrl+Alt+L
hotkey_tunnel=Ctrl+Alt+T
hotkey_sync_up=Ctrl+Alt+OemPlus
hotkey_sync_down=Ctrl+Alt+OemMinus
```

Run `view-bar-spotify.exe --diag` to print (and save to `diag.txt` next to `settings.ini`) version, detected monitors and refresh rates, cache size/quota, and active feature flags.

## 3D backdrop

**Lyrics timing (test build).** Turn lyrics on and use **Shift + wheel** over the 3D player. Each notch up advances lyrics by 50 ms, down delays them by 50 ms. The adjustment is limited to ±5 seconds and resets on track change. Playback and video timing do not change.

<p align="center"><img src="docs/backdrop.jpg" alt="3D player on the desktop with the track title in glossy 3D letters, a ring of text around it, album art and controls"></p>

Right-click the widget and choose **3D backdrop**: calm, strong, still (no motion and no music video) or off (the default). **Background** and **Title effect** are in the same menu.

- Buttons, seeking and scroll for volume work right on the desktop. Drag an empty part of the panel to move it.
- The track title gets a neon, flame or glossy effect that glows with the volume of the music. Choose one, a new one every track, or none.
- **Customize…**, also opened by right-clicking the panel, sets sizes, positions, colors, opacity, picture fit, blur, ring text, spheres, clock and how dark the music video is. Changes show right away.
- **Music video** fills the background. When Spotify has a video for the track, the full video is mirrored live in time with the music first. If no Spotify video appears after 6 seconds, the mod falls back to Apple's muted looping preview (Windows region and `US` in parallel, picking the highest compatible resolution via `video_width()`). For HLS (`.m3u8`) streams, it selects the highest H.264 (`avc1`, up to 2160p) variant on the worker thread and dynamically reallocates the GPU texture if the native resolution changes. Keep the Spotify window open (not minimized). Desktop icons are automatically hidden while a clip plays and restored on double-click on empty space (or automatically after a panic or restart if left hidden).
- **Live wallpaper compatibility**: compatible with **Sucrose Wallpaper**, **Lively Wallpaper**, and **Wallpaper Engine**, both inside WinRust's `WorkerW` container (`rs-wpe-wall`) and as top-level `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` overlay windows. When **Original background** is selected and a live wallpaper is detected, the backdrop switches to transparent premultiplied alpha so the animated wallpaper remains visible behind the 3D title, clock, card, and lyrics.
- **Native 3D Music Tunnel** *(off by default)*: enable it from the right-click menu or **Customize…**. When playing with no video clip, a lightweight GPU-accelerated infinite tunnel of the album cover smoothly fades in and out (matching your monitor's refresh rate on AC power, 30 fps on battery, zero external apps required) with a beat-reactive center cover.
- **Multi-monitor & adaptive refresh rate**: choose **Primary** or **Monitor 1–4** in **Customize…** (`backdrop_monitor`). Frame pacing automatically adapts to the selected monitor's refresh rate (e.g. 60 / 120 / 144 Hz) on AC power, and drops to 30 fps on battery.
- **Theme presets**: switch between built-in looks (*Default*, *Minimal*, *Glass*, *Cinema*, *Cover Match*) or save/delete your own configuration in `presets.ini` right from **Customize…**.
- **Video source priority & widget position**: choose **Full video first** (default) or **Best quality / fast preview** (`video_source`), and set taskbar widget placement (`bar_placement`: **Auto**, **Always above bar**, **Always below bar**, or **Inside bar**).
- **Music Tunnel center cover & cache quota**: toggle the focal center cover (`tunnel_center`), set the disk cache limit (`cache_max_mb`: 50 MB – 1 GB), and run diagnostics straight from **Customize…** (`Run diagnostics`).
- **Hover card lyrics & other players**: choose **1 line** (scrolling) or **3 lines** (previous / active / next) for the taskbar hover card (`card_lyrics_lines`). Dedicated music apps (**Spotify**, **Apple Music**, **iTunes**, **Deezer**, **TIDAL**, **SoundCloud**, **Qobuz**, **Amazon Music**, **YouTube Music**) work with lyrics, motion artwork, Music Tunnel, and video previews automatically when those features are enabled. Turn on **Extras for browsers & other players** (`other_player_extras`, off by default) to enable them for browser-based players too (e.g. Spotify Web).
- **Languages**: English, Portuguese, and French (auto-selected from your Windows display language for new options).
- **Smart taskbar placement**: on floating/narrow WinRust docks, the taskbar pill automatically stays above the dock (or below a top bar) even after dragging horizontally, without overlapping icons. Full-width taskbars keep their normal inside-the-bar behavior.
- **Standalone controls**: drag the card to move it (works in both WinRust and live-wallpaper overlay modes), **Ctrl + double-click** the card to reset it to its default position, **Shift + wheel** over the card to adjust lyrics offset (±50 ms per step, ±5 s max), click any lyric line (or timed syllable on the active line) to seek — even when no music video clip is active. Right-click either the taskbar widget or the 3D card for quick toggles (**Lyrics**, **Motion artwork**, **Music tunnel**, **Reset 3D position**), and use **Customize…** for **Clear cache** and full styling.
- Pick what is behind it: scenery, your own picture, the album art in motion or your original background. Your Windows wallpaper setting is never changed.
- While it is on, the widget on the primary taskbar stays in compact mode and opens on hover.
- It shows on the primary monitor and stops drawing while windows cover the desktop.

## How it works

WinRust script mods can only show a line of text on the bar. This mod is a WinRust command mod ([`view-bar-spotify.txt`](view-bar-spotify.txt)) that starts a small program written in Rust, which draws the widget over the bar with Direct2D. The 3D backdrop is drawn by the graphics card with Direct3D 11.

Track details come from the Windows media controls, so no Spotify login is needed. To avoid covering your icons, the widget looks at the taskbar area of the screen while it is visible. The 3D backdrop is a second process inside the WinRust desktop, started only when you turn it on. For the glow it reads the player's volume meter; no sound is recorded.

The full video is shown by Windows itself, like an Alt+Tab thumbnail: nothing is recorded. To find it, the mod reads the layout of the Spotify window through Windows accessibility, and presses its miniplayer and **Switch to video** buttons the same way.

The mod goes online only for the features you enable:

| Feature | Default | Endpoints contacted | Data sent |
|---|---|---|---|
| Music video preview fallback | On (with moving backdrop & Show videos) | `itunes.apple.com`, `mzstatic.com` / `apple.com` | Track title, artist, Windows region + `US` |
| Lyrics | **Off** | `lyrics-api.boidu.dev/getLyrics`, `lrclib.net/api/*`, plus optional `lyrics_ttml_1..3` | Track title, artist, album, duration |
| Motion artwork | **Off** | `itunes.apple.com`, `music.apple.com`, `mzstatic.com` | Track title, artist, album |
| Online static cover fallback | **Off** (part of Motion artwork) | `itunes.apple.com`, `api.deezer.com` | Track title, artist, album |

Local files saved next to `settings.ini`:
- `settings.ini` — your preferences.
- `presets.ini` — created only if you click **Save current look as preset**.
- `errors.log` — error types only (no track names or folder paths).
- `diag.txt` — created only if you run `view-bar-spotify.exe --diag`.
- `cache/clip` and `cache/ttml` — FNV-1a hashed filenames with no track names, 7-day TTL, and an automatic disk quota (`cache_max_mb`, default **250 MB**). The current cache size is shown on the **Clear cache** button in **Customize…**.

Like any website, those online services see your IP address.

## Known limits

- The bar must be horizontal and visible: the widget does not appear on vertical or auto-hidden bars, or over full-screen programs. On some WinRust styles, such as Oxid, it shows only the cover.
- Tested on one computer: Windows 11, 1920×1080 at 100% scale, Spotify in Portuguese. Other scales, monitor layouts and languages are supported but were only simulated.
- The full music video depends on the layout of the Spotify window, so a Spotify update can break it. The preview still works.
- Some players, such as Apple Music and TIDAL, may not support volume by scrolling or opening from the widget.
- On keyboards where `AltGr+S` types a character, the first shortcut is `Ctrl+Alt+Home` instead.

If something goes wrong, open an issue with `%LOCALAPPDATA%\WinRust\spotify-widget\errors.log`.

## Uninstall

In the folder you installed from, run (this also deletes the widget's settings):

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1 -Uninstall
```

## Credits

- **[WinRust](https://github.com/HuhDept/WinRust)** by [HuhDept](https://github.com/HuhDept) and its contributors: the taskbar and mod system this project depends on, and the source of the color palettes used to match the bar.
- **View Bar Spotify** by [jefimdev](https://github.com/jefimdev).
- **3D Backdrop v2, Music Tunnel, TTML Lyrics & enhancements** — made by **3rgooone** (GitHub) · Discord: **`3rgoune`** *(preferred contact)* · `3rgoune@proton.me`.

This is an independent project, not affiliated with or endorsed by WinRust or Spotify. Spotify is a trademark of Spotify AB. The tracks and artwork in the images are fictional.


### Online TTML & Best-First Lyrics

When lyrics are enabled, the backdrop runs a **100% standalone, no-login parallel search** across:
- **Cached TTML feed** (`lyrics-api.boidu.dev/getLyrics`) — returns word/syllable-timed TTML (`itunes:timing="Word"`) when available.
- **LRCLIB** (`lrclib.net`) — standard search, primary-artist collaboration fallback, and exact cached lookup.
- Optional custom public TTML feeds configured via `lyrics_ttml_1`, `lyrics_ttml_2`, `lyrics_ttml_3` in `settings.ini`:
  `lyrics_ttml_1=https://example.org/timing?title={title}&artist={artist}&album={album}&seconds={duration}`

All replies are ranked in real time with a **strict best-first rule**: **word-synced (`+1000` tier + `400 × ratio`) always beats line-synced**, then duration match and album fit. A discrete toast badge (`Lyrics · word sync` or `Lyrics · line sync`) confirms the active mode.

**Click any synchronized line** (or a timed syllable on the active line) to seek directly to that moment — **works with or without an active background clip**. Double-click empty space outside the text and card while a clip is active to reveal desktop icons.

The lyric renderer supports:
- Bloom-style scrolling and focus scaling, progressive word/syllable sweep, subtle active-line glow (no opaque box), and distance-based blur (cleared on hover).
- Per-letter scale emphasis on sustained words and 3 animated dots during instrumental breaks (≥ 3 s with known end time).
- Simultaneous multi-voice lines (duets and 3+ voices), opposite singer alignment (`ttm:agent`), nested/overlapping collapsible backing vocals (`x-bg`), and RTL shaping (Arabic/Hebrew).
- Album-change invalidation and late-duration re-ranking.


## Motion artwork and tests

Click the cover on the 3D panel to turn album motion on or off (`art_motion` in `settings.ini`). The video **inside** the cover is an album animation (not a crop of the music video), fetched from Apple Music's public pages (`videoArtwork`, `tallVideoArtwork`, `motionDetailSquare`, `motionSquareVideo1x1`, `motionDetailTall`, `motionTallVideo3x4`) and played via `best_hls()` at the highest H.264 (`avc1`, ≤ 2160p) resolution. When no public animation is available, it falls back to static cover art (Apple Music → Deezer) while preserving the 3D tilt, float, and flip animations on track change.

**No external client plugin or Spotify login is required.** Works directly with standard Spotify via Windows media controls.

For reproducible Windows verification:

- `cargo test --locked` — offline unit suite (**66 passed, 0 failed**).
- `cargo test --locked live_wallpaper_transparency -- --ignored` — Direct3D premultiplied alpha check.
- `cargo test --locked motion_source_status_notice -- --ignored` — status toast check.
- `cargo test --locked hit_area_includes_visible_lyrics -- --ignored` — lyrics click area union check.
- `cargo test --locked render_lyric_frames -- --ignored` — Direct3D + synthetic TTML check.
- `cargo test --locked live_editorial_video -- --ignored --nocapture` — online 1080×1080 HLS check.
- `cargo build --release --locked` — optimized release binary check.
