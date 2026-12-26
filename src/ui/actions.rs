//! メニューおよびボタン・入力コントロールのコマンド処理。

use crate::domain::validation::{
    PlanCheckOutcome, evaluate_backup_plan, format_elapsed, format_gib,
};
use crate::domain::wbadmin::{
    build_command_preview, build_get_versions_args, build_start_backup_args,
};
use crate::platform::io::{browse_folder_dialog, copy_to_clipboard, save_text_with_dialog};
use crate::platform::print::print_text_document;
use crate::platform::process::{WorkerKind, spawn_wbadmin};
use crate::platform::win32::{
    BM_SETCHECK, BST_CHECKED, BST_UNCHECKED, CB_GETCURSEL, CB_SETCURSEL, CBN_SELCHANGE, EN_CHANGE,
    EnableWindow, FALSE, GetFocus, LVM_DELETEALLITEMS, PBM_SETPOS, PBM_SETSTATE, PBST_PAUSED,
    PostMessageW, SendMessageW, SetFocus, SetTimer, TCM_SETCURSEL, WM_CLOSE, get_window_text,
    set_window_text,
};
use crate::ui::controls::{
    ID_T1_BTN_BROWSE, ID_T1_BTN_CLEAR_LOG, ID_T1_BTN_COPY_CMD, ID_T1_BTN_RESCAN,
    ID_T1_BTN_SAVE_LOG, ID_T1_BTN_START, ID_T1_BTN_STOP, ID_T1_CHK_SHOW_PASS, ID_T1_CRED_PASS_EDIT,
    ID_T1_CRED_USER_EDIT, ID_T1_DST_COMBO, ID_T1_DST_UNC_EDIT, ID_T1_RADIO_LOCAL, ID_T1_RADIO_UNC,
    ID_T2_BTN_APPLY_GUIDE, ID_T2_BTN_BROWSE, ID_T2_BTN_COPY_VER, ID_T2_BTN_FETCH,
    ID_T2_BTN_SYNC_DST, ID_T2_CHK_SHOW_PASS, ID_T2_RADIO_LOCAL, ID_T2_RADIO_UNC, ID_T3_BTN_COPY,
    ID_T3_BTN_PRINT, ID_T3_BTN_SAVE, ID_T3_BTN_SYNC_DST, ID_T3_TARGET_EDIT, ID_T3_VER_EDIT,
};
use crate::ui::menu::{
    IDM_FILE_EXIT, IDM_FILE_PRINT_GUIDE, IDM_FILE_SAVE_GUIDE, IDM_FILE_SAVE_LOG, IDM_HELP_ABOUT,
    IDM_HELP_PORTAL, IDM_HELP_RELEASES, IDM_VIEW_RESCAN, IDM_VIEW_TAB1, IDM_VIEW_TAB2,
    IDM_VIEW_TAB3, PORTAL_URL, RELEASES_URL, open_https_url, show_about_dialog,
};
use crate::ui::state::AppState;
use crate::ui::sync::{
    append_edit_line, apply_tab1_target_mode, apply_tab2_target_mode, focus_target_for_error,
    is_checked_radio, read_tab1_target, read_tab2_target, refresh_drives,
    selected_combo_drive_letter, selected_includes, selected_version_index, set_backup_running_ui,
    set_progress_marquee, set_status_bar, set_status_text_and_tone, switch_tab,
    toggle_password_visibility, update_tab1_preview_and_validation, update_tab3_guide,
};
use crate::ui::theme::StatusTone;
use crate::ui::{APP_TITLE_BASE, TIMER_ID_BACKUP, dialogs, uia};
use std::sync::Arc;
use std::time::Instant;

pub fn apply_selected_version_to_guide(st: &mut AppState) {
    if let Some(idx) = selected_version_index(st) {
        let vid = st.versions[idx].version_id.clone();
        if let Ok(target) = read_tab2_target(st) {
            set_window_text(st.t3_target_edit, &target.as_wbadmin_target());
        }
        set_window_text(st.t3_ver_edit, &vid);
        update_tab3_guide(st);
        unsafe {
            SendMessageW(st.hwnd_tab, TCM_SETCURSEL, 2, 0);
        }
        switch_tab(st, 2);
        let msg = format!("バージョン「{vid}」を復元手順タブへ反映しました");
        set_status_bar(st.hwnd_status, Some(&msg), None);
        uia::announce(st.hwnd_main, &msg);
    }
}

pub fn start_fetch_versions(st: &mut AppState) {
    if st.worker.is_some() {
        dialogs::show_warning(
            st.hwnd_main,
            "実行中",
            "別の処理が実行中です。完了までお待ちください。",
        );
        return;
    }
    let target = match read_tab2_target(st) {
        Ok(t) => t,
        Err(e) => {
            dialogs::show_error(st.hwnd_main, "入力エラー", &e.to_string());
            return;
        }
    };
    unsafe {
        SendMessageW(st.t2_ver_list, LVM_DELETEALLITEMS, 0, 0);
        let cur_focus = GetFocus();
        if cur_focus == st.t2_btn_copy_ver
            || cur_focus == st.t2_btn_apply_guide
            || cur_focus == st.t2_btn_fetch
        {
            SetFocus(st.t2_out_edit);
        }
        EnableWindow(st.t2_btn_copy_ver, FALSE);
        EnableWindow(st.t2_btn_apply_guide, FALSE);
        EnableWindow(st.t2_btn_fetch, FALSE);
        EnableWindow(st.t1_btn_start, FALSE);
    }
    set_window_text(st.t2_btn_fetch, "取得中...");
    st.versions.clear();
    set_window_text(st.t2_out_edit, "既存バックアップを検索しています...\r\n");
    set_status_bar(st.hwnd_status, Some("既存バックアップを検索中..."), None);
    uia::announce(st.hwnd_main, "既存バックアップを検索しています");

    let args = build_get_versions_args(&target);
    st.worker = Some(spawn_wbadmin(
        st.hwnd_main,
        WorkerKind::GetVersions,
        args,
        Arc::clone(&st.event_queue),
    ));
}

pub fn save_backup_log(st: &AppState) {
    let content = get_window_text(st.t1_log_edit);
    if content.trim().is_empty() {
        let msg = "保存できる実行ログがありません";
        set_status_bar(st.hwnd_status, Some(msg), None);
        uia::announce(st.hwnd_main, msg);
        return;
    }
    match save_text_with_dialog(
        st.hwnd_main,
        "実行ログをテキストファイルに保存",
        "WIB-GUI_実行ログ.txt",
        &content,
    ) {
        Ok(Some(path)) => {
            let msg = format!("実行ログを保存しました: {}", path.display());
            set_status_bar(st.hwnd_status, Some(&msg), None);
            uia::announce(st.hwnd_main, &msg);
        }
        Ok(None) => {}
        Err(e) => dialogs::show_error(st.hwnd_main, "保存エラー", &e),
    }
}

pub fn save_restore_guide(st: &AppState) {
    let content = get_window_text(st.t3_guide_edit);
    match save_text_with_dialog(
        st.hwnd_main,
        "復元手順をテキストファイルに保存",
        "WindowsImageBackup_復元手順.txt",
        &content,
    ) {
        Ok(Some(path)) => {
            let msg = format!("復元手順を保存しました: {}", path.display());
            set_status_bar(st.hwnd_status, Some(&msg), None);
            uia::announce(st.hwnd_main, &msg);
        }
        Ok(None) => {}
        Err(e) => dialogs::show_error(st.hwnd_main, "保存エラー", &e),
    }
}

pub fn print_restore_guide(st: &AppState) {
    let content = get_window_text(st.t3_guide_edit);
    match print_text_document(st.hwnd_main, "WindowsImageBackup 復元手順ガイド", &content) {
        Ok(true) => {
            let msg = "復元手順をプリンタへ送信しました";
            set_status_bar(st.hwnd_status, Some(msg), None);
            uia::announce(st.hwnd_main, msg);
        }
        Ok(false) => {}
        Err(e) => dialogs::show_error(st.hwnd_main, "印刷エラー", &e),
    }
}

fn sync_tab1_target_to_tab3(st: &AppState) {
    let target_text = match read_tab1_target(st) {
        Ok(t) => t.as_wbadmin_target(),
        Err(_) => {
            if is_checked_radio(st.t1_radio_local) {
                selected_combo_drive_letter(st.t1_dst_combo, &st.target_drives)
                    .map(|c| format!("{c}:"))
                    .unwrap_or_default()
            } else {
                get_window_text(st.t1_dst_unc_edit).trim().to_string()
            }
        }
    };
    if !target_text.is_empty() {
        set_window_text(st.t3_target_edit, &target_text);
        update_tab3_guide(st);
        let msg = format!("バックアップタブの保存先（{target_text}）を反映しました");
        set_status_bar(st.hwnd_status, Some(&msg), None);
        uia::announce(st.hwnd_main, &msg);
    } else {
        dialogs::show_warning(
            st.hwnd_main,
            "反映不可",
            "バックアップ作成タブで保存先が指定されていません。",
        );
    }
}

pub fn handle_command(st: &mut AppState, id: usize, code: u16) {
    match id {
        // メニューバー項目
        IDM_FILE_SAVE_LOG => save_backup_log(st),
        IDM_FILE_SAVE_GUIDE => save_restore_guide(st),
        IDM_FILE_PRINT_GUIDE => print_restore_guide(st),
        IDM_FILE_EXIT => unsafe {
            PostMessageW(st.hwnd_main, WM_CLOSE, 0, 0);
        },
        IDM_VIEW_TAB1 => {
            unsafe {
                SendMessageW(st.hwnd_tab, TCM_SETCURSEL, 0, 0);
            }
            switch_tab(st, 0);
        }
        IDM_VIEW_TAB2 => {
            unsafe {
                SendMessageW(st.hwnd_tab, TCM_SETCURSEL, 1, 0);
            }
            switch_tab(st, 1);
        }
        IDM_VIEW_TAB3 => {
            unsafe {
                SendMessageW(st.hwnd_tab, TCM_SETCURSEL, 2, 0);
            }
            switch_tab(st, 2);
        }
        IDM_VIEW_RESCAN => {
            if st.worker.is_none() {
                refresh_drives(st);
                update_tab1_preview_and_validation(st);
            }
        }
        IDM_HELP_PORTAL => open_https_url(st.hwnd_main, PORTAL_URL),
        IDM_HELP_RELEASES => open_https_url(st.hwnd_main, RELEASES_URL),
        IDM_HELP_ABOUT => show_about_dialog(st.hwnd_main),

        // タブ1
        ID_T1_BTN_RESCAN => {
            refresh_drives(st);
            update_tab1_preview_and_validation(st);
        }
        ID_T1_RADIO_LOCAL | ID_T1_RADIO_UNC => {
            apply_tab1_target_mode(st);
            update_tab1_preview_and_validation(st);
        }
        ID_T1_DST_COMBO if code == CBN_SELCHANGE => {
            update_tab1_preview_and_validation(st);
        }
        ID_T1_DST_UNC_EDIT | ID_T1_CRED_USER_EDIT | ID_T1_CRED_PASS_EDIT if code == EN_CHANGE => {
            update_tab1_preview_and_validation(st);
        }
        ID_T1_CHK_SHOW_PASS => {
            toggle_password_visibility(st.t1_chk_show_pass, st.t1_cred_pass_edit);
        }
        ID_T1_BTN_BROWSE => {
            if let Some(path) =
                browse_folder_dialog(st.hwnd_main, "バックアップ保存先の共有フォルダを選択")
            {
                set_window_text(st.t1_dst_unc_edit, &path);
                update_tab1_preview_and_validation(st);
            }
        }
        ID_T1_BTN_COPY_CMD => {
            let cmd = get_window_text(st.t1_cmd_edit);
            if cmd.is_empty() {
                let msg = "コピーできるコマンドがありません";
                set_status_bar(st.hwnd_status, Some(msg), None);
                uia::announce(st.hwnd_main, msg);
            } else if let Err(e) = copy_to_clipboard(st.hwnd_main, &cmd) {
                dialogs::show_error(st.hwnd_main, "エラー", &e);
            } else {
                let msg = "実行コマンドをクリップボードにコピーしました";
                set_status_bar(st.hwnd_status, Some(msg), None);
                uia::announce(st.hwnd_main, msg);
            }
        }
        ID_T1_BTN_CLEAR_LOG => {
            set_window_text(st.t1_log_edit, "");
            let msg = "実行ログをクリアしました";
            set_status_bar(st.hwnd_status, Some(msg), None);
            uia::announce(st.hwnd_main, msg);
        }
        ID_T1_BTN_SAVE_LOG => {
            save_backup_log(st);
        }
        ID_T1_BTN_START => {
            if st.worker.is_some() {
                return;
            }
            let includes = selected_includes(st);
            let target = match read_tab1_target(st) {
                Ok(t) => t,
                Err(err) => {
                    dialogs::show_error(st.hwnd_main, "入力エラー", &err.to_string());
                    focus_target_for_error(st, &err);
                    return;
                }
            };
            let outcome = match evaluate_backup_plan(&includes, &target, &st.all_drives) {
                Ok(o) => o,
                Err(err) => {
                    dialogs::show_error(st.hwnd_main, "設定エラー", &err.to_string());
                    focus_target_for_error(st, &err);
                    return;
                }
            };
            let low_space_msg = match outcome {
                PlanCheckOutcome::LowSpaceWarning {
                    estimated_used_bytes,
                    target_free_bytes,
                    target_drive,
                } => Some(format!(
                    "保存先ドライブ({target_drive}:)の空き容量（{}）が対象ドライブの使用量目安（{}）を下回っています。\n空き容量不足でバックアップに失敗するおそれがあります。",
                    format_gib(target_free_bytes),
                    format_gib(estimated_used_bytes)
                )),
                PlanCheckOutcome::Ok { .. } => None,
            };

            let inc_disp: Vec<String> = includes.iter().map(|c| format!("{c}:")).collect();
            let preview = build_command_preview(&includes, &target);
            if !dialogs::confirm_backup_start(
                st.hwnd_main,
                &inc_disp.join(", "),
                &target.as_wbadmin_target(),
                &preview,
                low_space_msg.as_deref(),
            ) {
                return;
            }

            set_window_text(st.t1_log_edit, "");
            st.last_status_percent = None;
            st.last_announced_milestone = None;
            st.is_stopping = false;
            st.backup_started_at = Some(Instant::now());
            unsafe {
                SendMessageW(st.t1_progress, PBM_SETPOS, 0, 0);
            }
            set_progress_marquee(st, true);
            set_status_text_and_tone(
                st,
                "準備中... (経過 00:00)",
                StatusTone::Running,
                "準備中... (経過 00:00)",
            );
            set_status_bar(st.hwnd_status, Some("バックアップを実行中..."), None);
            set_window_text(st.hwnd_main, &format!("[準備中] {APP_TITLE_BASE}"));
            append_edit_line(st.t1_log_edit, &format!("実行: {preview}"));
            uia::announce(st.hwnd_main, "システムイメージのバックアップを開始しました");

            let args = build_start_backup_args(&includes, &target);
            st.worker = Some(spawn_wbadmin(
                st.hwnd_main,
                WorkerKind::Backup,
                args,
                Arc::clone(&st.event_queue),
            ));
            unsafe {
                SetTimer(st.hwnd_main, TIMER_ID_BACKUP, 1000, std::ptr::null());
            }
            set_backup_running_ui(st, true);
        }
        ID_T1_BTN_STOP => {
            if st
                .worker
                .as_ref()
                .is_some_and(|w| w.kind() == WorkerKind::Backup)
                && dialogs::confirm_backup_stop(st.hwnd_main)
            {
                st.is_stopping = true;
                let elapsed = st
                    .backup_started_at
                    .map(|t| format_elapsed(t.elapsed().as_secs()))
                    .unwrap_or_else(|| "00:00".to_string());
                let txt = format!("中断処理中... (経過 {elapsed})");
                set_status_text_and_tone(st, &txt, StatusTone::Warn, &txt);
                set_status_bar(st.hwnd_status, Some("バックアップの中断を要求中..."), None);
                unsafe {
                    SendMessageW(st.t1_progress, PBM_SETSTATE, PBST_PAUSED, 0);
                }
                append_edit_line(
                    st.t1_log_edit,
                    "安全のため wbadmin stop job -quiet で中断を要求しています...",
                );
                uia::announce(st.hwnd_main, "バックアップの中断を要求しました");
                if let Some(ref w) = st.worker {
                    w.request_stop();
                }
                unsafe {
                    SetFocus(st.t1_log_edit);
                    EnableWindow(st.t1_btn_stop, FALSE);
                }
            }
        }

        // タブ2
        ID_T2_RADIO_LOCAL | ID_T2_RADIO_UNC => {
            apply_tab2_target_mode(st);
        }
        ID_T2_CHK_SHOW_PASS => {
            toggle_password_visibility(st.t2_chk_show_pass, st.t2_cred_pass_edit);
        }
        ID_T2_BTN_BROWSE => {
            if let Some(path) =
                browse_folder_dialog(st.hwnd_main, "確認するネットワーク共有フォルダを選択")
            {
                set_window_text(st.t2_dst_unc_edit, &path);
            }
        }
        ID_T2_BTN_SYNC_DST => {
            let local_mode = is_checked_radio(st.t1_radio_local);
            unsafe {
                SendMessageW(
                    st.t2_radio_local,
                    BM_SETCHECK,
                    if local_mode {
                        BST_CHECKED
                    } else {
                        BST_UNCHECKED
                    },
                    0,
                );
                SendMessageW(
                    st.t2_radio_unc,
                    BM_SETCHECK,
                    if local_mode {
                        BST_UNCHECKED
                    } else {
                        BST_CHECKED
                    },
                    0,
                );
                let sel = SendMessageW(st.t1_dst_combo, CB_GETCURSEL, 0, 0);
                if sel >= 0 {
                    SendMessageW(st.t2_dst_combo, CB_SETCURSEL, sel as usize, 0);
                }
            }
            apply_tab2_target_mode(st);
            set_window_text(st.t2_dst_unc_edit, &get_window_text(st.t1_dst_unc_edit));
            set_window_text(st.t2_cred_user_edit, &get_window_text(st.t1_cred_user_edit));
            set_window_text(st.t2_cred_pass_edit, &get_window_text(st.t1_cred_pass_edit));
            let msg = "バックアップタブの保存先設定を反映しました";
            set_status_bar(st.hwnd_status, Some(msg), None);
            uia::announce(st.hwnd_main, msg);
        }
        ID_T2_BTN_FETCH => {
            start_fetch_versions(st);
        }
        ID_T2_BTN_COPY_VER => {
            if let Some(idx) = selected_version_index(st) {
                let vid = &st.versions[idx].version_id;
                if let Err(e) = copy_to_clipboard(st.hwnd_main, vid) {
                    dialogs::show_error(st.hwnd_main, "エラー", &e);
                } else {
                    let msg = format!("バージョン識別子「{vid}」をコピーしました");
                    set_status_bar(st.hwnd_status, Some(&msg), None);
                    uia::announce(st.hwnd_main, &msg);
                }
            }
        }
        ID_T2_BTN_APPLY_GUIDE => {
            apply_selected_version_to_guide(st);
        }

        // タブ3
        ID_T3_TARGET_EDIT | ID_T3_VER_EDIT if code == EN_CHANGE => {
            update_tab3_guide(st);
        }
        ID_T3_BTN_SYNC_DST => {
            sync_tab1_target_to_tab3(st);
        }
        ID_T3_BTN_SAVE => {
            save_restore_guide(st);
        }
        ID_T3_BTN_PRINT => {
            print_restore_guide(st);
        }
        ID_T3_BTN_COPY => {
            let content = get_window_text(st.t3_guide_edit);
            if let Err(e) = copy_to_clipboard(st.hwnd_main, &content) {
                dialogs::show_error(st.hwnd_main, "エラー", &e);
            } else {
                let msg = "復元手順の全文をクリップボードにコピーしました";
                set_status_bar(st.hwnd_status, Some(msg), None);
                uia::announce(st.hwnd_main, msg);
            }
        }
        _ => {}
    }
}
