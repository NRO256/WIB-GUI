//! `WM_NOTIFY` および非同期ワーカーイベントの処理。

use crate::domain::diagnose::diagnose_wbadmin_error;
use crate::domain::validation::format_elapsed;
use crate::domain::wbadmin::parse_get_versions_output;
use crate::platform::process::{WorkerEvent, WorkerKind};
use crate::platform::win32::{
    EnableWindow, FALSE, GetFocus, KillTimer, LPARAM, LVIF_TEXT, LVITEMW, LVM_DELETEALLITEMS,
    LVM_INSERTITEMW, LVN_ITEMCHANGED, LVN_KEYDOWN, NM_DBLCLK, NMHDR, NMITEMACTIVATE, NMLVKEYDOWN,
    PBM_SETPOS, PBM_SETSTATE, PBST_ERROR, PBST_NORMAL, PBST_PAUSED, SendMessageW, SetFocus,
    TCM_GETCURSEL, TCN_SELCHANGE, TRUE, VK_RETURN, get_window_text, set_window_text, to_wide_null,
};
use crate::ui::actions::apply_selected_version_to_guide;
use crate::ui::state::AppState;
use crate::ui::sync::{
    append_edit_line, read_tab1_target, selected_version_index, set_backup_running_ui,
    set_lv_selected, set_lv_text, set_progress_marquee, set_status_bar, set_status_text_and_tone,
    switch_tab, update_tab1_preview_and_validation, update_tab3_guide,
};
use crate::ui::theme::StatusTone;
use crate::ui::{APP_TITLE_BASE, TIMER_ID_BACKUP, dialogs, uia};

pub fn handle_notify(st: &mut AppState, lparam: LPARAM) {
    if lparam == 0 {
        return;
    }
    let nmhdr = unsafe { &*(lparam as *const NMHDR) };
    if nmhdr.hwndFrom == st.hwnd_tab && nmhdr.code == TCN_SELCHANGE {
        let sel = unsafe { SendMessageW(st.hwnd_tab, TCM_GETCURSEL, 0, 0) };
        if sel >= 0 {
            switch_tab(st, sel as usize);
        }
    } else if nmhdr.hwndFrom == st.t1_src_list && nmhdr.code == LVN_ITEMCHANGED {
        update_tab1_preview_and_validation(st);
    } else if nmhdr.hwndFrom == st.t2_ver_list {
        if nmhdr.code == LVN_ITEMCHANGED {
            let has_sel = selected_version_index(st).is_some();
            unsafe {
                if !has_sel
                    && (GetFocus() == st.t2_btn_copy_ver || GetFocus() == st.t2_btn_apply_guide)
                {
                    SetFocus(st.t2_ver_list);
                }
                EnableWindow(st.t2_btn_copy_ver, if has_sel { TRUE } else { FALSE });
                EnableWindow(st.t2_btn_apply_guide, if has_sel { TRUE } else { FALSE });
            }
        } else if nmhdr.code == NM_DBLCLK {
            // 余白ダブルクリックによる誤反映を防止するため項目インデックスを確認する
            let item_act = unsafe { &*(lparam as *const NMITEMACTIVATE) };
            if item_act.iItem >= 0 {
                apply_selected_version_to_guide(st);
            }
        } else if nmhdr.code == LVN_KEYDOWN {
            let kd_ptr = lparam as *const NMLVKEYDOWN;
            let vkey = unsafe { std::ptr::addr_of!((*kd_ptr).wVKey).read_unaligned() };
            if vkey == VK_RETURN {
                apply_selected_version_to_guide(st);
            }
        }
    }
}

pub fn handle_worker_events(st: &mut AppState) {
    let events = st.event_queue.drain();

    for ev in events {
        match ev {
            WorkerEvent::LogLine { kind, text } => match kind {
                WorkerKind::Backup => append_edit_line(st.t1_log_edit, &text),
                WorkerKind::GetVersions => append_edit_line(st.t2_out_edit, &text),
            },
            WorkerEvent::Progress { percent } => {
                set_progress_marquee(st, false);
                unsafe {
                    SendMessageW(st.t1_progress, PBM_SETPOS, percent as usize, 0);
                }
                if st.last_status_percent != Some(percent) {
                    st.last_status_percent = Some(percent);
                    if !st.is_stopping {
                        let elapsed = st
                            .backup_started_at
                            .map(|t| format_elapsed(t.elapsed().as_secs()))
                            .unwrap_or_else(|| "00:00".to_string());
                        let txt = format!("処理中: {percent}% 完了 (経過 {elapsed})");
                        set_status_text_and_tone(st, &txt, StatusTone::Running, &txt);
                        set_window_text(st.hwnd_main, &format!("[{percent}%] {APP_TITLE_BASE}"));

                        // 25% 刻みの節目でスクリーンリーダーへ進捗を通知
                        let milestone = (percent / 25) * 25;
                        if milestone > 0
                            && milestone < 100
                            && st.last_announced_milestone != Some(milestone)
                        {
                            st.last_announced_milestone = Some(milestone);
                            uia::announce(
                                st.hwnd_main,
                                &format!("バックアップ進行状況 {milestone}% 完了"),
                            );
                        }
                    }
                }
            }
            WorkerEvent::StopRequestFailed { message } => {
                append_edit_line(st.t1_log_edit, &message);
                st.is_stopping = false;
                if st
                    .worker
                    .as_ref()
                    .is_some_and(|w| w.kind() == WorkerKind::Backup)
                {
                    unsafe {
                        EnableWindow(st.t1_btn_stop, TRUE);
                        SendMessageW(st.t1_progress, PBM_SETSTATE, PBST_NORMAL, 0);
                    }
                    set_status_bar(
                        st.hwnd_status,
                        Some("中断要求に失敗しました（再試行可能です）"),
                        None,
                    );
                    uia::announce(st.hwnd_main, &message);
                    dialogs::show_warning(st.hwnd_main, "中断要求エラー", &message);
                }
            }
            WorkerEvent::Error { kind, message } => {
                st.worker.take();
                match kind {
                    WorkerKind::Backup => {
                        unsafe {
                            KillTimer(st.hwnd_main, TIMER_ID_BACKUP);
                        }
                        st.backup_started_at = None;
                        set_progress_marquee(st, false);
                        unsafe {
                            SendMessageW(st.t1_progress, PBM_SETSTATE, PBST_ERROR, 0);
                        }
                        set_backup_running_ui(st, false);
                        set_window_text(st.hwnd_main, APP_TITLE_BASE);
                        set_status_text_and_tone(
                            st,
                            "起動エラー",
                            StatusTone::Danger,
                            "状態: 起動エラー",
                        );
                        set_status_bar(
                            st.hwnd_status,
                            Some("wbadmin.exe の起動に失敗しました"),
                            None,
                        );
                        append_edit_line(st.t1_log_edit, &message);
                        uia::announce(st.hwnd_main, &message);
                        dialogs::show_error(st.hwnd_main, "実行エラー", &message);
                    }
                    WorkerKind::GetVersions => {
                        set_window_text(st.t2_btn_fetch, "一覧を取得(&F)");
                        unsafe {
                            EnableWindow(st.t2_btn_fetch, TRUE);
                            EnableWindow(st.t1_btn_start, TRUE);
                        }
                        set_status_bar(
                            st.hwnd_status,
                            Some("既存バックアップの取得に失敗しました"),
                            None,
                        );
                        append_edit_line(st.t2_out_edit, &message);
                        uia::announce(st.hwnd_main, &message);
                        dialogs::show_error(st.hwnd_main, "取得エラー", &message);
                    }
                }
            }
            WorkerEvent::Finished {
                kind,
                exit_code,
                full_output,
            } => {
                st.worker.take();
                match kind {
                    WorkerKind::Backup => {
                        unsafe {
                            KillTimer(st.hwnd_main, TIMER_ID_BACKUP);
                        }
                        let elapsed = st
                            .backup_started_at
                            .take()
                            .map(|t| format_elapsed(t.elapsed().as_secs()))
                            .unwrap_or_else(|| "00:00".to_string());
                        set_progress_marquee(st, false);
                        set_backup_running_ui(st, false);
                        set_window_text(st.hwnd_main, APP_TITLE_BASE);

                        let code_val = exit_code.unwrap_or(-1);
                        if st.is_stopping {
                            unsafe {
                                SendMessageW(st.t1_progress, PBM_SETSTATE, PBST_PAUSED, 0);
                            }
                            let txt = format!("中断されました (経過 {elapsed})");
                            set_status_text_and_tone(st, &txt, StatusTone::Warn, &txt);
                            set_status_bar(
                                st.hwnd_status,
                                Some("バックアップが中断されました"),
                                None,
                            );
                            append_edit_line(
                                st.t1_log_edit,
                                &format!(
                                    "バックアップが中断されました（終了コード: {code_val}）。"
                                ),
                            );
                            uia::announce(st.hwnd_main, "バックアップが中断されました");
                        } else if code_val == 0 {
                            unsafe {
                                SendMessageW(st.t1_progress, PBM_SETSTATE, PBST_NORMAL, 0);
                                SendMessageW(st.t1_progress, PBM_SETPOS, 100, 0);
                            }
                            let txt = format!("完了しました (所要 {elapsed})");
                            set_status_text_and_tone(st, &txt, StatusTone::Ok, &txt);
                            set_status_bar(
                                st.hwnd_status,
                                Some("バックアップが正常に完了しました"),
                                None,
                            );
                            append_edit_line(
                                st.t1_log_edit,
                                "システムイメージの作成が正常に完了しました。",
                            );
                            if let Ok(target) = read_tab1_target(st) {
                                set_window_text(st.t3_target_edit, &target.as_wbadmin_target());
                                update_tab3_guide(st);
                            }
                            uia::announce(
                                st.hwnd_main,
                                &format!("バックアップが正常に完了しました（所要 {elapsed}）"),
                            );
                            dialogs::show_info(
                                st.hwnd_main,
                                "バックアップ完了",
                                &format!(
                                    "システムイメージの作成が完了しました（所要時間: {elapsed}）。\n「復元手順・印刷」タブから復元手順を印刷またはテキスト保存しておくことをおすすめします。"
                                ),
                            );
                        } else {
                            unsafe {
                                SendMessageW(st.t1_progress, PBM_SETSTATE, PBST_ERROR, 0);
                            }
                            let txt = format!("エラー終了 (コード: {code_val})");
                            set_status_text_and_tone(st, &txt, StatusTone::Danger, &txt);
                            set_status_bar(
                                st.hwnd_status,
                                Some("バックアップがエラーで終了しました"),
                                None,
                            );
                            append_edit_line(
                                st.t1_log_edit,
                                &format!("処理がエラーで終了しました（終了コード: {code_val}）。"),
                            );

                            let log_snapshot = get_window_text(st.t1_log_edit);
                            let hint = diagnose_wbadmin_error(code_val, &log_snapshot);
                            if let Some(h) = hint {
                                append_edit_line(st.t1_log_edit, h);
                            }
                            let dialog_msg = match hint {
                                Some(h) => format!(
                                    "バックアップが正常に完了しませんでした（終了コード: {code_val}）。\n\n{h}\n\n詳細は実行ログをご確認ください。"
                                ),
                                None => format!(
                                    "バックアップが正常に完了しませんでした（終了コード: {code_val}）。\n実行ログをご確認ください。"
                                ),
                            };
                            uia::announce(
                                st.hwnd_main,
                                &format!(
                                    "バックアップがエラーで終了しました。終了コード {code_val}"
                                ),
                            );
                            dialogs::show_error(st.hwnd_main, "バックアップエラー", &dialog_msg);
                        }
                        st.is_stopping = false;
                    }
                    WorkerKind::GetVersions => {
                        set_window_text(st.t2_btn_fetch, "一覧を取得(&F)");
                        unsafe {
                            EnableWindow(st.t2_btn_fetch, TRUE);
                            EnableWindow(st.t1_btn_start, TRUE);
                        }
                        st.versions = parse_get_versions_output(&full_output);
                        unsafe {
                            SendMessageW(st.t2_ver_list, LVM_DELETEALLITEMS, 0, 0);
                        }
                        for (idx, v) in st.versions.iter().enumerate() {
                            let mut time_w = to_wide_null(&v.backup_time);
                            let lvi = LVITEMW {
                                mask: LVIF_TEXT,
                                iItem: idx as i32,
                                iSubItem: 0,
                                pszText: time_w.as_mut_ptr(),
                                ..Default::default()
                            };
                            unsafe {
                                SendMessageW(
                                    st.t2_ver_list,
                                    LVM_INSERTITEMW,
                                    0,
                                    (&raw const lvi) as LPARAM,
                                );
                            }
                            set_lv_text(st.t2_ver_list, idx as i32, 1, &v.version_id);
                            set_lv_text(st.t2_ver_list, idx as i32, 2, &v.target_location);
                            set_lv_text(st.t2_ver_list, idx as i32, 3, &v.recoverable_items);
                        }
                        let count = st.versions.len();
                        if count > 0 {
                            set_lv_selected(st.t2_ver_list, 0);
                            unsafe {
                                EnableWindow(st.t2_btn_copy_ver, TRUE);
                                EnableWindow(st.t2_btn_apply_guide, TRUE);
                                if st.current_tab == 1 {
                                    SetFocus(st.t2_ver_list);
                                }
                            }
                            let msg = format!("既存バックアップを {count} 件取得しました");
                            set_status_bar(st.hwnd_status, Some(&msg), None);
                            uia::announce(st.hwnd_main, &msg);
                        } else {
                            unsafe {
                                if st.current_tab == 1 {
                                    SetFocus(st.t2_btn_fetch);
                                }
                            }
                            let msg = "指定された保存先に既存バックアップは見つかりませんでした";
                            set_status_bar(st.hwnd_status, Some(msg), None);
                            uia::announce(st.hwnd_main, msg);
                        }
                    }
                }
            }
        }
    }
}
