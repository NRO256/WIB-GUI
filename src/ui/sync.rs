//! 状態と UI コントロール間の同期（ドライブ一覧、ターゲット入力、プレビュー、進捗表示）。

use crate::domain::guide::generate_restore_guide;
use crate::domain::validation::{
    BackupTarget, DriveInfo, PlanCheckOutcome, ValidationError, evaluate_backup_plan,
    format_elapsed, format_gib, validate_credentials, validate_unc_path,
};
use crate::domain::wbadmin::build_command_preview;
use crate::platform::drive::enumerate_fixed_drives;
use crate::platform::process::WorkerKind;
use crate::platform::win32::{
    BM_GETCHECK, BST_CHECKED, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL, EM_GETSEL,
    EM_REPLACESEL, EM_SETPASSWORDCHAR, EM_SETSEL, EnableWindow, FALSE, GWL_STYLE, GetFocus,
    GetWindowLongPtrW, GetWindowTextLengthW, HWND, InvalidateRect, LPARAM, LVIF_STATE, LVIF_TEXT,
    LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_DELETEALLITEMS, LVM_GETITEMSTATE, LVM_GETNEXTITEM,
    LVM_INSERTITEMW, LVM_SETITEMSTATE, LVM_SETITEMTEXTW, LVNI_SELECTED, PBM_SETMARQUEE,
    PBM_SETSTATE, PBS_MARQUEE, PBST_NORMAL, SB_SETTEXTW, SW_HIDE, SW_SHOW, SendMessageW, SetFocus,
    SetWindowLongPtrW, ShowWindow, TRUE, WPARAM, get_window_text, set_window_text, to_wide_null,
};
use crate::ui::APP_TITLE_BASE;
use crate::ui::state::AppState;
use crate::ui::theme::{StatusTone, ValidationLevel};
use crate::ui::uia;

pub fn set_status_bar(hwnd_status: HWND, left: Option<&str>, right: Option<&str>) {
    if let Some(txt) = left {
        let w = to_wide_null(txt);
        unsafe {
            SendMessageW(hwnd_status, SB_SETTEXTW, 0, w.as_ptr() as LPARAM);
        }
    }
    if let Some(txt) = right {
        let w = to_wide_null(txt);
        unsafe {
            SendMessageW(hwnd_status, SB_SETTEXTW, 1, w.as_ptr() as LPARAM);
        }
    }
    unsafe {
        InvalidateRect(hwnd_status, std::ptr::null(), TRUE);
    }
}

pub fn switch_tab(st: &mut AppState, new_tab: usize) {
    st.current_tab = new_tab;
    let show_flag = |b: bool| if b { SW_SHOW } else { SW_HIDE };
    unsafe {
        for &h in &st.t1_controls {
            ShowWindow(h, show_flag(new_tab == 0));
        }
        for &h in &st.t2_controls {
            ShowWindow(h, show_flag(new_tab == 1));
        }
        for &h in &st.t3_controls {
            ShowWindow(h, show_flag(new_tab == 2));
        }
        let backup_running = st
            .worker
            .as_ref()
            .is_some_and(|w| w.kind() == WorkerKind::Backup);
        let target_focus = match new_tab {
            0 => {
                if backup_running {
                    st.t1_btn_stop
                } else {
                    st.t1_src_list
                }
            }
            1 => st.t2_radio_local,
            _ => st.t3_target_edit,
        };
        if GetFocus() != st.hwnd_tab {
            SetFocus(target_focus);
        }
    }
}

pub fn set_lv_checkbox(lv: HWND, item: i32, checked: bool) {
    let state_val = if checked { 2u32 << 12 } else { 1u32 << 12 };
    let lvi = LVITEMW {
        mask: LVIF_STATE,
        iItem: item,
        state: state_val,
        stateMask: 0xF000,
        ..Default::default()
    };
    unsafe {
        SendMessageW(
            lv,
            LVM_SETITEMSTATE,
            item as usize,
            (&raw const lvi) as LPARAM,
        );
    }
}

pub fn set_lv_selected(lv: HWND, item: i32) {
    let lvi = LVITEMW {
        mask: LVIF_STATE,
        iItem: item,
        state: LVIS_FOCUSED | LVIS_SELECTED,
        stateMask: LVIS_FOCUSED | LVIS_SELECTED,
        ..Default::default()
    };
    unsafe {
        SendMessageW(
            lv,
            LVM_SETITEMSTATE,
            item as usize,
            (&raw const lvi) as LPARAM,
        );
    }
}

fn is_lv_checked(lv: HWND, item: i32) -> bool {
    let state = unsafe { SendMessageW(lv, LVM_GETITEMSTATE, item as usize, 0xF000) } as u32;
    (state >> 12) == 2
}

pub fn set_lv_text(lv: HWND, item: i32, subitem: i32, text: &str) {
    let mut txt_w = to_wide_null(text);
    let lvi = LVITEMW {
        mask: LVIF_TEXT,
        iItem: item,
        iSubItem: subitem,
        pszText: txt_w.as_mut_ptr(),
        ..Default::default()
    };
    unsafe {
        SendMessageW(
            lv,
            LVM_SETITEMTEXTW,
            item as usize,
            (&raw const lvi) as LPARAM,
        );
    }
}

pub fn selected_combo_drive_letter(combo: HWND, drives: &[DriveInfo]) -> Option<char> {
    let sel = unsafe { SendMessageW(combo, CB_GETCURSEL, 0, 0) };
    if sel >= 0 && (sel as usize) < drives.len() {
        Some(drives[sel as usize].letter)
    } else {
        None
    }
}

fn select_combo_by_letter(combo: HWND, drives: &[DriveInfo], letter: Option<char>) {
    if drives.is_empty() {
        return;
    }
    let idx = letter
        .and_then(|c| {
            drives
                .iter()
                .position(|d| d.letter.eq_ignore_ascii_case(&c))
        })
        .or_else(|| drives.iter().position(DriveInfo::is_ntfs))
        .unwrap_or(0);
    unsafe {
        SendMessageW(combo, CB_SETCURSEL, idx, 0);
    }
}

pub fn refresh_drives(st: &mut AppState) {
    let is_rescan = !st.all_drives.is_empty();
    let prev_checked = if is_rescan {
        selected_includes(st)
    } else {
        Vec::new()
    };
    let prev_t1_dst = if is_rescan {
        selected_combo_drive_letter(st.t1_dst_combo, &st.target_drives)
    } else {
        None
    };
    let prev_t2_dst = if is_rescan {
        selected_combo_drive_letter(st.t2_dst_combo, &st.target_drives)
    } else {
        None
    };

    st.all_drives = enumerate_fixed_drives();
    st.target_drives = st
        .all_drives
        .iter()
        .filter(|d| !d.is_system)
        .cloned()
        .collect();

    unsafe {
        SendMessageW(st.t1_src_list, LVM_DELETEALLITEMS, 0, 0);
        SendMessageW(st.t1_dst_combo, CB_RESETCONTENT, 0, 0);
        SendMessageW(st.t2_dst_combo, CB_RESETCONTENT, 0, 0);
    }

    for (idx, d) in st.all_drives.iter().enumerate() {
        let mut drive_w = to_wide_null(&format!("{}:\\", d.letter));
        let lvi = LVITEMW {
            mask: LVIF_TEXT,
            iItem: idx as i32,
            iSubItem: 0,
            pszText: drive_w.as_mut_ptr(),
            ..Default::default()
        };
        unsafe {
            SendMessageW(
                st.t1_src_list,
                LVM_INSERTITEMW,
                0,
                (&raw const lvi) as LPARAM,
            );
        }
        let label = if d.label.is_empty() {
            "ローカル ディスク"
        } else {
            &d.label
        };
        let free_str = format_gib(d.free_bytes);
        let total_str = format_gib(d.total_bytes);
        let kind_str = d.kind_label();
        set_lv_text(st.t1_src_list, idx as i32, 1, label);
        set_lv_text(st.t1_src_list, idx as i32, 2, &d.fs_name);
        set_lv_text(
            st.t1_src_list,
            idx as i32,
            3,
            &format!("{free_str} / {total_str}"),
        );
        set_lv_text(st.t1_src_list, idx as i32, 4, &kind_str);

        let should_check = if is_rescan {
            prev_checked
                .iter()
                .any(|c| c.eq_ignore_ascii_case(&d.letter))
        } else {
            d.is_system
        };
        set_lv_checkbox(st.t1_src_list, idx as i32, should_check);
    }

    if !st.all_drives.is_empty() {
        set_lv_selected(st.t1_src_list, 0);
    }

    for d in &st.target_drives {
        let item_w = to_wide_null(&d.format_display());
        unsafe {
            SendMessageW(st.t1_dst_combo, CB_ADDSTRING, 0, item_w.as_ptr() as LPARAM);
            SendMessageW(st.t2_dst_combo, CB_ADDSTRING, 0, item_w.as_ptr() as LPARAM);
        }
    }

    select_combo_by_letter(st.t1_dst_combo, &st.target_drives, prev_t1_dst);
    select_combo_by_letter(st.t2_dst_combo, &st.target_drives, prev_t2_dst);

    let count = st.all_drives.len();
    let msg = if is_rescan {
        format!("ドライブ一覧を再スキャンしました（{count} 台検出）")
    } else {
        format!("固定ドライブを {count} 台検出しました")
    };
    set_status_bar(st.hwnd_status, Some(&msg), None);
    if is_rescan {
        uia::announce(st.hwnd_main, &msg);
    }
}

pub fn selected_includes(st: &AppState) -> Vec<char> {
    let mut out = Vec::new();
    for (idx, d) in st.all_drives.iter().enumerate() {
        if is_lv_checked(st.t1_src_list, idx as i32) {
            out.push(d.letter);
        }
    }
    out
}

pub fn is_checked_radio(hwnd: HWND) -> bool {
    unsafe { SendMessageW(hwnd, BM_GETCHECK, 0, 0) as usize == BST_CHECKED }
}

struct TargetControls {
    radio_local: HWND,
    dst_combo: HWND,
    dst_unc_edit: HWND,
    cred_user_edit: HWND,
    cred_pass_edit: HWND,
}

fn read_target_controls(
    st: &AppState,
    ctrls: &TargetControls,
) -> Result<BackupTarget, ValidationError> {
    if is_checked_radio(ctrls.radio_local) {
        let sel = unsafe { SendMessageW(ctrls.dst_combo, CB_GETCURSEL, 0, 0) };
        if sel < 0 || (sel as usize) >= st.target_drives.len() {
            return Err(ValidationError::EmptyTarget);
        }
        Ok(BackupTarget::LocalDrive(
            st.target_drives[sel as usize].letter,
        ))
    } else {
        let raw_path = get_window_text(ctrls.dst_unc_edit);
        let path = validate_unc_path(&raw_path)?;
        let raw_user = get_window_text(ctrls.cred_user_edit);
        let raw_pass = get_window_text(ctrls.cred_pass_edit);
        let (user, password) = validate_credentials(
            if raw_user.is_empty() {
                None
            } else {
                Some(&raw_user)
            },
            if raw_pass.is_empty() {
                None
            } else {
                Some(&raw_pass)
            },
        )?;
        Ok(BackupTarget::NetworkUnc {
            path,
            user,
            password,
        })
    }
}

pub fn read_tab1_target(st: &AppState) -> Result<BackupTarget, ValidationError> {
    read_target_controls(
        st,
        &TargetControls {
            radio_local: st.t1_radio_local,
            dst_combo: st.t1_dst_combo,
            dst_unc_edit: st.t1_dst_unc_edit,
            cred_user_edit: st.t1_cred_user_edit,
            cred_pass_edit: st.t1_cred_pass_edit,
        },
    )
}

pub fn read_tab2_target(st: &AppState) -> Result<BackupTarget, ValidationError> {
    read_target_controls(
        st,
        &TargetControls {
            radio_local: st.t2_radio_local,
            dst_combo: st.t2_dst_combo,
            dst_unc_edit: st.t2_dst_unc_edit,
            cred_user_edit: st.t2_cred_user_edit,
            cred_pass_edit: st.t2_cred_pass_edit,
        },
    )
}

pub fn focus_target_for_error(st: &AppState, err: &ValidationError) {
    let target_hwnd = match err {
        ValidationError::NoIncludeDrives | ValidationError::InvalidDriveLetter(_) => st.t1_src_list,
        ValidationError::SameDrive(_)
        | ValidationError::SamePhysicalDisk { .. }
        | ValidationError::NotNtfs { .. } => st.t1_dst_combo,
        ValidationError::EmptyTarget => {
            if is_checked_radio(st.t1_radio_local) {
                st.t1_dst_combo
            } else {
                st.t1_dst_unc_edit
            }
        }
        ValidationError::InvalidUncPath(_) => st.t1_dst_unc_edit,
        ValidationError::InvalidCredentials(_) => st.t1_cred_user_edit,
    };
    unsafe {
        SetFocus(target_hwnd);
    }
}

pub fn toggle_password_visibility(chk: HWND, pass_edit: HWND) {
    let show = is_checked_radio(chk);
    let ch: WPARAM = if show { 0 } else { 0x25CF };
    unsafe {
        SendMessageW(pass_edit, EM_SETPASSWORDCHAR, ch, 0);
        InvalidateRect(pass_edit, std::ptr::null(), TRUE);
    }
}

pub fn apply_tab1_target_mode(st: &AppState) {
    let local_mode = is_checked_radio(st.t1_radio_local);
    let local_flag = if local_mode { TRUE } else { FALSE };
    let unc_flag = if local_mode { FALSE } else { TRUE };
    unsafe {
        let cur = GetFocus();
        if local_mode
            && (cur == st.t1_dst_unc_edit
                || cur == st.t1_btn_browse
                || cur == st.t1_cred_user_edit
                || cur == st.t1_cred_pass_edit
                || cur == st.t1_chk_show_pass)
        {
            SetFocus(st.t1_radio_local);
        } else if !local_mode && cur == st.t1_dst_combo {
            SetFocus(st.t1_radio_unc);
        }
        EnableWindow(st.t1_dst_combo, local_flag);
        EnableWindow(st.t1_dst_unc_edit, unc_flag);
        EnableWindow(st.t1_btn_browse, unc_flag);
        EnableWindow(st.t1_cred_user_edit, unc_flag);
        EnableWindow(st.t1_cred_pass_edit, unc_flag);
        EnableWindow(st.t1_chk_show_pass, unc_flag);
    }
}

pub fn apply_tab2_target_mode(st: &AppState) {
    let local_mode = is_checked_radio(st.t2_radio_local);
    let local_flag = if local_mode { TRUE } else { FALSE };
    let unc_flag = if local_mode { FALSE } else { TRUE };
    unsafe {
        let cur = GetFocus();
        if local_mode
            && (cur == st.t2_dst_unc_edit
                || cur == st.t2_btn_browse
                || cur == st.t2_cred_user_edit
                || cur == st.t2_cred_pass_edit
                || cur == st.t2_chk_show_pass)
        {
            SetFocus(st.t2_radio_local);
        } else if !local_mode && cur == st.t2_dst_combo {
            SetFocus(st.t2_radio_unc);
        }
        EnableWindow(st.t2_dst_combo, local_flag);
        EnableWindow(st.t2_dst_unc_edit, unc_flag);
        EnableWindow(st.t2_btn_browse, unc_flag);
        EnableWindow(st.t2_cred_user_edit, unc_flag);
        EnableWindow(st.t2_cred_pass_edit, unc_flag);
        EnableWindow(st.t2_chk_show_pass, unc_flag);
    }
}

pub fn selected_version_index(st: &AppState) -> Option<usize> {
    let sel = unsafe {
        SendMessageW(
            st.t2_ver_list,
            LVM_GETNEXTITEM,
            usize::MAX,
            LVNI_SELECTED as LPARAM,
        )
    };
    if sel >= 0 && (sel as usize) < st.versions.len() {
        Some(sel as usize)
    } else {
        None
    }
}

pub fn update_tab1_preview_and_validation(st: &mut AppState) {
    let includes = selected_includes(st);
    match read_tab1_target(st) {
        Ok(target) => {
            if includes.is_empty() {
                set_window_text(st.t1_cmd_edit, "");
                st.validation_level = ValidationLevel::Error;
                set_window_text(
                    st.t1_warn_lbl,
                    " 【エラー】バックアップ対象のドライブを1つ以上選択してください。",
                );
                unsafe {
                    InvalidateRect(st.t1_warn_lbl, std::ptr::null(), TRUE);
                }
                return;
            }
            let preview = build_command_preview(&includes, &target);
            set_window_text(st.t1_cmd_edit, &preview);

            match evaluate_backup_plan(&includes, &target, &st.all_drives) {
                Ok(PlanCheckOutcome::Ok {
                    estimated_used_bytes,
                    target_free_bytes,
                }) => {
                    st.validation_level = ValidationLevel::Ok;
                    let used_s = format_gib(estimated_used_bytes);
                    let msg = match target_free_bytes {
                        Some(free) => format!(
                            " 事前チェック: 問題ありません。（対象使用量目安: {used_s} / 保存先空き: {}）",
                            format_gib(free)
                        ),
                        None => {
                            format!(" 事前チェック: 問題ありません。（対象使用量目安: {used_s}）")
                        }
                    };
                    set_window_text(st.t1_warn_lbl, &msg);
                }
                Ok(PlanCheckOutcome::LowSpaceWarning {
                    estimated_used_bytes,
                    target_free_bytes,
                    target_drive,
                }) => {
                    st.validation_level = ValidationLevel::Warn;
                    let msg = format!(
                        " 【注意】保存先({target_drive}:)の空き容量（{}）が対象ドライブの使用量目安（{}）を下回っています。\n 空き容量不足でバックアップに失敗するおそれがあります。",
                        format_gib(target_free_bytes),
                        format_gib(estimated_used_bytes)
                    );
                    set_window_text(st.t1_warn_lbl, &msg);
                }
                Err(e) => {
                    st.validation_level = ValidationLevel::Error;
                    set_window_text(st.t1_warn_lbl, &format!(" 【エラー】{e}"));
                }
            }
        }
        Err(err) => {
            set_window_text(st.t1_cmd_edit, "");
            st.validation_level = ValidationLevel::Error;
            set_window_text(st.t1_warn_lbl, &format!(" 【エラー】{err}"));
        }
    }
    unsafe {
        InvalidateRect(st.t1_warn_lbl, std::ptr::null(), TRUE);
    }
}

pub fn update_tab3_guide(st: &AppState) {
    let target = get_window_text(st.t3_target_edit);
    let version = get_window_text(st.t3_ver_edit);
    let guide = generate_restore_guide(&target, &version);
    set_window_text(st.t3_guide_edit, &guide);
}

pub fn append_edit_line(hwnd_edit: HWND, line: &str) {
    let mut formatted = String::with_capacity(line.len() + 2);
    formatted.push_str(line);
    formatted.push_str("\r\n");
    let w = to_wide_null(&formatted);
    unsafe {
        let focused = GetFocus() == hwnd_edit;
        let mut sel_start: u32 = 0;
        let mut sel_end: u32 = 0;
        if focused {
            SendMessageW(
                hwnd_edit,
                EM_GETSEL,
                (&raw mut sel_start) as WPARAM,
                (&raw mut sel_end) as LPARAM,
            );
        }
        let len = GetWindowTextLengthW(hwnd_edit);
        SendMessageW(hwnd_edit, EM_SETSEL, len as usize, len as isize);
        SendMessageW(hwnd_edit, EM_REPLACESEL, 0, w.as_ptr() as LPARAM);
        if focused && (sel_end as i32) < len {
            SendMessageW(hwnd_edit, EM_SETSEL, sel_start as usize, sel_end as isize);
        }
    }
}

pub fn set_progress_marquee(st: &mut AppState, enable: bool) {
    if st.is_marquee == enable {
        return;
    }
    unsafe {
        let style = GetWindowLongPtrW(st.t1_progress, GWL_STYLE) as u32;
        if enable {
            SetWindowLongPtrW(st.t1_progress, GWL_STYLE, (style | PBS_MARQUEE) as isize);
            SendMessageW(st.t1_progress, PBM_SETSTATE, PBST_NORMAL, 0);
            SendMessageW(st.t1_progress, PBM_SETMARQUEE, 1, 40);
        } else {
            SendMessageW(st.t1_progress, PBM_SETMARQUEE, 0, 0);
            SetWindowLongPtrW(st.t1_progress, GWL_STYLE, (style & !PBS_MARQUEE) as isize);
        }
    }
    st.is_marquee = enable;
}

pub fn set_status_text_and_tone(
    st: &mut AppState,
    val_text: &str,
    tone: StatusTone,
    sb_right: &str,
) {
    st.status_tone = tone;
    set_window_text(st.t1_status_val, val_text);
    set_status_bar(st.hwnd_status, None, Some(sb_right));
    unsafe {
        InvalidateRect(st.t1_status_val, std::ptr::null(), TRUE);
    }
}

pub fn update_running_backup_indicators(st: &AppState) {
    let Some(started) = st.backup_started_at else {
        return;
    };
    if !st
        .worker
        .as_ref()
        .is_some_and(|w| w.kind() == WorkerKind::Backup)
    {
        return;
    }
    let elapsed = format_elapsed(started.elapsed().as_secs());
    let (status_txt, title_prefix) = if st.is_stopping {
        (
            format!("中断処理中... (経過 {elapsed})"),
            "[中断中]".to_string(),
        )
    } else if let Some(pct) = st.last_status_percent {
        (
            format!("処理中: {pct}% 完了 (経過 {elapsed})"),
            format!("[{pct}%]"),
        )
    } else {
        (
            format!("準備中... (経過 {elapsed})"),
            "[準備中]".to_string(),
        )
    };
    set_window_text(st.t1_status_val, &status_txt);
    set_status_bar(st.hwnd_status, None, Some(&status_txt));
    set_window_text(st.hwnd_main, &format!("{title_prefix} {APP_TITLE_BASE}"));
}

pub fn set_backup_running_ui(st: &mut AppState, running: bool) {
    unsafe {
        if running {
            EnableWindow(st.t1_btn_stop, TRUE);
            let cur_focus = GetFocus();
            let will_disable = [
                st.t1_btn_start,
                st.t1_btn_rescan,
                st.t1_src_list,
                st.t1_radio_local,
                st.t1_dst_combo,
                st.t1_radio_unc,
                st.t1_dst_unc_edit,
                st.t1_btn_browse,
                st.t1_cred_user_edit,
                st.t1_cred_pass_edit,
                st.t1_chk_show_pass,
            ];
            if will_disable.contains(&cur_focus) {
                SetFocus(st.t1_btn_stop);
            }
            for h in will_disable {
                EnableWindow(h, FALSE);
            }
            EnableWindow(st.t2_btn_fetch, FALSE);
        } else {
            EnableWindow(st.t1_btn_start, TRUE);
            EnableWindow(st.t1_btn_rescan, TRUE);
            EnableWindow(st.t1_src_list, TRUE);
            EnableWindow(st.t1_radio_local, TRUE);
            EnableWindow(st.t1_radio_unc, TRUE);
            EnableWindow(st.t2_btn_fetch, TRUE);
            apply_tab1_target_mode(st);
            if GetFocus() == st.t1_btn_stop {
                SetFocus(st.t1_btn_start);
            }
            EnableWindow(st.t1_btn_stop, FALSE);
        }
    }
}
