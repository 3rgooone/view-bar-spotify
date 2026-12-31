//! Previa do clipe oficial, do catalogo aberto da Apple, sem login e sem som. Quem toca e o proprio Windows, na placa de video: nada de navegador.
use crate::{gpu::*, log, media::Snap};
use std::{collections::HashMap, sync::{Arc, atomic::{AtomicU8, Ordering::Relaxed}, mpsc::*}, time::{Duration, Instant}};
use windows::{Data::Json::JsonObject, Foundation::Uri, Web::Http::HttpClient, Win32::{Foundation::RECT, Globalization::*, Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM, Media::MediaFoundation::*, System::Com::*}, core::*};

// ---------- achar ----------

#[derive(Debug)]
pub(crate) enum MotionEvent { Url(String), SourceUnavailable }

type Found = (String, Option<String>);
pub struct Videos { known: HashMap<String, String>, busy: bool, current: String, again: Option<Instant>, link: (Sender<Found>, Receiver<Found>) }

impl Videos {
    pub fn new() -> Videos { Videos { known: HashMap::new(), busy: false, current: String::new(), again: None, link: channel() } }

    /// Endereco da previa, ou None: ainda nao se sabe ou nao tem.
    pub fn get(&mut self, m: &Snap) -> Option<String> {
        while let Ok((key, url)) = self.link.1.try_recv() {
            if key == self.current { self.busy = false; }
            match url { Some(u) => { self.known.insert(key, u); } None if key == self.current => self.again = Some(Instant::now() + Duration::from_secs(8)), None => {} } // sem internet, por exemplo
        }
        let key = format!("{}\t{}", m.title, m.artist);
        if self.current != key {
            self.current = key.clone();
            self.busy = false;
            self.again = None;
        }
        if let Some(u) = self.known.get(&key) { return (!u.is_empty()).then(|| u.clone()) }
        if let Some(cached) = crate::cache::get("clip", &key) {
            self.known.insert(key, cached.clone());
            return Some(cached);
        }
        if !self.busy && self.again.is_none_or(|a| a <= Instant::now()) && !m.title.is_empty() {
            let (tx, title, artist) = (self.link.0.clone(), m.title.clone(), m.artist.clone());
            self.busy = std::thread::Builder::new().spawn(move || {
                unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
                let found = apple(&title, &artist).ok();
                if let Some(url) = &found && !url.is_empty() {
                    crate::cache::set("clip", &key, url);
                }
                let _ = tx.send((key, found));
            }).is_ok();
        }
        None
    }
}

/// Estimated horizontal resolution encoded in an Apple video URL (e.g. `1920w`, `640x384`).
fn video_width(url: &str) -> i32 {
    url.split('.').filter_map(|p| p.split(['w', 'x']).next()?.parse::<i32>().ok()).find(|n| (100..10000).contains(n)).unwrap_or(0)
}

#[test]
fn video_quality_ranking() {
    assert!(video_width("https://x.apple.com/a.1920w.h264lc.U.p.m4v") > video_width("https://x.apple.com/b.1280x720.h264lc.U.p.m4v"));
    assert!(video_width("https://x.apple.com/b.1280x720.h264lc.U.p.m4v") > video_width("https://x.apple.com/c.640x384.h264lc.U.p.m4v"));
    assert_eq!(video_width("https://x.apple.com/unknown.m4v"), 0);
}

/// Endereco da previa do clipe na Apple, ou vazio. Consulta a regiao local e os EUA em paralelo
/// e escolhe sempre a maior resolucao compativel. So aceita o mesmo titulo e o mesmo artista.
pub fn apple(title: &str, artist: &str) -> Result<String> {
    let mut geo = [0u16; 8];
    unsafe { GetUserDefaultGeoName(&mut geo) };
    let country = if geo[0] >= 65 && geo[1] >= 65 && geo[2] == 0 { String::from_utf16_lossy(&geo[..2]) } else { "US".into() };
    let regions: Vec<&str> = if country == "US" { vec!["US"] } else { vec![country.as_str(), "US"] };
    let term = Uri::EscapeComponent(&HSTRING::from(format!("{} {artist}", short(title))))?.to_string_lossy();
    let results: Vec<Option<String>> = std::thread::scope(|s| {
        let handles: Vec<_> = regions.into_iter().map(|region| {
            let term = term.clone();
            s.spawn(move || -> Option<String> {
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                let client = HttpClient::new().ok()?;
                let ask = format!("https://itunes.apple.com/search?country={region}&media=musicVideo&entity=musicVideo&limit=50&term={term}");
                let text = client.GetStringAsync(&Uri::CreateUri(&HSTRING::from(ask)).ok()?).ok()?.join().ok()?;
                pick(&text.to_string_lossy(), title, artist).ok()
            })
        }).collect();
        handles.into_iter().map(|h| h.join().ok().flatten()).collect()
    });
    let mut any_ok = false;
    let mut best = String::new();
    for url in results.into_iter().flatten() {
        any_ok = true;
        if !url.is_empty() && (best.is_empty() || video_width(&url) > video_width(&best)) {
            best = url;
        }
    }
    if !any_ok { return Err(Error::from_hresult(HRESULT(0x80004005u32 as i32))) }
    Ok(best)
}

fn pick(json: &str, title: &str, artist: &str) -> Result<String> {
    let (name, who) = (plain(&short(title)), plain(artist));
    if name.is_empty() || who.is_empty() { return Ok(String::new()) }
    let all = JsonObject::Parse(&HSTRING::from(json))?.GetNamedArray(h!("results"))?;
    let mut best = String::new();
    // na segunda volta basta um dos artistas: o Spotify informa todos, a Apple as vezes so o principal
    let artists: Vec<_> = artist.split([',', ';']).map(plain).filter(|a| !a.is_empty()).collect();
    for turn in 0..2 {
        for i in 0..all.Size()? {
            let Ok(v) = all.GetObjectAt(i) else { continue };
            let get = |k: &HSTRING| v.GetNamedString(k).map(|s| s.to_string_lossy()).unwrap_or_default();
            let by = plain(&get(h!("artistName")));
            let same = if turn == 0 { format!(" {by} ").contains(&format!(" {who} ")) } else { artists.contains(&by) || artists.iter().any(|a| by.starts_with(&format!("{a} feat ")) || by.starts_with(&format!("{a} featuring "))) };
            if by.is_empty() || !same || plain(&short(&get(h!("trackName")))) != name { continue }
            let url = get(h!("previewUrl"));
            let host = url.strip_prefix("https://").and_then(|u| u.split('/').next()).unwrap_or("");
            if (host.ends_with(".apple.com") || host.ends_with(".mzstatic.com")) && (best.is_empty() || video_width(&url) > video_width(&best)) { best = url }
        }
        if !best.is_empty() { break }
    }
    Ok(best)
}

/// Titulo sem o que nao muda a gravacao: participacoes, "clipe oficial", ano da remasterizacao. Remix e ao vivo ficam: sao outra gravacao.
fn short(s: &str) -> String {
    const OUT: [&str; 13] = ["feat", "ft", "with", "com", "official", "oficial", "clipe oficial", "vídeo", "video", "music video", "4k", "hd", "explicit"];
    const KEEP: [&str; 7] = ["remix", "mix", "live", "ao vivo", "acoustic", "acústico", "acústica"];
    let word = |t: &str, w: &str| t.match_indices(w).any(|(i, _)| !t[..i].ends_with(char::is_alphanumeric) && !t[i + w.len()..].starts_with(char::is_alphanumeric));
    let year = |t: &str| t.split_once(' ').filter(|p| p.0.len() == 4 && p.0.parse::<u32>().is_ok()).map_or(t.to_string(), |p| p.1.to_string()).starts_with("remaster");
    let (mut o, mut rest) = (String::new(), s);
    while let Some(i) = rest.find(['(', '[']) {
        let Some(n) = rest[i..].find([')', ']']) else { break };
        let inside = rest[i + 1..i + n].to_lowercase();
        // "part. Fulano" sai; "Part 2" e "Part II" ficam
        let part = inside.strip_prefix("part").is_some_and(|p| !p.starts_with(char::is_alphanumeric) && !p.trim_start_matches('.').split_whitespace().next().is_some_and(|w| w.chars().all(|c| c.is_ascii_digit() || "ivx".contains(c))));
        let cut = !KEEP.iter().any(|w| word(&inside, w)) && (part || year(&inside) || OUT.iter().any(|w| inside.starts_with(w) && !inside[w.len()..].starts_with(char::is_alphanumeric)));
        o += if cut { rest[..i].trim_end() } else { &rest[..i + n + 1] };
        rest = &rest[i + n + 1..];
    }
    o += rest;
    if let Some(i) = o.find(" - ") && year(&o[i + 3..].trim().to_lowercase()) { o.truncate(i) }
    o.trim().into()
}

/// So letras e numeros, minusculos e sem acento.
fn plain(s: &str) -> String {
    let u: Vec<u16> = s.to_lowercase().encode_utf16().collect();
    let mut b = vec![0u16; u.len() * 4 + 16];
    let n = unsafe { NormalizeString(NormalizationD, &u, Some(&mut b)) };
    let s = if n > 0 { String::from_utf16_lossy(&b[..n as usize]) } else { s.to_lowercase() };
    let s: String = s.chars().filter(|c| !matches!(*c as u32, 0x300..=0x36F | 0x64B..=0x65F | 0x3099 | 0x309A)).map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------- tocar ----------

const PLAYING: u8 = 1;
const FAILED: u8 = 2;

#[implement(IMFMediaEngineNotify)]
struct Notify(Arc<AtomicU8>);
impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, _: usize, _: u32) -> Result<()> {
        if event == MF_MEDIA_ENGINE_EVENT_PLAYING.0 as u32 { self.0.fetch_or(PLAYING, Relaxed); }
        if event == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 { self.0.fetch_or(FAILED, Relaxed); }
        Ok(())
    }
}

struct Player { engine: IMFMediaEngine, state: Arc<AtomicU8>, _manager: IMFDXGIDeviceManager, image: Option<Target>, last: i64, run: bool }
impl Drop for Player { fn drop(&mut self) { unsafe { let _ = self.engine.Shutdown(); } } }

/// A previa atual e quanto ela ja apareceu.
#[derive(Default)]
pub struct Clip { url: Option<String>, player: Option<Player>, light: f64, started: bool }

impl Clip {
    pub fn loading_or_playing(&self) -> bool { self.player.is_some() }

    pub fn show(&mut self, gpu: &Gpu, url: Option<String>) {
        if url == self.url { return }
        (self.player, self.light) = (None, 0.0);
        self.url = url;
        if let Some(u) = &self.url {
            match open(gpu, u, &mut self.started) { Ok(p) => self.player = Some(p), Err(e) => log(&format!("clip {:?}", e.code())) }
        }
    }

    /// Um quadro: traz a imagem nova do video, se houver. true quando mudou algo.
    pub fn step(&mut self, gpu: &Gpu, dt: f64, run: bool) -> bool {
        let Some(p) = &mut self.player else { return false };
        let state = p.state.load(Relaxed);
        if state & FAILED != 0 { self.player = None; self.light = 0.0; return true }
        unsafe {
            if run != p.run { p.run = run; let _ = if run { p.engine.Play() } else { p.engine.Pause() }; }
            if state & PLAYING == 0 { return false }
            let (mut w, mut h) = (0, 0);
            if p.engine.GetNativeVideoSize(Some(&mut w), Some(&mut h)).is_err() || w == 0 || h == 0 { return false }
            if p.image.as_ref().is_none_or(|t| t.tex.w != w || t.tex.h != h) {
                p.image = gpu.target(w, h, false).ok();
                p.last = -1;
            }
            let Some(image) = &p.image else { return false };
            let mut new = false;
            if let Ok(at) = p.engine.OnVideoStreamTick() && at != p.last && let Some(s) = Gpu::surface(image) {
                new = p.engine.TransferVideoFrame(&s, None, &RECT { left: 0, top: 0, right: image.tex.w as i32, bottom: image.tex.h as i32 }, None).is_ok();
                if new { p.last = at }
            }
            if self.light < 1.0 && p.last >= 0 { self.light = (self.light + dt / 0.8).min(1.0); new = true }
            new
        }
    }

    pub fn image(&self) -> Option<(&Tex, f64)> { self.player.as_ref().filter(|_| self.light > 0.0).and_then(|p| p.image.as_ref()).map(|t| (&t.tex, self.light)) }
}

fn open(gpu: &Gpu, url: &str, started: &mut bool) -> Result<Player> {
    unsafe {
        if !*started { MFStartup(MF_VERSION, 0)?; *started = true }
        let (mut token, mut manager) = (0, None);
        MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
        let manager = manager.ok_or_else(Error::empty)?;
        manager.ResetDevice(&gpu.dev, token)?;
        let mut a = None;
        MFCreateAttributes(&mut a, 3)?;
        let a = a.ok_or_else(Error::empty)?;
        let state = Arc::new(AtomicU8::new(0));
        let notify: IMFMediaEngineNotify = Notify(state.clone()).into();
        a.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
        a.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &manager)?;
        a.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
        let factory: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
        let engine = factory.CreateInstance(0, &a)?;
        engine.SetMuted(true)?; // o som e o do Spotify que ja esta tocando
        engine.SetLoop(true)?;
        engine.SetSource(&BSTR::from(url))?;
        engine.Play()?;
        Ok(Player { engine, state, _manager: manager, image: None, last: -1, run: true })
    }
}

/// For Apple HLS master playlists, select the highest-resolution H.264 variant
/// (<= 2160p) so Media Foundation starts sharp immediately instead of locking
/// onto the lowest adaptive tier. Falls back to the master URL on any error.
fn best_hls(master_url: &str) -> Option<String> {
    let path = master_url.split('?').next().unwrap_or(master_url);
    if !path.ends_with(".m3u8") { return None }
    let body = HttpClient::new().ok()?.GetStringAsync(&Uri::CreateUri(&HSTRING::from(master_url)).ok()?).ok()?.join().ok()?.to_string_lossy();
    pick_hls_variant(&body, master_url)
}

fn pick_hls_variant(playlist: &str, base_url: &str) -> Option<String> {
    let base_prefix = base_url.rsplit_once('/').map(|(p, _)| format!("{p}/"))?;
    let mut best: Option<(bool, u64, u64, String)> = None;
    let mut pending: Option<(bool, u64, u64)> = None;
    for raw in playlist.lines() {
        let line = raw.trim();
        if let Some(info) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            let mut w = 0u64;
            let mut h = 0u64;
            let mut bw = 0u64;
            let is_avc = info.contains("avc1");
            for part in info.split(',') {
                if let Some(res) = part.strip_prefix("RESOLUTION=") {
                    if let Some((ws, hs)) = res.split_once('x') {
                        w = ws.parse().unwrap_or(0);
                        h = hs.parse().unwrap_or(0);
                    }
                } else if let Some(b) = part.strip_prefix("BANDWIDTH=") {
                    bw = b.parse().unwrap_or(0);
                }
            }
            let pixels = if h <= 2160 { w.saturating_mul(h) } else { 0 };
            pending = (pixels > 0).then_some((is_avc, pixels, bw));
        } else if !line.is_empty() && !line.starts_with('#') {
            if let Some((is_avc, pixels, bw)) = pending.take() {
                let candidate = if line.starts_with("https://") {
                    line.to_string()
                } else if line.starts_with('/') {
                    continue;
                } else {
                    format!("{base_prefix}{line}")
                };
                let host = candidate.strip_prefix("https://").and_then(|s| s.split('/').next()).unwrap_or("");
                if !(host.ends_with(".mzstatic.com") || host.ends_with(".itunes.apple.com") || host.ends_with(".apple.com")) {
                    continue;
                }
                let rank = (is_avc, pixels, bw);
                if best.as_ref().is_none_or(|b| rank > (b.0, b.1, b.2)) {
                    best = Some((is_avc, pixels, bw, candidate));
                }
            }
        }
    }
    best.map(|b| b.3)
}

#[test]
fn hls_picks_highest_avc_variant() {
    let master = "\
#EXTM3U
#EXT-X-STREAM-INF:BANDWIDTH=263923,CODECS=\"avc1.64001f\",RESOLUTION=310x414
low.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=11287731,CODECS=\"avc1.640028\",RESOLUTION=1080x1440
hd.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=26796986,CODECS=\"hvc1.2.20000000\",RESOLUTION=2048x2732
hevc.m3u8
";
    assert_eq!(
        pick_hls_variant(master, "https://mvod.itunes.apple.com/dir/master.m3u8").as_deref(),
        Some("https://mvod.itunes.apple.com/dir/hd.m3u8")
    );
    assert!(pick_hls_variant("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=100,RESOLUTION=640x480\nhttps://evil.invalid/v.m3u8\n", "https://mvod.itunes.apple.com/dir/master.m3u8").is_none());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn titles() {
        for (a, b) in [("Song (feat. X)", "Song"), ("Song (Official Video) [4K]", "Song"), ("Song - 2011 Remastered", "Song"), ("Song (Live)", "Song (Live)"), ("Song (Remix feat. X)", "Song (Remix feat. X)"), ("Song (Part 2)", "Song (Part 2)"), ("Song (part. Fulano)", "Song"), ("Song (Party)", "Song (Party)"), ("Song - Live", "Song - Live")] { assert_eq!(short(a), b, "{a}") }
        assert_eq!(plain("Águas de Março!"), "aguas de marco");
    }
    #[test]
    fn apple_cdn() {
        let j = r#"{"results":[{"trackName":"Sophie Marceau","artistName":"Test","previewUrl":"https://video.mzstatic.com/test.m4v"}]}"#;
        assert_eq!(pick(j, "Sophie Marceau", "Test").unwrap(), "https://video.mzstatic.com/test.m4v");
        assert_eq!(pick(j, "Sophie Marceau", "Other").unwrap(), "");
    }
    #[test]
    fn choice() {
        let j = r#"{"results":[{"trackName":"Song (Live)","artistName":"Ana","previewUrl":"https://a.apple.com/x.640x360.m4v"},{"trackName":"Song","artistName":"Ana","previewUrl":"https://a.apple.com/y.640x360.m4v"},{"trackName":"Song (Official Video)","artistName":"Ana","previewUrl":"https://a.apple.com/z.1280x720.m4v"},{"trackName":"Song","artistName":"Bia","previewUrl":"https://a.apple.com/w.m4v"},{"trackName":"Song","artistName":"Caio","previewUrl":"https://mal.com/w.m4v"}]}"#;
        assert_eq!(pick(j, "Song", "Ana").unwrap(), "https://a.apple.com/z.1280x720.m4v");
        assert_eq!(pick(j, "Song", "Bia, Léo").unwrap(), "https://a.apple.com/w.m4v");
        assert_eq!(pick(j, "Song", "Bia Junior").unwrap(), "");
        assert_eq!(pick(j, "Song", "Caio").unwrap(), "");
        assert_eq!(pick(j, "Other", "Ana").unwrap(), "");
    }
}

fn art_rank(title: &str, artist: &str, album: &str, song: &str, by: &str, record: &str) -> Option<u8> {
    let (pt, ps) = (plain(title), plain(song));
    let (st, ss) = (plain(&short(title)), plain(&short(song)));
    let exact_title = pt == ps;
    let same_title = exact_title || (!st.is_empty() && st == ss);
    if !same_title || plain(by).is_empty() { return None }
    let (pa, pb) = (plain(artist), plain(by));
    let (fa, fb) = (plain(crate::scene::primary_artist(artist)), plain(crate::scene::primary_artist(by)));
    let exact_artist = pa == pb;
    let same_artist = exact_artist || (!fa.is_empty() && fa == fb && ((pa == fa) != (pb == fb)));
    if !same_artist { return None }
    let exact_album = !album.is_empty() && plain(album) == plain(record);
    if !album.is_empty() && !exact_album && plain(&short(album)) != plain(&short(record)) { return None }
    Some(if exact_album { 3 } else if exact_title && exact_artist { 2 } else { 1 })
}

#[test]
fn artwork_match() {
    assert_eq!(art_rank("A","B","C","a","b","C"),Some(3));
    assert_eq!(art_rank("A","B","C","A","B","Other"),None);
    assert_eq!(art_rank("A","B","C","A (Live)","B","C"),None);
    assert!(art_rank("One Dance","Drake, Wizkid, Kyla","","One Dance (feat. Wizkid & Kyla)","Drake","Views").is_some());
    assert!(art_rank("One Dance","Drake, Wizkid, Kyla","","One Dance (Karaoke Version)","Karaoke","Views").is_none());
}

pub fn artwork(title: &str, artist: &str, album: &str, native: bool, motion: std::sync::mpsc::Sender<MotionEvent>) -> Result<crate::cover::Pic> {
    use windows::{Data::Json::JsonArray,Storage::Streams::DataReader};
    let client = HttpClient::new()?;
    let term = Uri::EscapeComponent(&HSTRING::from(format!("{title} {}", crate::scene::primary_artist(artist))))?.to_string_lossy();
    for apple in [true,false] {
        if !apple && native { break }
        let query = if apple { format!("https://itunes.apple.com/search?entity=song&limit=20&term={term}") }
            else { format!("https://api.deezer.com/search?limit=20&q={term}") };
        let Ok(body) = client.GetStringAsync(&Uri::CreateUri(&HSTRING::from(query))?)?.join() else { continue };
        let Ok(json) = JsonObject::Parse(&body) else { continue };
        let Ok(items): Result<JsonArray> = json.GetNamedArray(if apple { h!("results") } else { h!("data") }) else { continue };
        let mut choices = vec![];
        let mut album_candidates: Vec<(bool, u8, u64)> = vec![];
        for i in 0..items.Size()?.min(20) {
            let Ok(item) = items.GetObjectAt(i) else { continue };
            let field = |obj: &JsonObject, key: &HSTRING| obj.GetNamedString(key).map(|v| v.to_string_lossy()).unwrap_or_default();
            let (song,by,record,url) = if apple {
                (field(&item,h!("trackName")),field(&item,h!("artistName")),field(&item,h!("collectionName")),field(&item,h!("artworkUrl100")).replace("100x100bb","600x600bb"))
            } else {
                let (Ok(a),Ok(b)) = (item.GetNamedObject(h!("artist")),item.GetNamedObject(h!("album"))) else { continue };
                (field(&item,h!("title")),field(&a,h!("name")),field(&b,h!("title")),field(&b,h!("cover_xl")))
            };
            let Some(rank) = art_rank(title,artist,album,&song,&by,&record) else { continue };
            if apple && let Ok(n) = item.GetNamedNumber(h!("collectionId")) {
                let id = n as u64;
                if id != 0 && !album_candidates.iter().any(|c| c.2 == id) {
                    let is_album = !record.to_lowercase().ends_with(" - single");
                    album_candidates.push((is_album, rank, id));
                }
            }
            let host = url.strip_prefix("https://").and_then(|u| u.split('/').next()).unwrap_or("");
            if host.ends_with(if apple { ".mzstatic.com" } else { ".dzcdn.net" }) { choices.push((rank,url)) }
        }
        if !album_candidates.is_empty() {
            // Prefer full album releases over singles when SMTC omits the album title (e.g. web browsers).
            album_candidates.sort_by_key(|c| std::cmp::Reverse((c.0, c.1)));
            let ids: Vec<u64> = album_candidates.into_iter().take(3).map(|c| c.2).collect();
            let tx = motion.clone();
            let _ = std::thread::Builder::new().spawn(move || {
                unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
                for id in ids {
                    if let Ok(url) = public_motion(id) && !url.is_empty() {
                        let _ = tx.send(MotionEvent::Url(url));
                        break;
                    }
                }
            });
        }
        choices.sort_by_key(|v| std::cmp::Reverse(v.0));
        choices.dedup();
        for (_,url) in choices.into_iter().take(2) {
            let Ok(buf) = client.GetBufferAsync(&Uri::CreateUri(&HSTRING::from(url))?)?.join() else { continue };
            if buf.Length()? > 8_000_000 { continue }
            let mut bytes = vec![0;buf.Length()? as usize];
            DataReader::FromBuffer(&buf)?.ReadBytes(&mut bytes)?;
            if let Ok(pic) = crate::cover::Pic::decode(&bytes,600) { return Ok(pic) }
        }
    }
    Err(Error::from_hresult(HRESULT(0x80004005u32 as i32)))
}

// Only explicit album video metadata from the public page. Never use a song preview.
// Query the album separately. Radio edits, localized titles and featured artists
// regularly prevent a song search from identifying the release even when album data is exact.
fn album_match(artist: &str, album: &str, by: &str, record: &str) -> bool {
    let (a,b) = (plain(artist),plain(by));
    let (first_a,first_b) = (plain(crate::scene::primary_artist(artist)),plain(crate::scene::primary_artist(by)));
    let same_artist = a == b || first_a == first_b && ((a == first_a) != (b == first_b));
    !a.is_empty() && !b.is_empty() && !plain(album).is_empty() &&
    same_artist && plain(album)==plain(record)
}

#[test]
fn album_not_track() {
    assert!(album_match("Artiste","Été","ARTISTE","Ete"));
    assert!(!album_match("Artiste","Record","Artiste","Record (Live)"));
    assert!(!album_match("Artiste","Record","Autre","Record"));
    assert!(album_match("Artiste, Invitée","Record","Artiste","Record"));
    assert!(!album_match("Artiste, Invitée","Record","Artiste, Autre","Record"));
    assert!(!album_match("Artiste, Invitée","Record","Artiste","Different"));
    assert!(!album_match("Artiste","","Artiste",""));
}

pub fn apple_album_motion(artist: &str,album: &str,tx: Sender<MotionEvent>) -> Result<()> {
    if album.trim().is_empty() || artist.trim().is_empty() { return Ok(()) }
    let client = HttpClient::new()?;
    let term = Uri::EscapeComponent(&HSTRING::from(format!("{album} {}",crate::scene::primary_artist(artist))))?.to_string_lossy();
    let page = format!("https://itunes.apple.com/search?entity=album&limit=20&term={term}");
    let body = client.GetStringAsync(&Uri::CreateUri(&HSTRING::from(page))?)?.join()?;
    let matches = JsonObject::Parse(&body)?.GetNamedArray(h!("results"))?;
    let mut ids = Vec::new();
    let mut unavailable = false;
    for index in 0..matches.Size()?.min(20) {
        let Ok(item) = matches.GetObjectAt(index) else { continue };
        let get = |key:&HSTRING| item.GetNamedString(key).map(|s|s.to_string_lossy()).unwrap_or_default();
        if !album_match(artist,album,&get(h!("artistName")),&get(h!("collectionName"))) { continue }
        let Ok(n) = item.GetNamedNumber(h!("collectionId")) else { continue };
        let id = n as u64;
        if id==0 || ids.contains(&id) { continue }
        ids.push(id);
        match public_motion(id) {
            Ok(url) if !url.is_empty() => if tx.send(MotionEvent::Url(url)).is_err() { break },
            Err(_) => unavailable = true,
            _ => {}
        }
        if ids.len()>=2 { break }
    }
    if unavailable { Err(Error::from_hresult(HRESULT(0x80004005u32 as i32))) } else { Ok(()) }
}

#[cfg(test)]
#[test]
#[ignore = "network: verify public motion metadata by album rather than song"]
fn apple_album_live_lookup() -> Result<()> {
    unsafe { let _ = CoInitializeEx(None,COINIT_MULTITHREADED); }
    let (tx,rx) = channel();
    apple_album_motion("Taylor Swift","1989 (Taylor's Version)",tx)?;
    let MotionEvent::Url(url) = rx.try_recv().expect("expected an editorial asset for test album") else { panic!("source unavailable") };
    assert!(url.starts_with("https://") && (url.contains(".m3u8") || url.contains(".mp4")));
    Ok(())
}

fn public_motion(id: u64) -> Result<String> {
    let page = format!("https://music.apple.com/us/album/{id}");
    let html = HttpClient::new()?.GetStringAsync(&Uri::CreateUri(&HSTRING::from(page))?)?.join()?.to_string_lossy();
    let url = motion_url(&html).unwrap_or_default();
    if url.is_empty() { return Ok(url) }
    // Resolve best HLS variant here on the worker thread, never on the backdrop UI thread.
    Ok(best_hls(&url).unwrap_or(url))
}

fn motion_url(html: &str) -> Option<String> {
    for key in [
        r#""videoArtwork""#,
        r#""tallVideoArtwork""#,
        r#""motionDetailSquare""#,
        r#""motionSquareVideo1x1""#,
        r#""motionDetailTall""#,
        r#""motionTallVideo3x4""#,
    ] {
        for (offset,rest) in html.match_indices(key).take(16) {
            let at = offset+rest.len();
            let Some(block) = html[at..].trim_start().strip_prefix(':') else { continue };
            if let Some(url) = motion_block(block.trim_start()) { return Some(url) }
        }
    }
    None
}

fn motion_block(block: &str) -> Option<String> {
    if !block.starts_with('{') { return None }
    let mut depth = 0;
    let mut quoted = false;
    let mut escaped = false;
    for (i,c) in block.char_indices() {
        if escaped { escaped=false; continue }
        if quoted && c == '\\' { escaped=true; continue }
        if c == '"' { quoted = !quoted; continue }
        if quoted { continue }
        if c == '{' { depth+=1 }
        if c == '}' {
            depth-=1;
            if depth==0 {
                let body = block[..i].replace(r"\/","/").replace(r"\u0026","&").replace("&amp;","&");
                return body.split('"').find(|url| {
                    let Some((host,_)) = url.strip_prefix("https://").and_then(|s| s.split_once('/')) else { return false };
                    let path = url.split('?').next().unwrap_or("");
                    (host.ends_with(".mzstatic.com") || host.ends_with(".itunes.apple.com")) &&
                    (path.ends_with(".m3u8") || path.ends_with(".mp4"))
                }).map(str::to_owned)
            }
        }
    }
    None
}

#[test]
fn apple_motion_variants() {
    assert_eq!(motion_url(r#"{"videoArtwork": null,"tallVideoArtwork" : {"url":"https://v.mzstatic.com/t.mp4"}}"#).as_deref(),Some("https://v.mzstatic.com/t.mp4"));
    assert_eq!(motion_url(r#"{"tallVideoArtwork":{"url":"https://v.mzstatic.com/t.mp4"},"videoArtwork":{"url":"https://v.mzstatic.com/s.mp4?a=b\u0026c=d"}}"#).as_deref(),Some("https://v.mzstatic.com/s.mp4?a=b&c=d"));
    assert_eq!(motion_url(r#"{"videoArtwork":null,"preview":"https://v.mzstatic.com/other.mp4"}"#),None);
}

#[test]
fn motion_is_not_preview() {
    assert!(motion_url(r#"{"videoArtwork":null,"preview":"https://x.mzstatic.com/a.mp4"}"#).is_none());
    assert!(motion_url(r#"{"videoArtwork":{"url":"https://x.mzstatic.com/a.m3u8"}}"#).is_some());
    assert!(motion_url(r#"{"motionDetailSquare":{"video":"https://x.mzstatic.com/sq.m3u8"}}"#).as_deref() == Some("https://x.mzstatic.com/sq.m3u8"));
    assert!(motion_url(r#"{"videoArtwork":{"url":"https://x.invalid/a.mp4"}}"#).is_none());
}

#[cfg(test)]
#[test]
#[ignore = "online: public album motion artwork, requires Direct3D and Media Foundation"]
fn live_editorial_video() -> Result<()> {
    unsafe { let _ = CoInitializeEx(None,COINIT_MULTITHREADED); }
    let id = std::env::var("VIEWBAR_MOTION_TEST_ID").unwrap_or_else(|_| "1708308989".into()).parse::<u64>().unwrap();
    let url = public_motion(id)?;
    assert!(!url.is_empty(),"album {id}: no editorial video in page");
    let gpu = Gpu::new(640,360)?;
    let mut clip = Clip::default();
    clip.show(&gpu,Some(url));
    let before = Instant::now();
    let mut times = Vec::new();
    while before.elapsed() < Duration::from_secs(12) {
        clip.step(&gpu,0.03,true);
        let Some(p) = &clip.player else { break };
        if p.last>=0 && times.last()!=Some(&p.last) { times.push(p.last); }
        if times.len() >= 5 { break }
        std::thread::sleep(Duration::from_millis(30));
    }
    let shape = clip.image().map(|(t,_)| (t.w,t.h));
    println!("album={id} native={shape:?} frame_ticks={} elapsed_ms={}",times.len(),before.elapsed().as_millis());
    assert!(times.len()>=5 && shape.is_some());
    clip.show(&gpu,None);
    assert!(clip.image().is_none());
    Ok(())
}
