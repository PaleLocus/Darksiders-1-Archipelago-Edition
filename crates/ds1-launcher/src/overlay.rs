use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedKind {
    ItemReceived,
    ItemSent,
    Hint,
    Info,
    Error,
}

impl FeedKind {
    fn color_rgb(self) -> u32 {
        // Win32 COLORREF is 0x00BBGGRR
        match self {
            FeedKind::ItemReceived => 0x0070_C476, // emerald green
            FeedKind::ItemSent => 0x006D_C4F2,     // molten gold
            FeedKind::Hint => 0x003D_9FE6,         // ember amber
            FeedKind::Info => 0x00D1_DFE8,         // bone ivory
            FeedKind::Error => 0x002C_3ADA,        // crimson bright
        }
    }
}

#[derive(Debug, Clone)]
pub struct FeedEntry {
    pub text: String,
    pub kind: FeedKind,
    pub at: Instant,
}

#[derive(Debug, Clone)]
pub struct DebugSnapshot {
    pub ap_state: String,
    pub core_state: String,
    pub build_id: String,
    pub hooks_status: String,
    pub base_addr: String,
    pub in_game: bool,
    pub souls: u32,
    pub kills: u32,
    pub kills_next_target: Option<u32>,
    pub chests: u32,
    pub artifacts: u32,
    pub last_event: String,
}

impl Default for DebugSnapshot {
    fn default() -> Self {
        Self {
            ap_state: "Disconnected".into(),
            core_state: "Offline".into(),
            build_id: "cs:4334".into(),
            hooks_status: "pending".into(),
            base_addr: "-".into(),
            in_game: false,
            souls: 0,
            kills: 0,
            kills_next_target: None,
            chests: 0,
            artifacts: 0,
            last_event: "waiting...".into(),
        }
    }
}

struct SharedState {
    visible: bool,
    show_debug: bool,
    repositioning: bool,
    pos_x: i32,
    pos_y: i32,
    saved_pos: Option<(i32, i32)>,
    shutdown: bool,
    entries: VecDeque<FeedEntry>,
    debug: DebugSnapshot,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            visible: true,
            show_debug: true,
            repositioning: false,
            pos_x: 18,
            pos_y: 18,
            saved_pos: None,
            shutdown: false,
            entries: VecDeque::with_capacity(12),
            debug: DebugSnapshot::default(),
        }
    }
}

#[derive(Clone)]
pub struct OverlayHandle {
    state: Arc<Mutex<SharedState>>,
}

impl OverlayHandle {
    pub fn spawn() -> Self {
        let state = Arc::new(Mutex::new(SharedState::default()));
        let worker_state = state.clone();
        #[cfg(windows)]
        thread::spawn(move || win32::run_overlay_loop(worker_state));
        #[cfg(not(windows))]
        let _ = worker_state;
        Self { state }
    }

    pub fn push(&self, kind: FeedKind, text: impl Into<String>) {
        if let Ok(mut s) = self.state.lock() {
            let msg = text.into();
            s.debug.last_event = msg.chars().take(64).collect();
            if s.entries.len() >= 10 {
                s.entries.pop_front();
            }
            s.entries.push_back(FeedEntry {
                text: msg,
                kind,
                at: Instant::now(),
            });
        }
    }

    pub fn set_visible(&self, visible: bool) {
        if let Ok(mut s) = self.state.lock() {
            s.visible = visible;
        }
    }

    pub fn is_visible(&self) -> bool {
        self.state.lock().map(|s| s.visible).unwrap_or(false)
    }

    pub fn set_show_debug(&self, show: bool) {
        if let Ok(mut s) = self.state.lock() {
            s.show_debug = show;
        }
    }

    pub fn is_debug_shown(&self) -> bool {
        self.state.lock().map(|s| s.show_debug).unwrap_or(false)
    }

    pub fn set_pos(&self, x: i32, y: i32) {
        if let Ok(mut s) = self.state.lock() {
            s.pos_x = x.max(0);
            s.pos_y = y.max(0);
        }
    }

    pub fn set_repositioning(&self, active: bool) {
        if let Ok(mut s) = self.state.lock() {
            s.repositioning = active;
        }
    }

    pub fn is_repositioning(&self) -> bool {
        self.state.lock().map(|s| s.repositioning).unwrap_or(false)
    }

    pub fn take_saved_pos(&self) -> Option<(i32, i32)> {
        self.state.lock().ok().and_then(|mut s| s.saved_pos.take())
    }

    pub fn update_debug(&self, f: impl FnOnce(&mut DebugSnapshot)) {
        if let Ok(mut s) = self.state.lock() {
            f(&mut s.debug);
        }
    }

    pub fn shutdown(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.shutdown = true;
        }
    }
}

#[cfg(windows)]
mod win32 {
    use super::{FeedKind, SharedState};
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, Instant};

    type Hwnd = *mut c_void;
    type Hdc = *mut c_void;
    type Hmodule = *mut c_void;
    type Hbrush = *mut c_void;
    type Hfont = *mut c_void;
    type Hpen = *mut c_void;
    type Hgdiobj = *mut c_void;

    const WS_POPUP: u32 = 0x8000_0000;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    const LWA_ALPHA: u32 = 0x0000_0002;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const SW_HIDE: i32 = 0;
    const PM_REMOVE: u32 = 1;
    const WM_DESTROY: u32 = 0x0002;
    const TRANSPARENT_BK: i32 = 1;
    const FW_SEMIBOLD: i32 = 600;
    const FW_NORMAL: i32 = 400;
    const DEFAULT_CHARSET: u32 = 1;
    const CLEARTYPE_QUALITY: u32 = 5;
    const DT_LEFT: u32 = 0x00;
    const DT_RIGHT: u32 = 0x02;
    const DT_SINGLELINE: u32 = 0x20;
    const DT_END_ELLIPSIS: u32 = 0x8000;
    const PS_SOLID: i32 = 0;
    const VK_F8: i32 = 0x77;
    const VK_F9: i32 = 0x78;
    const VK_F10: i32 = 0x79;
    const VK_RETURN: i32 = 0x0D;
    const VK_LEFT: i32 = 0x25;
    const VK_UP: i32 = 0x26;
    const VK_RIGHT: i32 = 0x27;
    const VK_DOWN: i32 = 0x28;
    const VK_SHIFT: i32 = 0x10;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const OVERLAY_W: i32 = 460;
    const OVERLAY_MAX_H: i32 = 320;
    const MSG_LIFETIME_SECS: u64 = 12;

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: extern "system" fn(Hwnd, u32, usize, isize) -> isize,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: Hmodule,
        h_icon: *mut c_void,
        h_cursor: *mut c_void,
        hbr_background: Hbrush,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> Hmodule;
        fn RegisterClassW(wc: *const WndClassW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: Hwnd,
            menu: *mut c_void,
            inst: Hmodule,
            param: *mut c_void,
        ) -> Hwnd;
        fn DestroyWindow(hwnd: Hwnd) -> i32;
        fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
        fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize;
        fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn SetLayeredWindowAttributes(hwnd: Hwnd, cr_key: u32, alpha: u8, flags: u32) -> i32;
        fn GetDC(hwnd: Hwnd) -> Hdc;
        fn ReleaseDC(hwnd: Hwnd, hdc: Hdc) -> i32;
        fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
        fn DeleteDC(hdc: Hdc) -> i32;
        fn CreateCompatibleBitmap(hdc: Hdc, w: i32, h: i32) -> Hgdiobj;
        fn SelectObject(hdc: Hdc, obj: Hgdiobj) -> Hgdiobj;
        fn DeleteObject(obj: Hgdiobj) -> i32;
        fn BitBlt(
            dst: Hdc,
            dx: i32,
            dy: i32,
            w: i32,
            h: i32,
            src: Hdc,
            sx: i32,
            sy: i32,
            rop: u32,
        ) -> i32;
        fn CreateSolidBrush(color: u32) -> Hbrush;
        fn CreatePen(style: i32, width: i32, color: u32) -> Hpen;
        fn FillRect(hdc: Hdc, rc: *const Rect, brush: Hbrush) -> i32;
        fn Rectangle(hdc: Hdc, l: i32, t: i32, r: i32, b: i32) -> i32;
        fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
        fn SetTextColor(hdc: Hdc, color: u32) -> u32;
        fn CreateFontW(
            h: i32,
            w: i32,
            esc: i32,
            orient: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strike: u32,
            charset: u32,
            out_prec: u32,
            clip_prec: u32,
            quality: u32,
            pitch: u32,
            face: *const u16,
        ) -> Hfont;
        fn DrawTextW(hdc: Hdc, text: *const u16, len: i32, rc: *mut Rect, fmt: u32) -> i32;
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }

    extern "system" fn wnd_proc(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize {
        if msg == WM_DESTROY {
            return 0;
        }
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn draw_text(hdc: Hdc, text: &str, left: i32, top: i32, right: i32, bottom: i32, color: u32) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut rc = Rect { left, top, right, bottom };
        unsafe {
            SetTextColor(hdc, color);
            DrawTextW(
                hdc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut rc,
                DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }
    }

    fn draw_text_right(hdc: Hdc, text: &str, left: i32, top: i32, right: i32, bottom: i32, color: u32) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut rc = Rect { left, top, right, bottom };
        unsafe {
            SetTextColor(hdc, color);
            DrawTextW(
                hdc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut rc,
                DT_RIGHT | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }
    }

    pub fn run_overlay_loop(state: Arc<Mutex<SharedState>>) {
        let class_name = to_wide("DS1APOverlayWindow");
        let title = to_wide("DS1 AP Overlay");
        let font_face = to_wide("Segoe UI");
        let hinst = unsafe { GetModuleHandleW(ptr::null()) };
        let wc = WndClassW {
            style: 0,
            lpfn_wnd_proc: wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: ptr::null_mut(),
            h_cursor: ptr::null_mut(),
            hbr_background: ptr::null_mut(),
            lpsz_menu_name: ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
        };
        unsafe { RegisterClassW(&wc) };

        let (init_x, init_y) = state.lock().map(|s| (s.pos_x, s.pos_y)).unwrap_or((18, 18));
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                init_x,
                init_y,
                OVERLAY_W,
                120,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null_mut(),
            )
        };
        if hwnd.is_null() {
            return;
        }
        unsafe {
            SetLayeredWindowAttributes(hwnd, 0, 242, LWA_ALPHA);
        }

        let font_title = unsafe {
            CreateFontW(-14, 0, 0, 0, FW_SEMIBOLD, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, font_face.as_ptr())
        };
        let font_body = unsafe {
            CreateFontW(-13, 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, font_face.as_ptr())
        };
        let bg_brush = unsafe { CreateSolidBrush(0x000F_0C0E) }; // obsidian
        let header_brush = unsafe { CreateSolidBrush(0x0018_1316) };
        let accent_brush = unsafe { CreateSolidBrush(0x001F_22B2) }; // blood crimson
        let gold_brush = unsafe { CreateSolidBrush(0x006D_C4F2) };
        let border_pen = unsafe { CreatePen(PS_SOLID, 1, 0x0030_344C) };

        let mut last_f8 = false;
        let mut last_f9 = false;
        let mut last_f10 = false;
        let mut last_enter = false;
        let mut last_pos = (init_x, init_y, 0i32);
        let mut msg = Msg {
            hwnd: ptr::null_mut(),
            message: 0,
            w_param: 0,
            l_param: 0,
            time: 0,
            pt: Point { x: 0, y: 0 },
        };

        loop {
            unsafe {
                while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            let f8_down = unsafe { GetAsyncKeyState(VK_F8) } < 0;
            let f9_down = unsafe { GetAsyncKeyState(VK_F9) } < 0;
            let f10_down = unsafe { GetAsyncKeyState(VK_F10) } < 0;
            let enter_down = unsafe { GetAsyncKeyState(VK_RETURN) } < 0;
            let shift_down = unsafe { GetAsyncKeyState(VK_SHIFT) } < 0;
            let step = if shift_down { 45 } else { 15 };
            let (visible, show_debug, repositioning, pos_x, pos_y, debug, entries, shutdown) = {
                let Ok(mut s) = state.lock() else {
                    break;
                };
                if f8_down && !last_f8 {
                    s.visible = !s.visible;
                }
                if f9_down && !last_f9 {
                    s.show_debug = !s.show_debug;
                }
                if f10_down && !last_f10 {
                    s.repositioning = !s.repositioning;
                }
                if s.repositioning {
                    if unsafe { GetAsyncKeyState(VK_LEFT) } < 0 {
                        s.pos_x = (s.pos_x - step).max(0);
                    }
                    if unsafe { GetAsyncKeyState(VK_RIGHT) } < 0 {
                        s.pos_x = (s.pos_x + step).min(4000);
                    }
                    if unsafe { GetAsyncKeyState(VK_UP) } < 0 {
                        s.pos_y = (s.pos_y - step).max(0);
                    }
                    if unsafe { GetAsyncKeyState(VK_DOWN) } < 0 {
                        s.pos_y = (s.pos_y + step).min(2400);
                    }
                    if enter_down && !last_enter {
                        s.repositioning = false;
                        s.saved_pos = Some((s.pos_x, s.pos_y));
                    }
                }
                let now = Instant::now();
                let entries: Vec<(FeedKind, String)> = s
                    .entries
                    .iter()
                    .rev()
                    .filter(|e| now.duration_since(e.at) < Duration::from_secs(MSG_LIFETIME_SECS))
                    .take(8)
                    .map(|e| (e.kind, e.text.clone()))
                    .collect();
                (s.visible, s.show_debug, s.repositioning, s.pos_x, s.pos_y, s.debug.clone(), entries, s.shutdown)
            };
            last_f8 = f8_down;
            last_f9 = f9_down;
            last_f10 = f10_down;
            last_enter = enter_down;

            if shutdown {
                break;
            }

            if !visible || (!show_debug && !repositioning && entries.is_empty()) {
                unsafe { ShowWindow(hwnd, SW_HIDE) };
                thread::sleep(Duration::from_millis(80));
                continue;
            }

            let feed_lines = if entries.is_empty() {
                if show_debug || repositioning { 1 } else { 0 }
            } else {
                entries.len()
            };
            let dbg_h = if show_debug { 61 } else { 0 };
            let dyn_h = (34 + dbg_h + (feed_lines as i32) * 20 + 8).min(OVERLAY_MAX_H);
            if (pos_x, pos_y, dyn_h) != last_pos {
                last_pos = (pos_x, pos_y, dyn_h);
                unsafe {
                    SetWindowPos(hwnd, ptr::null_mut(), pos_x, pos_y, OVERLAY_W, dyn_h, SWP_NOZORDER | SWP_NOACTIVATE);
                }
            }

            unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };

            let wnd_dc = unsafe { GetDC(hwnd) };
            if !wnd_dc.is_null() {
                let mem_dc = unsafe { CreateCompatibleDC(wnd_dc) };
                let bmp = unsafe { CreateCompatibleBitmap(wnd_dc, OVERLAY_W, dyn_h) };
                let old_bmp = unsafe { SelectObject(mem_dc, bmp) };
                let old_pen = unsafe { SelectObject(mem_dc, border_pen) };
                let old_brush = unsafe { SelectObject(mem_dc, bg_brush) };
                unsafe {
                    SetBkMode(mem_dc, TRANSPARENT_BK);
                    Rectangle(mem_dc, 0, 0, OVERLAY_W, dyn_h);
                    let header_rc = Rect { left: 1, top: 1, right: OVERLAY_W - 1, bottom: 28 };
                    FillRect(mem_dc, &header_rc, header_brush);
                    let accent_rc = Rect { left: 0, top: 0, right: 4, bottom: dyn_h };
                    FillRect(mem_dc, &accent_rc, if repositioning { gold_brush } else { accent_brush });
                }

                let old_font = unsafe { SelectObject(mem_dc, font_title) };
                let header_text = if repositioning {
                    "MOVE: ARROWS (+SHIFT)  |  ENTER: SAVE"
                } else {
                    "DARKSIDERS AP   [F8/F9/F10]"
                };
                draw_text(
                    mem_dc,
                    header_text,
                    12,
                    5,
                    if !repositioning && debug.in_game { OVERLAY_W - 140 } else { OVERLAY_W - 10 },
                    25,
                    0x006D_C4F2,
                );
                if !repositioning && debug.in_game {
                    let kills_label = match debug.kills_next_target {
                        Some(target) => format!("Kills: {}/{target}", debug.kills),
                        None => format!("Kills: {}", debug.kills),
                    };
                    draw_text_right(mem_dc, &kills_label, OVERLAY_W - 135, 5, OVERLAY_W - 12, 25, 0x003D_9FE6);
                }

                unsafe { SelectObject(mem_dc, font_body) };
                let mut y = 34;
                if show_debug {
                    draw_text(
                        mem_dc,
                        &format!("AP: {}   |   Core: {} ({})", debug.ap_state, debug.core_state, debug.build_id),
                        12,
                        y,
                        OVERLAY_W - 10,
                        y + 18,
                        0x00D1_DFE8,
                    );
                    y += 19;
                    draw_text(
                        mem_dc,
                        &format!("Base: {}   |   Hooks: {}", debug.base_addr, debug.hooks_status),
                        12,
                        y,
                        OVERLAY_W - 10,
                        y + 18,
                        0x0086_8F9B,
                    );
                    y += 19;
                    draw_text(
                        mem_dc,
                        &format!(
                            "Kills: {}  |  Chests: {}  |  Artifacts: {}  |  Souls: {}",
                            debug.kills,
                            debug.chests,
                            debug.artifacts,
                            if debug.in_game { debug.souls.to_string() } else { "-".into() }
                        ),
                        12,
                        y,
                        OVERLAY_W - 10,
                        y + 18,
                        0x003D_9FE6,
                    );
                    y += 22;
                }

                if entries.is_empty() {
                    draw_text(
                        mem_dc,
                        "Waiting for Archipelago events...",
                        12,
                        y,
                        OVERLAY_W - 10,
                        y + 18,
                        0x0086_8F9B,
                    );
                } else {
                    for (kind, text) in entries {
                        if y + 20 > dyn_h - 4 {
                            break;
                        }
                        draw_text(mem_dc, &text, 12, y, OVERLAY_W - 10, y + 18, kind.color_rgb());
                        y += 20;
                    }
                }

                unsafe {
                    BitBlt(wnd_dc, 0, 0, OVERLAY_W, dyn_h, mem_dc, 0, 0, 0x00CC_0020);
                    SelectObject(mem_dc, old_font);
                    SelectObject(mem_dc, old_brush);
                    SelectObject(mem_dc, old_pen);
                    SelectObject(mem_dc, old_bmp);
                    DeleteObject(bmp);
                    DeleteDC(mem_dc);
                    ReleaseDC(hwnd, wnd_dc);
                }
            }

            thread::sleep(Duration::from_millis(80));
        }

        unsafe {
            DeleteObject(border_pen);
            DeleteObject(gold_brush);
            DeleteObject(accent_brush);
            DeleteObject(header_brush);
            DeleteObject(bg_brush);
            DeleteObject(font_body);
            DeleteObject(font_title);
            DestroyWindow(hwnd);
        }
    }
}
