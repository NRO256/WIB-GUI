use crate::platform::win32::{
    BOOL, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, COLOR_BTNFACE, COLOR_HOTLIGHT, COLOR_WINDOW,
    COLOR_WINDOWTEXT, COLORREF, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWORD, DeleteObject, DestroyIcon, DwmSetWindowAttribute,
    ExtractIconExW, FF_DONTCARE, FF_MODERN, FIXED_PITCH, FW_BOLD, FW_NORMAL, GetModuleHandleW,
    GetSysColor, GetSystemDirectoryW, GetSystemMetricsForDpi, HBRUSH, HCF_HIGHCONTRASTON, HFONT,
    HICON, HIGHCONTRASTW, HKEY_CURRENT_USER, HWND, IMAGE_ICON, LPARAM, LR_DEFAULTCOLOR,
    LVM_GETHEADER, LVM_SETBKCOLOR, LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, LoadImageW, MulDiv,
    OUT_DEFAULT_PRECIS, RRF_RT_REG_DWORD, RegGetValueW, SM_CXICON, SM_CXSMICON, SM_CYICON,
    SM_CYSMICON, SPI_GETHIGHCONTRAST, SendMessageW, SetWindowTheme, SystemParametersInfoW,
    make_int_resource_w, to_wide_null,
};
use std::path::Path;

pub const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as COLORREF) | ((g as COLORREF) << 8) | ((b as COLORREF) << 16)
}

// ライトモード配色
pub const COLOR_TAB_BG: COLORREF = rgb(255, 255, 255);
pub const COLOR_CODE_BG: COLORREF = rgb(248, 250, 252);
pub const COLOR_OK_BG: COLORREF = rgb(236, 253, 245);
pub const COLOR_WARN_BG: COLORREF = rgb(255, 251, 235);
pub const COLOR_DANGER_BG: COLORREF = rgb(254, 242, 242);

pub const COLOR_TEXT_PRIMARY: COLORREF = rgb(15, 23, 42);
pub const COLOR_TEXT_SECONDARY: COLORREF = rgb(71, 85, 105);
pub const COLOR_TEXT_INFO: COLORREF = rgb(15, 58, 120);
pub const COLOR_TEXT_OK: COLORREF = rgb(21, 107, 61);
pub const COLOR_TEXT_WARN: COLORREF = rgb(146, 64, 14);
pub const COLOR_TEXT_DANGER: COLORREF = rgb(185, 28, 28);

// ダークモード配色（WCAG 2.2 AA 4.5:1 以上）
pub const COLOR_DARK_WINDOW_BG: COLORREF = rgb(32, 32, 32);
pub const COLOR_DARK_TAB_BG: COLORREF = rgb(37, 37, 38);
pub const COLOR_DARK_TAB_HEADER_BG: COLORREF = rgb(45, 45, 48);
pub const COLOR_DARK_TAB_BORDER: COLORREF = rgb(72, 72, 76);
pub const COLOR_DARK_INPUT_BG: COLORREF = rgb(25, 25, 25);
pub const COLOR_DARK_CODE_BG: COLORREF = rgb(22, 24, 28);
pub const COLOR_DARK_OK_BG: COLORREF = rgb(20, 52, 32);
pub const COLOR_DARK_WARN_BG: COLORREF = rgb(66, 48, 12);
pub const COLOR_DARK_DANGER_BG: COLORREF = rgb(69, 20, 20);

pub const COLOR_DARK_TEXT_PRIMARY: COLORREF = rgb(240, 242, 245);
pub const COLOR_DARK_TEXT_SECONDARY: COLORREF = rgb(190, 195, 204);
pub const COLOR_DARK_TEXT_INFO: COLORREF = rgb(130, 195, 255);
pub const COLOR_DARK_TEXT_OK: COLORREF = rgb(134, 239, 172);
pub const COLOR_DARK_TEXT_WARN: COLORREF = rgb(253, 224, 71);
pub const COLOR_DARK_TEXT_DANGER: COLORREF = rgb(252, 165, 165);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationLevel {
    Ok,
    Warn,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Idle,
    Running,
    Ok,
    Warn,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub high_contrast: bool,
    pub dark_mode: bool,
    pub window_bg: COLORREF,
    pub tab_bg: COLORREF,
    pub tab_header_bg: COLORREF,
    pub tab_border: COLORREF,
    pub input_bg: COLORREF,
    pub code_bg: COLORREF,
    pub ok_bg: COLORREF,
    pub warn_bg: COLORREF,
    pub danger_bg: COLORREF,
    pub text_primary: COLORREF,
    pub text_secondary: COLORREF,
    pub text_info: COLORREF,
    pub text_ok: COLORREF,
    pub text_warn: COLORREF,
    pub text_danger: COLORREF,
}

impl ThemePalette {
    pub fn current() -> Self {
        let high_contrast = is_high_contrast();
        let dark_mode = !high_contrast && is_system_dark_mode();
        let sys_window = unsafe { GetSysColor(COLOR_WINDOW) };
        let sys_window_text = unsafe { GetSysColor(COLOR_WINDOWTEXT) };
        let sys_btn_face = unsafe { GetSysColor(COLOR_BTNFACE) };
        let sys_hotlight = unsafe { GetSysColor(COLOR_HOTLIGHT) };

        if high_contrast {
            let info = if sys_hotlight != sys_btn_face {
                sys_hotlight
            } else {
                sys_window_text
            };
            Self {
                high_contrast: true,
                dark_mode: false,
                window_bg: sys_btn_face,
                tab_bg: sys_btn_face,
                tab_header_bg: sys_btn_face,
                tab_border: sys_window_text,
                input_bg: sys_window,
                code_bg: sys_window,
                ok_bg: sys_btn_face,
                warn_bg: sys_btn_face,
                danger_bg: sys_btn_face,
                text_primary: sys_window_text,
                text_secondary: sys_window_text,
                text_info: info,
                text_ok: sys_window_text,
                text_warn: sys_window_text,
                text_danger: sys_window_text,
            }
        } else if dark_mode {
            Self {
                high_contrast: false,
                dark_mode: true,
                window_bg: COLOR_DARK_WINDOW_BG,
                tab_bg: COLOR_DARK_TAB_BG,
                tab_header_bg: COLOR_DARK_TAB_HEADER_BG,
                tab_border: COLOR_DARK_TAB_BORDER,
                input_bg: COLOR_DARK_INPUT_BG,
                code_bg: COLOR_DARK_CODE_BG,
                ok_bg: COLOR_DARK_OK_BG,
                warn_bg: COLOR_DARK_WARN_BG,
                danger_bg: COLOR_DARK_DANGER_BG,
                text_primary: COLOR_DARK_TEXT_PRIMARY,
                text_secondary: COLOR_DARK_TEXT_SECONDARY,
                text_info: COLOR_DARK_TEXT_INFO,
                text_ok: COLOR_DARK_TEXT_OK,
                text_warn: COLOR_DARK_TEXT_WARN,
                text_danger: COLOR_DARK_TEXT_DANGER,
            }
        } else {
            Self {
                high_contrast: false,
                dark_mode: false,
                window_bg: sys_btn_face,
                tab_bg: COLOR_TAB_BG,
                tab_header_bg: sys_btn_face,
                tab_border: rgb(208, 213, 221),
                input_bg: sys_window,
                code_bg: COLOR_CODE_BG,
                ok_bg: COLOR_OK_BG,
                warn_bg: COLOR_WARN_BG,
                danger_bg: COLOR_DANGER_BG,
                text_primary: COLOR_TEXT_PRIMARY,
                text_secondary: COLOR_TEXT_SECONDARY,
                text_info: COLOR_TEXT_INFO,
                text_ok: COLOR_TEXT_OK,
                text_warn: COLOR_TEXT_WARN,
                text_danger: COLOR_TEXT_DANGER,
            }
        }
    }
}

pub struct FontGuard(pub HFONT);

impl Drop for FontGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DeleteObject(self.0);
            }
            self.0 = std::ptr::null_mut();
        }
    }
}

pub struct BrushGuard(pub HBRUSH);

impl Drop for BrushGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DeleteObject(self.0);
            }
            self.0 = std::ptr::null_mut();
        }
    }
}

pub struct IconGuard(pub HICON);

impl Drop for IconGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DestroyIcon(self.0);
            }
            self.0 = std::ptr::null_mut();
        }
    }
}

pub fn scale(v: i32, dpi: u32) -> i32 {
    unsafe { MulDiv(v, dpi as i32, 96) }
}

pub fn is_high_contrast() -> bool {
    let mut hc = HIGHCONTRASTW::default();
    let ok =
        unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, (&raw mut hc).cast(), 0) };
    ok != 0 && (hc.dwFlags & HCF_HIGHCONTRASTON) != 0
}

pub fn is_system_dark_mode() -> bool {
    let subkey = to_wide_null("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let val_name = to_wide_null("AppsUseLightTheme");
    let mut val: DWORD = 1;
    let mut size: DWORD = std::mem::size_of::<DWORD>() as DWORD;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            val_name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut val).cast(),
            &raw mut size,
        )
    };
    status == 0 && val == 0
}

pub fn apply_dwm_dark_mode(hwnd: HWND, dark: bool) {
    if hwnd.is_null() {
        return;
    }
    let val: BOOL = i32::from(dark);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const val).cast(),
            std::mem::size_of::<BOOL>() as DWORD,
        );
    }
}

pub fn apply_control_theme(hwnd: HWND, theme_name: Option<&str>) {
    if hwnd.is_null() {
        return;
    }
    match theme_name {
        Some("") => {
            let empty = to_wide_null("");
            unsafe {
                let _ = SetWindowTheme(hwnd, empty.as_ptr(), empty.as_ptr());
            }
        }
        Some(name) => {
            let w = to_wide_null(name);
            unsafe {
                let _ = SetWindowTheme(hwnd, w.as_ptr(), std::ptr::null());
            }
        }
        None => unsafe {
            let _ = SetWindowTheme(hwnd, std::ptr::null(), std::ptr::null());
        },
    }
}

pub fn apply_listview_theme(hwnd_list: HWND, pal: &ThemePalette) {
    if hwnd_list.is_null() {
        return;
    }
    let hwnd_header = unsafe { SendMessageW(hwnd_list, LVM_GETHEADER, 0, 0) } as HWND;
    if pal.high_contrast {
        apply_control_theme(hwnd_list, None);
        apply_control_theme(hwnd_header, Some(""));
    } else if pal.dark_mode {
        apply_control_theme(hwnd_list, Some("DarkMode_Explorer"));
        apply_control_theme(hwnd_header, Some("DarkMode_ItemsView"));
    } else {
        apply_control_theme(hwnd_list, Some("Explorer"));
        apply_control_theme(hwnd_header, Some("Explorer"));
    }
    let bg = if pal.dark_mode || pal.high_contrast {
        pal.input_bg
    } else {
        COLOR_TAB_BG
    };
    unsafe {
        SendMessageW(hwnd_list, LVM_SETBKCOLOR, 0, bg as LPARAM);
        SendMessageW(hwnd_list, LVM_SETTEXTBKCOLOR, 0, bg as LPARAM);
        SendMessageW(hwnd_list, LVM_SETTEXTCOLOR, 0, pal.text_primary as LPARAM);
    }
}

pub struct Theme {
    pub palette: ThemePalette,
    pub font_normal: FontGuard,
    pub font_bold: FontGuard,
    pub font_mono: FontGuard,
    pub brush_window_bg: BrushGuard,
    pub brush_tab_bg: BrushGuard,
    pub brush_input_bg: BrushGuard,
    pub brush_code_bg: BrushGuard,
    pub brush_ok_bg: BrushGuard,
    pub brush_warn_bg: BrushGuard,
    pub brush_danger_bg: BrushGuard,
}

impl Theme {
    pub fn for_dpi(dpi: u32) -> Self {
        let dpi = dpi.max(96);
        let h_ui = -unsafe { MulDiv(19, dpi as i32, 144) };
        let face_ui = to_wide_null("BIZ UDPゴシック");
        let face_mono = to_wide_null("BIZ UDゴシック");
        let palette = ThemePalette::current();

        unsafe {
            let font_normal = CreateFontW(
                h_ui,
                0,
                0,
                0,
                FW_NORMAL,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                DEFAULT_PITCH | FF_DONTCARE,
                face_ui.as_ptr(),
            );
            let font_bold = CreateFontW(
                h_ui,
                0,
                0,
                0,
                FW_BOLD,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                DEFAULT_PITCH | FF_DONTCARE,
                face_ui.as_ptr(),
            );
            let font_mono = CreateFontW(
                h_ui,
                0,
                0,
                0,
                FW_NORMAL,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                FIXED_PITCH | FF_MODERN,
                face_mono.as_ptr(),
            );

            Self {
                font_normal: FontGuard(font_normal),
                font_bold: FontGuard(font_bold),
                font_mono: FontGuard(font_mono),
                brush_window_bg: BrushGuard(CreateSolidBrush(palette.window_bg)),
                brush_tab_bg: BrushGuard(CreateSolidBrush(palette.tab_bg)),
                brush_input_bg: BrushGuard(CreateSolidBrush(palette.input_bg)),
                brush_code_bg: BrushGuard(CreateSolidBrush(palette.code_bg)),
                brush_ok_bg: BrushGuard(CreateSolidBrush(palette.ok_bg)),
                brush_warn_bg: BrushGuard(CreateSolidBrush(palette.warn_bg)),
                brush_danger_bg: BrushGuard(CreateSolidBrush(palette.danger_bg)),
                palette,
            }
        }
    }

    pub fn refresh_system_mode(&mut self) {
        let palette = ThemePalette::current();
        self.palette = palette;
        unsafe {
            self.brush_window_bg = BrushGuard(CreateSolidBrush(palette.window_bg));
            self.brush_tab_bg = BrushGuard(CreateSolidBrush(palette.tab_bg));
            self.brush_input_bg = BrushGuard(CreateSolidBrush(palette.input_bg));
            self.brush_code_bg = BrushGuard(CreateSolidBrush(palette.code_bg));
            self.brush_ok_bg = BrushGuard(CreateSolidBrush(palette.ok_bg));
            self.brush_warn_bg = BrushGuard(CreateSolidBrush(palette.warn_bg));
            self.brush_danger_bg = BrushGuard(CreateSolidBrush(palette.danger_bg));
        }
    }
}

fn try_extract_icon(dll_path: &Path, index: i32) -> Option<(IconGuard, IconGuard)> {
    let path_str = dll_path.to_string_lossy();
    let path_w = to_wide_null(&path_str);
    let mut large: HICON = std::ptr::null_mut();
    let mut small: HICON = std::ptr::null_mut();
    let count =
        unsafe { ExtractIconExW(path_w.as_ptr(), index, &raw mut large, &raw mut small, 1) };
    if count > 0 && (!large.is_null() || !small.is_null()) {
        Some((IconGuard(large), IconGuard(small)))
    } else {
        if !large.is_null() {
            unsafe {
                DestroyIcon(large);
            }
        }
        if !small.is_null() {
            unsafe {
                DestroyIcon(small);
            }
        }
        None
    }
}

/// 埋め込みリソース（ID 1）から DPI に応じた大小アイコンを読み込み、失敗時はシステム DLL へフォールバックする。
pub fn load_app_icons(dpi: u32) -> (IconGuard, IconGuard) {
    let dpi = dpi.max(96);
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let cx_big = GetSystemMetricsForDpi(SM_CXICON, dpi).max(32);
        let cy_big = GetSystemMetricsForDpi(SM_CYICON, dpi).max(32);
        let cx_sm = GetSystemMetricsForDpi(SM_CXSMICON, dpi).max(16);
        let cy_sm = GetSystemMetricsForDpi(SM_CYSMICON, dpi).max(16);

        let big = LoadImageW(
            hinst,
            make_int_resource_w(1),
            IMAGE_ICON,
            cx_big,
            cy_big,
            LR_DEFAULTCOLOR,
        ) as HICON;
        let sm = LoadImageW(
            hinst,
            make_int_resource_w(1),
            IMAGE_ICON,
            cx_sm,
            cy_sm,
            LR_DEFAULTCOLOR,
        ) as HICON;

        if !big.is_null() || !sm.is_null() {
            return (IconGuard(big), IconGuard(sm));
        }
    }

    let mut buf = [0u16; 260];
    let len = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) };
    if len > 0 && (len as usize) < buf.len() {
        let sys_dir = String::from_utf16_lossy(&buf[..len as usize]);
        let sys_path = Path::new(&sys_dir);
        if let Some(pair) = try_extract_icon(&sys_path.join("imageres.dll"), 31) {
            return pair;
        }
        if let Some(pair) = try_extract_icon(&sys_path.join("shell32.dll"), 8) {
            return pair;
        }
    }
    (
        IconGuard(std::ptr::null_mut()),
        IconGuard(std::ptr::null_mut()),
    )
}
