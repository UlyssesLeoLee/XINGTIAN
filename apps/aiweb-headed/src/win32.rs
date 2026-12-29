//! Win32 FFI 声明与 UTF-16LE 辅助（纯 std，零第三方 crate）。
//!
//! 所有结构体布局严格匹配 Win64 ABI；`extern "system"` 回调不得跨越 unwind。
//! 非 Windows 平台下仅编译平台无关的 `to_wide`。

#![allow(
    dead_code,
    non_snake_case,
    non_camel_case_types,
    clippy::upper_case_acronyms
)]

/// 将 UTF-8 字符串编码为 UTF-16LE 并以 NUL 结尾；代理对按标准 UTF-16 编码。
pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
mod ffi {
    use std::ffi::{c_char, c_int, c_void};

    pub type BOOL = c_int;
    pub type DWORD = u32;
    pub type UINT = u32;
    pub type ATOM = u16;
    pub type COLORREF = u32;
    pub type WPARAM = usize;
    pub type LPARAM = isize;
    pub type LRESULT = isize;
    pub type LONG_PTR = isize;
    pub type HANDLE = *mut c_void;
    pub type HWND = HANDLE;
    pub type HINSTANCE = HANDLE;
    pub type HDC = HANDLE;
    pub type HBRUSH = HANDLE;
    pub type HFONT = HANDLE;
    pub type HGDIOBJ = HANDLE;
    pub type HCURSOR = HANDLE;
    pub type HICON = HANDLE;
    pub type HMENU = HANDLE;
    pub type LPCWSTR = *const u16;
    pub type LPWSTR = *mut u16;
    pub type LPCSTR = *const c_char;
    pub type WNDPROC = Option<unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT>;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct WNDCLASSW {
        pub style: UINT,
        pub lpfnWndProc: WNDPROC,
        pub cbClsExtra: c_int,
        pub cbWndExtra: c_int,
        pub hInstance: HINSTANCE,
        pub hIcon: HICON,
        pub hCursor: HCURSOR,
        pub hbrBackground: HBRUSH,
        pub lpszMenuName: LPCWSTR,
        pub lpszClassName: LPCWSTR,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct RECT {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct POINT {
        pub x: i32,
        pub y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct PAINTSTRUCT {
        pub hdc: HDC,
        pub fErase: BOOL,
        pub rcPaint: RECT,
        pub fRestore: BOOL,
        pub fIncUpdate: BOOL,
        pub rgbReserved: [u8; 32],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct MSG {
        pub hwnd: HWND,
        pub message: UINT,
        pub wParam: WPARAM,
        pub lParam: LPARAM,
        pub time: DWORD,
        pub pt: POINT,
    }

    pub const WM_CREATE: UINT = 0x0001;
    pub const WM_DESTROY: UINT = 0x0002;
    pub const WM_MOVE: UINT = 0x0003;
    pub const WM_SIZE: UINT = 0x0005;
    pub const WM_SETTEXT: UINT = 0x000C;
    pub const WM_PAINT: UINT = 0x000F;
    pub const WM_CLOSE: UINT = 0x0010;
    pub const WM_SETFONT: UINT = 0x0030;
    pub const WM_COMMAND: UINT = 0x0111;

    pub const BN_CLICKED: u16 = 0;
    pub const LBN_SELCHANGE: u16 = 1;
    pub const LB_ADDSTRING: UINT = 0x0180;
    pub const LB_RESETCONTENT: UINT = 0x0184;
    pub const LB_SETCURSEL: UINT = 0x0186;
    pub const LB_GETCURSEL: UINT = 0x0188;

    pub const CW_USEDEFAULT: c_int = i32::MIN;
    pub const SW_SHOWNORMAL: c_int = 1;
    pub const GWLP_USERDATA: c_int = -21;

    pub const WS_OVERLAPPEDWINDOW: DWORD = 0x00CF_0000;
    pub const WS_VISIBLE: DWORD = 0x1000_0000;
    pub const WS_CHILD: DWORD = 0x4000_0000;
    pub const WS_VSCROLL: DWORD = 0x0020_0000;
    pub const WS_BORDER: DWORD = 0x0080_0000;
    pub const WS_TABSTOP: DWORD = 0x0001_0000;
    pub const WS_EX_CLIENTEDGE: DWORD = 0x0000_0200;
    pub const BS_PUSHBUTTON: DWORD = 0x0000_0000;
    pub const SS_LEFT: DWORD = 0x0000_0000;
    pub const LBS_NOTIFY: DWORD = 0x0000_0001;
    pub const LBS_HASSTRINGS: DWORD = 0x0000_0040;

    pub const IDC_ARROW: usize = 32512;
    pub const TRANSPARENT: c_int = 1;
    pub const WHITE_BRUSH: c_int = 0;
    pub const BLACK_BRUSH: c_int = 4;

    pub const DEFAULT_CHARSET: DWORD = 1;
    pub const OUT_DEFAULT_PRECIS: DWORD = 0;
    pub const CLIP_DEFAULT_PRECIS: DWORD = 0;
    pub const DEFAULT_QUALITY: DWORD = 0;
    pub const DEFAULT_PITCH: DWORD = 0;
    pub const FW_NORMAL: c_int = 400;

    pub const DT_LEFT: UINT = 0x0000_0000;
    pub const DT_CENTER: UINT = 0x0000_0001;
    pub const DT_VCENTER: UINT = 0x0000_0004;
    pub const DT_WORDBREAK: UINT = 0x0000_0010;
    pub const DT_SINGLELINE: UINT = 0x0000_0020;
    pub const DT_NOPREFIX: UINT = 0x0000_0800;

    #[link(name = "user32")]
    extern "system" {
        pub fn RegisterClassW(lpWndClass: *const WNDCLASSW) -> ATOM;
        pub fn CreateWindowExW(
            dwExStyle: DWORD,
            lpClassName: LPCWSTR,
            lpWindowName: LPCWSTR,
            dwStyle: DWORD,
            x: c_int,
            y: c_int,
            nWidth: c_int,
            nHeight: c_int,
            hWndParent: HWND,
            hMenu: HMENU,
            hInstance: HINSTANCE,
            lpParam: *mut c_void,
        ) -> HWND;
        pub fn GetMessageW(
            lpMsg: *mut MSG,
            hWnd: HWND,
            wMsgFilterMin: UINT,
            wMsgFilterMax: UINT,
        ) -> BOOL;
        pub fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
        pub fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;
        pub fn BeginPaint(hWnd: HWND, lpPaint: *mut PAINTSTRUCT) -> HDC;
        pub fn EndPaint(hWnd: HWND, lpPaint: *const PAINTSTRUCT) -> BOOL;
        pub fn FillRect(hDC: HDC, lprc: *const RECT, hbr: HBRUSH) -> c_int;
        pub fn DrawTextW(
            hDC: HDC,
            lpchText: LPCWSTR,
            cchText: c_int,
            lprc: *mut RECT,
            uFormat: UINT,
        ) -> c_int;
        pub fn GetClientRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
        pub fn LoadCursorW(hInstance: HINSTANCE, lpCursorName: LPCWSTR) -> HCURSOR;
        pub fn SendMessageW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
        pub fn SetWindowTextW(hWnd: HWND, lpString: LPCWSTR) -> BOOL;
        pub fn PostQuitMessage(nExitCode: c_int);
        pub fn DefWindowProcW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
        pub fn GetWindowLongPtrW(hWnd: HWND, nIndex: c_int) -> LONG_PTR;
        pub fn SetWindowLongPtrW(hWnd: HWND, nIndex: c_int, dwNewLong: LONG_PTR) -> LONG_PTR;
        pub fn ShowWindow(hWnd: HWND, nCmdShow: c_int) -> BOOL;
        pub fn UpdateWindow(hWnd: HWND) -> BOOL;
        pub fn DestroyWindow(hWnd: HWND) -> BOOL;
        pub fn MoveWindow(
            hWnd: HWND,
            x: c_int,
            y: c_int,
            nWidth: c_int,
            nHeight: c_int,
            bRepaint: BOOL,
        ) -> BOOL;
    }

    #[link(name = "gdi32")]
    extern "system" {
        pub fn SetTextColor(hDC: HDC, color: COLORREF) -> COLORREF;
        pub fn SetBkMode(hDC: HDC, iBkMode: c_int) -> c_int;
        pub fn CreateFontW(
            cHeight: c_int,
            cWidth: c_int,
            cEscapement: c_int,
            cOrientation: c_int,
            cWeight: c_int,
            bItalic: DWORD,
            bUnderline: DWORD,
            bStrikeOut: DWORD,
            iCharSet: DWORD,
            iOutPrecision: DWORD,
            iClipPrecision: DWORD,
            iQuality: DWORD,
            iPitchAndFamily: DWORD,
            pszFaceName: LPCWSTR,
        ) -> HFONT;
        pub fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
        pub fn DeleteObject(hObject: HGDIOBJ) -> BOOL;
        pub fn GetStockObject(iObject: c_int) -> HGDIOBJ;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetModuleHandleW(lpModuleName: LPCWSTR) -> HMODULE;
        pub fn GetLastError() -> DWORD;
    }

    pub type HMODULE = HANDLE;
}

#[cfg(windows)]
#[allow(unused_imports)]
pub use ffi::*;

#[cfg(test)]
mod unit_win32_encoding {
    use super::*;

    #[test]
    fn unit_win32_to_wide_ascii_nul_terminated() {
        let wide = to_wide("HEAD");
        assert_eq!(
            wide,
            vec![b'H' as u16, b'E' as u16, b'A' as u16, b'D' as u16, 0]
        );
        assert_eq!(to_wide(""), vec![0]);
    }

    #[test]
    fn unit_win32_to_wide_cjk_and_emoji_surrogate_pair() {
        let wide = to_wide("中\u{1F600}");
        // '中' = U+4E2D, U+1F600 = D83D DE00, trailing NUL.
        assert_eq!(wide, vec![0x4E2D, 0xD83D, 0xDE00, 0]);
        assert_eq!(wide.len(), 4);
    }
}
