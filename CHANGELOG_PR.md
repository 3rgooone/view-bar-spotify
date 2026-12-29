# Pull Request Summary — 3D Backdrop v2, Best-First Media, Music Tunnel & Lyrics Engine

Branch: `feat/backdrop-v2` (based on `62b29d3` / v2.0.1)  
Made by: **3rgooone** (GitHub) · Discord: **`3rgoune`** *(preferred contact)* · `3rgoune@proton.me`  
Status: **100% standalone** — no Spicetify, Spotify login, Sucrose, Lively, or WebView required.

---

## Overview

1. **Best-First parallel media selection** across music videos, motion album artwork, static covers, and lyrics.
2. **HD HLS & Apple video quality fixes** (`360×360` → `1080×1080` verified on Apple editorial video).
3. **Full TTML + enhanced LRC lyrics engine** with word/syllable sync, multi-voice support, RTL shaping, loading skeleton, hover-card mini lyrics, and click-to-seek (with or without an active clip).
4. **Native 3D Music Tunnel** (Rust + Direct3D 11, 5 smooth perspective layers, sub-pixel beat-reactive center cover, 60 fps on AC / 30 fps on battery, zero external dependencies).
5. **Live wallpaper compatibility** for **Sucrose Wallpaper**, **Lively Wallpaper**, and **Wallpaper Engine** (inside `rs-wpe-wall` and as top-level `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` overlays).
6. **Smart universal taskbar placement** (`resolve_bar_pos()`): stays cleanly above/below floating narrow docks (even after dragging horizontally) and inside full-width taskbars.
7. **3D themed clock** (bold multi-layer extrusion + cover-matched glow, automatically hidden during lyrics mode and visible in 3D mode with or without a video clip).
8. **Persistent disk cache** (`src/cache.rs`, hashed FNV-1a keys, 7-day TTL, atomic writes) + **Clear cache** button in `Customize…`.
9. **Right-click quick toggles** (`Lyrics`, `Motion artwork`, `Music tunnel`, `Reset 3D position`) shared by taskbar widget and 3D card.
10. **Clean Glass style** (removed the rainbow ring around the cover) and **desktop icon safety** (hide during clips, double-click restore, panic-hook restore, startup recovery flag).
11. **GitHub Actions CI** (`.github/workflows/ci.yml`) running `cargo check --locked --all-targets`, `cargo test --locked`, and `cargo build --release --locked` on `windows-latest`.

---

## Files Added / Modified

- `src/ttml.rs` *(new)*: full TTML XML parser (word/syllable timing, durations, inheritance, bounds clamping, XML namespaces, nested/overlapping `x-bg` backing vocals, `ttm:agent` opposite alignment, translation filtering).
- `src/cache.rs` *(new)*: persistent hashed disk cache (`cache/ttml`, `cache/clip`, 7-day TTL, atomic write, `clear()`).
- `.github/workflows/ci.yml` *(new)*: Windows CI workflow for check, unit tests, and release build.
- `src/clip.rs`: parallel local + US Apple video search ranked by `video_width()`, `best_hls()` / `pick_hls_variant()` (highest H.264 `avc1` ≤ 2160p), dynamic GPU texture reallocation in `Clip::step()`, expanded Apple motion artwork keys, disk cache integration, zero `spicylyrics.org` dependency.
- `src/backdrop.rs`: WinRust z-order fix, top-level live wallpaper overlay window support, `active_mouse()` capture fix, `hit_area()` click-to-seek without active clip, `Ctrl + double-click` position reset, `Shift + wheel` lyrics sync offset, desktop icon hide/restore + panic hook + `icons_hidden` startup recovery, `frame_ms()` (60 fps AC / 30 fps battery).
- `src/scene.rs`: Best-First parallel lyrics (`BetterLyrics TTML` + `LRCLIB` + `lyrics_ttml_1..3`), strict `+1000` word-sync priority tier, Bloom/sweep/pose/glow/letter-emphasis/interlude dots, multi-voice & RTL rendering, loading skeleton, native 3D Music Tunnel with opaque backing & smooth sub-pixel center cover, bold 3D cover-themed clock (hidden during lyrics), `Pic::palette()` 2-color harmony, restored 3D cover flip/tilt/float, live settings sync, `Cover::Wallpaper` transparency, `reset_place()`, shortened status toast.
- `src/cover.rs`: `Pic::palette()` extracting primary + distinct secondary cover color.
- `src/widget.rs`: universal `resolve_bar_pos()` floating/full-width/top/bottom placement + drag persistence, upgraded hover preview card (`340×174`, cover-tinted background/border, bigger `12.0` bold horizontally scrolling cached lyrics), 4 new right-click menu items (`Lyrics`, `Motion artwork`, `Music tunnel`, `Reset 3D position`).
- `src/bars.rs`: exposes `monitor: RECT` on `Bar`.
- `src/app.rs`: handles new right-click menu actions; removes rainbow ring in Glass style.
- `src/customize.rs`: adds `Lyrics`, `Motion artwork`, `Music tunnel` switches and `Clear cache` button.
- `src/media.rs`: reads `AlbumArtist` from Windows SMTC (`album_by()`).
- `src/gfx.rs`, `src/title.rs`, `src/main.rs`, `Cargo.toml`, `README.md`.

---

## Verification

- `cargo check --locked --all-targets` → **0 errors, 0 warnings**
- `cargo test --locked` → **66 passed, 0 failed** (8 ignored)
- GPU `live_wallpaper_transparency` → **PASS**
- GPU `motion_source_status_notice` → **PASS**
- GPU `hit_area_includes_visible_lyrics` → **PASS**
- Online + GPU `live_editorial_video` → **PASS** (`1080×1080`, 5 frames)
- `cargo build --release --locked` → **PASS**
- Live z-order over `Sucrose.Live.MpvPlayer` on WinRust → **PASS**

---

## Known External Limits / Future v2.1

- Some albums do not expose public `.m3u8` / `videoArtwork` on `music.apple.com` (e.g. *Graduation*); they fall back to static cover art with 3D motion and the native Music Tunnel.
- Older iTunes `musicVideo` previews (e.g. 2007 *Stronger*) are capped at `640×384` by Apple's API, while newer releases serve `1920w` (1080p).
- Word-synced lyrics depend on public no-key availability (`lyrics-api.boidu.dev` cached TTML / `lrclib.net`); private Spicetify endpoints are intentionally not used.
- Multi-monitor 3D backdrop selection is left for a dedicated follow-up PR so it can be properly tested on multi-monitor setups without risking primary-monitor regressions.
