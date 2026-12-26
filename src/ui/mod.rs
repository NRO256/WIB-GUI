pub mod actions;
pub mod controls;
pub mod dialogs;
pub mod events;
pub mod layout;
pub mod menu;
pub mod state;
pub mod sync;
pub mod theme;
pub mod uia;

use crate::domain::config::{RectBounds, WindowGeometry, clamp_window_to_work_area};
use crate::platform::config::{load_window_geometry, save_window_geometry};
use crate::platform::process::{WM_APP_WORKER_EVENT, WorkerKind};
use crate::platform::win32::{
    ATOM, BeginPaint, COLOR_BTNFACE, CloseHandle, CoInitializeEx, CoUninitialize, CreateMutexW,
    CreatePen, CreateSolidBrush, CreateWindowExW, DLGC_WANTALLKEYS, DLGC_WANTTAB, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DWORD_PTR, DefSubclassProc,
    DefWindowProcW, DeleteObject, DestroyWindow, DispatchMessageW, DrawTextW, EM_SETSEL,
    ERROR_ALREADY_EXISTS, EndPaint, FALSE, FillRect, FindWindowW, FrameRect, GetClientRect,
    GetDpiForSystem, GetDpiForWindow, GetKeyState, GetLastActivePopup, GetLastError, GetMessageW,
    GetModuleHandleW, GetMonitorInfoW, GetNextDlgTabItem, GetParent, GetWindowPlacement, HANDLE,
    HDC, HWND, ICC_BAR_CLASSES, ICC_LISTVIEW_CLASSES, ICC_PROGRESS_CLASS, ICC_STANDARD_CLASSES,
    ICC_TAB_CLASSES, IDC_ARROW, IDI_APPLICATION, INITCOMMONCONTROLSEX, InitCommonControlsEx,
    InvalidateRect, IsDialogMessageW, IsIconic, IsWindowEnabled, KillTimer, LPARAM, LRESULT,
    LineTo, LoadCursorW, LoadIconW, MINMAXINFO, MONITOR_DEFAULTTONEAREST, MONITORINFO, MSG,
    MonitorFromRect, MoveToEx, OPAQUE, PAINTSTRUCT, POINT, PS_SOLID, PostQuitMessage, RECT,
    RegisterClassExW, RemoveWindowSubclass, SB_GETPARTS, SB_GETRECT, SB_GETTEXTLENGTHW,
    SB_GETTEXTW, SPI_GETWORKAREA, SW_RESTORE, SW_SHOW, SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED,
    SWP_NOACTIVATE, SWP_NOZORDER, SelectObject, SendMessageW, SetBkColor, SetBkMode, SetFocus,
    SetForegroundWindow, SetTextColor, SetWindowPos, ShowWindow, SystemParametersInfoW, TCIF_TEXT,
    TCITEMW, TCM_GETCURSEL, TCM_GETITEMCOUNT, TCM_GETITEMRECT, TCM_GETITEMW, TCM_SETCURSEL,
    TRANSPARENT, TRUE, TranslateMessage, UINT, UINT_PTR, UpdateWindow, VK_1, VK_2, VK_3, VK_A,
    VK_CONTROL, VK_F5, VK_MENU, VK_P, VK_S, VK_SHIFT, VK_TAB, WINDOWPLACEMENT, WM_CHAR, WM_CLOSE,
    WM_COMMAND, WM_CREATE, WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC,
    WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_GETDLGCODE, WM_GETMINMAXINFO, WM_KEYDOWN,
    WM_NCDESTROY, WM_NOTIFY, WM_PAINT, WM_SETTINGCHANGE, WM_SIZE, WM_SYSCOLORCHANGE, WM_SYSKEYDOWN,
    WM_TIMER, WNDCLASSEXW, WPARAM, WPF_RESTORETOMAXIMIZED, WS_OVERLAPPEDWINDOW, from_wide_slice,
    make_int_resource_w, set_window_text, to_wide_null,
};
use actions::{handle_command, print_restore_guide, save_restore_guide, start_fetch_versions};
use controls::{
    apply_all_fonts_and_margins, apply_theme_to_controls, apply_window_icons, create_initial_state,
};
use events::{handle_notify, handle_worker_events};
use layout::layout_controls;
use menu::attach_main_menu;
use state::AppState;
use std::cell::RefCell;
use sync::{
    read_tab1_target, refresh_drives, set_status_bar, switch_tab, update_running_backup_indicators,
    update_tab1_preview_and_validation, update_tab3_guide,
};
use theme::{StatusTone, Theme, ValidationLevel, load_app_icons, scale};

pub const APP_TITLE_BASE: &str = concat!(
    "WindowsImageBackup GUI (WIB-GUI) v",
    env!("CARGO_PKG_VERSION"),
    " [管理者]"
);

pub const TIMER_ID_BACKUP: UINT_PTR = 1;
const MAIN_WINDOW_CLASS: &str = "WibGuiMainWindowClass";
const SINGLE_INSTANCE_MUTEX: &str = "Local\\NRO_WIB_GUI_SingleInstance_Mutex";

thread_local! {
    static APP_STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

fn with_state<R>(f: impl FnOnce(&AppState) -> R) -> Option<R> {
    APP_STATE.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|guard| guard.as_ref().map(f))
    })
}

fn with_state_mut<R>(f: impl FnOnce(&mut AppState) -> R) -> Option<R> {
    APP_STATE.with(|cell| {
        cell.try_borrow_mut()
            .ok()
            .and_then(|mut guard| guard.as_mut().map(f))
    })
}

fn key_down(vk: i32) -> bool {
    (unsafe { GetKeyState(vk) } as u16 & 0x8000) != 0
}

struct MutexGuard(HANDLE);

impl Drop for MutexGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

fn try_acquire_single_instance() -> Option<MutexGuard> {
    let name_w = to_wide_null(SINGLE_INSTANCE_MUTEX);
    let handle = unsafe { CreateMutexW(std::ptr::null(), FALSE, name_w.as_ptr()) };
    if handle.is_null() {
        return Some(MutexGuard(std::ptr::null_mut()));
    }
    let last_err = unsafe { GetLastError() };
    if last_err == ERROR_ALREADY_EXISTS {
        let class_w = to_wide_null(MAIN_WINDOW_CLASS);
        unsafe {
            let existing = FindWindowW(class_w.as_ptr(), std::ptr::null());
            if !existing.is_null() {
                if IsIconic(existing) != 0 {
                    ShowWindow(existing, SW_RESTORE);
                }
                let popup = GetLastActivePopup(existing);
                let target = if !popup.is_null() { popup } else { existing };
                SetForegroundWindow(target);
            }
            CloseHandle(handle);
        }
        return None;
    }
    Some(MutexGuard(handle))
}

fn resolve_initial_window_rect(geom: &WindowGeometry, sys_dpi: u32) -> (i32, i32, i32, i32) {
    let default_w = scale(960, sys_dpi);
    let default_h = scale(820, sys_dpi);
    let min_w = scale(820, sys_dpi);
    let min_h = scale(710, sys_dpi);

    let work_rect = unsafe {
        if let (Some(x), Some(y)) = (geom.x, geom.y) {
            let probe_w = geom.width.unwrap_or(default_w).max(100);
            let probe_h = geom.height.unwrap_or(default_h).max(100);
            let probe = RECT {
                left: x,
                top: y,
                right: x + probe_w,
                bottom: y + probe_h,
            };
            let hmon = MonitorFromRect(&raw const probe, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO::default();
            if !hmon.is_null() && GetMonitorInfoW(hmon, &raw mut mi) != 0 {
                Some(mi.rcWork)
            } else {
                None
            }
        } else {
            None
        }
    }
    .or_else(|| {
        let mut work = RECT::default();
        let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0) };
        if ok != 0 { Some(work) } else { None }
    });

    if let Some(work) = work_rect {
        clamp_window_to_work_area(
            geom,
            RectBounds {
                left: work.left,
                top: work.top,
                right: work.right,
                bottom: work.bottom,
            },
            default_w,
            default_h,
            min_w,
            min_h,
        )
    } else {
        (
            crate::platform::win32::CW_USEDEFAULT,
            crate::platform::win32::CW_USEDEFAULT,
            default_w,
            default_h,
        )
    }
}

fn capture_and_save_window_geometry(hwnd: HWND) {
    let mut wp = WINDOWPLACEMENT::default();
    if unsafe { GetWindowPlacement(hwnd, &raw mut wp) } == 0 {
        return;
    }
    let maximized = wp.showCmd == SW_SHOWMAXIMIZED as u32
        || (wp.showCmd == SW_SHOWMINIMIZED as u32 && (wp.flags & WPF_RESTORETOMAXIMIZED) != 0);

    // rcNormalPosition はワークエリア基準座標のため、上・左タスクバー環境でのドリフトを補正する
    let mut rc = wp.rcNormalPosition;
    unsafe {
        let hmon = MonitorFromRect(&raw const rc, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO::default();
        if !hmon.is_null() && GetMonitorInfoW(hmon, &raw mut mi) != 0 {
            let offset_x = mi.rcWork.left - mi.rcMonitor.left;
            let offset_y = mi.rcWork.top - mi.rcMonitor.top;
            rc.left += offset_x;
            rc.right += offset_x;
            rc.top += offset_y;
            rc.bottom += offset_y;
        }
    }

    let width = (rc.right - rc.left).max(200);
    let height = (rc.bottom - rc.top).max(200);
    let geom = WindowGeometry {
        x: Some(rc.left),
        y: Some(rc.top),
        width: Some(width),
        height: Some(height),
        maximized,
    };
    save_window_geometry(&geom);
}

pub fn run_gui() -> i32 {
    let Some(_instance_guard) = try_acquire_single_instance() else {
        return 0;
    };

    unsafe {
        let co_hr = CoInitializeEx(std::ptr::null_mut(), 0x2); // COINIT_APARTMENTTHREADED
        let icce = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES
                | ICC_PROGRESS_CLASS
                | ICC_TAB_CLASSES
                | ICC_STANDARD_CLASSES
                | ICC_BAR_CLASSES,
        };
        InitCommonControlsEx(&raw const icce);

        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name = to_wide_null(MAIN_WINDOW_CLASS);
        let title = to_wide_null(APP_TITLE_BASE);

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: LoadIconW(std::ptr::null_mut(), make_int_resource_w(IDI_APPLICATION)),
            hCursor: LoadCursorW(std::ptr::null_mut(), make_int_resource_w(IDC_ARROW)),
            hbrBackground: (COLOR_BTNFACE + 1) as isize as crate::platform::win32::HBRUSH,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };

        let atom: ATOM = RegisterClassExW(&raw const wc);
        if atom == 0 {
            if co_hr >= 0 {
                CoUninitialize();
            }
            return 1;
        }

        let saved_geom = load_window_geometry();
        let sys_dpi = GetDpiForSystem().max(96);
        let (win_x, win_y, win_w, win_h) = resolve_initial_window_rect(&saved_geom, sys_dpi);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            win_x,
            win_y,
            win_w,
            win_h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            if co_hr >= 0 {
                CoUninitialize();
            }
            return 1;
        }

        attach_main_menu(hwnd);
        with_state(|st| {
            apply_window_icons(st);
            layout_controls(st);
        });

        let show_cmd = if saved_geom.maximized {
            SW_SHOWMAXIMIZED
        } else {
            SW_SHOW
        };
        ShowWindow(hwnd, show_cmd);
        UpdateWindow(hwnd);
        with_state(|st| {
            SetFocus(st.t1_src_list);
        });

        let mut msg = MSG::default();
        while GetMessageW(&raw mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            let main_enabled = IsWindowEnabled(hwnd) != 0;

            if main_enabled
                && msg.message == WM_KEYDOWN
                && msg.wParam == VK_TAB as usize
                && key_down(VK_CONTROL)
                && !key_down(VK_MENU)
            {
                let reverse = key_down(VK_SHIFT);
                with_state_mut(|st| {
                    let next = if reverse {
                        (st.current_tab + 2) % 3
                    } else {
                        (st.current_tab + 1) % 3
                    };
                    SendMessageW(st.hwnd_tab, TCM_SETCURSEL, next, 0);
                    switch_tab(st, next);
                });
                continue;
            }

            if main_enabled
                && msg.message == WM_SYSKEYDOWN
                && key_down(VK_MENU)
                && !key_down(VK_CONTROL)
            {
                let target_tab = match msg.wParam as u16 {
                    VK_1 => Some(0),
                    VK_2 => Some(1),
                    VK_3 => Some(2),
                    _ => None,
                };
                if let Some(tab) = target_tab {
                    with_state_mut(|st| {
                        SendMessageW(st.hwnd_tab, TCM_SETCURSEL, tab, 0);
                        switch_tab(st, tab);
                    });
                    continue;
                }
            }

            if main_enabled
                && msg.message == WM_KEYDOWN
                && msg.wParam == VK_F5 as usize
                && !key_down(VK_CONTROL)
                && !key_down(VK_MENU)
                && !key_down(VK_SHIFT)
            {
                let handled = with_state_mut(|st| match st.current_tab {
                    0 => {
                        if st.worker.is_none() {
                            refresh_drives(st);
                            update_tab1_preview_and_validation(st);
                        }
                        true
                    }
                    1 => {
                        if st.worker.is_none() {
                            start_fetch_versions(st);
                        }
                        true
                    }
                    _ => false,
                })
                .unwrap_or(false);
                if handled {
                    continue;
                }
            }

            if main_enabled
                && msg.message == WM_KEYDOWN
                && key_down(VK_CONTROL)
                && !key_down(VK_MENU)
                && !key_down(VK_SHIFT)
                && (msg.wParam == VK_S as usize || msg.wParam == VK_P as usize)
            {
                let wparam = msg.wParam;
                let handled = with_state_mut(|st| {
                    if st.current_tab == 2 {
                        if wparam == VK_S as usize {
                            save_restore_guide(st);
                        } else {
                            print_restore_guide(st);
                        }
                        true
                    } else {
                        false
                    }
                })
                .unwrap_or(false);
                if handled {
                    continue;
                }
            }

            if IsDialogMessageW(hwnd, &raw const msg) == 0 {
                TranslateMessage(&raw const msg);
                DispatchMessageW(&raw const msg);
            }
        }
        if co_hr >= 0 {
            CoUninitialize();
        }
        msg.wParam as i32
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let res = std::panic::catch_unwind(|| unsafe { wnd_proc_inner(hwnd, msg, wparam, lparam) });
    res.unwrap_or(0)
}

unsafe fn wnd_proc_inner(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            let state = create_initial_state(hwnd);
            APP_STATE.with(|cell| {
                *cell.borrow_mut() = Some(state);
            });
            with_state_mut(|st| {
                refresh_drives(st);
                if let Ok(target) = read_tab1_target(st) {
                    set_window_text(st.t3_target_edit, &target.as_wbadmin_target());
                }
                update_tab1_preview_and_validation(st);
                update_tab3_guide(st);
                layout_controls(st);
                switch_tab(st, 0);
                set_status_bar(st.hwnd_status, None, Some("状態: 待機中"));
            });
            0
        }
        WM_GETMINMAXINFO => {
            if lparam != 0 {
                let dpi = with_state(|s| s.dpi)
                    .unwrap_or_else(|| unsafe { GetDpiForWindow(hwnd) }.max(96));
                let mmi = unsafe { &mut *(lparam as *mut MINMAXINFO) };
                mmi.ptMinTrackSize.x = scale(820, dpi);
                mmi.ptMinTrackSize.y = scale(710, dpi);
            }
            0
        }
        WM_SIZE => {
            with_state(|st| {
                layout_controls(st);
            });
            0
        }
        WM_ERASEBKGND => {
            let handled = with_state(|st| {
                if st.theme.palette.dark_mode && !st.theme.palette.high_contrast {
                    let hdc = wparam as HDC;
                    let mut rc = RECT::default();
                    unsafe {
                        GetClientRect(hwnd, &raw mut rc);
                        FillRect(hdc, &raw const rc, st.theme.brush_window_bg.0);
                    }
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
            if handled {
                1
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
        WM_SYSCOLORCHANGE | WM_SETTINGCHANGE => {
            with_state_mut(|st| {
                st.theme.refresh_system_mode();
                apply_theme_to_controls(st);
            });
            unsafe {
                InvalidateRect(hwnd, std::ptr::null(), TRUE);
            }
            0
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam & 0xFFFF) as u32;
            let rect_ptr = lparam as *const RECT;
            unsafe {
                if !rect_ptr.is_null() {
                    let rc = *rect_ptr;
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        rc.left,
                        rc.top,
                        rc.right - rc.left,
                        rc.bottom - rc.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            with_state_mut(|st| {
                st.dpi = new_dpi.max(96);
                st.theme = Theme::for_dpi(st.dpi);
                let (new_big, new_sm) = load_app_icons(st.dpi);
                if !new_big.0.is_null() {
                    st.icon_large = new_big;
                }
                if !new_sm.0.is_null() {
                    st.icon_small = new_sm;
                }
                apply_window_icons(st);
                apply_all_fonts_and_margins(st);
                apply_theme_to_controls(st);
                layout_controls(st);
            });
            unsafe {
                InvalidateRect(hwnd, std::ptr::null(), TRUE);
            }
            0
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let ctrl = lparam as HWND;
            let brush = with_state(|st| unsafe {
                let pal = &st.theme.palette;
                if pal.high_contrast {
                    return None;
                }
                if st.is_readonly_code_edit(ctrl) {
                    SetBkMode(hdc, OPAQUE);
                    SetBkColor(hdc, pal.code_bg);
                    SetTextColor(hdc, pal.text_primary);
                    return Some(st.theme.brush_code_bg.0);
                }
                if st.is_editable_input(ctrl) {
                    if pal.dark_mode {
                        SetBkMode(hdc, OPAQUE);
                        SetBkColor(hdc, pal.input_bg);
                        SetTextColor(hdc, pal.text_secondary);
                        return Some(st.theme.brush_input_bg.0);
                    }
                    return None;
                }
                if ctrl == st.t1_warn_lbl {
                    let (bg, fg, br) = match st.validation_level {
                        ValidationLevel::Ok => (pal.ok_bg, pal.text_ok, st.theme.brush_ok_bg.0),
                        ValidationLevel::Warn => {
                            (pal.warn_bg, pal.text_warn, st.theme.brush_warn_bg.0)
                        }
                        ValidationLevel::Error => {
                            (pal.danger_bg, pal.text_danger, st.theme.brush_danger_bg.0)
                        }
                    };
                    SetBkMode(hdc, OPAQUE);
                    SetBkColor(hdc, bg);
                    SetTextColor(hdc, fg);
                    return Some(br);
                }
                if ctrl == st.t3_banner {
                    SetBkMode(hdc, OPAQUE);
                    SetBkColor(hdc, pal.danger_bg);
                    SetTextColor(hdc, pal.text_danger);
                    return Some(st.theme.brush_danger_bg.0);
                }
                if ctrl == st.t1_status_val {
                    let fg = match st.status_tone {
                        StatusTone::Idle => pal.text_secondary,
                        StatusTone::Running => pal.text_info,
                        StatusTone::Ok => pal.text_ok,
                        StatusTone::Warn => pal.text_warn,
                        StatusTone::Danger => pal.text_danger,
                    };
                    SetBkMode(hdc, TRANSPARENT);
                    SetBkColor(hdc, pal.tab_bg);
                    SetTextColor(hdc, fg);
                    return Some(st.theme.brush_tab_bg.0);
                }
                if st.is_secondary_label(ctrl) {
                    SetBkMode(hdc, TRANSPARENT);
                    SetBkColor(hdc, pal.tab_bg);
                    SetTextColor(hdc, pal.text_secondary);
                    return Some(st.theme.brush_tab_bg.0);
                }
                if st.is_tab_child(ctrl) {
                    SetBkMode(hdc, TRANSPARENT);
                    SetBkColor(hdc, pal.tab_bg);
                    SetTextColor(hdc, pal.text_primary);
                    return Some(st.theme.brush_tab_bg.0);
                }
                None
            })
            .flatten();
            brush.map_or_else(
                || unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
                |b| b as LRESULT,
            )
        }
        WM_CTLCOLORBTN => {
            let hdc = wparam as HDC;
            let ctrl = lparam as HWND;
            let brush = with_state(|st| unsafe {
                let pal = &st.theme.palette;
                if !pal.high_contrast && st.is_tab_child(ctrl) {
                    SetBkMode(hdc, TRANSPARENT);
                    SetBkColor(hdc, pal.tab_bg);
                    SetTextColor(hdc, pal.text_primary);
                    Some(st.theme.brush_tab_bg.0)
                } else {
                    None
                }
            })
            .flatten();
            brush.map_or_else(
                || unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
                |b| b as LRESULT,
            )
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let hdc = wparam as HDC;
            let ctrl = lparam as HWND;
            let brush = with_state(|st| unsafe {
                let pal = &st.theme.palette;
                if pal.high_contrast {
                    return None;
                }
                if st.is_readonly_code_edit(ctrl) {
                    SetBkMode(hdc, OPAQUE);
                    SetBkColor(hdc, pal.code_bg);
                    SetTextColor(hdc, pal.text_primary);
                    return Some(st.theme.brush_code_bg.0);
                }
                if pal.dark_mode {
                    SetBkMode(hdc, OPAQUE);
                    SetBkColor(hdc, pal.input_bg);
                    SetTextColor(hdc, pal.text_primary);
                    return Some(st.theme.brush_input_bg.0);
                }
                None
            })
            .flatten();
            brush.map_or_else(
                || unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
                |b| b as LRESULT,
            )
        }
        WM_TIMER => {
            if wparam == TIMER_ID_BACKUP {
                with_state(|st| {
                    update_running_backup_indicators(st);
                });
            }
            0
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            let code = ((wparam >> 16) & 0xFFFF) as u16;
            with_state_mut(|st| {
                handle_command(st, id, code);
                // モーダルダイアログ表示中に到着したワーカイベントの取りこぼしを回収
                handle_worker_events(st);
            });
            0
        }
        WM_NOTIFY => {
            with_state_mut(|st| {
                handle_notify(st, lparam);
            });
            0
        }
        WM_APP_WORKER_EVENT => {
            with_state_mut(|st| {
                handle_worker_events(st);
            });
            0
        }
        WM_CLOSE => {
            let is_backup_running = with_state(|s| {
                s.worker
                    .as_ref()
                    .is_some_and(|w| w.kind() == WorkerKind::Backup)
            })
            .unwrap_or(false);
            if is_backup_running {
                dialogs::show_warning(
                    hwnd,
                    "バックアップ実行中",
                    "現在バックアップを実行中です。安全のため、先に「バックアップ中断」ボタンで停止してからウィンドウを閉じてください。",
                );
                return 0;
            }
            capture_and_save_window_geometry(hwnd);
            unsafe {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            unsafe {
                KillTimer(hwnd, TIMER_ID_BACKUP);
            }
            APP_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    *guard = None;
                }
            });
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub unsafe extern "system" fn edit_ctrl_a_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
    uid: UINT_PTR,
    _ref_data: DWORD_PTR,
) -> LRESULT {
    let res = std::panic::catch_unwind(|| unsafe {
        match msg {
            WM_GETDLGCODE => {
                let code = DefSubclassProc(hwnd, msg, wparam, lparam);
                code & !(DLGC_WANTALLKEYS | DLGC_WANTTAB)
            }
            WM_KEYDOWN => {
                if wparam == VK_TAB as usize && !key_down(VK_CONTROL) && !key_down(VK_MENU) {
                    let parent = GetParent(hwnd);
                    if !parent.is_null() {
                        let prev = if key_down(VK_SHIFT) { TRUE } else { FALSE };
                        let next = GetNextDlgTabItem(parent, hwnd, prev);
                        if !next.is_null() && next != hwnd {
                            SetFocus(next);
                            return 0;
                        }
                    }
                }
                if wparam == VK_A as usize && key_down(VK_CONTROL) && !key_down(VK_MENU) {
                    SendMessageW(hwnd, EM_SETSEL, 0, -1);
                    return 0;
                }
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            WM_CHAR => {
                // Ctrl+A (0x01) および Tab (0x09) による警告音・誤入力を抑止
                if wparam == 0x01 || wparam == 0x09 {
                    return 0;
                }
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, edit_ctrl_a_proc, uid);
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            _ => DefSubclassProc(hwnd, msg, wparam, lparam),
        }
    });
    res.unwrap_or(0)
}

/// ダークモード時に SysTabControl32 のペイン・タブ見出しを WCAG AA 準拠の暗色で描画するサブクラス。
pub unsafe extern "system" fn tab_dark_subclass_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
    uid: UINT_PTR,
    _ref_data: DWORD_PTR,
) -> LRESULT {
    let res = std::panic::catch_unwind(|| unsafe {
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, tab_dark_subclass_proc, uid);
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }
        let dark_info = with_state(|st| {
            let p = st.theme.palette;
            if p.dark_mode && !p.high_contrast {
                Some((p, st.theme.font_normal.0, st.theme.font_bold.0))
            } else {
                None
            }
        })
        .flatten();
        let Some((pal, font_normal, font_bold)) = dark_info else {
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        };

        match msg {
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &raw mut ps);
                let mut rc = RECT::default();
                GetClientRect(hwnd, &raw mut rc);

                let br_win = CreateSolidBrush(pal.window_bg);
                let br_pane = CreateSolidBrush(pal.tab_bg);
                let br_hdr = CreateSolidBrush(pal.tab_header_bg);
                let br_border = CreateSolidBrush(pal.tab_border);

                FillRect(hdc, &raw const rc, br_win);

                let count = SendMessageW(hwnd, TCM_GETITEMCOUNT, 0, 0) as i32;
                let cur_sel = SendMessageW(hwnd, TCM_GETCURSEL, 0, 0) as i32;

                let mut pane_top = rc.top;
                if count > 0 {
                    let mut first_rc = RECT::default();
                    if SendMessageW(hwnd, TCM_GETITEMRECT, 0, (&raw mut first_rc) as LPARAM) != 0 {
                        pane_top = first_rc.bottom;
                    }
                }
                let pane_rc = RECT {
                    left: rc.left,
                    top: pane_top,
                    right: rc.right,
                    bottom: rc.bottom,
                };
                FillRect(hdc, &raw const pane_rc, br_pane);
                FrameRect(hdc, &raw const pane_rc, br_border);

                SetBkMode(hdc, TRANSPARENT);
                let mut text_buf = [0u16; 128];
                for i in 0..count {
                    let mut item_rc = RECT::default();
                    if SendMessageW(
                        hwnd,
                        TCM_GETITEMRECT,
                        i as usize,
                        (&raw mut item_rc) as LPARAM,
                    ) == 0
                    {
                        continue;
                    }
                    let selected = i == cur_sel;
                    let draw_rc = RECT {
                        left: item_rc.left,
                        top: if selected {
                            item_rc.top
                        } else {
                            item_rc.top + 2
                        },
                        right: item_rc.right,
                        bottom: if selected { pane_top + 1 } else { pane_top },
                    };
                    FillRect(
                        hdc,
                        &raw const draw_rc,
                        if selected { br_pane } else { br_hdr },
                    );
                    FrameRect(hdc, &raw const draw_rc, br_border);
                    if selected {
                        // 選択タブ下端の境界線を消してペインと一体化
                        let bottom_cover = RECT {
                            left: draw_rc.left + 1,
                            top: pane_top,
                            right: draw_rc.right - 1,
                            bottom: pane_top + 2,
                        };
                        FillRect(hdc, &raw const bottom_cover, br_pane);
                    }

                    let mut tci = TCITEMW {
                        mask: TCIF_TEXT,
                        pszText: text_buf.as_mut_ptr(),
                        cchTextMax: text_buf.len() as i32,
                        ..Default::default()
                    };
                    SendMessageW(hwnd, TCM_GETITEMW, i as usize, (&raw mut tci) as LPARAM);
                    let label = from_wide_slice(&text_buf);
                    let label_w: Vec<u16> = label.encode_utf16().collect();

                    let old_font =
                        SelectObject(hdc, if selected { font_bold } else { font_normal });
                    SetTextColor(
                        hdc,
                        if selected {
                            pal.text_primary
                        } else {
                            pal.text_secondary
                        },
                    );
                    let mut text_rc = draw_rc;
                    DrawTextW(
                        hdc,
                        label_w.as_ptr(),
                        label_w.len() as i32,
                        &raw mut text_rc,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                    SelectObject(hdc, old_font);
                }

                DeleteObject(br_win);
                DeleteObject(br_pane);
                DeleteObject(br_hdr);
                DeleteObject(br_border);
                EndPaint(hwnd, &raw const ps);
                0
            }
            _ => DefSubclassProc(hwnd, msg, wparam, lparam),
        }
    });
    res.unwrap_or(0)
}

/// ダークモード時に msctls_statusbar32 を暗色描画するサブクラス。
pub unsafe extern "system" fn status_dark_subclass_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
    uid: UINT_PTR,
    _ref_data: DWORD_PTR,
) -> LRESULT {
    let res = std::panic::catch_unwind(|| unsafe {
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, status_dark_subclass_proc, uid);
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }
        let dark_info = with_state(|st| {
            let p = st.theme.palette;
            if p.dark_mode && !p.high_contrast {
                Some((p, st.theme.font_normal.0))
            } else {
                None
            }
        })
        .flatten();
        let Some((pal, font_normal)) = dark_info else {
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        };

        match msg {
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &raw mut ps);
                let mut rc = RECT::default();
                GetClientRect(hwnd, &raw mut rc);

                let br_bg = CreateSolidBrush(pal.tab_bg);
                FillRect(hdc, &raw const rc, br_bg);

                let pen = CreatePen(PS_SOLID, 1, pal.tab_border);
                let old_pen = SelectObject(hdc, pen);
                MoveToEx(hdc, rc.left, rc.top, std::ptr::null_mut::<POINT>());
                LineTo(hdc, rc.right, rc.top);

                let mut parts = [0i32; 4];
                let part_count =
                    (SendMessageW(hwnd, SB_GETPARTS, parts.len(), parts.as_mut_ptr() as LPARAM)
                        as usize)
                        .min(parts.len());

                let old_font = SelectObject(hdc, font_normal);
                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, pal.text_primary);

                for i in 0..part_count {
                    let mut part_rc = RECT::default();
                    if SendMessageW(hwnd, SB_GETRECT, i, (&raw mut part_rc) as LPARAM) == 0 {
                        continue;
                    }
                    if i > 0 {
                        MoveToEx(
                            hdc,
                            part_rc.left,
                            part_rc.top + 3,
                            std::ptr::null_mut::<POINT>(),
                        );
                        LineTo(hdc, part_rc.left, part_rc.bottom - 3);
                    }
                    let len = (SendMessageW(hwnd, SB_GETTEXTLENGTHW, i, 0) & 0xFFFF) as usize;
                    if len > 0 {
                        let mut buf = vec![0u16; len + 1];
                        SendMessageW(hwnd, SB_GETTEXTW, i, buf.as_mut_ptr() as LPARAM);
                        let mut text_rc = RECT {
                            left: part_rc.left + 6,
                            top: part_rc.top,
                            right: part_rc.right - 6,
                            bottom: part_rc.bottom,
                        };
                        DrawTextW(
                            hdc,
                            buf.as_ptr(),
                            len as i32,
                            &raw mut text_rc,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                        );
                    }
                }

                SelectObject(hdc, old_font);
                SelectObject(hdc, old_pen);
                DeleteObject(pen);
                DeleteObject(br_bg);
                EndPaint(hwnd, &raw const ps);
                0
            }
            _ => DefSubclassProc(hwnd, msg, wparam, lparam),
        }
    });
    res.unwrap_or(0)
}
