//! Modern tabbed Settings window drawn in Direct2D inside the main widget process.
//! Every change writes to `settings.ini` and applies live to the 3D backdrop.
use crate::{app, design::*, gfx::*, settings, t, tf, theme::Rgb, widget::{SCENERIES, TITLES}};
use std::cell::RefCell;
use windows::{Win32::{Foundation::*, Graphics::{Direct2D::ID2D1PathGeometry, Dwm::*, Gdi::*}, System::{Com::*, DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, Ole::CF_UNICODETEXT, Registry::*}, UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, Shell::{Common::COMDLG_FILTERSPEC, *}, WindowsAndMessaging::*}}, core::*};

const COLORS: [&str; 8] = ["8B5CF6", "3B82F6", "06B6D4", "22C55E", "EAB308", "F97316", "EF4444", "EC4899"];
const CLASS: PCWSTR = w!("ViewBarSpotifyCustomize");
const EDGE: f64 = 20.0;
const LEFT: f64 = 196.0;
const HEADER_H: f64 = 96.0;
const TAB_Y: f64 = 52.0;
const TAB_H: f64 = 32.0;
const TAB_COUNT: usize = 4;

type List = Vec<(&'static str, &'static str)>;
enum Kind {
    Head, Note,
    Choice(&'static str, List),
    Num(&'static str, i32, i32, i32),
    Switch(&'static str),
    SwitchOff(&'static str),
    Write(&'static str, usize),
    Push(Run),
    Auto, Dots,
}
#[derive(Clone, Copy)]
enum Run { Places, Pick, Restore, ClearCache, SavePreset, DeletePreset, Diag }
struct Item { tab: usize, kind: Kind, name: &'static str, y: f64, h: f64 }

struct Win {
    hwnd: HWND, g: Gfx, font: String, dark: bool, accent: Rgb, scale: f64, w: f64, h: f64,
    tab: usize, scroll: f64, total: f64, arrow: ID2D1PathGeometry,
    items: Vec<Item>, focus: Option<usize>, keys: bool, drop: Option<(usize, usize)>, drag: Option<usize>,
    bar: Option<f64>, over: (f64, f64), wait: Vec<(&'static str, Option<String>)>,
}
thread_local!(static WIN: RefCell<Option<Win>> = const { RefCell::new(None) });

fn hwnd() -> Option<HWND> { WIN.with(|w| w.try_borrow().ok().and_then(|w| w.as_ref().map(|w| w.hwnd))) }

fn tab_label(idx: usize) -> &'static str {
    match idx {
        0 => tf("General", "Geral", "Général"),
        1 => tf("Lyrics & Tunnel", "Letras e Túnel", "Paroles & Tunnel"),
        2 => tf("Scene", "Cena", "Scène"),
        _ => tf("Video & Cache", "Vídeo e Cache", "Vidéo & Cache"),
    }
}

/// "Imagem" sem arquivo escolhido, ou escolhida de novo, abre a escolha.
pub fn set_scenery(v: Scenery) {
    let file = settings::text("fundo_imagem").unwrap_or_default();
    if v == Scenery::Image && (Scenery::load() == v || !std::path::Path::new(&file).is_file()) { app::pick() } else { v.save() }
    if let Some(h) = hwnd() { unsafe { let _ = InvalidateRect(Some(h), None, false); } }
}

pub fn pick_image() {
    let file = unsafe {
        (|| -> Result<String> {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetTitle(&HSTRING::from(t("Choose a picture", "Escolha uma imagem")))?;
            let name = HSTRING::from(t("Pictures", "Imagens"));
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: w!("*.jpg;*.jpeg;*.png;*.bmp;*.webp;*.gif;*.tif;*.tiff") }])?;
            d.Show(hwnd())?;
            let p = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            Ok(s)
        })()
    };
    if let Ok(f) = file && !f.is_empty() { settings::set_many(&[("fundo_imagem", Some(&f)), ("fundo_tipo", Some("imagem"))]) }
    if let Some(h) = hwnd() { unsafe { let _ = InvalidateRect(Some(h), None, false); } }
}

fn dword(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)).is_ok().then_some(v) }
}

pub fn open() {
    unsafe {
        if let Some(h) = hwnd() {
            if IsIconic(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); }
            let _ = SetForegroundWindow(h);
            return;
        }
        let Ok(inst) = GetModuleHandleW(None) else { return };
        RegisterClassW(&WNDCLASSW { style: CS_DROPSHADOW, lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
        let mut room = RECT::default();
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut room as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        let title = HSTRING::from(t("View Bar Spotify · Settings", "View Bar Spotify · Personalizar"));
        let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, &title, WS_POPUP | WS_CLIPCHILDREN, room.left, room.top, 100, 100, None, None, Some(inst.into()), None) else { return };
        let (Ok(g), scale) = (Gfx::new(), GetDpiForWindow(h) as f64 / 96.0) else { let _ = DestroyWindow(h); return };
        let dark = dword(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme")) == Some(0);
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &(dark as i32) as *const _ as _, 4);
        let round_pref = 2i32; // DWMWCP_ROUND
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &round_pref as *const _ as _, 4);
        let a = dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor")).unwrap_or(0xFFD47800);
        let accent = crate::cover::readable(Rgb(a as u8, (a >> 8) as u8, (a >> 16) as u8), if dark { Rgb(24, 24, 28) } else { WHITE });
        let Ok(arrow) = g.path("M0,0 L4,4 L8,0") else { let _ = DestroyWindow(h); return };
        let font = g.font(&["Segoe UI Variable Text".into(), "Segoe UI".into()]);
        WIN.set(Some(Win { hwnd: h, g, font, dark, accent, scale, w: 0.0, h: 0.0, tab: 0, scroll: 0.0, total: 0.0, arrow, items: items(), focus: None, keys: false, drop: None, drag: None, bar: None, over: (-1.0, -1.0), wait: vec![] }));
        let (w, high) = ((540.0 * scale) as i32, ((600.0 * scale) as i32).min(room.bottom - room.top - 48));
        let x = room.left + ((room.right - room.left) - w) / 2;
        let y = room.top + ((room.bottom - room.top) - high) / 2;
        let _ = SetWindowPos(h, None, x, y, w, high, SWP_NOZORDER);
        let _ = ShowWindow(h, SW_SHOW);
        let _ = SetForegroundWindow(h);
    }
}

fn items() -> Vec<Item> {
    use Kind::*;
    let i = |tab: usize, kind: Kind, en: &'static str, pt: &'static str| Item { tab, kind, name: t(en, pt), y: 0.0, h: 0.0 };
    let i3 = |tab: usize, kind: Kind, en: &'static str, pt: &'static str, fr: &'static str| Item { tab, kind, name: tf(en, pt, fr), y: 0.0, h: 0.0 };
    let l = |v: &[(&'static str, &'static str, &'static str)]| v.iter().map(|(e, p, k)| (t(e, p), *k)).collect::<List>();
    vec![
        // Tab 0: General
        i3(0, Head, "Backdrop & Display", "Fundo e Tela", "Fond & Écran"),
        i3(0, Choice("fundo", l(&[("Off", "Desligado", "desligado"), ("Calm", "Calmo", "calmo"), ("Strong", "Forte", "forte"), ("Still", "Parado", "parado")])), "3D backdrop", "Fundo 3D", "Fond 3D"),
        i3(0, Choice("backdrop_monitor", l(&[("Primary", "Principal", "primary"), ("Monitor 1", "Monitor 1", "1"), ("Monitor 2", "Monitor 2", "2"), ("Monitor 3", "Monitor 3", "3"), ("Monitor 4", "Monitor 4", "4")])), "Monitor", "Monitor", "Écran"),
        i3(0, Choice("bar_placement", l(&[("Auto", "Auto", "auto"), ("Always above bar", "Sempre acima", "above"), ("Always below bar", "Sempre abaixo", "below"), ("Inside bar", "Dentro da barra", "inside")])), "Widget position", "Posição do widget", "Position du widget"),
        i3(0, Head, "Presets", "Predefinições", "Thèmes"),
        i3(0, Choice("theme_preset", l(&[("Default", "Padrão", "default"), ("Minimal", "Minimal", "minimal"), ("Glass", "Glass", "glass"), ("Cinema", "Cinema", "cinema"), ("Cover Match", "Cor da capa", "cover_match"), ("Saved custom", "Personalizado", "custom")])), "Preset", "Predefinição", "Thème"),
        i3(0, Push(Run::SavePreset), "Save current look as preset", "Salvar visual atual", "Sauvegarder le thème actuel"),
        i3(0, Push(Run::DeletePreset), "Delete saved preset", "Apagar visual salvo", "Supprimer le thème sauvegardé"),
        i3(0, Head, "Accent Color", "Cor de destaque", "Couleur d'accent"),
        i3(0, Auto, "Color", "Cor", "Couleur"),
        i(0, Dots, "", ""),
        i(0, Write("fundo_cor", 7), "Color code", "Código da cor"),
        i(0, Push(Run::Places), "Reset positions", "Voltar tudo ao lugar padrão"),

        // Tab 1: Lyrics & Tunnel
        i3(1, Head, "Lyrics", "Letras", "Paroles"),
        i3(1, SwitchOff("lyrics"), "Synced lyrics", "Letras sincronizadas", "Paroles synchronisées"),
        i3(1, Choice("card_lyrics_lines", l(&[("1 line", "1 linha", "1"), ("3 lines", "3 linhas", "3")])), "Card lyrics", "Letras no cartão", "Paroles (carte)"),
        i3(1, Note, "Click any line or syllable to seek. Use Shift + wheel over the card to shift timing (±50 ms).", "Clique em qualquer linha para pular. Use Shift + roda no painel para ajustar o tempo (±50 ms).", "Cliquez une ligne pour avancer. Shift + molette sur la carte règle le décalage (±50 ms)."),
        i3(1, Head, "Motion & Music Tunnel", "Capa animada e Túnel", "Pochette & Tunnel"),
        i3(1, SwitchOff("art_motion"), "Motion artwork", "Capa animada", "Pochette animée"),
        i3(1, SwitchOff("music_tunnel"), "Music tunnel", "Túnel musical", "Tunnel musical"),
        i3(1, Switch("tunnel_center"), "Tunnel center cover", "Capa central no túnel", "Pochette au centre"),
        i3(1, Head, "Compatibility", "Compatibilidade", "Compatibilité"),
        i3(1, SwitchOff("other_player_extras"), "Extras for browsers & other players", "Extras em navegadores e outros", "Extras navigateurs & autres"),
        i3(1, Note, "Enable to use lyrics, motion artwork, tunnel and previews on Spotify Web, Deezer, SoundCloud, Apple Music, etc.", "Ative para usar letras, capa animada, túnel e prévias no Spotify Web, Deezer, SoundCloud, Apple Music, etc.", "Activez pour les paroles, pochettes animées, tunnel et clips sur Spotify Web, Deezer, SoundCloud, Apple Music, etc."),

        // Tab 2: Scene
        i(2, Head, "Background", "Papel de parede"),
        i(2, Choice("fundo_tipo", SCENERIES.iter().zip(["paisagem", "imagem", "capa", "original"]).map(|(s, k)| (t(s.0, s.1), k)).collect()), "Type", "Tipo"),
        i(2, Push(Run::Pick), "Choose picture…", "Escolher imagem…"),
        i(2, Choice("fundo_ajuste", l(&[("Fill the screen", "Preencher a tela", "preencher"), ("Show it whole", "Mostrar inteira", "ajustar"), ("Actual size", "Tamanho real", "real")])), "Picture size", "Tamanho da imagem"),
        i(2, Num("fundo_escurecer", 0, 0, 90), "Darken", "Escurecer"),
        i(2, Num("fundo_desfoque", 0, 0, 100), "Blur", "Desfocar"),
        i(2, Head, "Track title", "Nome da música"),
        i(2, Choice("fundo_efeito", TITLES.iter().zip(["desligado", "neon", "chama", "cromado", "rodizio"]).map(|(s, k)| (t(s.0, s.1), k)).collect()), "Effect", "Efeito"),
        i(2, Num("nome_tamanho", 100, 50, 130), "Size", "Tamanho"),
        i(2, Num("nome_x", 0, -50, 50), "Left / right", "Esquerda / direita"),
        i(2, Num("nome_y", 0, -50, 50), "Up / down", "Cima / baixo"),
        i(2, Num("ritmo", 100, 0, 150), "Glow with the music", "Brilho no ritmo"),
        i(2, Switch("esferas"), "Metal spheres", "Esferas de metal"),
        i(2, Switch("anel"), "Spinning ring", "Anel girando"),
        i(2, Num("anel_velocidade", 100, 0, 300), "Ring speed", "Velocidade do anel"),
        i(2, Write("anel_texto", 60), "Ring text", "Texto do anel"),
        i(2, Head, "Player panel & Clock", "Painel e Relógio"),
        i(2, Switch("painel"), "Show panel", "Mostrar painel"),
        i(2, Num("painel_tamanho", 100, 60, 170), "Panel size", "Tamanho do painel"),
        i(2, Num("painel_solidez", 100, 15, 100), "Panel opacity", "Opacidade"),
        i(2, Choice("relogio", l(&[("Bottom right", "Inferior direito", "inferiordireito"), ("Bottom left", "Inferior esquerdo", "inferioresquerdo"), ("Top right", "Superior direito", "superiordireito"), ("Top left", "Superior esquerdo", "superioresquerdo"), ("Hidden", "Oculto", "oculto")])), "Clock corner", "Canto do relógio"),
        i(2, Num("relogio_tamanho", 100, 50, 200), "Clock size", "Tamanho do relógio"),

        // Tab 3: Video & Cache
        i(3, Head, "Music video", "Clipe da música"),
        i(3, Switch("clipe"), "Show videos", "Mostrar clipes"),
        i3(3, Choice("video_source", l(&[("Full video first", "Clipe inteiro primeiro", "spotify"), ("Best quality / fast preview", "Melhor qualidade / prévia rápida", "best")])), "Video priority", "Prioridade de vídeo", "Priorité vidéo"),
        i(3, Num("clipe_escurecer", 72, 0, 90), "Darken", "Escurecer"),
        i(3, Num("clipe_cor", 20, 0, 100), "Album color", "Cor da capa"),
        i(3, Num("clipe_fumaca", 80, 0, 100), "Edge smoke", "Fumaça nas bordas"),
        i3(3, Note, "Full video mirrors Spotify when open and not minimized. Otherwise a 30s preview plays when available.", "O clipe inteiro espelha o Spotify quando aberto. Sem isso, toca uma prévia de 30s quando disponível.", "Le clip entier reflète Spotify quand ouvert. Sinon un aperçu de 30 s est lu si disponible."),
        i3(3, Head, "Cache & Maintenance", "Cache e Manutenção", "Cache & Maintenance"),
        i3(3, Choice("cache_max_mb", l(&[("50 MB", "50 MB", "50"), ("100 MB", "100 MB", "100"), ("250 MB", "250 MB", "250"), ("500 MB", "500 MB", "500"), ("1 GB", "1 GB", "1000")])), "Cache limit", "Limite do cache", "Limite du cache"),
        i(3, Push(Run::ClearCache), "Clear cache", "Limpar cache"),
        i3(3, Push(Run::Diag), "Run diagnostics", "Executar diagnóstico", "Lancer le diagnostic"),
        i(3, Push(Run::Restore), "Restore defaults", "Restaurar o padrão"),
        i3(3, Note, "Keeps your background, your picture and whether videos show.", "Mantém o papel de parede, a sua imagem e a escolha de mostrar clipes.", "Conserve votre fond, votre image et le réglage vidéo."),
    ]
}

fn normal(key: &str) -> &'static str {
    match key {
        "fundo" => "desligado", "fundo_tipo" => "paisagem", "fundo_ajuste" => "preencher", "fundo_efeito" => "rodizio",
        "backdrop_monitor" => "primary", "theme_preset" => "default", "card_lyrics_lines" => "1",
        "bar_placement" => "auto", "video_source" => "spotify", "cache_max_mb" => "250",
        _ => "inferiordireito",
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_DESTROY { if let Some(w) = WIN.take() { w.flush_all() } return LRESULT(0) }
    let done = WIN.with(|w| w.try_borrow_mut().ok().and_then(|mut w| w.as_mut().and_then(|w| w.handle(msg, wp, lp))));
    done.unwrap_or_else(|| unsafe { DefWindowProcW(h, msg, wp, lp) })
}

impl Win {
    fn text(&self, key: &str) -> String { self.wait.iter().find(|w| w.0 == key).map_or_else(|| settings::text(key).unwrap_or_default(), |w| w.1.clone().unwrap_or_default()) }
    fn later(&mut self, key: &'static str, v: Option<String>) {
        self.wait.retain(|w| w.0 != key);
        self.wait.push((key, v));
        unsafe { SetTimer(Some(self.hwnd), 1, 80, None); }
    }
    fn flush_all(&self) { if !self.wait.is_empty() { settings::set_many(&self.wait.iter().map(|(k, v)| (*k, v.as_deref())).collect::<Vec<_>>()) } }
    fn flush(&mut self) {
        unsafe { let _ = KillTimer(Some(self.hwnd), 1); }
        self.flush_all();
        let motion = self.wait.iter().any(|w| matches!(w.0, "fundo" | "backdrop_monitor"));
        self.wait.clear();
        if motion { app::keep() }
    }
    fn clear(&mut self, keys: &[&'static str]) { self.wait.clear(); settings::set_many(&keys.iter().map(|k| (*k, None)).collect::<Vec<_>>()) }

    fn index(&self, key: &str, list: &List) -> usize {
        let v = self.text(key).to_lowercase();
        let f = |v: &str| list.iter().position(|l| l.1 == v);
        f(&v).or_else(|| f(normal(key))).unwrap_or(0)
    }
    fn number(&self, key: &str, n: i32, min: i32, max: i32) -> i32 { self.text(key).parse::<i32>().map_or(n, |v| v.clamp(min, max)) }

    fn choose(&mut self, i: usize, n: usize) {
        let Kind::Choice(key, list) = &self.items[i].kind else { return };
        let (key, v) = (*key, list[n.min(list.len() - 1)].1);
        if key == "fundo_tipo" {
            set_scenery(match v { "imagem" => Scenery::Image, "capa" => Scenery::Cover, "original" => Scenery::Original, _ => Scenery::Land })
        } else if key == "theme_preset" {
            apply_preset(v);
            settings::set("theme_preset", Some(v));
        } else if key == "cache_max_mb" {
            settings::set("cache_max_mb", Some(v));
            crate::cache::prune();
        } else {
            self.later(key, Some(v.into()))
        }
    }

    fn slide(&mut self, i: usize, to: i32) {
        let Kind::Num(key, n, min, max) = self.items[i].kind else { return };
        let v = to.clamp(min, max);
        self.later(key, (v != n).then(|| v.to_string()));
    }

    fn write(&mut self, i: usize, s: String) {
        let Kind::Write(key, max) = self.items[i].kind else { return };
        let s: String = s.chars().filter(|c| !c.is_control()).take(max).collect();
        self.later(key, (!s.trim().is_empty()).then_some(s));
    }

    fn act(&mut self, i: usize) {
        match &self.items[i].kind {
            Kind::Switch(key) => { let key = *key; let on = self.text(key) != "nao"; self.later(key, on.then(|| "nao".into())) }
            Kind::SwitchOff(key) => { let key = *key; let on = self.text(key) == "sim"; self.later(key, (!on).then(|| "sim".into())) }
            Kind::Auto => { let on = self.text("fundo_cor").is_empty(); self.later("fundo_cor", on.then(|| COLORS[0].into())) }
            Kind::Choice(key, list) => { let n = self.index(key, list); self.drop = if self.drop.is_some() { None } else { Some((i, n)) } }
            Kind::Push(Run::Places) => self.clear(&["fundo_lugar", "nome_x", "nome_y"]),
            Kind::Push(Run::ClearCache) => crate::cache::clear(),
            Kind::Push(Run::SavePreset) => { save_custom_preset(); settings::set("theme_preset", Some("custom")); }
            Kind::Push(Run::DeletePreset) => { delete_custom_preset(); if self.text("theme_preset") == "custom" { settings::set("theme_preset", Some("default")); } }
            Kind::Push(Run::Diag) => {
                let (path, _) = crate::write_diag();
                unsafe { let _ = ShellExecuteW(None, w!("open"), &HSTRING::from(path.to_string_lossy().as_ref()), None, None, SW_SHOWNORMAL); }
            }
            Kind::Push(Run::Restore) => self.clear(&KEYS),
            Kind::Push(Run::Pick) => app::pick(),
            _ => {}
        }
    }

    fn tab_rect(&self, idx: usize) -> (f64, f64, f64, f64) {
        let gap = 6.0;
        let total = self.w - 2.0 * EDGE;
        let tw = (total - gap * (TAB_COUNT as f64 - 1.0)) / TAB_COUNT as f64;
        (EDGE + idx as f64 * (tw + gap), TAB_Y, tw, TAB_H)
    }

    fn close_rect(&self) -> (f64, f64, f64, f64) {
        (self.w - EDGE - 28.0, 14.0, 28.0, 28.0)
    }

    fn hit_close(&self, p: (f64, f64)) -> bool {
        let (x, y, w, h) = self.close_rect();
        p.0 >= x && p.0 < x + w && p.1 >= y && p.1 < y + h
    }

    fn hit_tab(&self, p: (f64, f64)) -> Option<usize> {
        (0..TAB_COUNT).find(|&i| {
            let (x, y, w, h) = self.tab_rect(i);
            p.0 >= x && p.0 < x + w && p.1 >= y && p.1 < y + h
        })
    }

    fn content_h(&self) -> f64 { (self.h - HEADER_H).max(1.0) }

    fn layout(&mut self) {
        let mut y = 8.0;
        let width = self.w - 2.0 * EDGE - 24.0;
        let active = self.tab;
        for it in &mut self.items {
            if it.tab != active { it.y = -1000.0; it.h = 0.0; continue }
            it.y = y;
            it.h = match it.kind {
                Kind::Head => 32.0,
                Kind::Note => 14.0 + self.g.text(it.name, &self.font, 12.0, false, Some(17.0), width, 10.0).map_or(17.0, |t| t.rows() * 17.0),
                Kind::Push(_) => 44.0,
                Kind::Dots => 40.0,
                _ => 46.0,
            };
            y += it.h + match it.kind { Kind::Head => 2.0, _ => 6.0 };
        }
        self.total = y + 18.0;
        self.scroll = self.scroll.clamp(0.0, (self.total - self.content_h()).max(0.0));
    }

    fn control(&self, i: usize) -> (f64, f64, f64, f64) {
        let it = &self.items[i];
        let y = HEADER_H + it.y - self.scroll;
        let inner_x = EDGE + 14.0;
        let inner_w = self.w - 2.0 * EDGE - 28.0;
        match it.kind {
            Kind::Push(_) => (EDGE, y + 4.0, self.w - 2.0 * EDGE, 36.0),
            Kind::Switch(_) | Kind::SwitchOff(_) => (inner_x + inner_w - 42.0, y + (it.h - 22.0) / 2.0, 42.0, 22.0),
            _ => (LEFT, y + (it.h - 30.0) / 2.0, self.w - EDGE - 14.0 - LEFT, 30.0),
        }
    }
    fn rail(&self, i: usize) -> (f64, f64) { let (x, _, w, _) = self.control(i); (x + 10.0, w - 20.0 - 48.0) }
    fn list_rect(&self, i: usize, n: usize) -> (f64, f64, f64, f64) {
        let (x, y, w, h) = self.control(i);
        let high = n as f64 * 30.0 + 8.0;
        (x, if y + h + high > self.h - 6.0 && y - HEADER_H > high { y - high - 4.0 } else { y + h + 4.0 }, w, high)
    }
    fn at(&self, p: (f64, f64)) -> Option<usize> {
        if p.1 < HEADER_H { return None }
        (0..self.items.len()).find(|&i| {
            let it = &self.items[i];
            if it.tab != self.tab || matches!(it.kind, Kind::Head | Kind::Note) { return false }
            let (x, y, w, h) = self.control(i);
            p.0 >= x && p.0 < x + w && p.1 >= y && p.1 < y + h
        })
    }

    fn draw(&self, s: &Surface) {
        let (dark, a, g) = (self.dark, self.accent, &self.g);
        let (bg, header_bg, card_bg, ink, list_bg) = if dark {
            (Rgb(24, 24, 28), Rgb(20, 20, 24), Rgb(35, 35, 41), WHITE, Rgb(38, 38, 44))
        } else {
            (Rgb(242, 244, 247), Rgb(250, 251, 253), WHITE, Rgb(24, 24, 28), WHITE)
        };
        let pill_off = if dark { Rgb(44, 44, 52) } else { Rgb(228, 232, 238) };
        let word = |s: &str, x: f64, y: f64, alpha: f64, max: f64| {
            let t = g.text(s, &self.font, 13.0, false, None, max, 1.0);
            let h = t.as_ref().map_or(18.0, |t| t.height());
            g.write(&t, x, y - h / 2.0, ink, alpha, false);
            t.map_or(0.0, |t| t.width.min(max))
        };
        let _ = g.paint(s, self.scale, |g| {
            g.rect(rc(0.0, 0.0, self.w + 1.0, self.h + 1.0), 0.0, bg, 1.0);
            // Scrollable content clipped strictly below the header bar
            let hot = if self.drop.is_none() { self.at(self.over) } else { None };
            let ch = self.content_h();
            g.clip(rc(0.0, HEADER_H, self.w, ch), || {
                for (i, it) in self.items.iter().enumerate() {
                    if it.tab != self.tab { continue }
                    let top = HEADER_H + it.y - self.scroll;
                    if top > self.h || top + it.h < HEADER_H { continue }
                    let (x, y, w, h) = self.control(i);
                    let (mid, over) = (y + h / 2.0, hot == Some(i));
                    let field = |fx: f64, fw: f64| {
                        g.rect(rc(fx, y, fw, h), 6.0, pill_off, if over { 1.0 } else { 0.85 });
                        g.border(rc(fx, y, fw, h), 6.0, ink, if over { 0.22 } else { 0.1 });
                    };
                    let row_card = || {
                        let cr = rc(EDGE, top, self.w - 2.0 * EDGE, it.h);
                        g.rect(cr, 8.0, card_bg, 1.0);
                        g.border(cr, 8.0, ink, if dark { 0.07 } else { 0.08 });
                    };
                    let name = |g: &Gfx| {
                        let max_nw = (LEFT - EDGE - 22.0).max(80.0);
                        let t = g.text(it.name, &self.font, 13.0, false, Some(17.0), max_nw, 2.0);
                        let rows = t.as_ref().map_or(1.0, |t| t.rows().min(2.0));
                        g.write(&t, EDGE + 14.0, top + (it.h - rows * 17.0) / 2.0, ink, 0.94, false);
                    };
                    let toggle = |on: bool| {
                        let tr = rc(x, mid - 11.0, 42.0, 22.0);
                        g.rect(tr, 11.0, if on { a } else { pill_off }, 1.0);
                        if !on { g.border(tr, 11.0, ink, 0.22) }
                        let kx = if on { x + 23.0 } else { x + 3.0 };
                        g.rect(rc(kx, mid - 8.0, 16.0, 16.0), 8.0, if on && dark { Rgb(18, 18, 22) } else { WHITE }, 1.0);
                    };
                    match &it.kind {
                        Kind::Head => {
                            let ht = g.text(it.name, &self.font, 11.5, true, None, self.w, 1.0);
                            g.write(&ht, EDGE + 4.0, top + 12.0, a, 0.95, false);
                        }
                        Kind::Note => {
                            let nt = g.text(it.name, &self.font, 12.0, false, Some(17.0), self.w - 2.0 * EDGE - 16.0, 10.0);
                            g.write(&nt, EDGE + 8.0, top + 4.0, ink, 0.58, false);
                        }
                        Kind::Choice(key, list) => {
                            row_card(); name(g); field(x, w);
                            word(list[self.index(key, list)].0, x + 10.0, mid, 1.0, w - 34.0);
                            g.shape(&self.arrow, x + w - 20.0, mid - 2.0, 1.0, ink, 0.65, Some(1.3));
                        }
                        Kind::Num(key, n, min, max) => {
                            row_card(); name(g);
                            let v = self.number(key, *n, *min, *max);
                            let (rx, rw) = self.rail(i);
                            let at = rx + rw * (v - min) as f64 / (max - min) as f64;
                            g.rect(rc(rx - 8.0, mid - 2.0, rw + 16.0, 4.0), 2.0, ink, 0.22);
                            g.rect(rc(rx - 8.0, mid - 2.0, at - rx + 8.0, 4.0), 2.0, a, 1.0);
                            let r = if over || self.drag == Some(i) { 8.0 } else { 7.0 };
                            g.rect(rc(at - r, mid - r, 2.0 * r, 2.0 * r), r, WHITE, 1.0);
                            g.border(rc(at - r, mid - r, 2.0 * r, 2.0 * r), r, a, 1.0);
                            let lt = g.text(&format!("{v}%"), &self.font, 12.5, false, None, 52.0, 1.0);
                            if let Some(l) = &lt { g.write(&lt, x + w - l.width, mid - l.height() / 2.0, ink, 0.72, true) }
                        }
                        Kind::Switch(key) => {
                            row_card();
                            let t = g.text(it.name, &self.font, 13.0, false, None, x - EDGE - 24.0, 1.0);
                            g.write(&t, EDGE + 14.0, mid - t.as_ref().map_or(17.0, |t| t.height()) / 2.0, ink, 0.94, false);
                            toggle(self.text(key) != "nao");
                        }
                        Kind::SwitchOff(key) => {
                            row_card();
                            let t = g.text(it.name, &self.font, 13.0, false, None, x - EDGE - 24.0, 1.0);
                            g.write(&t, EDGE + 14.0, mid - t.as_ref().map_or(17.0, |t| t.height()) / 2.0, ink, 0.94, false);
                            toggle(self.text(key) == "sim");
                        }
                        Kind::Auto => {
                            row_card(); name(g);
                            let on = self.text("fundo_cor").is_empty();
                            let tr = rc(x, mid - 11.0, 42.0, 22.0);
                            g.rect(tr, 11.0, if on { a } else { pill_off }, 1.0);
                            let kx = if on { x + 23.0 } else { x + 3.0 };
                            g.rect(rc(kx, mid - 8.0, 16.0, 16.0), 8.0, if on && dark { Rgb(18, 18, 22) } else { WHITE }, 1.0);
                            word(t("From album art", "A cor da capa"), x + 50.0, mid, 0.85, w - 50.0);
                        }
                        Kind::Dots => {
                            row_card();
                            for (n, c) in COLORS.iter().enumerate() {
                                let cx = x + 12.0 + n as f64 * (w - 24.0) / 7.0;
                                if self.text("fundo_cor").eq_ignore_ascii_case(c) { g.rect(rc(cx - 12.0, mid - 12.0, 24.0, 24.0), 12.0, ink, 1.0) }
                                g.rect(rc(cx - 9.0, mid - 9.0, 18.0, 18.0), 9.0, hex(c).unwrap_or(ink), 1.0);
                            }
                        }
                        Kind::Write(key, _) => {
                            row_card(); name(g); field(x, w);
                            let sv = self.text(key);
                            let sv = if *key == "fundo_cor" && !sv.is_empty() && !sv.starts_with('#') { format!("#{sv}") } else { sv };
                            let full = g.text(&sv, &self.font, 13.0, false, None, 1e4, 1.0);
                            let wide = full.as_ref().map_or(0.0, |t| t.width);
                            let shift = (wide - (w - 22.0)).max(0.0);
                            g.clip(rc(x + 8.0, y, w - 16.0, h), || { if let Some(l) = &full { g.write(&full, x + 10.0 - shift, mid - l.height() / 2.0, ink, 1.0, true) } });
                            if self.focus == Some(i) {
                                g.rect(rc(x + 10.5 + wide - shift, mid - 8.0, 1.0, 16.0), 0.0, ink, 1.0);
                                g.rect(rc(x + 2.0, y + h - 2.0, w - 4.0, 2.0), 1.0, a, 1.0);
                            }
                        }
                        Kind::Push(run) => {
                            let is_accent = matches!(run, Run::SavePreset);
                            let bg_btn = if is_accent { a } else { card_bg };
                            g.rect(rc(x, y, w, h), 8.0, bg_btn, if over { 0.92 } else { 1.0 });
                            g.border(rc(x, y, w, h), 8.0, if is_accent { a } else { ink }, if over { 0.25 } else { 0.12 });
                            let owned;
                            let label = if matches!(run, Run::ClearCache) {
                                owned = format!("{} ({})", it.name, crate::cache::size_label());
                                owned.as_str()
                            } else { it.name };
                            let txt_color = if is_accent && dark { Rgb(16, 16, 20) } else if is_accent { WHITE } else { ink };
                            let t = g.text(label, &self.font, 13.0, is_accent, None, w - 16.0, 1.0);
                            if let Some(l) = &t { g.write(&t, x + (w - l.width) / 2.0, mid - l.height() / 2.0, txt_color, 1.0, true) }
                        }
                    }
                    if self.keys && self.focus == Some(i) {
                        g.line(rc(x - 2.0, y - 2.0, w + 4.0, h + 4.0), 7.0, g.linear(pt(0.0, 0.0), pt(1.0, 0.0), &[(0.0, a, 1.0)]), 1.5);
                    }
                }
            });

            // Modern fixed header + compact pill tab bar
            g.rect(rc(0.0, 0.0, self.w, HEADER_H), 0.0, header_bg, 1.0);
            g.rect(rc(0.0, HEADER_H - 1.0, self.w, 1.0), 0.0, ink, 0.09);
            let title_t = g.text(tf("Settings", "Configurações", "Paramètres"), &self.font, 18.0, true, None, self.w - 40.0, 1.0);
            g.write(&title_t, EDGE, 12.0, ink, 1.0, false);
            let sub_t = g.text(tf("Changes apply live on your desktop", "Mudanças aparecem na hora", "Les réglages s'appliquent en direct"), &self.font, 11.5, false, None, self.w - 40.0, 1.0);
            g.write(&sub_t, EDGE, 34.0, ink, 0.55, false);

            let hover_tab = self.hit_tab(self.over);
            for ti in 0..TAB_COUNT {
                let (tx, ty, tw, th) = self.tab_rect(ti);
                let active = ti == self.tab;
                if active {
                    g.rect(rc(tx, ty, tw, th), 7.0, a, 1.0);
                } else if hover_tab == Some(ti) {
                    g.rect(rc(tx, ty, tw, th), 7.0, pill_off, 1.0);
                } else {
                    g.rect(rc(tx, ty, tw, th), 7.0, pill_off, 0.45);
                }
                let tc = if active && dark { Rgb(16, 16, 20) } else if active { WHITE } else { ink };
                let lbl = g.text(tab_label(ti), &self.font, 12.0, active, None, tw - 8.0, 1.0);
                if let Some(l) = &lbl {
                    g.write(&lbl, tx + (tw - l.width) / 2.0, ty + (th - l.height()) / 2.0, tc, if active { 1.0 } else { 0.82 }, true);
                }
            }

            let (cx, cy, cw, ch_b) = self.close_rect();
            let over_close = self.hit_close(self.over);
            if over_close {
                g.rect(rc(cx, cy, cw, ch_b), 6.0, Rgb(232, 17, 35), 0.9);
            } else {
                g.rect(rc(cx, cy, cw, ch_b), 6.0, pill_off, 0.45);
            }
            let x_lbl = g.text("×", &self.font, 17.0, false, None, cw, 1.0);
            if let Some(l) = &x_lbl {
                g.write(&x_lbl, cx + (cw - l.width) / 2.0, cy + (ch_b - l.height()) / 2.0 - 1.0, if over_close { WHITE } else { ink }, if over_close { 1.0 } else { 0.8 }, true);
            }

            if self.total > ch {
                let (sy, sh) = self.thumb();
                let wide = if self.over.0 > self.w - 14.0 || self.bar.is_some() { 5.0 } else { 3.0 };
                g.rect(rc(self.w - 4.0 - wide, HEADER_H + sy, wide, sh), wide / 2.0, ink, 0.35);
            }

            // Crisp outer hairline border for the borderless floating panel.
            g.border(rc(0.5, 0.5, self.w - 1.0, self.h - 1.0), 8.0, ink, if dark { 0.14 } else { 0.12 });

            if let Some((i, n)) = self.drop && let Kind::Choice(key, list) = &self.items[i].kind {
                let (x, y, w, h) = self.list_rect(i, list.len());
                g.rect(rc(x, y, w, h), 8.0, list_bg, 1.0);
                g.border(rc(x, y, w, h), 8.0, ink, 0.22);
                let now = self.index(key, list);
                for (j, l) in list.iter().enumerate() {
                    let top = y + 4.0 + j as f64 * 30.0;
                    if j == n { g.rect(rc(x + 4.0, top + 1.0, w - 8.0, 28.0), 5.0, ink, 0.08) }
                    if j == now { g.rect(rc(x + 4.0, top + 7.0, 3.0, 16.0), 1.5, a, 1.0) }
                    word(l.0, x + 14.0, top + 15.0, 1.0, w - 22.0);
                }
            }
        });
    }

    fn thumb(&self) -> (f64, f64) {
        let ch = self.content_h();
        let h = (ch * ch / self.total).max(30.0);
        (self.scroll / (self.total - ch).max(1.0) * (ch - h), h)
    }

    fn show(&mut self, i: usize) {
        let it = &self.items[i];
        let ch = self.content_h();
        if it.y < self.scroll { self.scroll = (it.y - 8.0).max(0.0) }
        if it.y + it.h > self.scroll + ch - 8.0 { self.scroll = it.y + it.h - ch + 8.0 }
        self.layout();
    }

    fn handle(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let p = ((lp.0 as i16) as f64 / self.scale, ((lp.0 >> 16) as i16) as f64 / self.scale);
        match msg {
            WM_PAINT => unsafe {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(self.hwnd, &mut ps);
                let (w, h) = ((self.w * self.scale).round() as i32, (self.h * self.scale).round() as i32);
                if w > 0 && h > 0 && let Ok(s) = Surface::new(w, h) { self.draw(&s); let _ = BitBlt(dc, 0, 0, w, h, Some(s.dc()), 0, 0, SRCCOPY); }
                let _ = EndPaint(self.hwnd, &ps);
                return Some(LRESULT(0));
            },
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_GETMINMAXINFO => { let m = unsafe { &mut *(lp.0 as *mut MINMAXINFO) }; m.ptMinTrackSize = POINT { x: (480.0 * self.scale) as i32, y: (440.0 * self.scale) as i32 }; return Some(LRESULT(0)) }
            WM_SIZE => { (self.w, self.h) = ((lp.0 & 0xFFFF) as f64 / self.scale, ((lp.0 >> 16) & 0xFFFF) as f64 / self.scale); if self.w > 0.0 { self.layout() } }
            WM_DPICHANGED => {
                self.scale = (wp.0 & 0xFFFF) as f64 / 96.0;
                let r = unsafe { *(lp.0 as *const RECT) };
                unsafe { let _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS); let _ = GetClientRect(self.hwnd, &mut RECT::default()); }
            }
            WM_TIMER => self.flush(),
            WM_ACTIVATE => {}
            WM_MOUSEWHEEL => { self.drop = None; self.scroll -= (wp.0 >> 16) as i16 as f64 / 120.0 * 60.0; self.layout() }
            WM_MOUSEMOVE => {
                self.over = p;
                if let Some(i) = self.drag { self.drag_to(i, p.0) }
                if let Some(from) = self.bar {
                    let ch = self.content_h();
                    let (_, h) = self.thumb();
                    self.scroll = (p.1 - HEADER_H - from) / (ch - h).max(1.0) * (self.total - ch);
                    self.layout();
                }
                if let Some((i, _)) = self.drop && let Some(n) = self.row(p) { self.drop = Some((i, n)) }
            }
            WM_LBUTTONDOWN => {
                self.keys = false;
                if let Some((i, _)) = self.drop.take() {
                    if let Some(n) = self.row_of(i, p) { self.choose(i, n) }
                } else if self.hit_close(p) {
                    unsafe { let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); }
                    return Some(LRESULT(0));
                } else if let Some(ti) = self.hit_tab(p) {
                    if ti != self.tab {
                        self.tab = ti;
                        self.scroll = 0.0;
                        self.focus = None;
                        self.drop = None;
                        self.layout();
                    }
                } else if p.1 < TAB_Y {
                    // Drag the borderless Settings panel smoothly from its header.
                    unsafe {
                        let _ = ReleaseCapture();
                        SendMessageW(self.hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0)));
                    }
                    return Some(LRESULT(0));
                } else if p.0 > self.w - 14.0 && p.1 >= HEADER_H && self.total > self.content_h() {
                    let (y, h) = self.thumb();
                    let rel = p.1 - HEADER_H;
                    self.bar = Some(if rel >= y && rel < y + h { rel - y } else { h / 2.0 });
                    unsafe { SetCapture(self.hwnd); }
                } else {
                    self.focus = self.at(p);
                    if let Some(i) = self.focus {
                        match self.items[i].kind {
                            Kind::Num(..) => { self.drag = Some(i); unsafe { SetCapture(self.hwnd); } self.drag_to(i, p.0) }
                            Kind::Dots => {
                                let (x, _, w, _) = self.control(i);
                                let idx = (((p.0 - (x + 12.0)) / ((w - 24.0) / 7.0)).round() as isize).clamp(0, 7) as usize;
                                self.later("fundo_cor", Some(COLORS[idx].into()));
                            }
                            Kind::Push(_) => {}
                            _ => self.act(i),
                        }
                    }
                }
            }
            WM_LBUTTONUP => {
                if self.drag.take().is_some() | self.bar.take().is_some() { unsafe { let _ = ReleaseCapture(); } }
                else if let Some(i) = self.focus && matches!(self.items[i].kind, Kind::Push(_)) && self.at(p) == Some(i) { self.act(i); self.focus = None }
            }
            WM_CAPTURECHANGED => (self.drag, self.bar) = (None, None),
            WM_KEYDOWN => self.key(wp.0 as u16),
            WM_CHAR => {
                let c = char::from_u32(wp.0 as u32)?;
                if let Some(i) = self.focus && let Kind::Write(key, _) = self.items[i].kind {
                    let mut s = self.text(key);
                    match c { '\u{8}' => { s.pop(); } '\u{16}' => s += &paste(), c if c.is_control() => return Some(LRESULT(0)), c => s.push(c) }
                    self.write(i, s);
                }
            }
            _ => return None,
        }
        unsafe { let _ = InvalidateRect(Some(self.hwnd), None, false); }
        if msg == WM_ACTIVATE { None } else { Some(LRESULT(0)) }
    }

    fn row_of(&self, i: usize, p: (f64, f64)) -> Option<usize> {
        let Kind::Choice(_, list) = &self.items[i].kind else { return None };
        let (x, y, w, h) = self.list_rect(i, list.len());
        (p.0 >= x && p.0 < x + w && p.1 >= y + 4.0 && p.1 < y + h - 4.0).then(|| ((p.1 - y - 4.0) / 30.0) as usize)
    }
    fn row(&self, p: (f64, f64)) -> Option<usize> { self.row_of(self.drop?.0, p) }

    fn drag_to(&mut self, i: usize, x: f64) {
        let Kind::Num(_, _, min, max) = self.items[i].kind else { return };
        let (rx, rw) = self.rail(i);
        self.slide(i, min + ((x - rx) / rw * (max - min) as f64).round() as i32);
    }

    fn key(&mut self, k: u16) {
        let k = VIRTUAL_KEY(k);
        if let Some((i, n)) = self.drop {
            let Kind::Choice(_, list) = &self.items[i].kind else { return };
            let last = list.len() - 1;
            match k { VK_UP => self.drop = Some((i, n.saturating_sub(1))), VK_DOWN => self.drop = Some((i, (n + 1).min(last))), VK_RETURN | VK_SPACE => { self.drop = None; self.choose(i, n) } VK_ESCAPE | VK_TAB => self.drop = None, _ => {} }
            return;
        }
        match k {
            VK_TAB => {
                let back = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
                let valid: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].tab == self.tab && !matches!(self.items[i].kind, Kind::Head | Kind::Note | Kind::Dots)).collect();
                if valid.is_empty() { return }
                let pos = self.focus.and_then(|f| valid.iter().position(|&v| v == f)).unwrap_or(if back { 0 } else { valid.len() - 1 });
                let next = valid[(pos + if back { valid.len() - 1 } else { 1 }) % valid.len()];
                (self.focus, self.keys) = (Some(next), true);
                self.show(next);
            }
            VK_ESCAPE => unsafe { let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); },
            VK_PRIOR | VK_NEXT => { self.scroll += if k == VK_NEXT { self.content_h() * 0.8 } else { -self.content_h() * 0.8 }; self.layout() }
            _ => if let Some(i) = self.focus {
                match (&self.items[i].kind, k) {
                    (Kind::Num(key, n, min, max), VK_LEFT | VK_RIGHT) => { let v = self.number(key, *n, *min, *max); self.slide(i, v + if k == VK_RIGHT { 1 } else { -1 }) }
                    (Kind::Choice(key, list), VK_LEFT | VK_RIGHT) => { let n = self.index(key, list); self.choose(i, if k == VK_RIGHT { n + 1 } else { n.saturating_sub(1) }) }
                    (Kind::Write(..), _) => {}
                    (_, VK_SPACE | VK_RETURN) => self.act(i),
                    _ => {}
                }
            },
        }
    }
}

fn paste() -> String {
    unsafe {
        if OpenClipboard(None).is_err() { return String::new() }
        let s = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|h| {
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u16;
            if p.is_null() { return None }
            let n = (0..GlobalSize(g) / 2).take(200).take_while(|i| *p.add(*i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            let _ = GlobalUnlock(g);
            Some(s)
        });
        let _ = CloseClipboard();
        s.unwrap_or_default()
    }
}
