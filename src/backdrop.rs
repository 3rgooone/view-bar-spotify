//! Fundo 3D atras dos icones, num processo proprio ("--fundo"): so ele usa a placa de video, e a memoria volta quando e desligado.
//! Duas janelas dentro da area de trabalho: a cena, do tamanho do monitor, e uma invisivel sobre o painel, que recebe o mouse
//! (o WinRust entrega cliques a janelas menores que o monitor e deixa o resto para os icones).
use crate::{app::ask_name, clip::*, design::*, gpu::*, log, media::{self, Do}, mirror::{Mirror, main_dpi}, scene::{Cover, Scene}, settings, t, volume};
use std::{cell::RefCell, sync::atomic::{AtomicIsize, Ordering}, time::{Duration, Instant}};
use windows::{Win32::{Foundation::*, Graphics::{DirectComposition::IDCompositionTarget, Gdi::*}, System::{LibraryLoader::GetModuleHandleW, StationsAndDesktops::*, Threading::*}, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}, core::*};

const CLASS: PCWSTR = w!("ViewBarSpotifyFundo");
const WM_MEDIA: u32 = WM_APP + 1;
const WM_VOLUME: u32 = WM_APP + 2;
const WM_TEST: u32 = WM_APP + 3;
const FRAME: usize = 1;
const CHECK: usize = 2;

struct Back {
    #[cfg(debug_assertions)] test_cinema: Option<bool>,
    cinema: bool, icons_visible: bool, hidden_icons: std::cell::Cell<Option<HWND>>, wallpaper_live: bool,
    overlay_wall: Option<HWND>, overlay_pic: HWND, overlay_mouse: HWND, overlay_target: IDCompositionTarget,
    desktop: HWND, host: HWND, picture: HWND, mouse: HWND, parent: HANDLE, pid: u32,
    gpu: Gpu, target: IDCompositionTarget, scene: Scene, clip: Clip, videos: Videos, mirror: Mirror, pulse: volume::Pulse,
    wide: i32, high: i32, mon_pos: (i32, i32), scale: i32, origin: POINT, corner: (i32, i32),
    motion: Motion, design: Design, covered: bool, last: Instant, frames: u32, ticks: u32, wheel: i32, sync_wheel: i32,
    track: u32, title: String, since: Instant, down: (f64, f64), grab: (f64, f64), hit: Option<Do>, pressed: bool, dragging: bool, hand: bool,
    forced: Option<bool>, count: u32, counted: Instant, photo: Option<String>,
    notice_pending: bool, hit_sig: u64,
}

thread_local!(static BACK: RefCell<Option<Back>> = const { RefCell::new(None) });
// Accessible even if a panic occurs while BACK is mutably borrowed.
static HIDDEN_ICONS: AtomicIsize = AtomicIsize::new(0);

pub(crate) fn restore_icons_after_panic() {
    let raw = HIDDEN_ICONS.swap(0,Ordering::SeqCst);
    if raw == 0 { return }
    let window = HWND(raw as _);
    // Do not touch a recycled handle or a different desktop.
    if desktop().and_then(|d|child(d,w!("SysListView32"),PCWSTR::null())) == Some(window) {
        unsafe { let _ = ShowWindowAsync(window,SW_SHOWNOACTIVATE); }
        settings::set("icons_hidden", None);
    }
}

fn child(parent: HWND, class: PCWSTR, title: PCWSTR) -> Option<HWND> { unsafe { FindWindowExW(Some(parent), None, class, title).ok() } }
/// Pede ao WinRust para olhar de novo quais janelas estao no fundo.
fn refresh(desktop: HWND) { unsafe { SendMessageTimeoutW(desktop, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_ABORTIFHUNG, 1000, None); } }
fn screen() -> (i32, i32) { unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) } }

fn enum_monitors() -> Vec<(RECT, String)> {
    unsafe extern "system" fn cb(hmon: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        unsafe {
            let out = &mut *(data.0 as *mut Vec<(RECT, String)>);
            let mut info = MONITORINFOEXW { monitorInfo: MONITORINFO { cbSize: size_of::<MONITORINFOEXW>() as u32, ..Default::default() }, ..Default::default() };
            if GetMonitorInfoW(hmon, &mut info.monitorInfo).as_bool() {
                let end = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
                out.push((info.monitorInfo.rcMonitor, String::from_utf16_lossy(&info.szDevice[..end])));
            }
        }
        true.into()
    }
    let mut list = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut list as *mut _ as isize)); }
    if list.is_empty() {
        let (w, h) = screen();
        list.push((RECT { left: 0, top: 0, right: w, bottom: h }, String::new()));
    }
    list
}

fn target_monitor() -> (RECT, String) {
    let list = enum_monitors();
    if let Some(raw) = settings::text("backdrop_monitor")
        && let Ok(idx) = raw.trim().parse::<usize>()
        && idx >= 1
        && let Some(m) = list.get(idx - 1)
    {
        return m.clone();
    }
    list.iter().find(|(r, _)| r.left == 0 && r.top == 0).cloned().unwrap_or_else(|| list[0].clone())
}

fn refresh_hz(device: &str) -> u32 {
    if device.is_empty() { return 60 }
    let mut dm = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    let name = HSTRING::from(device);
    let ok = unsafe { EnumDisplaySettingsW(PCWSTR(name.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm) }.as_bool();
    if ok && dm.dmDisplayFrequency >= 30 && dm.dmDisplayFrequency <= 240 { dm.dmDisplayFrequency } else { 60 }
}

pub(crate) fn monitors_summary() -> String {
    enum_monitors().into_iter().enumerate().map(|(i, (r, dev))| {
        format!("  [{}] {}x{} at ({},{}) @ {} Hz", i + 1, r.right - r.left, r.bottom - r.top, r.left, r.top, refresh_hz(&dev))
    }).collect::<Vec<_>>().join("\n")
}

fn frame_pace(hz: u32, on_battery: bool) -> (u32, u32) {
    if on_battery { return (33, 0) }
    if hz <= 60 { return (10, 12) }
    let step = (1000 / hz.clamp(60, 240)).max(4);
    (step.saturating_sub(2).max(4), step.saturating_sub(1).max(4))
}

fn current_pace(hz: u32) -> (u32, u32) {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut ps = SYSTEM_POWER_STATUS::default();
    let on_battery = unsafe { GetSystemPowerStatus(&mut ps) }.is_ok() && ps.ACLineStatus == 0;
    frame_pace(hz, on_battery)
}

fn frame_ms() -> u32 {
    current_pace(refresh_hz(&target_monitor().1)).0
}

#[test]
fn frame_pace_values() {
    assert_eq!(frame_pace(60, true), (33, 0));
    assert_eq!(frame_pace(60, false), (10, 12));
    assert_eq!(frame_pace(120, false), (6, 7));
    assert_eq!(frame_pace(144, false), (4, 5));
}

fn covers_primary(r: RECT, wide: i32, high: i32) -> bool {
    wide > 0 && high > 0 && r.left <= wide/20 && r.top <= high/20
        && i64::from(r.right)*20 >= i64::from(wide)*19
        && i64::from(r.bottom)*20 >= i64::from(high)*19
}

#[test]
fn wallpaper_coverage_respects_monitor_position() {
    assert!(covers_primary(RECT { left:0,top:0,right:1920,bottom:1080 },1920,1080));
    assert!(covers_primary(RECT { left:-1920,top:0,right:1920,bottom:1080 },1920,1080));
    assert!(!covers_primary(RECT { left:1920,top:0,right:3840,bottom:1080 },1920,1080));
    assert!(!covers_primary(RECT { left:0,top:0,right:800,bottom:600 },1920,1080));
}

// Inspect window hierarchy, not process names: wallpaper applications can use
// different renderer processes and can replace their windows at runtime.
fn live_wallpaper(desktop: HWND, wide: i32, high: i32) -> bool {
    unsafe {
        let mut shell_pid = 0;
        GetWindowThreadProcessId(desktop,Some(&mut shell_pid));
        let ours = GetCurrentProcessId();
        let full = |h: HWND| {
            let mut pid = 0; GetWindowThreadProcessId(h,Some(&mut pid));
            if pid == 0 || pid == shell_pid || pid == ours || !IsWindowVisible(h).as_bool() { return false }
            let mut class = [0u16;80];
            let n = GetClassNameW(h,&mut class).max(0) as usize;
            if String::from_utf16_lossy(&class[..n]) == "ViewBarSpotifyFundo" { return false }
            let mut r = RECT::default();
            GetWindowRect(h,&mut r).is_ok() && covers_primary(r,wide,high)
        };
        let mut window = GetWindow(desktop,GW_CHILD).unwrap_or_default();
        while !window.is_invalid() {
            if full(window) { return true }
            let mut class = [0u16;80];
            let n = GetClassNameW(window,&mut class).max(0) as usize;
            if String::from_utf16_lossy(&class[..n]) == "WorkerW" {
                let mut nested = GetWindow(window,GW_CHILD).unwrap_or_default();
                while !nested.is_invalid() {
                    if full(nested) { return true }
                    nested = GetWindow(nested,GW_HWNDNEXT).unwrap_or_default();
                }
            }
            window = GetWindow(window,GW_HWNDNEXT).unwrap_or_default();
        }
        false
    }
}

/// Detects a top-level live wallpaper window sitting above `desktop` for
/// third-party renderers that do not attach inside WinRust's `rs-wpe-wall`
/// container. Matches only full-primary, non-topmost `WS_EX_TOOLWINDOW |
/// WS_EX_NOACTIVATE` windows from another process, skips the GPU overlay
/// (`CEF-OSC-WIDGET`), and stops at the first normal program window so the
/// backdrop can never sit above an application.
fn overlay_wallpaper(desktop: HWND, wide: i32, high: i32) -> Option<HWND> {
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    unsafe {
        let mut shell_pid = 0;
        GetWindowThreadProcessId(desktop, Some(&mut shell_pid));
        let ours = GetCurrentProcessId();
        let mut found = None;
        let mut h = GetWindow(desktop, GW_HWNDPREV).unwrap_or_default();
        while !h.is_invalid() {
            if IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() {
                let mut cloaked = 0u32;
                let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, size_of::<u32>() as u32);
                if cloaked != 0 {
                    h = GetWindow(h, GW_HWNDPREV).unwrap_or_default();
                    continue;
                }
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
                let is_wall_style = (ex & WS_EX_TOOLWINDOW.0) != 0
                    && (ex & WS_EX_NOACTIVATE.0) != 0
                    && (ex & WS_EX_TOPMOST.0) == 0;
                if pid != 0 && pid != shell_pid && pid != ours {
                    let mut class = [0u16; 80];
                    let n = GetClassNameW(h, &mut class).max(0) as usize;
                    let cls = String::from_utf16_lossy(&class[..n]);
                    let shell_class = matches!(cls.as_str(), "ViewBarSpotifyFundo" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "topbar" | "topbar_second" | "Progman" | "WorkerW" | "CEF-OSC-WIDGET");
                    let mut r = RECT::default();
                    let has_rect = GetWindowRect(h, &mut r).is_ok();
                    if is_wall_style {
                        if !shell_class && has_rect && covers_primary(r, wide, high) {
                            found = Some(h);
                        }
                    } else if !shell_class
                        && (ex & WS_EX_TOPMOST.0) == 0
                        && (ex & WS_EX_TRANSPARENT.0) == 0
                        && has_rect
                        && r.right - r.left > 100
                        && r.bottom - r.top > 100
                        && GetWindowTextLengthW(h) > 0
                    {
                        break;
                    }
                }
            }
            h = GetWindow(h, GW_HWNDPREV).unwrap_or_default();
        }
        found
    }
}

/// A area de trabalho do WinRust; sem ela nao ha onde abrir.
pub fn desktop() -> Option<HWND> { unsafe { FindWindowW(w!("Progman"), w!("rs-desktop")).ok() } }

pub fn run(pid: u32) -> Result<()> {
    unsafe {
        let Some(desktop) = desktop() else { return Ok(()) }; // o widget tenta de novo em alguns segundos
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: CLASS, hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), ..Default::default() });
        refresh(desktop);
        // The scene belongs above all wallpaper hosts but below desktop icons.
        // A WorkerW may contain a full-screen live renderer above its children.
        let host = desktop;
        let (mon, mon_dev) = target_monitor();
        let (wide, high) = (mon.right - mon.left, mon.bottom - mon.top);
        let mut origin = POINT { x: mon.left, y: mon.top }; // monitor corner inside desktop client space
        let _ = ScreenToClient(host, &mut origin);
        let style = WS_CHILD | WS_CLIPSIBLINGS;
        let picture = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, CLASS, w!("View Bar Spotify backdrop"), WS_CHILD, origin.x, origin.y, wide, high, Some(host), None, Some(inst), None)?;
        // 1 de 255: o olho nao ve, o mouse acerta
        let mouse = CreateWindowExW(WS_EX_LAYERED, CLASS, w!("View Bar Spotify mouse"), style, 0, 0, 10, 10, Some(host), None, Some(inst), None)?;
        SetLayeredWindowAttributes(mouse, COLORREF(0), 1, LWA_ALPHA)?;
        let over_ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let overlay_pic = CreateWindowExW(over_ex | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP, CLASS, w!("View Bar Spotify overlay backdrop"), WS_POPUP, mon.left, mon.top, wide, high, None, None, Some(inst), None)?;
        let _ = SetLayeredWindowAttributes(overlay_pic, COLORREF(0), 255, LWA_ALPHA);
        let overlay_mouse = CreateWindowExW(over_ex, CLASS, w!("View Bar Spotify overlay mouse"), WS_POPUP, mon.left, mon.top, 10, 10, None, None, Some(inst), None)?;
        let _ = SetLayeredWindowAttributes(overlay_mouse, COLORREF(0), 1, LWA_ALPHA);
        let _ = mon_dev;

        let gpu = Gpu::new(wide as u32, high as u32)?;
        let target = gpu.place(picture)?;
        let overlay_target = gpu.place(overlay_pic)?;
        gpu.move_to(None, &target)?;
        if settings::text("icons_hidden").as_deref() == Some("1") {
            if let Some(lv) = child(desktop, w!("SysListView32"), PCWSTR::null()) {
                let _ = ShowWindowAsync(lv, SW_SHOWNOACTIVATE);
            }
            settings::set("icons_hidden", None);
        }
        let mut scene = Scene::new(&gpu)?;
        scene.middle = child(desktop, w!("SysListView32"), PCWSTR::null()).is_none_or(|h| !IsWindowVisible(h).as_bool()); // sem icones, fica no meio
        let design = Design::load();
        scene.apply(&gpu, design.clone());
        scene.show_clock();
        let notice_pending = settings::text("v2_notice").as_deref() != Some("1");
        let now = Instant::now();
        let mut b = Back {
            desktop, host, picture, mouse, parent: OpenProcess(PROCESS_SYNCHRONIZE, false, pid).unwrap_or_default(), pid,
            gpu, target, scene, clip: Clip::default(), videos: Videos::new(), mirror: Mirror::new(desktop, wide, high), pulse: Default::default(),
            wide, high, mon_pos: (mon.left, mon.top), scale: main_dpi(), origin, corner: (0, 0),
            motion: Motion::load(), design, covered: false, last: now, frames: 0, ticks: 0, wheel: 0, sync_wheel: 0,
            track: u32::MAX, title: String::new(), since: now, down: (0.0, 0.0), grab: (0.0, 0.0), hit: None, pressed: false, dragging: false, hand: false,
            #[cfg(debug_assertions)] test_cinema: None,
            cinema: false, icons_visible: false, hidden_icons: Default::default(), wallpaper_live: live_wallpaper(desktop, wide, high),
            overlay_wall: None, overlay_pic, overlay_mouse, overlay_target,
            forced: None, count: 0, counted: now, photo: None, notice_pending, hit_sig: 0,
        };
        b.place_picture();
        b.sync_overlay();
        b.place_mouse();
        BACK.set(Some(b));
        let to = mouse.0 as isize;
        let post = move |m: u32, l: isize| { let _ = PostMessageW(Some(HWND(to as _)), m, WPARAM(0), LPARAM(l)); };
        media::start(300, move |_| post(WM_MEDIA, 0));
        if media::testing() { std::thread::spawn(move || for l in std::io::stdin().lines().map_while(std::result::Result::ok) { post(WM_TEST, Box::into_raw(Box::new(l)) as isize) }); }
        SetTimer(Some(mouse), FRAME, frame_ms(), None);
        SetTimer(Some(mouse), CHECK, 500, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() { DispatchMessageW(&msg); }
        if let Some(mut b) = BACK.take() {
            b.pulse.run(false);
            b.mirror.close(&b.gpu, &b.target);
            b.clip.show(&b.gpu, None);
            b.mirror.end();
            b.cinema = false;
            b.layers();
            let desktop = b.desktop;
            let _ = DestroyWindow(b.overlay_mouse);
            let _ = DestroyWindow(b.overlay_pic);
            let _ = DestroyWindow(b.mouse);
            let _ = DestroyWindow(b.picture);
            drop(b);
            refresh(desktop);
        }
        std::process::exit(0)
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_DESTROY && BACK.with(|b| b.try_borrow().is_ok_and(|b| b.as_ref().is_some_and(|b| b.picture == h))) { unsafe { PostQuitMessage(0) } } // a area de trabalho foi reiniciada
    if msg == WM_LBUTTONDBLCLK {
        let handled = BACK.with(|b| {
            let Ok(mut state) = b.try_borrow_mut() else { return false };
            let Some(b) = state.as_mut() else { return false };
            if (h != b.picture && h != b.overlay_pic) || !b.cinema || b.icons_visible { return false }
            b.icons_visible = true;
            b.layers(); b.place_mouse();
            true
        });
        if handled { return LRESULT(0) }
    }
    let done = BACK.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b.as_mut().filter(|b| b.mouse == h || b.overlay_mouse == h).and_then(|b| b.handle(msg, wp, lp))));
    done.unwrap_or_else(|| unsafe { DefWindowProcW(h, msg, wp, lp) })
}

impl Back {
    fn over_panel(&self, (x,y): (f64,f64)) -> bool {
        let (l,t,r,b) = self.scene.area();
        self.scene.has_panel() && x >= l && x <= r && y >= t && y <= b
    }

    fn active_mouse(&self) -> HWND {
        if self.overlay_wall.is_some() { self.overlay_mouse } else { self.mouse }
    }

    fn handle(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let here = |s: &Back| ((s.corner.0 + lp.0 as i16 as i32) as f64, (s.corner.1 + (lp.0 >> 16) as i16 as i32) as f64);
        let far = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1);
        match msg {
            WM_TIMER if wp.0 == FRAME => self.frame(),
            WM_TIMER => self.check(),
            WM_MEDIA => {
                let had = self.scene.has_panel();
                self.scene.show_media(&self.gpu, media::snap(), self.covered || self.motion == Motion::Still);
                if had != self.scene.has_panel() { self.place_mouse() }
                self.show_clip();
            }
            WM_VOLUME => self.scene.toast(if lp.0 < 0 { t("No audio", "Sem áudio").into() } else { format!("Volume {:.0}%", lp.0 as f64 / 10.0) }),
            WM_TEST => self.test(*unsafe { Box::from_raw(lp.0 as *mut String) }),
            WM_MOUSEACTIVATE => return Some(LRESULT(MA_NOACTIVATE as isize)), // nao tira o foco do programa em uso
            WM_SETCURSOR => { unsafe { SetCursor(LoadCursorW(None, if self.hand { IDC_HAND } else { IDC_ARROW }).ok()); } return Some(LRESULT(1)) }
            WM_MOUSEMOVE => {
                let p = here(self);
                if self.pressed && self.hit.is_none() && self.over_panel(self.down) && (self.dragging || far(p, self.down) > 5.0) {
                    self.dragging = true;
                    self.scene.move_to((self.grab.0 + p.0 - self.down.0, self.grab.1 + p.1 - self.down.1));
                } else if !self.pressed { self.hand = self.scene.hover(Some(p)) }
            }
            WM_LBUTTONDBLCLK if (wp.0 & 0x0008) != 0 && self.over_panel(here(self)) => {
                settings::set("fundo_lugar", None);
                self.scene.reset_place();
                self.place_mouse();
            }
            WM_LBUTTONDBLCLK if self.cinema && self.scene.target(here(self)).is_none() && (!self.over_panel(here(self)) || self.icons_visible) => {
                self.icons_visible = !self.icons_visible;
                self.layers(); self.place_mouse();
            }
            WM_LBUTTONDOWN if self.cinema && !self.icons_visible && !self.over_panel(here(self)) && self.scene.verse_target(here(self)).is_none() => {}
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                (self.down, self.grab, self.pressed, self.dragging) = (here(self), self.scene.centre, true, false);
                self.hit = self.scene.target(self.down);
                unsafe { SetCapture(self.active_mouse()); }
            }
            WM_LBUTTONUP if self.pressed => {
                let end = here(self);
                let click = !self.dragging && far(end, self.down) < 25.0;
                let was_hit = self.hit.take();
                self.drop();
                unsafe { let _ = ReleaseCapture(); }
                if let Some(Do::Seek(start_frac)) = was_hit {
                    // Scrubbing the progress bar allows drag even > 25 px; lyric seeks keep their exact timestamp.
                    if self.scene.seek_at(self.down).is_some() {
                        media::send(Do::Seek(self.scene.seek_x(end.0)));
                    } else if click {
                        media::send(Do::Seek(start_frac));
                    }
                } else if click {
                    if let Some(d) = was_hit {
                        media::send(d);
                    } else if self.scene.toggle_at(&self.gpu, self.down) {
                        self.show_clip();
                    }
                }
            }
            WM_CAPTURECHANGED => self.drop(), // perdeu o mouse no meio (Alt+Tab, tela de senha): solta o painel
            WM_RBUTTONUP => unsafe { if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, &HSTRING::from(ask_name(self.pid))) { let _ = SetEvent(e); let _ = CloseHandle(e); } },
            WM_MOUSEWHEEL if wp.0 & 4 != 0 => {
                let mut point = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
                if unsafe { ScreenToClient(self.host,&mut point) }.as_bool()
                    && self.over_panel(((point.x-self.origin.x) as f64,(point.y-self.origin.y) as f64)) {
                    self.sync_wheel += (wp.0 >> 16) as i16 as i32;
                    let steps = self.sync_wheel / 120;
                    self.sync_wheel %= 120;
                    for _ in 0..steps.unsigned_abs() { self.scene.adjust_sync(steps); }
                }
            }
            WM_MOUSEWHEEL => {
                self.wheel += (wp.0 >> 16) as i16 as i32;
                let n = self.wheel / 24;
                self.wheel -= n * 24;
                if n != 0 && let Some(app) = media::snap().process() {
                    let to = self.active_mouse().0 as isize;
                    std::thread::spawn(move || {
                        let v = volume::change(&app, n as f32 * 0.01).map_or(-1, |v| (v * 1000.0).round() as isize);
                        unsafe { let _ = PostMessageW(Some(HWND(to as _)), WM_VOLUME, WPARAM(0), LPARAM(v)); }
                    });
                }
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn drop(&mut self) {
        self.pressed = false;
        self.hit = None;
        if !std::mem::take(&mut self.dragging) { return }
        settings::set("fundo_lugar", Some(&format!("{:.0},{:.0}", self.scene.centre.0, self.scene.centre.1)));
        self.place_mouse();
    }

    // WinRust puts SysListView32 beside WorkerW, not inside it.
    fn layers(&self) {
        let icons = child(self.desktop,w!("SysListView32"),PCWSTR::null());
        unsafe {
            if self.cinema && !self.icons_visible {
                if let Some(h) = icons && IsWindowVisible(h).as_bool() {
                    self.hidden_icons.set(Some(h));
                    HIDDEN_ICONS.store(h.0 as isize,Ordering::SeqCst);
                    settings::set("icons_hidden", Some("1"));
                    let _ = ShowWindowAsync(h,SW_HIDE);
                }
            } else if let Some(h) = self.hidden_icons.take() {
                if Some(h) == icons { let _ = ShowWindowAsync(h,SW_SHOWNOACTIVATE); }
                HIDDEN_ICONS.store(0,Ordering::SeqCst);
                settings::set("icons_hidden", None);
            }
        }
    }

    fn place_picture(&self) {
        unsafe {
            let after = child(self.desktop,w!("SysListView32"),PCWSTR::null()).unwrap_or(self.mouse);
            if GetWindow(self.picture,GW_HWNDPREV).ok() != Some(after) || !IsWindowVisible(self.picture).as_bool() {
                let _ = SetWindowPos(self.picture,Some(after),0,0,0,0,
                    SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
    }

    fn sync_overlay(&mut self) {
        let next = overlay_wallpaper(self.desktop, self.wide, self.high);
        let changed = next != self.overlay_wall;
        let was_on = self.overlay_wall.is_some();
        self.overlay_wall = next;
        let now_on = next.is_some();
        unsafe {
            if was_on != now_on {
                if !self.mirror.on() {
                    if now_on {
                        let _ = self.gpu.move_to(Some(&self.target), &self.overlay_target);
                    } else {
                        let _ = self.gpu.move_to(Some(&self.overlay_target), &self.target);
                    }
                }
                if !now_on {
                    let _ = ShowWindow(self.overlay_mouse, SW_HIDE);
                    let _ = ShowWindow(self.overlay_pic, SW_HIDE);
                }
                self.place_mouse();
            }
            if let Some(wall) = next {
                let mut above = GetWindow(wall, GW_HWNDPREV).unwrap_or_default();
                while !above.is_invalid() && (above == self.overlay_pic || above == self.overlay_mouse) {
                    above = GetWindow(above, GW_HWNDPREV).unwrap_or_default();
                }
                let need_z = changed
                    || GetWindow(self.overlay_pic, GW_HWNDPREV).ok() != Some(self.overlay_mouse)
                    || GetWindow(self.overlay_pic, GW_HWNDNEXT).ok() != Some(wall)
                    || !IsWindowVisible(self.overlay_pic).as_bool();
                if need_z {
                    let flags = SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER;
                    let mouse_flags = SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
                    let anchor = if above.is_invalid() { Some(HWND_TOP) } else { Some(above) };
                    let _ = SetWindowPos(self.overlay_mouse, anchor, 0, 0, 0, 0, mouse_flags);
                    let _ = SetWindowPos(self.overlay_pic, Some(self.overlay_mouse), 0, 0, 0, 0, flags);
                }
            }
        }
    }

    fn hit_signature(rects: &[(f64, f64, f64, f64)], fullscreen: bool) -> u64 {
        let mut sig = 0xcbf29ce484222325u64;
        for &(rl, rt, rr, rb) in rects {
            for v in [rl as i32, rt as i32, rr as i32, rb as i32] {
                sig ^= v as u64;
                sig = sig.wrapping_mul(0x100000001b3);
            }
        }
        sig ^ (fullscreen as u64)
    }

    fn place_mouse(&mut self) {
        let fullscreen = self.cinema && !self.icons_visible;
        let (l, t, r, b) = if fullscreen { (0.0,0.0,self.wide as f64,self.high as f64) } else { self.scene.hit_area() };
        let (x, y) = ((l as i32).max(0), (t as i32).max(0));
        let (w, h) = ((r as i32).min(self.wide) - x, (b as i32).min(self.high) - y);
        let show = fullscreen || self.scene.has_panel();
        let flags = SWP_NOACTIVATE | if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
        let rects = if fullscreen { vec![] } else { self.scene.hit_rects() };
        self.hit_sig = Self::hit_signature(&rects, fullscreen);
        unsafe {
            let active = if self.overlay_wall.is_some() {
                let _ = ShowWindow(self.mouse, SW_HIDE);
                let _ = SetWindowPos(self.overlay_mouse, None, self.mon_pos.0 + x, self.mon_pos.1 + y, w.max(0), h.max(0), flags | SWP_NOZORDER | SWP_NOOWNERZORDER);
                self.overlay_mouse
            } else {
                let _ = ShowWindow(self.overlay_mouse, SW_HIDE);
                let _ = SetWindowPos(self.mouse, Some(HWND_TOP), self.origin.x + x, self.origin.y + y, w.max(0), h.max(0), flags);
                self.mouse
            };
            if fullscreen || rects.len() <= 1 || w <= 0 || h <= 0 {
                let _ = SetWindowRgn(active, None, false);
            } else {
                let mut combined = HRGN::default();
                for &(rl, rt, rr, rb) in &rects {
                    let (a, b, c, d) = ((rl as i32 - x).clamp(0, w), (rt as i32 - y).clamp(0, h), (rr as i32 - x).clamp(0, w), (rb as i32 - y).clamp(0, h));
                    if c > a && d > b {
                        let part = CreateRectRgn(a, b, c, d);
                        if !part.is_invalid() {
                            if combined.is_invalid() {
                                combined = part;
                            } else {
                                let _ = CombineRgn(Some(combined), Some(combined), Some(part), RGN_OR);
                                let _ = DeleteObject(part.into());
                            }
                        }
                    }
                }
                if !combined.is_invalid() {
                    if SetWindowRgn(active, Some(combined), false) == 0 {
                        let _ = DeleteObject(combined.into());
                    }
                } else {
                    let _ = SetWindowRgn(active, None, false);
                }
            }
        }
        self.corner = (x, y);
        refresh(self.desktop);
    }

    /// Full Spotify desktop video first when available; falls back to online preview
    /// for Spotify (desktop or web) and other supported music players.
    fn show_clip(&mut self) {
        let m = media::snap();
        let extras = m.spotify() || m.is_music_app() || settings::text("other_player_extras").as_deref() == Some("sim");
        let want_mirror = self.design.clip && self.motion != Motion::Still && m.id.is_some() && m.spotify();
        let want_preview = self.design.clip && self.motion != Motion::Still && m.id.is_some() && extras;
        self.mirror.set(want_mirror, want_mirror && !self.covered && (m.playing || self.mirror.on()));
        if self.covered { return }
        if m.track != self.track || m.title != self.title {
            (self.track, self.since, self.title) = (m.track, Instant::now(), m.title.clone());
            self.clip.show(&self.gpu, None);
        }
        // Prefer Spotify's full video first when using the desktop app.
        let target = if self.overlay_wall.is_some() { &self.overlay_target } else { &self.target };
        if want_mirror && self.mirror.found().is_some() {
            if self.mirror.on() {
                if self.mirror.follow() { return }
            } else {
                self.clip.show(&self.gpu, None);
                if self.mirror.open(&self.gpu, CLASS, target) { return }
            }
        }
        if self.mirror.on() { self.mirror.close(&self.gpu, target) }
        let fast_preview = settings::text("video_source").as_deref() == Some("best");
        let ready = fast_preview || !m.spotify() || self.since.elapsed() > Duration::from_secs(6);
        let url = if want_preview && ready { self.videos.get(&m) } else { None };
        if !want_preview || ready || url.is_some() || !m.playing { self.clip.show(&self.gpu, url) }
    }

    // ---------- quadros ----------

    fn frame(&mut self) {
        let elapsed = self.last.elapsed();
        let min_ms = current_pace(refresh_hz(&target_monitor().1)).1;
        if min_ms > 0 && elapsed < Duration::from_millis(min_ms as u64) { return }
        let dt = elapsed.as_secs_f64().min(0.1);
        self.last = Instant::now();
        self.frames += 1;
        // a janela Personalizar mostra a mudanca enquanto arrasta
        if self.frames.is_multiple_of(4) && !self.pressed {
            let d = Design::load();
            if d != self.design { self.design = d.clone(); self.scene.apply(&self.gpu, d); self.place_mouse(); self.show_clip() }
        }
        let playing = media::snap().playing;
        let new = self.clip.step(&self.gpu, dt, playing) | self.scene.motion_player.step(&self.gpu,dt,playing && self.motion != Motion::Still);
        self.mirror.step(dt);
        let mut p = POINT::default();
        unsafe { let _ = GetCursorPos(&mut p); }
        let lx = p.x - self.mon_pos.0;
        let ly = p.y - self.mon_pos.1;
        let inside = lx >= 0 && ly >= 0 && lx < self.wide && ly < self.high;
        let at = |v: i32, n: i32| if inside { v as f64 * 2.0 / n as f64 - 1.0 } else { 0.0 };
        let force = match self.motion { Motion::Strong => 2.2, Motion::Still => 0.0, _ => 1.0 };
        let beat = self.pulse.step(dt);

        let cinema = self.mirror.on() || (self.design.clip && self.clip.image().is_some());
        #[cfg(debug_assertions)]
        let cinema = self.test_cinema.unwrap_or(cinema);
        if cinema != self.cinema {
            self.cinema = cinema;
            self.icons_visible = false;
            self.layers(); self.place_mouse();
        }
        let clip = self.clip.image().filter(|_| self.design.clip);
        self.scene.step(dt, at(lx, self.wide), at(ly, self.high), force, beat, self.mirror.on() || clip.is_some());
        let cover = if self.mirror.on() { Cover::Behind }
            else if let Some((t,a)) = clip { Cover::Clip(t,a) }
            else if self.design.scenery == Scenery::Original && (self.wallpaper_live || self.overlay_wall.is_some()) { Cover::Wallpaper }
            else { Cover::None };
        match self.scene.draw(&self.gpu, cover, None, new) {
            Ok(false) => {}
            r => {
                if let Some(f) = self.photo.take() && let Ok(p) = self.gpu.photo() { let _ = std::fs::write(f, p.px); }
                if let Err(e) = r.and_then(|_| self.gpu.show()) { log(&format!("backdrop {:?}", e.code())); unsafe { PostQuitMessage(0) } } // a placa de video reiniciou: o widget abre outro
                self.count += 1;
            }
        }
    }

    /// Duas vezes por segundo: coberto por janelas? configuracao mudou? o widget ainda esta aberto?
    fn check(&mut self) {
        unsafe {
            let (mon, _) = target_monitor();
            if WaitForSingleObject(self.parent, 0) != WAIT_TIMEOUT || Motion::load() == Motion::Off || !IsWindow(Some(self.host)).as_bool() || (mon.right - mon.left, mon.bottom - mon.top) != (self.wide, self.high) || (mon.left, mon.top) != self.mon_pos || main_dpi() != self.scale { return PostQuitMessage(0) }
        }
        // The shell can recreate or re-show its icon list while the clip is active.
        // Reconcile on the existing timer, including when another window covers us.
        if self.cinema && !self.icons_visible { self.layers(); }
        self.place_picture();
        self.sync_overlay();
        self.wallpaper_live = live_wallpaper(self.desktop,self.wide,self.high);
        let covered = !self.seen();
        if covered != self.covered {
            (self.covered, self.last) = (covered, Instant::now());
            if covered { self.clip.step(&self.gpu, 0.0, false); }
            self.show_clip();
            unsafe { if covered { let _ = KillTimer(Some(self.mouse), FRAME); } else { SetTimer(Some(self.mouse), FRAME, frame_ms(), None); } }
        } else if !covered && self.ticks.is_multiple_of(8) {
            unsafe { SetTimer(Some(self.mouse), FRAME, frame_ms(), None); }
        }
        let playing = media::snap().playing;
        self.pulse.run(!covered && self.scene.has_fx() && playing && self.motion != Motion::Still); // sem musica, ninguem le o som
        if covered { return }
        if self.notice_pending && self.scene.has_panel() {
            self.notice_pending = false;
            settings::set("v2_notice", Some("1"));
            self.scene.toast_many(vec![
                t("New: Lyrics, Motion, Tunnel", "Novo: Letras, Capa, Túnel").into(),
                t("Off by default in Customize", "Desligados em Personalizar").into(),
                t("Lyrics & motion go online", "Letras e capa usam internet").into(),
            ]);
        }
        self.motion = Motion::load();
        self.show_clip();
        self.scene.show_time();
        if !self.pressed && !(self.cinema && !self.icons_visible) {
            let rects = self.scene.hit_rects();
            let sig = Self::hit_signature(&rects, false);
            let (l, t, r, b) = self.scene.hit_area();
            let (nx, ny) = ((l as i32).max(0), (t as i32).max(0));
            let (nw, nh) = ((r as i32).min(self.wide) - nx, (b as i32).min(self.high) - ny);
            let mut wr = RECT::default();
            let active = self.active_mouse();
            if sig != self.hit_sig || unsafe { GetWindowRect(active, &mut wr) }.is_ok()
                && (((wr.right - wr.left) - nw).abs() > 8 || ((wr.bottom - wr.top) - nh).abs() > 8
                    || (nx - self.corner.0).abs() > 8 || (ny - self.corner.1).abs() > 8)
            {
                self.place_mouse();
            }
        }
        self.ticks += 1;
        if self.ticks.is_multiple_of(2) { self.scene.show_clock() }
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
            let at = WindowFromPoint(p);
            if !self.pressed && !media::testing() && at != self.mouse && at != self.overlay_mouse { self.scene.hover(None); }
        }
    }

    /// Alguma parte do monitor ainda mostra a area de trabalho?
    fn seen(&self) -> bool {
        if let Some(f) = self.forced { return f }
        unsafe {
            // bloqueado, a area de trabalho em uso e outra: ninguem ve
            let Ok(d) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_SWITCHDESKTOP) else { return false };
            let _ = CloseDesktop(d);
            (0..54).any(|i| {
                let (x, y) = (i % 9, i / 9);
                let h = WindowFromPoint(POINT {
                    x: self.mon_pos.0 + (2 * x + 1) * self.wide / 18,
                    y: self.mon_pos.1 + (2 * y + 1) * (self.high - 40) / 12,
                });
                if h.is_invalid() { return false }
                let root = GetAncestor(h, GA_ROOT);
                root == self.desktop
                    || self.overlay_wall.is_some_and(|w| root == w)
                    || root == self.overlay_pic
                    || root == self.overlay_mouse
            })
        }
    }

    /// Comandos dos testes, pela entrada padrao.
    fn test(&mut self, line: String) {
        match line.as_str() {
            #[cfg(debug_assertions)]
            "cinema-on" => self.test_cinema = Some(true),
            #[cfg(debug_assertions)]
            "cinema-off" => self.test_cinema = Some(false),
            #[cfg(debug_assertions)]
            "cinema-panic" => panic!("synthetic backdrop panic"),
            "ver" => self.forced = Some(true),
            "cobrir" => self.forced = Some(false),
            "quadros" => { println!("QUADROS {:.1}", self.count as f64 / self.counted.elapsed().as_secs_f64()); (self.count, self.counted) = (0, Instant::now()) }
            "pontos" => println!("PONTOS {},{} {}", self.corner.0, self.corner.1, self.scene.spots()),
            "estado" => { let m = media::snap(); println!("ESTADO {} | tocando {} | aleatorio {} | repetir {:?} | parte {:.2} | espelho {} | previa {:?} | coberto {}", m.title, m.playing, m.shuffle, m.repeat, m.part(), self.mirror.on(), self.clip.image().map(|i| (i.0.w, i.0.h, i.1)), self.covered) }
            l => if let Some(f) = l.strip_prefix("foto ") { self.photo = Some(f.into()); self.scene.move_to(self.scene.centre) },
        }
    }
}
