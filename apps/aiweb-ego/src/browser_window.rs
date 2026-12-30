//! 原生内核浏览器的卡通真 3D Win32 桌面窗口与跨平台布局/点击分发逻辑。
//!
//! 诚实边界：`BROWSER_BANNER` 明示本窗口驱动的是纯 Rust HTML/CSS 子集内核，
//! 仅支持回环 HTTP、本地 `file://` 与内置 `about:`；无 JavaScript、无 TLS/HTTPS，
//! 不是完整浏览器兼容、OS 沙箱或安全验收。非 Windows 平台 `run` 返回
//! `PLATFORM_UNSUPPORTED`（主程序映射为退出码 3）。

use super::scene3d::{self, DockAction, SceneClickTarget, SceneOverlay};
use super::workspace::{BrowserWorkspace, PAGE_TEX_H, PAGE_TEX_W};

pub const BROWSER_WINDOW_TITLE: &str =
    "XINGTIAN Native Core Browser | Cartoon True 3D (aiweb-core)";
pub const BROWSER_BANNER: &str = "XINGTIAN NATIVE RUST BROWSER | HTML/CSS-subset (loopback/file/about) | NO JS | NO TLS/HTTPS | Cartoon True 3D | NOT full browser compat / sandbox / security acceptance";

pub const CONTROL_COUNT: usize = 19;
pub const VIEWPORT_INDEX: usize = 17;

pub const CONTROL_IDS: [u16; CONTROL_COUNT] = [
    3101, 3102, 3103, 3104, 3105, 3106, 3107, 3108, 3109, 3110, 3111, 3112, 3113, 3114, 3115, 3116,
    3117, 3118, 3119,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrowserUiLayout {
    pub banner: (i32, i32, i32, i32),
    pub btn_back: (i32, i32, i32, i32),
    pub btn_forward: (i32, i32, i32, i32),
    pub btn_reload: (i32, i32, i32, i32),
    pub btn_home: (i32, i32, i32, i32),
    pub url_edit: (i32, i32, i32, i32),
    pub btn_go: (i32, i32, i32, i32),
    pub btn_space_prev: (i32, i32, i32, i32),
    pub btn_space_next: (i32, i32, i32, i32),
    pub btn_snapshot: (i32, i32, i32, i32),
    pub btn_scope: (i32, i32, i32, i32),
    pub btn_handoff: (i32, i32, i32, i32),
    pub btn_takeover: (i32, i32, i32, i32),
    pub btn_release: (i32, i32, i32, i32),
    pub btn_demo: (i32, i32, i32, i32),
    pub space_list: (i32, i32, i32, i32),
    pub log_list: (i32, i32, i32, i32),
    pub viewport: (i32, i32, i32, i32),
    pub status: (i32, i32, i32, i32),
}

impl BrowserUiLayout {
    pub fn get(&self, idx: usize) -> (i32, i32, i32, i32) {
        match idx {
            0 => self.banner,
            1 => self.btn_back,
            2 => self.btn_forward,
            3 => self.btn_reload,
            4 => self.btn_home,
            5 => self.url_edit,
            6 => self.btn_go,
            7 => self.btn_space_prev,
            8 => self.btn_space_next,
            9 => self.btn_snapshot,
            10 => self.btn_scope,
            11 => self.btn_handoff,
            12 => self.btn_takeover,
            13 => self.btn_release,
            14 => self.btn_demo,
            15 => self.space_list,
            16 => self.log_list,
            17 => self.viewport,
            18 => self.status,
            _ => (0, 0, 0, 0),
        }
    }
}

pub fn browser_ui_layout(width: i32, height: i32) -> BrowserUiLayout {
    let margin = 10;
    let gap = 6;
    let w = width.max(960);
    let h = height.max(560);
    let inner_w = w - 2 * margin;

    let banner = (margin, margin, inner_w, 32);
    let nav_y = margin + 32 + gap;
    let nav_h = 28;
    let btn_back = (margin, nav_y, 72, nav_h);
    let btn_forward = (margin + 78, nav_y, 72, nav_h);
    let btn_reload = (margin + 156, nav_y, 72, nav_h);
    let btn_home = (margin + 234, nav_y, 72, nav_h);
    let url_x = margin + 312;
    let url_w = (inner_w - 374).max(80);
    let url_edit = (url_x, nav_y, url_w, nav_h);
    let btn_go = (url_x + url_w + gap, nav_y, 56, nav_h);

    let row2_y = nav_y + nav_h + gap;
    let row2_h = 28;
    let row2_w = (inner_w - 7 * gap) / 8;
    let row2_x = |i: i32| margin + i * (row2_w + gap);
    let btn_space_prev = (row2_x(0), row2_y, row2_w, row2_h);
    let btn_space_next = (row2_x(1), row2_y, row2_w, row2_h);
    let btn_snapshot = (row2_x(2), row2_y, row2_w, row2_h);
    let btn_scope = (row2_x(3), row2_y, row2_w, row2_h);
    let btn_handoff = (row2_x(4), row2_y, row2_w, row2_h);
    let btn_takeover = (row2_x(5), row2_y, row2_w, row2_h);
    let btn_release = (row2_x(6), row2_y, row2_w, row2_h);
    let btn_demo = (row2_x(7), row2_y, margin + inner_w - row2_x(7), row2_h);

    let content_y = row2_y + row2_h + gap;
    let status_h = 26;
    let status_y = h - margin - status_h;
    let content_h = (status_y - gap - content_y).max(80);
    let left_w = inner_w * 21 / 100;
    let space_h = ((content_h - gap) * 38 / 100)
        .max(100)
        .min(content_h - gap - 60);
    let log_h = (content_h - space_h - gap).max(40);
    let space_list = (margin, content_y, left_w, space_h);
    let log_list = (margin, content_y + space_h + gap, left_w, log_h);
    let vx = margin + left_w + gap;
    let viewport = (vx, content_y, inner_w - left_w - gap, content_h);
    let status = (margin, status_y, inner_w, status_h);

    BrowserUiLayout {
        banner,
        btn_back,
        btn_forward,
        btn_reload,
        btn_home,
        url_edit,
        btn_go,
        btn_space_prev,
        btn_space_next,
        btn_snapshot,
        btn_scope,
        btn_handoff,
        btn_takeover,
        btn_release,
        btn_demo,
        space_list,
        log_list,
        viewport,
        status,
    }
}

/// 将一次 3D 场景命中分发到真实工作区/会话动作；窗口鼠标处理与纯逻辑测试共用。
pub fn dispatch_scene_click(
    workspace: &mut BrowserWorkspace,
    overlay: &SceneOverlay,
    target: SceneClickTarget,
) {
    match target {
        SceneClickTarget::Pin(i) => {
            if let Some((reference, _)) = overlay.pin_badges.get(i) {
                let _ = workspace.activate_pin(reference);
            }
        }
        SceneClickTarget::Dock(action) => match action {
            DockAction::Back => {
                let _ = workspace.go_back();
            }
            DockAction::Forward => {
                let _ = workspace.go_forward();
            }
            DockAction::Reload => {
                let _ = workspace.reload();
            }
            DockAction::Home => {
                let _ = workspace.go_home();
            }
        },
        SceneClickTarget::Space(idx) => {
            workspace.select_space(idx);
        }
        SceneClickTarget::PageUv(u, v) => {
            let px = u * PAGE_TEX_W as f32;
            let py = v * PAGE_TEX_H as f32;
            let _ = workspace.viewport_click(px, py);
        }
    }
}

pub fn local_demo_url() -> String {
    super::workspace::local_path_to_file_url(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/browser_site/index.html"
    ))
}

#[cfg(not(windows))]
pub fn run(_workspace: &mut BrowserWorkspace) -> Result<(), &'static str> {
    Err(super::contract::PLATFORM_UNSUPPORTED)
}

#[cfg(windows)]
pub fn run(workspace: &mut BrowserWorkspace) -> Result<(), &'static str> {
    platform::run(workspace)
}

#[cfg(windows)]
mod platform {
    use super::super::win32;
    use super::super::workspace::MAX_LOG_LINES;
    use super::*;
    use aiweb_core::browser::BrowserSession;
    use aiweb_core::layout::PaintItem;
    use std::cell::RefCell;
    use std::collections::{btree_map::Entry, BTreeMap};
    use std::ffi::c_void;
    use std::mem::{size_of, transmute, zeroed};
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::ptr::{copy_nonoverlapping, null, null_mut};
    use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

    const CLASS_NAME: &str = "AIWEB_NATIVE_BROWSER_3D_CLASS";
    const TEXT_COLOR: win32::COLORREF = 0x0014_1414;

    static OWNED_WORKSPACE: AtomicIsize = AtomicIsize::new(0);
    static CONTROL_FONT: AtomicIsize = AtomicIsize::new(0);
    static URL_EDIT_PREV_PROC: AtomicIsize = AtomicIsize::new(0);
    static YAW_BITS: AtomicU32 = AtomicU32::new(0);
    static PITCH_BITS: AtomicU32 = AtomicU32::new(0);

    thread_local! {
        static CONTROLS: RefCell<[isize; CONTROL_COUNT]> = const { RefCell::new([0; CONTROL_COUNT]) };
        static LAST_OVERLAY: RefCell<Option<SceneOverlay>> = const { RefCell::new(None) };
    }

    fn camera() -> (f32, f32) {
        (
            f32::from_bits(YAW_BITS.load(Ordering::SeqCst)),
            f32::from_bits(PITCH_BITS.load(Ordering::SeqCst)),
        )
    }

    fn set_camera(yaw: f32, pitch: f32) {
        YAW_BITS.store(yaw.clamp(-0.55, 0.55).to_bits(), Ordering::SeqCst);
        PITCH_BITS.store(pitch.clamp(-0.25, 0.35).to_bits(), Ordering::SeqCst);
    }

    pub fn run(workspace: &mut BrowserWorkspace) -> Result<(), &'static str> {
        let replacement =
            BrowserWorkspace::new(None, None).map_err(|_| "browser_workspace_init_failed")?;
        let owned = Box::new(std::mem::replace(workspace, replacement));
        let raw = Box::into_raw(owned);
        OWNED_WORKSPACE.store(raw as isize, Ordering::SeqCst);
        set_camera(0.10, 0.08);

        unsafe {
            let instance = win32::GetModuleHandleW(null());
            let class_name = win32::to_wide(CLASS_NAME);
            let wc = win32::WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: win32::LoadCursorW(null_mut(), win32::IDC_ARROW as win32::LPCWSTR),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
            };
            if win32::RegisterClassW(&wc) == 0 {
                reclaim_owned();
                return Err("browser_3d_class_registration_failed");
            }
            let title = win32::to_wide(BROWSER_WINDOW_TITLE);
            let hwnd = win32::CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                win32::WS_OVERLAPPEDWINDOW | win32::WS_VISIBLE,
                win32::CW_USEDEFAULT,
                win32::CW_USEDEFAULT,
                1360,
                860,
                null_mut(),
                null_mut(),
                instance,
                null_mut(),
            );
            if hwnd.is_null() {
                reclaim_owned();
                return Err("browser_3d_window_creation_failed");
            }
            win32::ShowWindow(hwnd, win32::SW_SHOWNORMAL);
            win32::UpdateWindow(hwnd);

            let mut msg: win32::MSG = zeroed();
            loop {
                let status = win32::GetMessageW(&mut msg, null_mut(), 0, 0);
                if status <= 0 {
                    break;
                }
                win32::TranslateMessage(&msg);
                win32::DispatchMessageW(&msg);
            }
            reclaim_owned();
        }
        Ok(())
    }

    unsafe fn reclaim_owned() {
        let stored = OWNED_WORKSPACE.swap(0, Ordering::SeqCst);
        if stored != 0 {
            drop(Box::from_raw(stored as *mut BrowserWorkspace));
        }
        let font = CONTROL_FONT.swap(0, Ordering::SeqCst);
        if font != 0 {
            win32::DeleteObject(font as win32::HGDIOBJ);
        }
        CONTROLS.with(|controls| *controls.borrow_mut() = [0; CONTROL_COUNT]);
        LAST_OVERLAY.with(|overlay| *overlay.borrow_mut() = None);
    }

    unsafe fn workspace_ptr(hwnd: win32::HWND) -> Option<&'static mut BrowserWorkspace> {
        let stored = win32::GetWindowLongPtrW(hwnd, win32::GWLP_USERDATA);
        if stored == 0 {
            None
        } else {
            Some(&mut *(stored as *mut BrowserWorkspace))
        }
    }

    unsafe fn release_workspace(hwnd: win32::HWND) {
        let url_edit = CONTROLS.with(|controls| controls.borrow()[5]) as win32::HWND;
        let prev_proc = URL_EDIT_PREV_PROC.swap(0, Ordering::SeqCst);
        if prev_proc != 0 && !url_edit.is_null() {
            win32::SetWindowLongPtrW(url_edit, win32::GWLP_WNDPROC, prev_proc);
        }
        let stored = win32::GetWindowLongPtrW(hwnd, win32::GWLP_USERDATA);
        if stored != 0 {
            win32::SetWindowLongPtrW(hwnd, win32::GWLP_USERDATA, 0);
            let current = OWNED_WORKSPACE.load(Ordering::SeqCst);
            if current == stored
                && OWNED_WORKSPACE
                    .compare_exchange(current, 0, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                drop(Box::from_raw(stored as *mut BrowserWorkspace));
            }
        }
        let font = CONTROL_FONT.swap(0, Ordering::SeqCst);
        if font != 0 {
            win32::DeleteObject(font as win32::HGDIOBJ);
        }
        CONTROLS.with(|controls| *controls.borrow_mut() = [0; CONTROL_COUNT]);
        LAST_OVERLAY.with(|overlay| *overlay.borrow_mut() = None);
    }

    fn initial_label(index: usize) -> &'static str {
        match index {
            0 => BROWSER_BANNER,
            1 => "< Back",
            2 => "Forward >",
            3 => "Reload",
            4 => "Home",
            6 => "Go",
            7 => "< Space",
            8 => "Space >",
            9 => "Snapshot @N",
            10 => "Scope: full",
            11 => "Hand off",
            12 => "Take over (User)",
            13 => "Release to Agent",
            14 => "Local Demo",
            18 => "Native browser ready",
            _ => "",
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: win32::HWND,
        msg: win32::UINT,
        wparam: win32::WPARAM,
        lparam: win32::LPARAM,
    ) -> win32::LRESULT {
        match catch_unwind(AssertUnwindSafe(|| dispatch(hwnd, msg, wparam, lparam))) {
            Ok(result) => result,
            Err(_) => win32::DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe fn dispatch(
        hwnd: win32::HWND,
        msg: win32::UINT,
        wparam: win32::WPARAM,
        lparam: win32::LPARAM,
    ) -> win32::LRESULT {
        match msg {
            win32::WM_CREATE => {
                let ptr = OWNED_WORKSPACE.load(Ordering::SeqCst);
                if ptr != 0 {
                    win32::SetWindowLongPtrW(hwnd, win32::GWLP_USERDATA, ptr);
                }
                create_controls(hwnd);
                refresh_controls(hwnd, true);
                0
            }
            win32::WM_SIZE => {
                let width = (lparam & 0xFFFF) as i32;
                let height = ((lparam >> 16) & 0xFFFF) as i32;
                layout_controls(width, height);
                win32::InvalidateRect(hwnd, null(), 0);
                0
            }
            win32::WM_COMMAND => {
                let control_id = (wparam & 0xFFFF) as u16;
                let notify = (wparam >> 16) as u16;
                handle_command(hwnd, control_id, notify);
                0
            }
            win32::WM_LBUTTONDOWN => {
                if let Some(ws) = workspace_ptr(hwnd) {
                    let mut rc: win32::RECT = zeroed();
                    win32::GetClientRect(hwnd, &mut rc);
                    let layout = browser_ui_layout(rc.right - rc.left, rc.bottom - rc.top);
                    let x = (lparam as i16) as i32;
                    let y = ((lparam >> 16) as i16) as i32;
                    let fx = (x - layout.viewport.0) as f32;
                    let fy = (y - layout.viewport.1) as f32;
                    let overlay = LAST_OVERLAY.with(|o| o.borrow().clone());
                    if let Some(overlay) = overlay {
                        if let Some(target) = scene3d::scene_click_target(&overlay, fx, fy) {
                            dispatch_scene_click(ws, &overlay, target);
                        }
                    }
                    refresh_controls(hwnd, true);
                }
                0
            }
            win32::WM_MOUSEWHEEL => {
                if let Some(ws) = workspace_ptr(hwnd) {
                    let delta = ((wparam >> 16) as i16) as i32;
                    ws.scroll(-(delta as f32) * 1.5);
                    refresh_controls(hwnd, false);
                }
                0
            }
            win32::WM_KEYDOWN => {
                let (yaw, pitch) = camera();
                match wparam {
                    win32::VK_LEFT => set_camera(yaw - 0.08, pitch),
                    win32::VK_RIGHT => set_camera(yaw + 0.08, pitch),
                    win32::VK_UP => {
                        if let Some(ws) = workspace_ptr(hwnd) {
                            ws.scroll(-40.0);
                        }
                    }
                    win32::VK_DOWN => {
                        if let Some(ws) = workspace_ptr(hwnd) {
                            ws.scroll(40.0);
                        }
                    }
                    win32::VK_F5 => {
                        if let Some(ws) = workspace_ptr(hwnd) {
                            let _ = ws.reload();
                        }
                    }
                    _ => return win32::DefWindowProcW(hwnd, msg, wparam, lparam),
                }
                refresh_controls(hwnd, false);
                0
            }
            win32::WM_PAINT => {
                paint(hwnd);
                0
            }
            win32::WM_CLOSE => {
                win32::DestroyWindow(hwnd);
                0
            }
            win32::WM_DESTROY => {
                release_workspace(hwnd);
                win32::PostQuitMessage(0);
                0
            }
            _ => win32::DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe extern "system" fn url_edit_proc(
        hwnd: win32::HWND,
        msg: win32::UINT,
        wparam: win32::WPARAM,
        lparam: win32::LPARAM,
    ) -> win32::LRESULT {
        let prev = URL_EDIT_PREV_PROC.load(Ordering::SeqCst);
        let fallback = || {
            if prev != 0 {
                let proc_fn: win32::WNDPROC = transmute(prev);
                win32::CallWindowProcW(proc_fn, hwnd, msg, wparam, lparam)
            } else {
                win32::DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            if msg == win32::WM_KEYDOWN && wparam == win32::VK_RETURN {
                let parent = win32::GetParent(hwnd);
                if !parent.is_null() {
                    open_url_from_edit(parent);
                    return Some(0);
                }
            }
            None
        }));
        match result {
            Ok(Some(code)) => code,
            _ => fallback(),
        }
    }

    #[allow(clippy::identity_op)]
    unsafe fn create_controls(hwnd: win32::HWND) {
        let mut rc: win32::RECT = zeroed();
        win32::GetClientRect(hwnd, &mut rc);
        let layout = browser_ui_layout(rc.right - rc.left, rc.bottom - rc.top);

        let face = win32::to_wide("Segoe UI");
        let font = win32::CreateFontW(
            -14,
            0,
            0,
            0,
            win32::FW_NORMAL,
            0,
            0,
            0,
            win32::DEFAULT_CHARSET,
            win32::OUT_DEFAULT_PRECIS,
            win32::CLIP_DEFAULT_PRECIS,
            win32::DEFAULT_QUALITY,
            win32::DEFAULT_PITCH,
            face.as_ptr(),
        );

        for (i, &control_id) in CONTROL_IDS.iter().enumerate() {
            // viewport 由父窗口 WM_PAINT 直接绘制真 3D 帧，绝不创建遮挡子控件。
            if i == VIEWPORT_INDEX {
                continue;
            }
            let (x, y, w, h) = layout.get(i);
            let (class, style, ex_style) = match i {
                0 | 18 => (
                    "STATIC",
                    win32::WS_CHILD | win32::WS_VISIBLE | win32::SS_LEFT,
                    0,
                ),
                5 => (
                    "EDIT",
                    win32::WS_CHILD
                        | win32::WS_VISIBLE
                        | win32::WS_BORDER
                        | win32::WS_TABSTOP
                        | 0x0000,
                    0,
                ),
                15 => (
                    "LISTBOX",
                    win32::WS_CHILD
                        | win32::WS_VISIBLE
                        | win32::WS_VSCROLL
                        | win32::WS_BORDER
                        | win32::LBS_NOTIFY
                        | win32::LBS_HASSTRINGS,
                    win32::WS_EX_CLIENTEDGE,
                ),
                16 => (
                    "LISTBOX",
                    win32::WS_CHILD
                        | win32::WS_VISIBLE
                        | win32::WS_VSCROLL
                        | 0x0010_0000 // WS_HSCROLL：长日志行可横向滚动查看
                        | win32::WS_BORDER
                        | win32::LBS_NOTIFY
                        | win32::LBS_HASSTRINGS,
                    win32::WS_EX_CLIENTEDGE,
                ),
                _ => (
                    "BUTTON",
                    win32::WS_CHILD | win32::WS_VISIBLE | win32::WS_TABSTOP | win32::BS_PUSHBUTTON,
                    0,
                ),
            };
            let class_wide = win32::to_wide(class);
            let label_wide = win32::to_wide(initial_label(i));
            let control = win32::CreateWindowExW(
                ex_style,
                class_wide.as_ptr(),
                label_wide.as_ptr(),
                style,
                x,
                y,
                w,
                h,
                hwnd,
                control_id as usize as win32::HMENU,
                win32::GetModuleHandleW(null()),
                null_mut(),
            );
            CONTROLS.with(|controls| controls.borrow_mut()[i] = control as isize);
            if control.is_null() {
                continue;
            }
            if !font.is_null() {
                win32::SendMessageW(control, win32::WM_SETFONT, font as usize, 1);
            }
            if i == 5 {
                let prev = win32::SetWindowLongPtrW(
                    control,
                    win32::GWLP_WNDPROC,
                    url_edit_proc as *const () as usize as isize,
                );
                URL_EDIT_PREV_PROC.store(prev, Ordering::SeqCst);
            }
        }
        if !font.is_null() {
            let previous = CONTROL_FONT.swap(font as isize, Ordering::SeqCst);
            if previous != 0 {
                win32::DeleteObject(previous as win32::HGDIOBJ);
            }
        }
    }

    unsafe fn layout_controls(width: i32, height: i32) {
        let layout = browser_ui_layout(width, height);
        let controls = CONTROLS.with(|controls| *controls.borrow());
        for (i, stored) in controls.iter().enumerate() {
            if i == VIEWPORT_INDEX || *stored == 0 {
                continue;
            }
            let control = *stored as win32::HWND;
            let (x, y, w, h) = layout.get(i);
            win32::MoveWindow(control, x, y, w, h, 1);
        }
    }

    unsafe fn window_text(hwnd: win32::HWND) -> String {
        if hwnd.is_null() {
            return String::new();
        }
        let len = win32::GetWindowTextLengthW(hwnd).max(0) as usize;
        let mut buf = vec![0u16; len + 2];
        let copied =
            win32::GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&buf[..copied.min(len)])
    }

    unsafe fn open_url_from_edit(hwnd: win32::HWND) {
        let edit = CONTROLS.with(|controls| controls.borrow()[5]) as win32::HWND;
        let text = window_text(edit);
        if let Some(ws) = workspace_ptr(hwnd) {
            let _ = ws.open_target(&text);
        }
        refresh_controls(hwnd, true);
        if !edit.is_null() {
            win32::SetFocus(edit);
            win32::SendMessageW(edit, win32::EM_SETSEL, 0, -1);
        }
    }

    unsafe fn refresh_controls(hwnd: win32::HWND, sync_url: bool) {
        let Some(ws) = workspace_ptr(hwnd) else {
            return;
        };
        let controls = CONTROLS.with(|controls| *controls.borrow());
        let url_edit = controls[5] as win32::HWND;
        if sync_url && !url_edit.is_null() {
            let url = win32::to_wide(ws.active_session().current_url());
            win32::SetWindowTextW(url_edit, url.as_ptr());
        }
        let scope_btn = controls[10] as win32::HWND;
        if !scope_btn.is_null() {
            let label = win32::to_wide(&format!("Scope: {}", ws.scope()));
            win32::SetWindowTextW(scope_btn, label.as_ptr());
        }
        let space_list = controls[15] as win32::HWND;
        if !space_list.is_null() {
            win32::SendMessageW(space_list, win32::LB_RESETCONTENT, 0, 0);
            for (i, session) in ws.sessions().iter().enumerate() {
                let short_name = super::super::contract::SPACE_IDS[i].trim_start_matches("space-");
                let line = format!("S{} {} [{}]", i + 1, short_name, session.control_label());
                let wide = win32::to_wide(&line);
                win32::SendMessageW(
                    space_list,
                    win32::LB_ADDSTRING,
                    0,
                    wide.as_ptr() as win32::LPARAM,
                );
            }
            win32::SendMessageW(space_list, win32::LB_SETCURSEL, ws.active_index(), 0);
        }
        let log_list = controls[16] as win32::HWND;
        if !log_list.is_null() {
            win32::SendMessageW(log_list, win32::LB_RESETCONTENT, 0, 0);
            win32::SendMessageW(log_list, 0x0193, 640, 0); // LB_SETHORIZONTALEXTENT
            for line in ws.log_lines().into_iter().take(MAX_LOG_LINES) {
                let wide = win32::to_wide(&line);
                win32::SendMessageW(
                    log_list,
                    win32::LB_ADDSTRING,
                    0,
                    wide.as_ptr() as win32::LPARAM,
                );
            }
        }
        let status = controls[18] as win32::HWND;
        if !status.is_null() {
            let text = format!(
                "{} | err={} | Left/Right yaw, Up/Down scroll, F5 reload",
                ws.active_session().status_line(),
                ws.last_error().unwrap_or("-")
            );
            let wide = win32::to_wide(&text);
            win32::SetWindowTextW(status, wide.as_ptr());
        }
        let title = format!("{BROWSER_WINDOW_TITLE} — {}", ws.active_session().title());
        let title_wide = win32::to_wide(&title);
        win32::SetWindowTextW(hwnd, title_wide.as_ptr());
        win32::InvalidateRect(hwnd, null(), 0);
    }

    unsafe fn handle_command(hwnd: win32::HWND, control_id: u16, notify: u16) {
        let Some(ws) = workspace_ptr(hwnd) else {
            return;
        };
        if control_id == CONTROL_IDS[15] && notify == win32::LBN_SELCHANGE {
            let list = CONTROLS.with(|controls| controls.borrow()[15]) as win32::HWND;
            if !list.is_null() {
                let idx = win32::SendMessageW(list, win32::LB_GETCURSEL, 0, 0);
                if idx >= 0 {
                    ws.select_space(idx as usize);
                }
            }
            refresh_controls(hwnd, true);
            return;
        }
        if notify != win32::BN_CLICKED {
            return;
        }
        let Some(index) = CONTROL_IDS.iter().position(|id| *id == control_id) else {
            return;
        };
        match index {
            1 => {
                let _ = ws.go_back();
            }
            2 => {
                let _ = ws.go_forward();
            }
            3 => {
                let _ = ws.reload();
            }
            4 => {
                let _ = ws.go_home();
            }
            6 => {
                let edit = CONTROLS.with(|controls| controls.borrow()[5]) as win32::HWND;
                let text = window_text(edit);
                let _ = ws.open_target(&text);
            }
            7 => {
                let prev = (ws.active_index() + ws.space_count() - 1) % ws.space_count();
                ws.select_space(prev);
            }
            8 => {
                let next = (ws.active_index() + 1) % ws.space_count();
                ws.select_space(next);
            }
            9 => {
                let scope = ws.scope().to_string();
                let _ = ws.take_snapshot(&scope);
            }
            10 => {
                let next = if ws.scope() == "full" {
                    "viewport"
                } else {
                    "full"
                };
                let _ = ws.set_scope(next);
            }
            11 => {
                let _ = ws.hand_off("user handoff from 3D toolbar");
            }
            12 => {
                let _ = ws.user_takeover();
            }
            13 => {
                let _ = ws.user_release();
            }
            14 => {
                let url = super::local_demo_url();
                let _ = ws.open_target(&url);
            }
            _ => return,
        }
        refresh_controls(hwnd, true);
    }

    unsafe fn present_3d(hdc: win32::HDC, rect: (i32, i32, i32, i32), ws: &BrowserWorkspace) {
        let (x, y, w, h) = rect;
        if w <= 0 || h <= 0 {
            return;
        }
        let page_bgra = render_page_texture_gdi(ws.active_session(), PAGE_TEX_W, PAGE_TEX_H)
            .unwrap_or_else(|| ws.render_active_page_bgra(PAGE_TEX_W, PAGE_TEX_H));
        let (yaw, pitch) = camera();
        let (pixels, overlay) = scene3d::render_browser_scene(
            ws, &page_bgra, PAGE_TEX_W, PAGE_TEX_H, yaw, pitch, w as usize, h as usize,
        );
        LAST_OVERLAY.with(|o| *o.borrow_mut() = Some(overlay));

        let mut bmi: win32::BITMAPINFO = zeroed();
        bmi.bmiHeader.biSize = size_of::<win32::BITMAPINFOHEADER>() as win32::DWORD;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = win32::BI_RGB;
        if pixels.len() >= (w as usize) * (h as usize) * 4 {
            let _ = win32::StretchDIBits(
                hdc,
                x,
                y,
                w,
                h,
                0,
                0,
                w,
                h,
                pixels.as_ptr() as *const c_void,
                &bmi,
                win32::DIB_RGB_COLORS,
                win32::SRCCOPY,
            );
        }
    }

    fn colorref(rgb: (u8, u8, u8)) -> u32 {
        (rgb.0 as u32) | ((rgb.1 as u32) << 8) | ((rgb.2 as u32) << 16)
    }

    fn gdi_fill_color(dc: win32::HDC, r: win32::RECT, color: (u8, u8, u8)) {
        let brush = unsafe { win32::CreateSolidBrush(colorref(color)) };
        if !brush.is_null() {
            unsafe {
                win32::FillRect(dc, &r, brush);
                win32::DeleteObject(brush as win32::HGDIOBJ);
            }
        }
    }

    unsafe fn render_page_texture_gdi(
        session: &BrowserSession,
        tex_w: usize,
        tex_h: usize,
    ) -> Option<Vec<u8>> {
        if tex_w == 0 || tex_h == 0 {
            return None;
        }
        let mem_dc = win32::CreateCompatibleDC(null_mut());
        if mem_dc.is_null() {
            return None;
        }
        let mut bmi: win32::BITMAPINFO = zeroed();
        bmi.bmiHeader.biSize = size_of::<win32::BITMAPINFOHEADER>() as win32::DWORD;
        bmi.bmiHeader.biWidth = tex_w as i32;
        bmi.bmiHeader.biHeight = -(tex_h as i32);
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = win32::BI_RGB;

        let mut bits: *mut c_void = null_mut();
        let bitmap = win32::CreateDIBSection(
            mem_dc,
            &bmi,
            win32::DIB_RGB_COLORS,
            &mut bits,
            null_mut(),
            0,
        );
        if bitmap.is_null() || bits.is_null() {
            if !bitmap.is_null() {
                win32::DeleteObject(bitmap as win32::HGDIOBJ);
            }
            win32::DeleteDC(mem_dc);
            return None;
        }
        let old_bitmap = win32::SelectObject(mem_dc, bitmap as win32::HGDIOBJ);

        let white = win32::GetStockObject(win32::WHITE_BRUSH) as win32::HBRUSH;
        let full = win32::RECT {
            left: 0,
            top: 0,
            right: tex_w as i32,
            bottom: tex_h as i32,
        };
        if !white.is_null() {
            win32::FillRect(mem_dc, &full, white);
        }

        let scroll_y = session.scroll_y();
        let tw = tex_w as f32;
        let th = tex_h as f32;
        let to_gdi = |x: f32, y: f32, w: f32, h: f32| -> Option<win32::RECT> {
            let x0 = x.max(0.0).min(tw);
            let y0 = y.max(0.0).min(th);
            let x1 = (x + w).max(0.0).min(tw);
            let y1 = (y + h).max(0.0).min(th);
            if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
                None
            } else {
                Some(win32::RECT {
                    left: x0.round() as i32,
                    top: y0.round() as i32,
                    right: x1.round() as i32,
                    bottom: y1.round() as i32,
                })
            }
        };

        for item in &session.layout().paint_items {
            if let PaintItem::Box {
                rect,
                background,
                border_width,
                border_color,
            } = item
            {
                let sy = rect.y - scroll_y;
                if sy + rect.h < 0.0 || sy > th {
                    continue;
                }
                if let Some(rgb) = background {
                    if let Some(gr) = to_gdi(rect.x, sy, rect.w, rect.h) {
                        gdi_fill_color(mem_dc, gr, *rgb);
                    }
                }
                if *border_width > 0.0 {
                    let t = border_width.max(1.0);
                    let strips = [
                        (rect.x, sy, rect.w, t),
                        (rect.x, sy + (rect.h - t).max(0.0), rect.w, t),
                        (rect.x, sy + t, t, (rect.h - 2.0 * t).max(0.0)),
                        (
                            rect.x + (rect.w - t).max(0.0),
                            sy + t,
                            t,
                            (rect.h - 2.0 * t).max(0.0),
                        ),
                    ];
                    for (bx, by, bw, bh) in strips {
                        if let Some(gr) = to_gdi(bx, by, bw, bh) {
                            gdi_fill_color(mem_dc, gr, *border_color);
                        }
                    }
                }
            }
        }

        let mut fonts: BTreeMap<(i32, bool, bool, bool), win32::HFONT> = BTreeMap::new();
        let mut original_font: win32::HFONT = null_mut();
        for item in &session.layout().paint_items {
            if let PaintItem::Text(run) = item {
                let y = (run.rect.y - scroll_y).round() as i32;
                if y < -80 || y > tex_h as i32 + 40 {
                    continue;
                }
                let size = (run.font_size.round() as i32).clamp(8, 72);
                let key = (size, run.bold, run.italic, run.underline);
                if let Entry::Vacant(vacant) = fonts.entry(key) {
                    let face = win32::to_wide("Segoe UI");
                    let font = win32::CreateFontW(
                        -size,
                        0,
                        0,
                        0,
                        if run.bold {
                            win32::FW_BOLD
                        } else {
                            win32::FW_NORMAL
                        },
                        if run.italic { 1 } else { 0 },
                        if run.underline { 1 } else { 0 },
                        0,
                        win32::DEFAULT_CHARSET,
                        win32::OUT_DEFAULT_PRECIS,
                        win32::CLIP_DEFAULT_PRECIS,
                        win32::DEFAULT_QUALITY,
                        win32::DEFAULT_PITCH,
                        face.as_ptr(),
                    );
                    if !font.is_null() {
                        vacant.insert(font);
                    }
                }
                if let Some(font) = fonts.get(&key) {
                    let prev = win32::SelectObject(mem_dc, *font as win32::HGDIOBJ);
                    if original_font.is_null() && !prev.is_null() {
                        original_font = prev as win32::HFONT;
                    }
                    win32::SetTextColor(mem_dc, colorref(run.color));
                    win32::SetBkMode(mem_dc, win32::TRANSPARENT);
                    let wide = win32::to_wide(&run.text);
                    win32::TextOutW(
                        mem_dc,
                        run.rect.x.round() as i32,
                        y,
                        wide.as_ptr(),
                        wide.len().saturating_sub(1) as i32,
                    );
                }
            }
        }

        let mut pixels = vec![0u8; tex_w * tex_h * 4];
        copy_nonoverlapping(bits as *const u8, pixels.as_mut_ptr(), pixels.len());

        if !original_font.is_null() {
            win32::SelectObject(mem_dc, original_font as win32::HGDIOBJ);
        }
        for font in fonts.into_values() {
            win32::DeleteObject(font as win32::HGDIOBJ);
        }
        if !old_bitmap.is_null() {
            win32::SelectObject(mem_dc, old_bitmap);
        }
        win32::DeleteObject(bitmap as win32::HGDIOBJ);
        win32::DeleteDC(mem_dc);
        Some(pixels)
    }

    unsafe fn paint(hwnd: win32::HWND) {
        let mut ps: win32::PAINTSTRUCT = zeroed();
        let hdc = win32::BeginPaint(hwnd, &mut ps);
        if hdc.is_null() {
            return;
        }
        let mut rc: win32::RECT = zeroed();
        win32::GetClientRect(hwnd, &mut rc);
        let layout = browser_ui_layout(rc.right - rc.left, rc.bottom - rc.top);

        let white = win32::GetStockObject(win32::WHITE_BRUSH) as win32::HBRUSH;
        if !white.is_null() {
            win32::FillRect(hdc, &rc, white);
        }
        if let Some(ws) = workspace_ptr(hwnd) {
            present_3d(hdc, layout.viewport, ws);
        }

        let black = win32::GetStockObject(win32::BLACK_BRUSH) as win32::HBRUSH;
        if !black.is_null() {
            let (x, y, w, h) = layout.viewport;
            let t = 3;
            let borders = [
                win32::RECT {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + t,
                },
                win32::RECT {
                    left: x,
                    top: y + h - t,
                    right: x + w,
                    bottom: y + h,
                },
                win32::RECT {
                    left: x,
                    top: y,
                    right: x + t,
                    bottom: y + h,
                },
                win32::RECT {
                    left: x + w - t,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
            ];
            for border in &borders {
                win32::FillRect(hdc, border, black);
            }
        }
        win32::EndPaint(hwnd, &ps);
    }
}

#[cfg(test)]
mod unit_browser_window_layout {
    use super::*;

    fn overlaps(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
        a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
    }

    #[test]
    fn unit_browser_ui_layout_non_overlapping_and_clamped() {
        for (w, h) in [
            (1024, 720),
            (1280, 800),
            (1600, 900),
            (320, 200),
            (0, 0),
            (960, 560),
        ] {
            let layout = browser_ui_layout(w, h);
            let cw = w.max(960);
            let ch = h.max(560);
            let mut rects = Vec::new();
            for i in 0..CONTROL_COUNT {
                let r = layout.get(i);
                assert!(r.0 >= 10 && r.1 >= 10, "margin violated at {w}x{h}: {r:?}");
                assert!(r.2 > 0 && r.3 > 0, "non-positive rect at {w}x{h}: {r:?}");
                assert!(r.0 + r.2 <= cw - 10, "right overflow at {w}x{h}: {r:?}");
                assert!(r.1 + r.3 <= ch - 10, "bottom overflow at {w}x{h}: {r:?}");
                for prev in &rects {
                    assert!(!overlaps(*prev, r), "overlap at {w}x{h}: {prev:?} vs {r:?}");
                }
                rects.push(r);
            }
            assert!(layout.viewport.2 > layout.space_list.2 * 2);
            assert_eq!(layout.get(99), (0, 0, 0, 0));
            assert_eq!(browser_ui_layout(w, h), layout);
        }
    }

    #[test]
    fn unit_browser_banner_title_and_ids_distinct_from_fixture() {
        assert_ne!(
            BROWSER_WINDOW_TITLE,
            "Ego-style Cartoon 3D (fixture) | NOT headless kernel"
        );
        assert!(BROWSER_BANNER.contains("NO JS"));
        assert!(BROWSER_BANNER.contains("NO TLS/HTTPS"));
        assert_ne!(BROWSER_BANNER, crate::contract::MODE_BANNER);
        let mut ids = CONTROL_IDS.to_vec();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), CONTROL_COUNT);
    }
}
