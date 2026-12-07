//! 窗口与托盘：设置窗口、胶囊浮层（hud）、候选面板（pick）
use crate::settings::{Channel, Settings};
use crate::AppState;
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, Monitor, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const TRAY: &[u8] = include_bytes!("../icons/tray.png");
const HUD_W: f64 = 680.0;
const HUD_H: f64 = 120.0;
const PICK_W: f64 = 520.0;
const CHIP_W: f64 = 152.0;
const CHIP_H: f64 = 34.0;

static HUD_TOKEN: AtomicU64 = AtomicU64::new(0);
/// 候选面板锚点（统一坐标空间：macOS 逻辑点 / Windows 物理像素）
static PICK_ANCHOR: Mutex<Option<Anchor>> = Mutex::new(None);

#[derive(Clone, Copy)]
struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
}

#[derive(Clone, Copy)]
struct Anchor {
    caret: Option<(f64, f64, f64, f64)>,
    area: Area,
    secure: bool,
    layout: PickLayout,
}

#[derive(Clone, Copy, PartialEq)]
enum PickLayout {
    Chip,
    List(f64),
}

impl PickLayout {
    fn for_rows(expanded: bool, rows: usize) -> Self {
        if expanded { Self::List(92.0 + rows as f64 * 48.0) } else { Self::Chip }
    }

    fn size(self) -> (f64, f64) {
        match self { Self::Chip => (CHIP_W, CHIP_H), Self::List(h) => (PICK_W, h) }
    }
}

fn work_area(m: &Monitor) -> Area {
    let wa = m.work_area();
    let s = m.scale_factor();
    let k = if cfg!(target_os = "macos") { s } else { 1.0 };
    Area {
        x: wa.position.x as f64 / k,
        y: wa.position.y as f64 / k,
        w: wa.size.width as f64 / k,
        h: wa.size.height as f64 / k,
        scale: s,
    }
}

/// 统一坐标空间下的尺寸换算：macOS 用逻辑点，Windows 用物理像素
fn units(a: &Area, logical: f64) -> f64 {
    if cfg!(target_os = "macos") { logical } else { logical * a.scale }
}

fn set_pos<R: Runtime>(w: &WebviewWindow<R>, x: f64, y: f64) {
    let _ = if cfg!(target_os = "macos") {
        w.set_position(tauri::LogicalPosition::new(x, y))
    } else {
        w.set_position(tauri::PhysicalPosition::new(x.round() as i32, y.round() as i32))
    };
}

/// macOS 逻辑点；Windows 用物理像素向上取整。否则 120% 缩放下 WebView 客户区比内容小一截
fn set_client<R: Runtime>(w: &WebviewWindow<R>, a: &Area, logical_w: f64, logical_h: f64) {
    let _ = if cfg!(target_os = "macos") {
        w.set_size(LogicalSize::new(logical_w, logical_h))
    } else {
        w.set_size(tauri::PhysicalSize::new(
            (logical_w * a.scale).ceil() as u32,
            (logical_h * a.scale).ceil() as u32,
        ))
    };
}

fn cursor_area<R: Runtime>(app: &AppHandle<R>) -> Option<Area> {
    let p = app.cursor_position().ok();
    let m = p
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())?;
    Some(work_area(&m))
}

fn overlay<R: Runtime>(app: &AppHandle<R>, label: &str, w: f64, h: f64) -> tauri::Result<WebviewWindow<R>> {
    WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .initialization_script(format!("window.__VK_VIEW = {label:?};"))
        .title(label)
        .transparent(true)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .visible(false)
        .focused(false)
        .focusable(false)
        .visible_on_all_workspaces(true)
        .inner_size(w, h)
        .build()
}

pub fn create_overlays<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    overlay(app, "hud", HUD_W, HUD_H)?.set_ignore_cursor_events(true)?;
    Ok(())
}

/// 候选面板只在多渠道模式下常驻，其他模式销毁以释放 WebView 内存
pub fn sync_pick<R: Runtime>(app: &AppHandle<R>, need: bool) {
    match app.get_webview_window("pick") {
        Some(w) if !need && !w.is_visible().unwrap_or(false) => {
            destroy_pick(&w);
        }
        None if need => {
            // 异步创建：同步命令里建窗口在 Windows 上会死锁
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let Ok(pick) = overlay(&app, "pick", CHIP_W, CHIP_H) else { return };
                #[cfg(target_os = "macos")]
                panel::convert(&pick);
                #[cfg(not(target_os = "macos"))]
                let _ = pick;
            });
        }
        _ => {}
    }
}

fn destroy_pick<R: Runtime>(w: &WebviewWindow<R>) {
    #[cfg(target_os = "macos")]
    panel::restore(w);
    let _ = w.destroy();
}

pub fn show_settings<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let b = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .initialization_script("window.__VK_VIEW = \"settings\";")
        .title("VoiceKey 设置")
        .inner_size(860.0, 600.0)
        .resizable(false)
        .maximizable(false)
        .center();
    #[cfg(target_os = "macos")]
    let b = b.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
    let built = b.build();
    if let Ok(w) = built {
        let _ = w.set_focus();
    }
}

fn current_channel<R: Runtime>(app: &AppHandle<R>) -> Channel {
    app.state::<AppState>().settings.read().unwrap().channel
}

/// 胶囊浮层：state = listen | wait | error | info
pub fn hud<R: Runtime>(app: &AppHandle<R>, state: &str, text: &str, ch: Channel) {
    HUD_TOKEN.fetch_add(1, Ordering::Relaxed);
    let _ = app.emit_to("hud", "hud", json!({ "state": state, "text": text, "channel": ch }));
    let Some(w) = app.get_webview_window("hud") else { return };
    if !w.is_visible().unwrap_or(false) {
        if let Some(a) = cursor_area(app) {
            let (ww, hh) = (units(&a, HUD_W), units(&a, HUD_H));
            set_client(&w, &a, HUD_W, HUD_H);
            set_pos(&w, a.x + (a.w - ww) / 2.0, a.y + a.h - hh - units(&a, 24.0));
        }
        let _ = w.show();
    }
}

pub fn hud_error<R: Runtime>(app: &AppHandle<R>, msg: &str) {
    hud(app, "error", msg, current_channel(app));
    hud_hide(app, 2500);
}

pub fn hud_hide<R: Runtime>(app: &AppHandle<R>, delay_ms: u64) {
    let token = HUD_TOKEN.load(Ordering::Relaxed);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        if HUD_TOKEN.load(Ordering::Relaxed) != token {
            return;
        }
        let _ = app.emit_to("hud", "hud", json!({ "state": "hidden" }));
        tokio::time::sleep(Duration::from_millis(160)).await;
        if HUD_TOKEN.load(Ordering::Relaxed) == token {
            if let Some(w) = app.get_webview_window("hud") {
                let _ = w.hide();
            }
        }
    });
}

fn caret_in_space<R: Runtime>(app: &AppHandle<R>, r: voicekey_platform::Rect) -> Option<((f64, f64, f64, f64), Area)> {
    let mons = app.available_monitors().ok()?;
    mons.iter().find_map(|m| {
        let s = m.scale_factor();
        let (px, py) = (m.position().x as f64, m.position().y as f64);
        let (pw, ph) = (m.size().width as f64, m.size().height as f64);
        let (bx, by, bw, bh) = if r.physical { (px, py, pw, ph) } else { (px / s, py / s, pw / s, ph / s) };
        let inside = r.x >= bx && r.x < bx + bw && r.y >= by && r.y < by + bh;
        inside.then(|| ((r.x, r.y, r.w, r.h), work_area(m)))
    })
}

fn pick_rect(a: &Anchor) -> (f64, f64, f64, f64) {
    let ar = &a.area;
    let gap = units(ar, 6.0);
    let (width, height) = a.layout.size();
    let pw = cap_len(units(ar, width), ar.w, gap);
    let ph = cap_len(units(ar, height), ar.h, gap);
    let (x, y) = match a.caret {
        Some((cx, cy, _, chh)) => {
            let above = cy - ph - gap;
            (cx - units(ar, 40.0), if above >= ar.y { above } else { cy + chh + gap })
        }
        None => (ar.x + (ar.w - pw) / 2.0, ar.y + ar.h - ph - units(ar, 120.0)),
    };
    let x = clamp_axis(x, ar.x + gap, ar.x + ar.w - pw - gap);
    let y = clamp_axis(y, ar.y + gap, ar.y + ar.h - ph - gap);
    let scale = units(ar, 1.0);
    (x, y, pw / scale, ph / scale)
}

fn place_pick<R: Runtime>(w: &WebviewWindow<R>, a: &Anchor) {
    let (x, y, width, height) = pick_rect(a);
    set_client(w, &a.area, width, height);
    set_pos(w, x, y);
}

/// `f64::clamp` 在 min > max 时 panic。面板比屏幕还宽/高时上界可能小于下界。
fn clamp_axis(v: f64, min: f64, max: f64) -> f64 {
    v.clamp(min, max.max(min))
}

fn cap_len(requested: f64, area: f64, gap: f64) -> f64 {
    requested.min((area - gap * 2.0).max(1.0)).max(1.0)
}

pub fn pick_show<R: Runtime>(app: &AppHandle<R>, caret: Option<voicekey_platform::Rect>, secure: bool, expanded: bool, rows: usize) {
    let (caret, area) = match caret.and_then(|r| caret_in_space(app, r)) {
        Some((c, a)) => (Some(c), a),
        None => match cursor_area(app) {
            Some(a) => (None, a),
            None => return,
        },
    };
    *PICK_ANCHOR.lock().unwrap() = Some(Anchor { caret, area, secure, layout: PickLayout::for_rows(expanded, rows) });
    present_pick(app);
}

/// 窗口是异步预建的；页面加载较晚时也能拿到这一轮的锚点。
pub fn present_pick<R: Runtime>(app: &AppHandle<R>) { apply_pick_layout(app, true); }

fn apply_pick_layout<R: Runtime>(app: &AppHandle<R>, show: bool) {
    let Some(a) = *PICK_ANCHOR.lock().unwrap() else { return };
    let Some(w) = app.get_webview_window("pick") else { return };
    let focus = a.secure && matches!(a.layout, PickLayout::List(_));
    // 无边框窗口也受 Windows 默认最小跟踪高度限制；显式放开才能缩到胶囊的真实尺寸。
    #[cfg(windows)]
    if matches!(a.layout, PickLayout::Chip) { let _ = w.set_min_size(Some(LogicalSize::new(1.0, 1.0))); }
    place_pick(&w, &a);
    #[cfg(target_os = "macos")]
    panel::set_keyable(&w, focus);
    if show && !w.is_visible().unwrap_or(false) { let _ = w.show(); }
    #[cfg(not(target_os = "macos"))]
    if focus { let _ = w.set_focus(); }
}

pub fn pick_expand<R: Runtime>(app: &AppHandle<R>, expanded: bool, rows: usize) {
    if let Some(a) = PICK_ANCHOR.lock().unwrap().as_mut() {
        a.layout = PickLayout::for_rows(expanded, rows);
    }
    apply_pick_layout(app, false);
}

/// 只有展开列表才接受内容高度；不让迟到的回报或重复的 resize 放大胶囊。
pub fn pick_resize<R: Runtime>(app: &AppHandle<R>, height: f64) {
    if !height.is_finite() || height < 1.0 { return; }
    let a = {
        let mut g = PICK_ANCHOR.lock().unwrap();
        let Some(a) = g.as_mut() else { return };
        if !matches!(a.layout, PickLayout::List(h) if h != height) { return; }
        a.layout = PickLayout::List(height);
        *a
    };
    if let Some(w) = app.get_webview_window("pick") { place_pick(&w, &a); }
}

pub fn pick_hide<R: Runtime>(app: &AppHandle<R>) {
    *PICK_ANCHOR.lock().unwrap() = None;
    let Some(w) = app.get_webview_window("pick") else { return };
    #[cfg(target_os = "macos")]
    panel::set_keyable(&w, false);
    // 挑选途中切走了多渠道：收起即销毁
    if current_channel(app) == Channel::All {
        let _ = w.hide();
    } else {
        destroy_pick(&w);
    }
}

fn tray_menu<R: Runtime>(app: &AppHandle<R>, s: &Settings, paused: bool) -> tauri::Result<Menu<R>> {
    let head = if paused {
        "已暂停监听".to_string()
    } else {
        let tap = s.tap_shortcut.as_ref().map(|t| format!(" 或点按 {}", t.title())).unwrap_or_default();
        format!("长按 {}{} 说话", s.hold_name(), tap)
    };
    let mut items: Vec<Box<dyn IsMenuItem<R>>> = vec![
        Box::new(MenuItem::with_id(app, "head", head, false, None::<&str>)?),
        Box::new(PredefinedMenuItem::separator(app)?),
    ];
    for c in Channel::available() {
        let id = format!("ch:{}", serde_json::to_value(c)?.as_str().unwrap_or(""));
        items.push(Box::new(CheckMenuItem::with_id(app, id, c.title(), true, s.channel == c, None::<&str>)?));
    }
    items.push(Box::new(PredefinedMenuItem::separator(app)?));
    items.push(Box::new(CheckMenuItem::with_id(app, "pause", "暂停监听", true, paused, None::<&str>)?));
    if let Some(v) = crate::update::available() {
        items.push(Box::new(MenuItem::with_id(app, "update", format!("更新到 v{v} 并重启"), true, None::<&str>)?));
    } else if crate::update::downloading() {
        items.push(Box::new(MenuItem::with_id(app, "update", "正在下载更新…", false, None::<&str>)?));
    }
    items.push(Box::new(MenuItem::with_id(app, "settings", "设置…", true, Some("CmdOrCtrl+,"))?));
    items.push(Box::new(PredefinedMenuItem::separator(app)?));
    items.push(Box::new(MenuItem::with_id(app, "quit", "退出 VoiceKey", true, Some("CmdOrCtrl+Q"))?));
    let refs: Vec<&dyn IsMenuItem<R>> = items.iter().map(|b| b.as_ref()).collect();
    Menu::with_items(app, &refs)
}

fn tray_icon<R: Runtime>(app: &AppHandle<R>) -> Option<Image<'static>> {
    if cfg!(target_os = "macos") {
        Image::from_bytes(TRAY).ok()
    } else {
        app.default_window_icon().map(|i| i.clone().to_owned())
    }
}

pub fn build_tray<R: Runtime>(app: &AppHandle<R>, s: &Settings) -> tauri::Result<()> {
    let mut b = TrayIconBuilder::with_id("main")
        .menu(&tray_menu(app, s, false)?)
        .show_menu_on_left_click(true)
        .icon_as_template(true)
        .tooltip("VoiceKey")
        .on_menu_event(|app, ev| crate::tray_event(app, ev.id().as_ref()));
    if let Some(i) = tray_icon(app) {
        b = b.icon(i);
    }
    let _tray = b.build(app)?;
    #[cfg(target_os = "macos")]
    if !s.show_tray_icon {
        _tray.set_visible(false)?;
    }
    Ok(())
}

pub fn refresh_tray<R: Runtime>(app: &AppHandle<R>, s: &Settings, paused: bool) {
    if let (Some(t), Ok(m)) = (app.tray_by_id("main"), tray_menu(app, s, paused)) {
        let _ = t.set_menu(Some(m));
    }
}

#[cfg(target_os = "macos")]
pub fn sync_tray_visibility<R: Runtime>(app: &AppHandle<R>) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(tray) = handle.tray_by_id("main") {
            // 在主线程读取最新值，避免较早排队的设置更新覆盖当前选择。
            let visible = handle.state::<AppState>().settings.read().unwrap().show_tray_icon;
            let _ = tray.set_visible(visible);
        }
    });
}

/// macOS：候选面板换成不激活应用的 NSPanel。需要接收按键时（安全输入）成为 key window，
/// 键盘事件直达面板而前台应用保持激活；其余时候不抢键盘。
#[cfg(target_os = "macos")]
mod panel {
    use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
    use objc2::{msg_send, sel};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use tauri::{Runtime, WebviewWindow};

    static KEYABLE: AtomicBool = AtomicBool::new(false);

    pub fn set_keyable<R: Runtime>(w: &WebviewWindow<R>, allow: bool) {
        if KEYABLE.swap(allow, Ordering::Relaxed) && !allow {
            let panel = w.clone();
            let _ = w.run_on_main_thread(move || {
                if let Ok(ptr) = panel.ns_window() {
                    unsafe {
                        let obj = &*(ptr as *mut AnyObject);
                        let key: Bool = msg_send![obj, isKeyWindow];
                        if key.as_bool() { let _: () = msg_send![obj, resignKeyWindow]; }
                    }
                }
            });
        }
    }
    /// 换类前的原始 isa（WebKit 已在其上注册 KVO），销毁前必须换回，否则移除观察者抛 NSException 闪退
    static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
    const NONACTIVATING: usize = 1 << 7;

    extern "C" {
        fn object_setClass(obj: *mut AnyObject, cls: *const AnyClass) -> *const AnyClass;
    }

    extern "C-unwind" fn can_key(_: &AnyObject, _: Sel) -> Bool {
        Bool::new(KEYABLE.load(Ordering::Relaxed))
    }

    extern "C-unwind" fn no(_: &AnyObject, _: Sel) -> Bool {
        Bool::NO
    }

    fn class() -> &'static AnyClass {
        if let Some(c) = AnyClass::get(c"VKPanel") {
            return c;
        }
        let mut b = ClassBuilder::new(c"VKPanel", AnyClass::get(c"NSPanel").unwrap()).unwrap();
        unsafe {
            b.add_method(sel!(canBecomeKeyWindow), can_key as extern "C-unwind" fn(_, _) -> _);
            b.add_method(sel!(canBecomeMainWindow), no as extern "C-unwind" fn(_, _) -> _);
        }
        b.register()
    }

    pub fn convert<R: Runtime>(w: &WebviewWindow<R>) {
        let Ok(ptr) = w.ns_window() else { return };
        let ptr = ptr as usize;
        let _ = w.run_on_main_thread(move || unsafe {
            let obj = ptr as *mut AnyObject;
            ORIGINAL.store(object_setClass(obj, class()) as usize, Ordering::Relaxed);
            let o = &*obj;
            let mask: usize = msg_send![o, styleMask];
            let _: () = msg_send![o, setStyleMask: mask | NONACTIVATING];
            let _: () = msg_send![o, setHidesOnDeactivate: Bool::NO];
            let _: () = msg_send![o, setHasShadow: Bool::NO];
        });
    }

    /// destroy 走事件循环代理，排在本任务之后执行
    pub fn restore<R: Runtime>(w: &WebviewWindow<R>) {
        let Ok(ptr) = w.ns_window() else { return };
        let ptr = ptr as usize;
        let _ = w.run_on_main_thread(move || unsafe {
            let cls = ORIGINAL.swap(0, Ordering::Relaxed);
            if cls != 0 {
                object_setClass(ptr as *mut AnyObject, cls as *const AnyClass);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{cap_len, clamp_axis, pick_rect, units, Anchor, Area, PickLayout};

    #[test]
    fn first_native_size_matches_the_start_preference() {
        assert_eq!(PickLayout::for_rows(false, 8).size(), (152.0, 34.0));
        assert_eq!(PickLayout::for_rows(true, 8).size(), (520.0, 476.0));
    }

    #[test]
    fn chip_and_list_use_different_native_bounds_at_any_scale() {
        for scale in [1.0, 1.25, 2.0] {
            let area = Area { x: -1920.0, y: 25.0, w: 1920.0, h: 1000.0, scale };
            for caret in [None, Some((-1920.0, 25.0, 2.0, 20.0)), Some((-10.0, 990.0, 2.0, 22.0))] {
                let mut a = Anchor { caret, area, secure: false, layout: PickLayout::Chip };
                for (layout, expected) in [(PickLayout::Chip, (152.0, 34.0)), (PickLayout::List(280.0), (520.0, 280.0)), (PickLayout::Chip, (152.0, 34.0))] {
                    a.layout = layout;
                    let (x, y, w, h) = pick_rect(&a);
                    assert_eq!((w, h), expected);
                    assert!(x >= area.x && x + units(&area, w) <= area.x + area.w);
                    assert!(y >= area.y && y + units(&area, h) <= area.y + area.h);
                }
            }
        }
    }

    #[test]
    fn clamp_axis_when_panel_exceeds_work_area() {
        // 旧代码上界只 max(ar.y)，下界是 ar.y + gap，面板超高时 min > max。
        let ar_y = 25.0;
        let gap = 6.0;
        let min_y = ar_y + gap;
        let max_y = ar_y;
        assert!(min_y > max_y);
        assert_eq!(clamp_axis(10.0, min_y, max_y), min_y);
    }

    #[test]
    fn cap_len_keeps_panel_inside_work_area() {
        let ar_y = 25.0;
        let area = 800.0;
        let gap = 6.0;
        let ph = cap_len(1400.0, area, gap);
        assert!(ar_y + area - ph - gap >= ar_y + gap);
        assert!(ph + gap * 2.0 <= area + f64::EPSILON);
    }
}
