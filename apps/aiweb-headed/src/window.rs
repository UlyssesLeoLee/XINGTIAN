//! 有头桌面窗口布局与 Win32 消息循环（纯 std，零第三方 crate）。
//!
//! 本模块只渲染本地夹具展示控件；不是浏览器 / DOM / JS / 布局 / 渲染引擎，
//! 不监听网络，不依赖无头内核。非 Windows 平台返回平台不支持错误。

use super::{contract, model};

/// 控件顺序：banner、scenario_list、viewport、log_list、btn_step、btn_run、btn_reset、btn_exit。
pub const CONTROL_IDS: [u16; 8] = [1001, 1002, 1003, 1004, 1010, 1011, 1012, 1013];

pub const CONTROL_LABELS: [&str; 8] = [
    contract::MODE_BANNER,
    "Scenarios (fixture)",
    "Fixture presentation viewport",
    "Run log (bounded 64)",
    "Run step",
    "Run all",
    "Reset",
    "Exit",
];

/// 控件矩形，元素为 `(x, y, width, height)`，单位为像素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiLayout {
    pub banner: (i32, i32, i32, i32),
    pub scenario_list: (i32, i32, i32, i32),
    pub viewport: (i32, i32, i32, i32),
    pub log_list: (i32, i32, i32, i32),
    pub btn_step: (i32, i32, i32, i32),
    pub btn_run: (i32, i32, i32, i32),
    pub btn_reset: (i32, i32, i32, i32),
    pub btn_exit: (i32, i32, i32, i32),
}

impl UiLayout {
    #[allow(dead_code)]
    fn get(&self, index: usize) -> (i32, i32, i32, i32) {
        match index {
            0 => self.banner,
            1 => self.scenario_list,
            2 => self.viewport,
            3 => self.log_list,
            4 => self.btn_step,
            5 => self.btn_run,
            6 => self.btn_reset,
            7 => self.btn_exit,
            _ => (0, 0, 0, 0),
        }
    }
}

/// 依据窗口客户区尺寸按比例计算互不重叠且含边距的控件布局。
pub fn ui_layout(width: i32, height: i32) -> UiLayout {
    let margin = 12;
    let gap = 8;
    let banner_h = 44;
    let btn_h = 32;
    let w = width.max(240);
    let h = height.max(200);
    let inner_w = w - 2 * margin;

    let banner = (margin, margin, inner_w, banner_h);
    let content_y = margin + banner_h + gap;
    let content_h = h - 2 * margin - banner_h - btn_h - 3 * gap;

    let list_w = inner_w * 28 / 100;
    let main_x = margin + list_w + gap;
    let main_w = w - margin - main_x;

    let log_h = content_h * 30 / 100;
    let viewport_h = content_h - log_h - gap;

    let scenario_list = (margin, content_y, list_w, content_h);
    let viewport = (main_x, content_y, main_w, viewport_h);
    let log_list = (main_x, content_y + viewport_h + gap, main_w, log_h);

    let btn_y = h - margin - btn_h;
    let btn_w = (main_w - 3 * gap) / 4;
    let btn_step = (main_x, btn_y, btn_w, btn_h);
    let btn_run = (main_x + (btn_w + gap), btn_y, btn_w, btn_h);
    let btn_reset = (main_x + 2 * (btn_w + gap), btn_y, btn_w, btn_h);
    let btn_exit = (main_x + 3 * (btn_w + gap), btn_y, btn_w, btn_h);

    UiLayout {
        banner,
        scenario_list,
        viewport,
        log_list,
        btn_step,
        btn_run,
        btn_reset,
        btn_exit,
    }
}

#[cfg(not(windows))]
pub fn run(_session: &mut model::HeadedSession) -> Result<(), &'static str> {
    Err(contract::PLATFORM_UNSUPPORTED)
}

#[cfg(windows)]
pub fn run(session: &mut model::HeadedSession) -> Result<(), &'static str> {
    platform::run(session)
}

#[cfg(windows)]
mod platform {
    use super::super::win32;
    use super::*;
    use std::cell::RefCell;
    use std::mem::zeroed;
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicIsize, Ordering};

    const CLASS_NAME: &str = "AIWEB_HEADED_FIXTURE_CLASS";
    const WINDOW_TITLE: &str = "AIWEB Headed GUI (fixture) - NOT headless kernel";
    const TEXT_COLOR: win32::COLORREF = 0x0020_2020;

    /// 由窗口独占的 session 指针；WM_CREATE 交给 GWLP_USERDATA，WM_DESTROY 或异常退出时回收。
    static OWNED_SESSION: AtomicIsize = AtomicIsize::new(0);
    static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
    static CONTROL_FONT: AtomicIsize = AtomicIsize::new(0);

    thread_local! {
        static CONTROLS: RefCell<[isize; 8]> = const { RefCell::new([0; 8]) };
    }

    pub fn run(session: &mut model::HeadedSession) -> Result<(), &'static str> {
        let replacement =
            model::HeadedSession::new(None).map_err(|_| contract::UNKNOWN_SCENARIO)?;
        let owned = Box::new(std::mem::replace(session, replacement));
        let raw = Box::into_raw(owned);
        OWNED_SESSION.store(raw as isize, Ordering::SeqCst);

        // SAFETY: all Win32 calls below use null-terminated wide strings and valid handles;
        // ownership of `raw` is reclaimed on any failure path or after the message loop.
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
                return Err("headed_gui_class_registration_failed");
            }
            let title = win32::to_wide(WINDOW_TITLE);
            let hwnd = win32::CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                win32::WS_OVERLAPPEDWINDOW | win32::WS_VISIBLE,
                win32::CW_USEDEFAULT,
                win32::CW_USEDEFAULT,
                960,
                640,
                null_mut(),
                null_mut(),
                instance,
                null_mut(),
            );
            if hwnd.is_null() {
                reclaim_owned();
                return Err("headed_gui_window_creation_failed");
            }
            MAIN_HWND.store(hwnd as isize, Ordering::SeqCst);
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
            MAIN_HWND.store(0, Ordering::SeqCst);
            reclaim_owned();
        }
        Ok(())
    }

    unsafe fn reclaim_owned() {
        let stored = OWNED_SESSION.swap(0, Ordering::SeqCst);
        if stored != 0 {
            drop(Box::from_raw(stored as *mut model::HeadedSession));
        }
    }

    /// 返回仅在当前消息期间有效的 session 引用；WM_DESTROY 前保证非空且唯一。
    unsafe fn session_ptr(hwnd: win32::HWND) -> Option<&'static mut model::HeadedSession> {
        let stored = win32::GetWindowLongPtrW(hwnd, win32::GWLP_USERDATA);
        if stored == 0 {
            None
        } else {
            Some(&mut *(stored as *mut model::HeadedSession))
        }
    }

    unsafe fn release_session(hwnd: win32::HWND) {
        let stored = win32::GetWindowLongPtrW(hwnd, win32::GWLP_USERDATA);
        if stored != 0 {
            win32::SetWindowLongPtrW(hwnd, win32::GWLP_USERDATA, 0);
            let current = OWNED_SESSION.load(Ordering::SeqCst);
            if current == stored
                && OWNED_SESSION
                    .compare_exchange(current, 0, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                drop(Box::from_raw(stored as *mut model::HeadedSession));
            }
        }
        let font = CONTROL_FONT.swap(0, Ordering::SeqCst) as win32::HGDIOBJ;
        if !font.is_null() {
            win32::DeleteObject(font);
        }
        CONTROLS.with(|controls| *controls.borrow_mut() = [0; 8]);
        MAIN_HWND.store(0, Ordering::SeqCst);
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
                let ptr = OWNED_SESSION.load(Ordering::SeqCst);
                if ptr != 0 {
                    win32::SetWindowLongPtrW(hwnd, win32::GWLP_USERDATA, ptr);
                }
                create_controls(hwnd);
                refresh(hwnd);
                0
            }
            win32::WM_SIZE => {
                let width = (lparam & 0xFFFF) as i32;
                let height = ((lparam >> 16) & 0xFFFF) as i32;
                layout_controls(width, height);
                0
            }
            win32::WM_COMMAND => {
                let control_id = (wparam & 0xFFFF) as u16;
                let notify = (wparam >> 16) as u16;
                handle_command(hwnd, control_id, notify);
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
                release_session(hwnd);
                win32::PostQuitMessage(0);
                0
            }
            _ => win32::DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe fn create_controls(hwnd: win32::HWND) {
        let mut rc: win32::RECT = zeroed();
        win32::GetClientRect(hwnd, &mut rc);
        let layout = ui_layout(rc.right - rc.left, rc.bottom - rc.top);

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
        CONTROL_FONT.store(font as isize, Ordering::SeqCst);

        for i in 0..8 {
            let (x, y, w, h) = layout.get(i);
            let (class, style, ex_style) = match i {
                0 => (
                    "STATIC",
                    win32::WS_CHILD | win32::WS_VISIBLE | win32::SS_LEFT,
                    0,
                ),
                1 => (
                    "LISTBOX",
                    win32::WS_CHILD
                        | win32::WS_VISIBLE
                        | win32::WS_VSCROLL
                        | win32::WS_BORDER
                        | win32::LBS_NOTIFY
                        | win32::LBS_HASSTRINGS,
                    win32::WS_EX_CLIENTEDGE,
                ),
                2 => (
                    "STATIC",
                    win32::WS_CHILD | win32::WS_VISIBLE | win32::WS_BORDER | win32::SS_LEFT,
                    win32::WS_EX_CLIENTEDGE,
                ),
                3 => (
                    "LISTBOX",
                    win32::WS_CHILD
                        | win32::WS_VISIBLE
                        | win32::WS_VSCROLL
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
            let label_wide = win32::to_wide(CONTROL_LABELS[i]);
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
                CONTROL_IDS[i] as usize as win32::HMENU,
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
            if i == 1 {
                for spec in model::SCENARIOS {
                    let id_wide = win32::to_wide(spec.id);
                    win32::SendMessageW(
                        control,
                        win32::LB_ADDSTRING,
                        0,
                        id_wide.as_ptr() as win32::LPARAM,
                    );
                }
            }
        }
    }

    unsafe fn layout_controls(width: i32, height: i32) {
        let layout = ui_layout(width, height);
        let controls = CONTROLS.with(|controls| *controls.borrow());
        for (i, stored) in controls.iter().enumerate() {
            let control = *stored as win32::HWND;
            if control.is_null() {
                continue;
            }
            let (x, y, w, h) = layout.get(i);
            win32::MoveWindow(control, x, y, w, h, 1);
        }
    }

    unsafe fn refresh(hwnd: win32::HWND) {
        let Some(session) = session_ptr(hwnd) else {
            return;
        };
        let title = format!("{WINDOW_TITLE} | {}", session.status_line());
        let title_wide = win32::to_wide(&title);
        win32::SetWindowTextW(hwnd, title_wide.as_ptr());

        let controls = CONTROLS.with(|controls| *controls.borrow());
        let viewport = controls[2] as win32::HWND;
        if !viewport.is_null() {
            let text = session.viewport_lines().join("\r\n");
            let text_wide = win32::to_wide(&text);
            win32::SetWindowTextW(viewport, text_wide.as_ptr());
        }
        let list = controls[1] as win32::HWND;
        if !list.is_null() {
            win32::SendMessageW(list, win32::LB_SETCURSEL, session.scenario_index(), 0);
        }
        let log = controls[3] as win32::HWND;
        if !log.is_null() {
            win32::SendMessageW(log, win32::LB_RESETCONTENT, 0, 0);
            for line in session.log_lines() {
                let line_wide = win32::to_wide(&line);
                win32::SendMessageW(
                    log,
                    win32::LB_ADDSTRING,
                    0,
                    line_wide.as_ptr() as win32::LPARAM,
                );
            }
        }
    }

    unsafe fn handle_command(hwnd: win32::HWND, control_id: u16, notify: u16) {
        let Some(session) = session_ptr(hwnd) else {
            return;
        };
        if control_id == CONTROL_IDS[1] && notify == win32::LBN_SELCHANGE {
            let list = CONTROLS.with(|controls| controls.borrow()[1]) as win32::HWND;
            if !list.is_null() {
                let index = win32::SendMessageW(list, win32::LB_GETCURSEL, 0, 0);
                if index >= 0 {
                    session.select_scenario(index as usize);
                }
            }
            refresh(hwnd);
            return;
        }
        if notify != win32::BN_CLICKED {
            return;
        }
        match control_id {
            id if id == CONTROL_IDS[4] => {
                session.run_step();
            }
            id if id == CONTROL_IDS[5] => {
                session.run_all();
            }
            id if id == CONTROL_IDS[6] => {
                session.reset();
            }
            id if id == CONTROL_IDS[7] => {
                win32::DestroyWindow(hwnd);
                return;
            }
            _ => return,
        }
        refresh(hwnd);
    }

    unsafe fn paint(hwnd: win32::HWND) {
        let mut ps: win32::PAINTSTRUCT = zeroed();
        let hdc = win32::BeginPaint(hwnd, &mut ps);
        if hdc.is_null() {
            return;
        }
        let mut rc: win32::RECT = zeroed();
        win32::GetClientRect(hwnd, &mut rc);
        let layout = ui_layout(rc.right - rc.left, rc.bottom - rc.top);

        let white = win32::GetStockObject(win32::WHITE_BRUSH) as win32::HBRUSH;
        if !white.is_null() {
            win32::FillRect(hdc, &rc, white);
        }
        win32::SetBkMode(hdc, win32::TRANSPARENT);
        win32::SetTextColor(hdc, TEXT_COLOR);

        let face = win32::to_wide("Segoe UI");
        let font = win32::CreateFontW(
            -16,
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
        let old_font = if font.is_null() {
            null_mut()
        } else {
            win32::SelectObject(hdc, font as win32::HGDIOBJ)
        };

        let (bx, by, bw, bh) = layout.banner;
        let mut banner_rect = win32::RECT {
            left: bx,
            top: by,
            right: bx + bw,
            bottom: by + bh,
        };
        let banner = win32::to_wide(contract::MODE_BANNER);
        win32::DrawTextW(
            hdc,
            banner.as_ptr(),
            -1,
            &mut banner_rect,
            win32::DT_LEFT | win32::DT_VCENTER | win32::DT_WORDBREAK | win32::DT_NOPREFIX,
        );

        let black = win32::GetStockObject(win32::BLACK_BRUSH) as win32::HBRUSH;
        if !black.is_null() {
            let (x, y, w, h) = layout.viewport;
            let thickness = 2;
            let borders = [
                win32::RECT {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + thickness,
                },
                win32::RECT {
                    left: x,
                    top: y + h - thickness,
                    right: x + w,
                    bottom: y + h,
                },
                win32::RECT {
                    left: x,
                    top: y,
                    right: x + thickness,
                    bottom: y + h,
                },
                win32::RECT {
                    left: x + w - thickness,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
            ];
            for border in &borders {
                win32::FillRect(hdc, border, black);
            }
        }

        if !old_font.is_null() {
            win32::SelectObject(hdc, old_font);
        }
        if !font.is_null() {
            win32::DeleteObject(font as win32::HGDIOBJ);
        }
        win32::EndPaint(hwnd, &ps);
    }
}

#[cfg(test)]
mod unit_window_layout {
    use super::*;

    fn overlaps(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
        a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
    }

    fn rects(layout: UiLayout) -> [(i32, i32, i32, i32); 8] {
        [
            layout.banner,
            layout.scenario_list,
            layout.viewport,
            layout.log_list,
            layout.btn_step,
            layout.btn_run,
            layout.btn_reset,
            layout.btn_exit,
        ]
    }

    #[test]
    fn unit_window_control_ids_unique() {
        let mut sorted = CONTROL_IDS;
        sorted.sort_unstable();
        for pair in sorted.windows(2) {
            assert_ne!(pair[0], pair[1]);
        }
        assert_eq!(CONTROL_IDS.len(), 8);
        assert_eq!(CONTROL_LABELS.len(), 8);
    }

    #[test]
    fn unit_window_control_labels_cover_actions_and_banner() {
        assert_eq!(CONTROL_LABELS[0], contract::MODE_BANNER);
        for label in ["Run step", "Run all", "Reset", "Exit"] {
            assert!(CONTROL_LABELS.contains(&label), "missing {label}");
        }
    }

    #[test]
    fn unit_window_layout_non_overlapping_with_margins() {
        for (w, h) in [(240, 200), (640, 480), (960, 640), (1600, 900)] {
            let layout = ui_layout(w, h);
            let all = rects(layout);
            for (i, a) in all.iter().enumerate() {
                assert!(a.0 >= 12 && a.1 >= 12, "margin violated at {w}x{h}: {a:?}");
                assert!(a.2 > 0 && a.3 > 0, "non-positive rect at {w}x{h}: {a:?}");
                assert!(a.0 + a.2 <= w.max(240), "right overflow: {a:?}");
                assert!(a.1 + a.3 <= h.max(200), "bottom overflow: {a:?}");
                for (j, b) in all.iter().enumerate() {
                    if i != j {
                        assert!(!overlaps(*a, *b), "overlap {i}/{j} at {w}x{h}: {a:?} {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn unit_window_layout_scales_with_window_size() {
        let small = ui_layout(800, 600);
        let large = ui_layout(1200, 900);
        assert!(large.banner.2 > small.banner.2);
        assert!(large.scenario_list.2 > small.scenario_list.2);
        assert!(large.viewport.2 > small.viewport.2);
        assert!(large.viewport.3 > small.viewport.3);
        assert!(large.log_list.3 > small.log_list.3);
        assert!(large.btn_step.2 > small.btn_step.2);
        assert_eq!(ui_layout(800, 600), small);
    }
}
