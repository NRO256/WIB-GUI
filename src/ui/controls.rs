//! コントロール ID 定数、コントロール構築、フォント・余白・テーマ適用。

use crate::platform::process::WorkerEventQueue;
use crate::platform::win32::{
    BM_SETCHECK, BS_AUTOCHECKBOX, BS_AUTORADIOBUTTON, BS_DEFPUSHBUTTON, BS_GROUPBOX, BS_PUSHBUTTON,
    BST_CHECKED, CBS_DROPDOWNLIST, CBS_HASSTRINGS, CreateWindowExW, EC_LEFTMARGIN, EC_RIGHTMARGIN,
    EM_SETCUEBANNER, EM_SETLIMITTEXT, EM_SETMARGINS, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_LEFT,
    ES_MULTILINE, ES_PASSWORD, ES_READONLY, EnableWindow, FALSE, GetDpiForWindow, GetModuleHandleW,
    HFONT, HINSTANCE, HMENU, HWND, ICON_BIG, ICON_SMALL, LPARAM, LVCF_FMT, LVCF_TEXT, LVCF_WIDTH,
    LVCFMT_LEFT, LVCFMT_RIGHT, LVCOLUMNW, LVM_INSERTCOLUMNW, LVM_SETEXTENDEDLISTVIEWSTYLE,
    LVS_EX_CHECKBOXES, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT, LVS_REPORT, LVS_SHOWSELALWAYS,
    LVS_SINGLESEL, PBM_SETPOS, PBM_SETRANGE, SBARS_SIZEGRIP, SS_CENTERIMAGE, SS_LEFT, SS_NOPREFIX,
    SendMessageW, SetWindowSubclass, TCIF_TEXT, TCITEMW, TCM_INSERTITEMW, WM_SETFONT, WM_SETICON,
    WS_BORDER, WS_CHILD, WS_EX_CLIENTEDGE, WS_GROUP, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
    set_window_text, to_wide_null,
};
use crate::ui::state::AppState;
use crate::ui::theme::{
    StatusTone, Theme, ValidationLevel, apply_control_theme, apply_dwm_dark_mode,
    apply_listview_theme, load_app_icons, scale,
};
use crate::ui::{edit_ctrl_a_proc, status_dark_subclass_proc, tab_dark_subclass_proc};

pub const ID_STATUS_BAR: usize = 99;
pub const ID_TAB: usize = 100;

pub const ID_T1_SRC_LIST: usize = 101;
pub const ID_T1_BTN_RESCAN: usize = 102;
pub const ID_T1_RADIO_LOCAL: usize = 103;
pub const ID_T1_DST_COMBO: usize = 104;
pub const ID_T1_RADIO_UNC: usize = 105;
pub const ID_T1_DST_UNC_EDIT: usize = 106;
pub const ID_T1_BTN_BROWSE: usize = 107;
pub const ID_T1_CRED_USER_EDIT: usize = 108;
pub const ID_T1_CRED_PASS_EDIT: usize = 109;
pub const ID_T1_CMD_EDIT: usize = 110;
pub const ID_T1_BTN_START: usize = 111;
pub const ID_T1_BTN_STOP: usize = 112;
pub const ID_T1_BTN_COPY_CMD: usize = 113;
pub const ID_T1_LOG_EDIT: usize = 114;
pub const ID_T1_BTN_CLEAR_LOG: usize = 115;
pub const ID_T1_CHK_SHOW_PASS: usize = 116;
pub const ID_T1_BTN_SAVE_LOG: usize = 117;

pub const ID_T2_RADIO_LOCAL: usize = 201;
pub const ID_T2_DST_COMBO: usize = 202;
pub const ID_T2_RADIO_UNC: usize = 203;
pub const ID_T2_DST_UNC_EDIT: usize = 204;
pub const ID_T2_CRED_USER_EDIT: usize = 205;
pub const ID_T2_CRED_PASS_EDIT: usize = 206;
pub const ID_T2_BTN_FETCH: usize = 207;
pub const ID_T2_BTN_SYNC_DST: usize = 208;
pub const ID_T2_VER_LIST: usize = 209;
pub const ID_T2_BTN_COPY_VER: usize = 210;
pub const ID_T2_BTN_APPLY_GUIDE: usize = 211;
pub const ID_T2_OUT_EDIT: usize = 212;
pub const ID_T2_BTN_BROWSE: usize = 213;
pub const ID_T2_CHK_SHOW_PASS: usize = 214;

pub const ID_T3_TARGET_EDIT: usize = 301;
pub const ID_T3_VER_EDIT: usize = 302;
pub const ID_T3_GUIDE_EDIT: usize = 303;
pub const ID_T3_BTN_SAVE: usize = 304;
pub const ID_T3_BTN_PRINT: usize = 305;
pub const ID_T3_BTN_COPY: usize = 306;
pub const ID_T3_BTN_SYNC_DST: usize = 307;

struct CtrlFactory {
    hinst: HINSTANCE,
    parent: HWND,
    dpi: u32,
}

impl CtrlFactory {
    fn create(
        &self,
        class: &str,
        text: &str,
        style: u32,
        ex_style: u32,
        id: usize,
        font: HFONT,
    ) -> HWND {
        let cls_w = to_wide_null(class);
        let txt_w = to_wide_null(text);
        unsafe {
            let h = CreateWindowExW(
                ex_style,
                cls_w.as_ptr(),
                txt_w.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                10,
                10,
                self.parent,
                id as HMENU,
                self.hinst,
                std::ptr::null(),
            );
            apply_font(h, font);
            h
        }
    }

    fn readonly_edit(&self, id: usize, multiline: bool, font: HFONT) -> HWND {
        let style = if multiline {
            WS_TABSTOP | WS_VSCROLL | ES_LEFT | ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY
        } else {
            WS_TABSTOP | ES_LEFT | ES_AUTOHSCROLL | ES_READONLY
        };
        let h = self.create("EDIT", "", style, WS_EX_CLIENTEDGE, id, font);
        unsafe {
            if multiline {
                SendMessageW(h, EM_SETLIMITTEXT, 0x7FFF_FFFE, 0);
            }
            SetWindowSubclass(h, edit_ctrl_a_proc, 1, 0);
        }
        set_edit_margins(h, self.dpi);
        h
    }

    fn input_edit(&self, id: usize, is_password: bool, font: HFONT, cue: &str) -> HWND {
        let style = if is_password {
            WS_TABSTOP | ES_LEFT | ES_AUTOHSCROLL | ES_PASSWORD
        } else {
            WS_TABSTOP | ES_LEFT | ES_AUTOHSCROLL
        };
        let h = self.create("EDIT", "", style, WS_EX_CLIENTEDGE, id, font);
        set_edit_margins(h, self.dpi);
        set_cue_banner(h, cue);
        h
    }
}

pub fn apply_font(hwnd: HWND, hfont: HFONT) {
    unsafe {
        SendMessageW(hwnd, WM_SETFONT, hfont as usize, 1);
    }
}

pub fn set_edit_margins(hwnd: HWND, dpi: u32) {
    let m = scale(6, dpi).max(2) as usize;
    let lparam = ((m << 16) | m) as LPARAM;
    unsafe {
        SendMessageW(hwnd, EM_SETMARGINS, EC_LEFTMARGIN | EC_RIGHTMARGIN, lparam);
    }
}

fn set_cue_banner(hwnd: HWND, text: &str) {
    let w = to_wide_null(text);
    unsafe {
        SendMessageW(hwnd, EM_SETCUEBANNER, 1, w.as_ptr() as LPARAM);
    }
}

fn insert_lv_col(lv: HWND, idx: i32, text: &str, width: i32, fmt: i32) {
    let mut txt_w = to_wide_null(text);
    let col = LVCOLUMNW {
        mask: LVCF_FMT | LVCF_WIDTH | LVCF_TEXT,
        fmt,
        cx: width,
        pszText: txt_w.as_mut_ptr(),
        ..Default::default()
    };
    unsafe {
        SendMessageW(
            lv,
            LVM_INSERTCOLUMNW,
            idx as usize,
            (&raw const col) as LPARAM,
        );
    }
}

fn init_drive_list_columns(lv: HWND, dpi: u32) {
    insert_lv_col(lv, 0, "ドライブ", scale(86, dpi), LVCFMT_LEFT);
    insert_lv_col(lv, 1, "ボリューム名", scale(145, dpi), LVCFMT_LEFT);
    insert_lv_col(lv, 2, "形式", scale(68, dpi), LVCFMT_LEFT);
    insert_lv_col(lv, 3, "空き / 合計", scale(190, dpi), LVCFMT_RIGHT);
    insert_lv_col(lv, 4, "種別", scale(160, dpi), LVCFMT_LEFT);
}

fn init_version_list_columns(lv: HWND, dpi: u32) {
    insert_lv_col(lv, 0, "バックアップ日時", scale(165, dpi), LVCFMT_LEFT);
    insert_lv_col(lv, 1, "バージョン識別子", scale(155, dpi), LVCFMT_LEFT);
    insert_lv_col(lv, 2, "保存先", scale(195, dpi), LVCFMT_LEFT);
    insert_lv_col(lv, 3, "復元可能項目", scale(220, dpi), LVCFMT_LEFT);
}

pub fn apply_window_icons(st: &AppState) {
    unsafe {
        if !st.icon_large.0.is_null() {
            SendMessageW(
                st.hwnd_main,
                WM_SETICON,
                ICON_BIG,
                st.icon_large.0 as LPARAM,
            );
        }
        if !st.icon_small.0.is_null() {
            SendMessageW(
                st.hwnd_main,
                WM_SETICON,
                ICON_SMALL,
                st.icon_small.0 as LPARAM,
            );
        }
    }
}

/// 現在のテーマ（ライト / ダーク / ハイコントラスト）をウィンドウおよび全子コントロールへ適用する。
pub fn apply_theme_to_controls(st: &AppState) {
    let pal = &st.theme.palette;
    apply_dwm_dark_mode(st.hwnd_main, pal.dark_mode);
    apply_listview_theme(st.t1_src_list, pal);
    apply_listview_theme(st.t2_ver_list, pal);

    let btn_theme = if pal.high_contrast {
        None
    } else if pal.dark_mode {
        Some("DarkMode_Explorer")
    } else {
        None
    };
    let combo_theme = if pal.high_contrast {
        None
    } else if pal.dark_mode {
        Some("DarkMode_CFD")
    } else {
        None
    };
    let edit_theme = if pal.high_contrast {
        None
    } else if pal.dark_mode {
        Some("DarkMode_Explorer")
    } else {
        None
    };
    let grp_theme = if pal.dark_mode && !pal.high_contrast {
        Some("")
    } else {
        None
    };

    for h in st.all_buttons_and_checks() {
        apply_control_theme(h, btn_theme);
    }
    for h in [st.t1_dst_combo, st.t2_dst_combo] {
        apply_control_theme(h, combo_theme);
    }
    for h in [
        st.t1_dst_unc_edit,
        st.t1_cred_user_edit,
        st.t1_cred_pass_edit,
        st.t1_cmd_edit,
        st.t1_log_edit,
        st.t2_dst_unc_edit,
        st.t2_cred_user_edit,
        st.t2_cred_pass_edit,
        st.t2_out_edit,
        st.t3_target_edit,
        st.t3_ver_edit,
        st.t3_guide_edit,
    ] {
        apply_control_theme(h, edit_theme);
    }
    for h in [
        st.t1_grp_src,
        st.t1_grp_dst,
        st.t1_grp_cmd,
        st.t1_grp_log,
        st.t2_grp_dst,
        st.t2_grp_list,
        st.t2_grp_out,
        st.t3_grp_info,
        st.t3_grp_guide,
    ] {
        apply_control_theme(h, grp_theme);
    }
}

pub fn apply_all_fonts_and_margins(st: &AppState) {
    let normal = st.theme.font_normal.0;
    let bold = st.theme.font_bold.0;
    let mono = st.theme.font_mono.0;

    apply_font(st.hwnd_tab, normal);
    apply_font(st.hwnd_status, normal);
    for &h in &st.t1_controls {
        apply_font(h, normal);
    }
    for &h in &st.t2_controls {
        apply_font(h, normal);
    }
    for &h in &st.t3_controls {
        apply_font(h, normal);
    }

    for &h in &[
        st.t1_grp_src,
        st.t1_grp_dst,
        st.t1_grp_cmd,
        st.t1_grp_log,
        st.t2_grp_dst,
        st.t2_grp_list,
        st.t2_grp_out,
        st.t3_grp_info,
        st.t3_grp_guide,
        st.t1_warn_lbl,
        st.t1_status_val,
        st.t3_banner,
    ] {
        apply_font(h, bold);
    }

    for &h in &[
        st.t1_cmd_edit,
        st.t1_log_edit,
        st.t2_out_edit,
        st.t3_guide_edit,
    ] {
        apply_font(h, mono);
    }

    for &h in &[
        st.t1_dst_unc_edit,
        st.t1_cred_user_edit,
        st.t1_cred_pass_edit,
        st.t1_cmd_edit,
        st.t1_log_edit,
        st.t2_dst_unc_edit,
        st.t2_cred_user_edit,
        st.t2_cred_pass_edit,
        st.t2_out_edit,
        st.t3_target_edit,
        st.t3_ver_edit,
        st.t3_guide_edit,
    ] {
        set_edit_margins(h, st.dpi);
    }
}

pub fn create_initial_state(hwnd_main: HWND) -> AppState {
    let dpi = unsafe { GetDpiForWindow(hwnd_main) }.max(96);
    let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
    let theme = Theme::for_dpi(dpi);
    let (icon_large, icon_small) = load_app_icons(dpi);
    let hfont_normal = theme.font_normal.0;
    let hfont_bold = theme.font_bold.0;
    let hfont_mono = theme.font_mono.0;
    let f = CtrlFactory {
        hinst,
        parent: hwnd_main,
        dpi,
    };

    let hwnd_status = f.create(
        "msctls_statusbar32",
        "",
        SBARS_SIZEGRIP,
        0,
        ID_STATUS_BAR,
        hfont_normal,
    );
    unsafe {
        SetWindowSubclass(hwnd_status, status_dark_subclass_proc, 1, 0);
    }

    let hwnd_tab = f.create("SysTabControl32", "", WS_TABSTOP, 0, ID_TAB, hfont_normal);
    unsafe {
        SetWindowSubclass(hwnd_tab, tab_dark_subclass_proc, 1, 0);
    }
    for (idx, label) in [
        "バックアップ作成(&1)",
        "既存バックアップ確認(&2)",
        "復元手順・印刷(&3)",
    ]
    .iter()
    .enumerate()
    {
        let mut lbl_w = to_wide_null(label);
        let item = TCITEMW {
            mask: TCIF_TEXT,
            pszText: lbl_w.as_mut_ptr(),
            ..Default::default()
        };
        unsafe {
            SendMessageW(hwnd_tab, TCM_INSERTITEMW, idx, (&raw const item) as LPARAM);
        }
    }

    // --- タブ1 ---
    let t1_guide = f.create(
        "STATIC",
        "Windows全体のシステムイメージを作成します。対象ドライブと保存先を選び、内容を確認してから実行してください。",
        SS_LEFT | SS_NOPREFIX,
        0,
        0,
        hfont_normal,
    );
    let t1_grp_src = f.create(
        "BUTTON",
        "1. バックアップ対象のドライブ（複数選択可）",
        BS_GROUPBOX,
        0,
        0,
        hfont_bold,
    );
    let t1_src_desc = f.create(
        "STATIC",
        "システムドライブは既定で選択済みです。※Windowsの仕様上、固定ディスクのみ表示されます（USBメモリ等のリムーバブルは対象外）。",
        SS_LEFT | SS_NOPREFIX,
        0,
        0,
        hfont_normal,
    );
    let t1_src_lbl = f.create(
        "STATIC",
        "対象ドライブ一覧(&D):",
        SS_LEFT,
        0,
        0,
        hfont_normal,
    );
    let t1_src_list = f.create(
        "SysListView32",
        "",
        WS_TABSTOP | WS_BORDER | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS,
        WS_EX_CLIENTEDGE,
        ID_T1_SRC_LIST,
        hfont_normal,
    );
    unsafe {
        SendMessageW(
            t1_src_list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            0,
            (LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as LPARAM,
        );
    }
    init_drive_list_columns(t1_src_list, dpi);
    let t1_btn_rescan = f.create(
        "BUTTON",
        "再スキャン(&R)",
        WS_TABSTOP | BS_PUSHBUTTON,
        0,
        ID_T1_BTN_RESCAN,
        hfont_normal,
    );

    let t1_grp_dst = f.create(
        "BUTTON",
        "2. バックアップの保存先",
        BS_GROUPBOX,
        0,
        0,
        hfont_bold,
    );
    let t1_radio_local = f.create(
        "BUTTON",
        "ローカルドライブ（外付けHDD/SSD等、NTFS必須）(&L)",
        WS_TABSTOP | WS_GROUP | BS_AUTORADIOBUTTON,
        0,
        ID_T1_RADIO_LOCAL,
        hfont_normal,
    );
    unsafe {
        SendMessageW(t1_radio_local, BM_SETCHECK, BST_CHECKED, 0);
    }
    let t1_dst_local_lbl = f.create(
        "STATIC",
        "保存先ドライブ(&T):",
        SS_LEFT | SS_CENTERIMAGE,
        0,
        0,
        hfont_normal,
    );
    let t1_dst_combo = f.create(
        "COMBOBOX",
        "",
        WS_TABSTOP | CBS_DROPDOWNLIST | CBS_HASSTRINGS | WS_VSCROLL,
        0,
        ID_T1_DST_COMBO,
        hfont_normal,
    );
    let t1_radio_unc = f.create(
        "BUTTON",
        "ネットワーク共有フォルダ（例: \\\\Server\\Share）(&N)",
        WS_TABSTOP | BS_AUTORADIOBUTTON,
        0,
        ID_T1_RADIO_UNC,
        hfont_normal,
    );
    let t1_dst_unc_lbl = f.create(
        "STATIC",
        "共有パス(&P):",
        SS_LEFT | SS_CENTERIMAGE,
        0,
        0,
        hfont_normal,
    );
    let t1_dst_unc_edit = f.input_edit(
        ID_T1_DST_UNC_EDIT,
        false,
        hfont_normal,
        "例: \\\\Server\\Share",
    );
    let t1_btn_browse = f.create(
        "BUTTON",
        "参照(&B)...",
        WS_TABSTOP | BS_PUSHBUTTON,
        0,
        ID_T1_BTN_BROWSE,
        hfont_normal,
    );
    let t1_cred_user_lbl = f.create(
        "STATIC",
        "ユーザー名(任意)(&U):",
        SS_LEFT | SS_CENTERIMAGE,
        0,
        0,
        hfont_normal,
    );
    let t1_cred_user_edit = f.input_edit(
        ID_T1_CRED_USER_EDIT,
        false,
        hfont_normal,
        "例: PC名\\ユーザー名（省略可）",
    );
    let t1_cred_pass_lbl = f.create(
        "STATIC",
        "パスワード(任意)(&W):",
        SS_LEFT | SS_CENTERIMAGE,
        0,
        0,
        hfont_normal,
    );
    let t1_cred_pass_edit = f.input_edit(
        ID_T1_CRED_PASS_EDIT,
        true,
        hfont_normal,
        "必要な場合のみ入力",
    );
    let t1_chk_show_pass = f.create(
        "BUTTON",
        "表示(&H)",
        WS_TABSTOP | BS_AUTOCHECKBOX,
        0,
        ID_T1_CHK_SHOW_PASS,
        hfont_normal,
    );
    let t1_dst_note = f.create(
        "STATIC",
        "※ ネットワーク共有は1世代上書き保存となり、必要時は資格情報をご入力ください。",
        SS_LEFT | SS_NOPREFIX,
        0,
        0,
        hfont_normal,
    );
    let t1_warn_lbl = f.create("STATIC", "", SS_LEFT | SS_NOPREFIX, 0, 0, hfont_bold);

    let t1_grp_cmd = f.create(
        "BUTTON",
        "3. 実行コマンドの確認と操作",
        BS_GROUPBOX,
        0,
        0,
        hfont_bold,
    );
    let t1_cmd_lbl = f.create(
        "STATIC",
        "実行コマンド（プレビュー）(&M):",
        SS_LEFT | SS_CENTERIMAGE,
        0,
        0,
        hfont_normal,
    );
    let t1_cmd_edit = f.readonly_edit(ID_T1_CMD_EDIT, false, hfont_mono);
    let t1_btn_start = f.create(
        "BUTTON",
        "バックアップ開始(&S)...",
        WS_TABSTOP | BS_DEFPUSHBUTTON,
        0,
        ID_T1_BTN_START,
        hfont_normal,
    );
    let t1_btn_stop = f.create(
        "BUTTON",
        "バックアップ中断(&C)",
        WS_TABSTOP | BS_PUSHBUTTON,
        0,
        ID_T1_BTN_STOP,
        hfont_normal,
    );
    let t1_btn_copy_cmd = f.create(
        "BUTTON",
        "コマンドをコピー(&K)",
        WS_TABSTOP | BS_PUSHBUTTON,
        0,
        ID_T1_BTN_COPY_CMD,
        hfont_normal,
    );

    let t1_grp_log = f.create("BUTTON", "4. 実行状況とログ", BS_GROUPBOX, 0, 0, hfont_bold);
    let t1_status_lbl = f.create(
        "STATIC",
        "状態:",
        SS_LEFT | SS_CENTERIMAGE,
        0,
        0,
        hfont_normal,
    );
    let t1_status_val = f.create(
        "STATIC",
        "待機中",
        SS_LEFT | SS_NOPREFIX | SS_CENTERIMAGE,
        0,
        0,
        hfont_bold,
    );
    let t1_progress = f.create("msctls_progress32", "", 0, 0, 0, hfont_normal);
    unsafe {
        SendMessageW(t1_progress, PBM_SETRANGE, 0, (100 << 16) as LPARAM);
        SendMessageW(t1_progress, PBM_SETPOS, 0, 0);
    }
    let t1_log_lbl = f.create("STATIC", "実行ログ(&G):", SS_LEFT, 0, 0, hfont_normal);
    let t1_log_edit = f.readonly_edit(ID_T1_LOG_EDIT, true, hfont_mono);
    let t1_btn_clear_log = f.create(
        "BUTTON",
        "ログをクリア(&E)",
        WS_TABSTOP | BS_PUSHBUTTON,
        0,
        ID_T1_BTN_CLEAR_LOG,
        hfont_normal,
    );
    let t1_btn_save_log = f.create(
        "BUTTON",
        "ログを保存(&V)...",
        WS_TABSTOP | BS_PUSHBUTTON,
        0,
        ID_T1_BTN_SAVE_LOG,
        hfont_normal,
    );

    unsafe {
        EnableWindow(t1_dst_unc_edit, FALSE);
        EnableWindow(t1_btn_browse, FALSE);
        EnableWindow(t1_cred_user_edit, FALSE);
        EnableWindow(t1_cred_pass_edit, FALSE);
        EnableWindow(t1_chk_show_pass, FALSE);
        EnableWindow(t1_btn_stop, FALSE);
    }

    let t1_controls = vec![
        t1_guide,
        t1_grp_src,
        t1_src_desc,
        t1_src_lbl,
        t1_src_list,
        t1_btn_rescan,
        t1_grp_dst,
        t1_radio_local,
        t1_dst_local_lbl,
        t1_dst_combo,
        t1_radio_unc,
        t1_dst_unc_lbl,
        t1_dst_unc_edit,
        t1_btn_browse,
        t1_cred_user_lbl,
        t1_cred_user_edit,
        t1_cred_pass_lbl,
        t1_cred_pass_edit,
        t1_chk_show_pass,
        t1_dst_note,
        t1_warn_lbl,
        t1_grp_cmd,
        t1_cmd_lbl,
        t1_cmd_edit,
        t1_btn_start,
        t1_btn_stop,
        t1_btn_copy_cmd,
        t1_grp_log,
        t1_status_lbl,
        t1_status_val,
        t1_progress,
        t1_log_lbl,
        t1_log_edit,
        t1_btn_clear_log,
        t1_btn_save_log,
    ];

    // --- タブ2 ---
    let t2_guide = f.create(
        "STATIC",
        "指定した保存先に作成済みのシステムイメージ一覧を確認します。選択行をダブルクリックまたはEnterで復元手順へ反映できます。",
        SS_LEFT | SS_NOPREFIX,
        0,
        0,
        hfont_normal,
    );
    let t2_grp_dst = f.create("BUTTON", "確認する保存先", BS_GROUPBOX, 0, 0, hfont_bold);
    let t2_radio_local = f.create(
        "BUTTON",
        "ローカルドライブ(&L)",
        WS_TABSTOP | WS_GROUP | BS_AUTORADIOBUTTON,
        0,
        ID_T2_RADIO_LOCAL,
        hfont_normal,
    );
    unsafe {
        SendMessageW(t2_radio_local, BM_SETCHECK, BST_CHECKED, 0);
    }
    let t2_dst_local_lbl = f.create(
        "STATIC",
        "保存先ドライブ(&T):",
        SS_LEFT | SS_CENTERIMAGE,
        0,
        0,
        hfont_normal,
    );
    let t2_dst_combo = f.create(
        "COMBOBOX",
        "",
        WS_TABSTOP | CBS_DROPDOWNLIST | CBS_HASSTRINGS | WS_VSCROLL,
        0,
        ID_T2_DST_COMBO,
        hfont_normal,
    );
    let t2_radio_unc = f.create(
        "BUTTON",
        "ネットワーク共有フォルダ(&N)",
        WS_TABSTOP | BS_AUTORADIOBUTTON,
        0,
        ID_T2_RADIO_UNC,
        hfont_normal,
    );
    let t2_dst_unc_lbl = f.create(
        "STATIC",
        "共有パス(&P):",
        SS_LEFT | SS_CENTERIMAGE,
        0,
        0,
        hfont_normal,
    );
    let t2_dst_unc_edit = f.input_edit(
        ID_T2_DST_UNC_EDIT,
        false,
        hfont_normal,
        "例: \\\\Server\\Share",
    );
    let t2_btn_browse = f.create(
        "BUTTON",
        "参照(&B)...",
        WS_TABSTOP | BS_PUSHBUTTON,
        0,
        ID_T2_BTN_BROWSE,
        hfont_normal,
    );
    let t2_cred_user_lbl = f.create(
        "STATIC",
        "ユーザー名(任意)(&U):",
        SS_LEFT | SS_CENTERIMAGE,
        0,
        0,
        hfont_normal,
    );
    let t2_cred_user_edit = f.input_edit(
        ID_T2_CRED_USER_EDIT,
        false,
        hfont_normal,
        "例: PC名\\ユーザー名（省略可）",
    );
    let t2_cred_pass_lbl = f.create(
        "STATIC",
        "パスワード(任意)(&W):",
        SS_LEFT | SS_CENTERIMAGE,
        0,
        0,
        hfont_normal,
    );
    let t2_cred_pass_edit = f.input_edit(
        ID_T2_CRED_PASS_EDIT,
        true,
        hfont_normal,
        "必要な場合のみ入力",
    );
    let t2_chk_show_pass = f.create(
        "BUTTON",
        "表示(&H)",
        WS_TABSTOP | BS_AUTOCHECKBOX,
        0,
        ID_T2_CHK_SHOW_PASS,
        hfont_normal,
    );
    let t2_btn_fetch = f.create(
        "BUTTON",
        "一覧を取得(&F)",
        WS_TABSTOP | BS_DEFPUSHBUTTON,
        0,
        ID_T2_BTN_FETCH,
        hfont_normal,
    );
    let t2_btn_sync_dst = f.create(
        "BUTTON",
        "バックアップタブの保存先を反映(&M)",
        WS_TABSTOP | BS_PUSHBUTTON,
        0,
        ID_T2_BTN_SYNC_DST,
        hfont_normal,
    );

    let t2_grp_list = f.create(
        "BUTTON",
        "保存済みバックアップ一覧",
        BS_GROUPBOX,
        0,
        0,
        hfont_bold,
    );
    let t2_list_lbl = f.create(
        "STATIC",
        "バックアップ一覧(&V):",
        SS_LEFT,
        0,
        0,
        hfont_normal,
    );
    let t2_ver_list = f.create(
        "SysListView32",
        "",
        WS_TABSTOP | WS_BORDER | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS,
        WS_EX_CLIENTEDGE,
        ID_T2_VER_LIST,
        hfont_normal,
    );
    unsafe {
        SendMessageW(
            t2_ver_list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            0,
            (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as LPARAM,
        );
    }
    init_version_list_columns(t2_ver_list, dpi);
    let t2_btn_copy_ver = f.create(
        "BUTTON",
        "バージョン識別子をコピー(&C)",
        WS_TABSTOP | BS_PUSHBUTTON,
        0,
        ID_T2_BTN_COPY_VER,
        hfont_normal,
    );
    let t2_btn_apply_guide = f.create(
        "BUTTON",
        "選択項目を復元手順に反映(&A)",
        WS_TABSTOP | BS_PUSHBUTTON,
        0,
        ID_T2_BTN_APPLY_GUIDE,
        hfont_normal,
    );

    let t2_grp_out = f.create(
        "BUTTON",
        "取得結果の詳細出力",
        BS_GROUPBOX,
        0,
        0,
        hfont_bold,
    );
    let t2_out_lbl = f.create("STATIC", "コマンド出力(&D):", SS_LEFT, 0, 0, hfont_normal);
    let t2_out_edit = f.readonly_edit(ID_T2_OUT_EDIT, true, hfont_mono);

    unsafe {
        EnableWindow(t2_dst_unc_edit, FALSE);
        EnableWindow(t2_btn_browse, FALSE);
        EnableWindow(t2_cred_user_edit, FALSE);
        EnableWindow(t2_cred_pass_edit, FALSE);
        EnableWindow(t2_chk_show_pass, FALSE);
        EnableWindow(t2_btn_copy_ver, FALSE);
        EnableWindow(t2_btn_apply_guide, FALSE);
    }

    let t2_controls = vec![
        t2_guide,
        t2_grp_dst,
        t2_radio_local,
        t2_dst_local_lbl,
        t2_dst_combo,
        t2_radio_unc,
        t2_dst_unc_lbl,
        t2_dst_unc_edit,
        t2_btn_browse,
        t2_cred_user_lbl,
        t2_cred_user_edit,
        t2_cred_pass_lbl,
        t2_cred_pass_edit,
        t2_chk_show_pass,
        t2_btn_fetch,
        t2_btn_sync_dst,
        t2_grp_list,
        t2_list_lbl,
        t2_ver_list,
        t2_btn_copy_ver,
        t2_btn_apply_guide,
        t2_grp_out,
        t2_out_lbl,
        t2_out_edit,
    ];

    // --- タブ3 ---
    let t3_banner = f.create(
        "STATIC",
        " 【重要】システムイメージからの復元は、現在起動しているWindows上からは実行できません。\n 必ずPCを再起動し、「Windows回復環境（WinRE）」から実行してください。",
        SS_LEFT | SS_NOPREFIX,
        0,
        0,
        hfont_bold,
    );
    let t3_grp_info = f.create(
        "BUTTON",
        "手順に反映する情報",
        BS_GROUPBOX,
        0,
        0,
        hfont_bold,
    );
    let t3_target_lbl = f.create(
        "STATIC",
        "保存先(&T):",
        SS_LEFT | SS_CENTERIMAGE,
        0,
        0,
        hfont_normal,
    );
    let t3_target_edit = f.input_edit(
        ID_T3_TARGET_EDIT,
        false,
        hfont_normal,
        "例: D: または \\\\Server\\Share",
    );
    set_window_text(t3_target_edit, "D:");
    let t3_ver_lbl = f.create(
        "STATIC",
        "バージョン識別子(&I):",
        SS_LEFT | SS_CENTERIMAGE,
        0,
        0,
        hfont_normal,
    );
    let t3_ver_edit = f.input_edit(ID_T3_VER_EDIT, false, hfont_normal, "例: 11/17/2026-00:30");
    let t3_btn_sync_dst = f.create(
        "BUTTON",
        "保存先を反映(&M)",
        WS_TABSTOP | BS_PUSHBUTTON,
        0,
        ID_T3_BTN_SYNC_DST,
        hfont_normal,
    );
    let t3_grp_guide = f.create("BUTTON", "復元手順ガイド", BS_GROUPBOX, 0, 0, hfont_bold);
    let t3_guide_lbl = f.create("STATIC", "手順本文(&G):", SS_LEFT, 0, 0, hfont_normal);
    let t3_guide_edit = f.readonly_edit(ID_T3_GUIDE_EDIT, true, hfont_mono);
    let t3_btn_save = f.create(
        "BUTTON",
        "テキストファイルに保存(&S)...",
        WS_TABSTOP | BS_PUSHBUTTON,
        0,
        ID_T3_BTN_SAVE,
        hfont_normal,
    );
    let t3_btn_print = f.create(
        "BUTTON",
        "印刷(&P)...",
        WS_TABSTOP | BS_PUSHBUTTON,
        0,
        ID_T3_BTN_PRINT,
        hfont_normal,
    );
    let t3_btn_copy = f.create(
        "BUTTON",
        "手順をすべてコピー(&C)",
        WS_TABSTOP | BS_PUSHBUTTON,
        0,
        ID_T3_BTN_COPY,
        hfont_normal,
    );

    let t3_controls = vec![
        t3_banner,
        t3_grp_info,
        t3_target_lbl,
        t3_target_edit,
        t3_ver_lbl,
        t3_ver_edit,
        t3_btn_sync_dst,
        t3_grp_guide,
        t3_guide_lbl,
        t3_guide_edit,
        t3_btn_save,
        t3_btn_print,
        t3_btn_copy,
    ];

    let state = AppState {
        hwnd_main,
        dpi,
        theme,
        icon_large,
        icon_small,
        hwnd_tab,
        hwnd_status,
        current_tab: 0,
        t1_controls,
        t1_guide,
        t1_grp_src,
        t1_src_desc,
        t1_src_lbl,
        t1_src_list,
        t1_btn_rescan,
        t1_grp_dst,
        t1_radio_local,
        t1_dst_local_lbl,
        t1_dst_combo,
        t1_radio_unc,
        t1_dst_unc_lbl,
        t1_dst_unc_edit,
        t1_btn_browse,
        t1_cred_user_lbl,
        t1_cred_user_edit,
        t1_cred_pass_lbl,
        t1_cred_pass_edit,
        t1_chk_show_pass,
        t1_dst_note,
        t1_warn_lbl,
        t1_grp_cmd,
        t1_cmd_lbl,
        t1_cmd_edit,
        t1_btn_start,
        t1_btn_stop,
        t1_btn_copy_cmd,
        t1_grp_log,
        t1_status_lbl,
        t1_status_val,
        t1_progress,
        t1_log_lbl,
        t1_log_edit,
        t1_btn_clear_log,
        t1_btn_save_log,
        t2_controls,
        t2_guide,
        t2_grp_dst,
        t2_radio_local,
        t2_dst_local_lbl,
        t2_dst_combo,
        t2_radio_unc,
        t2_dst_unc_lbl,
        t2_dst_unc_edit,
        t2_btn_browse,
        t2_cred_user_lbl,
        t2_cred_user_edit,
        t2_cred_pass_lbl,
        t2_cred_pass_edit,
        t2_chk_show_pass,
        t2_btn_fetch,
        t2_btn_sync_dst,
        t2_grp_list,
        t2_list_lbl,
        t2_ver_list,
        t2_btn_copy_ver,
        t2_btn_apply_guide,
        t2_grp_out,
        t2_out_lbl,
        t2_out_edit,
        t3_controls,
        t3_banner,
        t3_grp_info,
        t3_target_lbl,
        t3_target_edit,
        t3_ver_lbl,
        t3_ver_edit,
        t3_btn_sync_dst,
        t3_grp_guide,
        t3_guide_lbl,
        t3_guide_edit,
        t3_btn_save,
        t3_btn_print,
        t3_btn_copy,
        all_drives: Vec::new(),
        target_drives: Vec::new(),
        versions: Vec::new(),
        last_status_percent: None,
        last_announced_milestone: None,
        is_stopping: false,
        validation_level: ValidationLevel::Ok,
        status_tone: StatusTone::Idle,
        backup_started_at: None,
        is_marquee: false,
        worker: None,
        event_queue: WorkerEventQueue::new(),
    };
    apply_theme_to_controls(&state);
    state
}
