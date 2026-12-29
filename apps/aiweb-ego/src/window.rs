//! Ego 对标卡通真 3D 桌面窗口布局与 Win32 消息循环（纯 std，零第三方 crate）。
//!
//! 只渲染本地确定性夹具与软件 3D 管线；不是浏览器 / DOM / JS / 布局 / 渲染引擎，
//! 不监听网络、不写审计文件、不依赖无头内核。非 Windows 平台返回平台不支持错误。

use super::{contract, ego};

/// 控件顺序：banner、space_list、viewport、log_list、
/// Space +、Space -、Snapshot、Hand off、Take over、Exit。
pub const CONTROL_IDS: [u16; 10] = [2001, 2002, 2003, 2004, 2010, 2011, 2012, 2013, 2014, 2015];

pub const CONTROL_LABELS: [&str; 10] = [
    contract::MODE_BANNER,
    "Spaces (fixture)",
    "American cartoon true 3D viewport (software z-buffer)",
    "Event log (bounded 64)",
    "Space +",
    "Space -",
    "Snapshot",
    "Hand off",
    "Take over",
    "Exit",
];

/// 控件矩形，元素为 `(x, y, width, height)`，单位为像素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiLayout {
    pub banner: (i32, i32, i32, i32),
    pub space_list: (i32, i32, i32, i32),
    pub viewport: (i32, i32, i32, i32),
    pub log_list: (i32, i32, i32, i32),
    pub btn_space_next: (i32, i32, i32, i32),
    pub btn_space_prev: (i32, i32, i32, i32),
    pub btn_snapshot: (i32, i32, i32, i32),
    pub btn_handoff: (i32, i32, i32, i32),
    pub btn_takeover: (i32, i32, i32, i32),
    pub btn_exit: (i32, i32, i32, i32),
}

impl UiLayout {
    #[allow(dead_code)]
    fn get(&self, index: usize) -> (i32, i32, i32, i32) {
        match index {
            0 => self.banner,
            1 => self.space_list,
            2 => self.viewport,
            3 => self.log_list,
            4 => self.btn_space_next,
            5 => self.btn_space_prev,
            6 => self.btn_snapshot,
            7 => self.btn_handoff,
            8 => self.btn_takeover,
            9 => self.btn_exit,
            _ => (0, 0, 0, 0),
        }
    }
}

/// 依据窗口客户区尺寸计算互不重叠且含边距的控件布局。
pub fn ui_layout(width: i32, height: i32) -> UiLayout {
    let margin = 12;
    let gap = 8;
    let banner_h = 44;
    let btn_h = 28;
    let row_gap = 6;
    let bottom_h = 2 * btn_h + row_gap;
    let w = width.max(240);
    let h = height.max(260);
    let inner_w = w - 2 * margin;

    let banner = (margin, margin, inner_w, banner_h);
    let content_y = margin + banner_h + gap;
    let content_h = h - 2 * margin - banner_h - bottom_h - 3 * gap;

    let list_w = inner_w * 24 / 100;
    let main_x = margin + list_w + gap;
    let main_w = inner_w - list_w - gap;

    let log_h = content_h * 25 / 100;
    let viewport_h = content_h - log_h - gap;

    let space_list = (margin, content_y, list_w, content_h);
    let viewport = (main_x, content_y, main_w, viewport_h);
    let log_list = (main_x, content_y + viewport_h + gap, main_w, log_h);

    let btn_w = (main_w - 2 * gap) / 3;
    let row1_y = h - margin - bottom_h;
    let row2_y = h - margin - btn_h;
    let btn_space_next = (main_x, row1_y, btn_w, btn_h);
    let btn_space_prev = (main_x + (btn_w + gap), row1_y, btn_w, btn_h);
    let btn_snapshot = (main_x + 2 * (btn_w + gap), row1_y, btn_w, btn_h);
    let btn_handoff = (main_x, row2_y, btn_w, btn_h);
    let btn_takeover = (main_x + (btn_w + gap), row2_y, btn_w, btn_h);
    let btn_exit = (main_x + 2 * (btn_w + gap), row2_y, btn_w, btn_h);

    UiLayout {
        banner,
        space_list,
        viewport,
        log_list,
        btn_space_next,
        btn_space_prev,
        btn_snapshot,
        btn_handoff,
        btn_takeover,
        btn_exit,
    }
}

#[cfg(not(windows))]
pub fn run(_fixture: &mut ego::EgoFixture) -> Result<(), &'static str> {
    Err(contract::PLATFORM_UNSUPPORTED)
}

#[cfg(windows)]
pub fn run(fixture: &mut ego::EgoFixture) -> Result<(), &'static str> {
    platform::run(fixture)
}

#[cfg(windows)]
mod platform {
    use super::super::{render3d, win32};
    use super::*;
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::ptr::{copy_nonoverlapping, null, null_mut};
    use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

    const CLASS_NAME: &str = "AIWEB_EGO_CARTOON3D_CLASS";
    const WINDOW_TITLE: &str = "Ego-style Cartoon 3D (fixture) | NOT headless kernel";
    const TEXT_COLOR: win32::COLORREF = 0x0020_2020;
    const TIMER_ID: usize = 1;
    const TWO_PI: f32 = std::f32::consts::TAU;

    /// 由窗口独占的夹具指针；WM_CREATE 交给 GWLP_USERDATA，WM_DESTROY 或异常退出时回收。
    static OWNED_FIXTURE: AtomicIsize = AtomicIsize::new(0);
    static YAW_BITS: AtomicU32 = AtomicU32::new(0);
    static PITCH_BITS: AtomicU32 = AtomicU32::new(0);

    thread_local! {
        static CONTROLS: RefCell<[isize; 10]> = const { RefCell::new([0; 10]) };
    }

    fn camera() -> (f32, f32) {
        (
            f32::from_bits(YAW_BITS.load(Ordering::SeqCst)),
            f32::from_bits(PITCH_BITS.load(Ordering::SeqCst)),
        )
    }

    fn set_camera(yaw: f32, pitch: f32) {
        YAW_BITS.store(yaw.to_bits(), Ordering::SeqCst);
        PITCH_BITS.store(pitch.clamp(-0.6, 0.6).to_bits(), Ordering::SeqCst);
    }

    pub fn run(fixture: &mut ego::EgoFixture) -> Result<(), &'static str> {
        let replacement = ego::EgoFixture::new(None).map_err(|_| contract::UNKNOWN_SPACE)?;
        let owned = Box::new(std::mem::replace(fixture, replacement));
        let raw = Box::into_raw(owned);
        OWNED_FIXTURE.store(raw as isize, Ordering::SeqCst);
        set_camera(0.0, 0.12);

        // SAFETY: 所有 Win32 调用均使用 NUL 结尾宽字符串和有效句柄；
        // `raw` 在任意失败路径或消息循环结束后由 reclaim_owned 回收。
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
                return Err("ego_cartoon3d_class_registration_failed");
            }
            let title = win32::to_wide(WINDOW_TITLE);
            let hwnd = win32::CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                win32::WS_OVERLAPPEDWINDOW | win32::WS_VISIBLE,
                win32::CW_USEDEFAULT,
                win32::CW_USEDEFAULT,
                1024,
                720,
                null_mut(),
                null_mut(),
                instance,
                null_mut(),
            );
            if hwnd.is_null() {
                reclaim_owned();
                return Err("ego_cartoon3d_window_creation_failed");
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
        let stored = OWNED_FIXTURE.swap(0, Ordering::SeqCst);
        if stored != 0 {
            drop(Box::from_raw(stored as *mut ego::EgoFixture));
        }
        // swap(0) 保证 CONTROL_FONT 至多释放一次，与 release_fixture 幂等。
        let font = CONTROL_FONT.swap(0, Ordering::SeqCst);
        if font != 0 {
            win32::DeleteObject(font as win32::HGDIOBJ);
        }
    }

    /// 仅在当前消息期间有效的夹具引用；WM_DESTROY 前保证唯一且非空。
    unsafe fn fixture_ptr(hwnd: win32::HWND) -> Option<&'static mut ego::EgoFixture> {
        let stored = win32::GetWindowLongPtrW(hwnd, win32::GWLP_USERDATA);
        if stored == 0 {
            None
        } else {
            Some(&mut *(stored as *mut ego::EgoFixture))
        }
    }

    unsafe fn release_fixture(hwnd: win32::HWND) {
        win32::KillTimer(hwnd, TIMER_ID);
        let stored = win32::GetWindowLongPtrW(hwnd, win32::GWLP_USERDATA);
        if stored != 0 {
            win32::SetWindowLongPtrW(hwnd, win32::GWLP_USERDATA, 0);
            let current = OWNED_FIXTURE.load(Ordering::SeqCst);
            if current == stored
                && OWNED_FIXTURE
                    .compare_exchange(current, 0, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                drop(Box::from_raw(stored as *mut ego::EgoFixture));
            }
        }
        let font = CONTROL_FONT.swap(0, Ordering::SeqCst);
        if font != 0 {
            win32::DeleteObject(font as win32::HGDIOBJ);
        }
        CONTROLS.with(|controls| *controls.borrow_mut() = [0; 10]);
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
                let ptr = OWNED_FIXTURE.load(Ordering::SeqCst);
                if ptr != 0 {
                    win32::SetWindowLongPtrW(hwnd, win32::GWLP_USERDATA, ptr);
                }
                create_controls(hwnd);
                win32::SetTimer(hwnd, TIMER_ID, 66, null_mut());
                refresh(hwnd);
                0
            }
            win32::WM_SIZE => {
                let width = (lparam & 0xFFFF) as i32;
                let height = ((lparam >> 16) & 0xFFFF) as i32;
                layout_controls(width, height);
                0
            }
            win32::WM_TIMER => {
                let (yaw, pitch) = camera();
                set_camera((yaw + 0.035) % TWO_PI, pitch);
                win32::InvalidateRect(hwnd, null(), 0);
                0
            }
            win32::WM_KEYDOWN => {
                let (yaw, pitch) = camera();
                match wparam {
                    win32::VK_LEFT => set_camera(yaw - 0.12, pitch),
                    win32::VK_RIGHT => set_camera(yaw + 0.12, pitch),
                    win32::VK_UP => set_camera(yaw, pitch + 0.10),
                    win32::VK_DOWN => set_camera(yaw, pitch - 0.10),
                    _ => return win32::DefWindowProcW(hwnd, msg, wparam, lparam),
                }
                win32::InvalidateRect(hwnd, null(), 0);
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
                release_fixture(hwnd);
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

        for i in 0..CONTROL_IDS.len() {
            // viewport 索引 2 由父窗口 WM_PAINT 以真 3D 缓冲直接呈现，不创建遮挡子控件。
            if i == 2 {
                continue;
            }
            let (x, y, w, h) = layout.get(i);
            let (class, style, ex_style) = match i {
                0 => (
                    "STATIC",
                    win32::WS_CHILD | win32::WS_VISIBLE | win32::SS_LEFT,
                    0,
                ),
                1 | 3 => (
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
                for id in ego::SPACE_IDS {
                    let id_wide = win32::to_wide(id);
                    win32::SendMessageW(
                        control,
                        win32::LB_ADDSTRING,
                        0,
                        id_wide.as_ptr() as win32::LPARAM,
                    );
                }
            }
        }
        // 字体随父窗口生命周期持有，WM_DESTROY 时由 release_fixture 统一回收。
        if !font.is_null() {
            let previous = CONTROL_FONT.swap(font as isize, Ordering::SeqCst);
            if previous != 0 {
                win32::DeleteObject(previous as win32::HGDIOBJ);
            }
        }
    }

    static CONTROL_FONT: AtomicIsize = AtomicIsize::new(0);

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
        let Some(fixture) = fixture_ptr(hwnd) else {
            return;
        };
        let title = format!("{WINDOW_TITLE} | {}", fixture.status_line());
        let title_wide = win32::to_wide(&title);
        win32::SetWindowTextW(hwnd, title_wide.as_ptr());

        let controls = CONTROLS.with(|controls| *controls.borrow());
        let list = controls[1] as win32::HWND;
        if !list.is_null() {
            win32::SendMessageW(list, win32::LB_SETCURSEL, fixture.space_index(), 0);
        }
        let log = controls[3] as win32::HWND;
        if !log.is_null() {
            win32::SendMessageW(log, win32::LB_RESETCONTENT, 0, 0);
            for line in fixture.log_lines() {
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
        let Some(fixture) = fixture_ptr(hwnd) else {
            return;
        };
        if control_id == CONTROL_IDS[1] && notify == win32::LBN_SELCHANGE {
            let list = CONTROLS.with(|controls| controls.borrow()[1]) as win32::HWND;
            if !list.is_null() {
                let index = win32::SendMessageW(list, win32::LB_GETCURSEL, 0, 0);
                if index >= 0 {
                    fixture.select_space(index as usize);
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
                let next = (fixture.space_index() + 1) % ego::SPACE_IDS.len();
                fixture.select_space(next);
            }
            id if id == CONTROL_IDS[5] => {
                let prev =
                    (fixture.space_index() + ego::SPACE_IDS.len() - 1) % ego::SPACE_IDS.len();
                fixture.select_space(prev);
            }
            id if id == CONTROL_IDS[6] => {
                // 用户接管态下不触发 Agent 写入类操作（语义入口亦会拒绝）。
                if fixture.control() == ego::Control::Agent {
                    let _ = fixture.snapshot("viewport");
                }
            }
            id if id == CONTROL_IDS[7] => {
                if fixture.control() == ego::Control::Agent {
                    let _ = fixture.hand_off("desktop user handoff");
                }
            }
            id if id == CONTROL_IDS[8] => {
                let epoch = fixture.current_epoch();
                let _ = fixture.take_over(epoch);
            }
            id if id == CONTROL_IDS[9] => {
                win32::DestroyWindow(hwnd);
                return;
            }
            _ => return,
        }
        refresh(hwnd);
    }

    unsafe fn present_3d(hdc: win32::HDC, rect: (i32, i32, i32, i32), fixture: &ego::EgoFixture) {
        let (x, y, w, h) = rect;
        if w <= 0 || h <= 0 {
            return;
        }
        let (yaw, pitch) = camera();
        let pixels = render3d::render_frame(fixture, yaw, pitch, w as usize, h as usize);
        let mut bmi: win32::BITMAPINFO = zeroed();
        bmi.bmiHeader.biSize = size_of::<win32::BITMAPINFOHEADER>() as win32::DWORD;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h; // top-down DIB，首行即屏幕顶部
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = win32::BI_RGB;

        let mem_dc = win32::CreateCompatibleDC(hdc);
        if mem_dc.is_null() {
            return;
        }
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
            win32::DeleteDC(mem_dc);
            return;
        }
        let old = win32::SelectObject(mem_dc, bitmap);
        copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
        let drawn = win32::StretchDIBits(
            hdc,
            x,
            y,
            w,
            h,
            0,
            0,
            w,
            h,
            bits,
            &bmi,
            win32::DIB_RGB_COLORS,
            win32::SRCCOPY,
        );
        if drawn < 0 {
            // StretchDIBits 返回 GDI_ERROR：回收 GDI 资源并放弃本帧，不向 FFI 传播 panic。
            release_dib(mem_dc, bitmap, old);
            return;
        }
        release_dib(mem_dc, bitmap, old);
    }

    unsafe fn release_dib(mem_dc: win32::HDC, bitmap: win32::HBITMAP, old: win32::HGDIOBJ) {
        if !old.is_null() {
            win32::SelectObject(mem_dc, old);
        }
        win32::DeleteObject(bitmap as win32::HGDIOBJ);
        win32::DeleteDC(mem_dc);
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

        let font = CONTROL_FONT.load(Ordering::SeqCst) as win32::HFONT;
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

        if let Some(fixture) = fixture_ptr(hwnd) {
            present_3d(hdc, layout.viewport, fixture);
        }

        let black = win32::GetStockObject(win32::BLACK_BRUSH) as win32::HBRUSH;
        if !black.is_null() {
            let (x, y, w, h) = layout.viewport;
            let thickness = 3;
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
        win32::EndPaint(hwnd, &ps);
    }
}

#[cfg(test)]
mod unit_window_layout {
    use super::*;

    fn overlaps(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
        a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
    }

    fn rects(layout: UiLayout) -> [(i32, i32, i32, i32); 10] {
        [
            layout.banner,
            layout.space_list,
            layout.viewport,
            layout.log_list,
            layout.btn_space_next,
            layout.btn_space_prev,
            layout.btn_snapshot,
            layout.btn_handoff,
            layout.btn_takeover,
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
        assert_eq!(CONTROL_IDS.len(), 10);
        assert_eq!(CONTROL_LABELS.len(), 10);
    }

    #[test]
    fn unit_window_control_labels_cover_ego_actions_and_banner() {
        assert_eq!(CONTROL_LABELS[0], contract::MODE_BANNER);
        for label in [
            "Space +",
            "Space -",
            "Snapshot",
            "Hand off",
            "Take over",
            "Exit",
        ] {
            assert!(
                CONTROL_LABELS.contains(&label),
                "missing control label {label}"
            );
        }
    }

    #[test]
    fn unit_window_layout_non_overlapping_with_margins() {
        for (w, h) in [(240, 200), (640, 480), (1024, 720), (1600, 900)] {
            let layout = ui_layout(w, h);
            let all = rects(layout);
            for (i, a) in all.iter().enumerate() {
                assert!(a.0 >= 12 && a.1 >= 12, "margin violated at {w}x{h}: {a:?}");
                assert!(a.2 > 0 && a.3 > 0, "non-positive rect at {w}x{h}: {a:?}");
                assert!(a.0 + a.2 <= w.max(240), "right overflow: {a:?}");
                assert!(a.1 + a.3 <= h.max(260), "bottom overflow: {a:?}");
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
        assert!(large.viewport.2 > small.viewport.2);
        assert!(large.viewport.3 > small.viewport.3);
        assert!(large.log_list.3 > small.log_list.3);
        assert!(large.btn_exit.2 > small.btn_exit.2);
        assert_eq!(ui_layout(800, 600), small);
    }
}
