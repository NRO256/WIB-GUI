//! メニューバー・外部リンク起動（https 限定）・シンプルバージョン情報ダイアログ。

use crate::platform::win32::{
    AppendMenuW, CreateMenu, CreatePopupMenu, DrawMenuBar, HMENU, HWND, MF_POPUP, MF_SEPARATOR,
    MF_STRING, SW_SHOW, SetMenu, ShellExecuteW, to_wide_null,
};
use crate::ui::dialogs;

pub const PORTAL_URL: &str = "https://nro256.github.io/portal/";
pub const RELEASES_URL: &str = "https://github.com/NRO256/WIB-GUI/releases";

pub const IDM_FILE_SAVE_LOG: usize = 9001;
pub const IDM_FILE_SAVE_GUIDE: usize = 9002;
pub const IDM_FILE_PRINT_GUIDE: usize = 9003;
pub const IDM_FILE_EXIT: usize = 9004;

pub const IDM_VIEW_TAB1: usize = 9101;
pub const IDM_VIEW_TAB2: usize = 9102;
pub const IDM_VIEW_TAB3: usize = 9103;
pub const IDM_VIEW_RESCAN: usize = 9104;

pub const IDM_HELP_PORTAL: usize = 9201;
pub const IDM_HELP_RELEASES: usize = 9202;
pub const IDM_HELP_ABOUT: usize = 9203;

fn append_item(menu: HMENU, id: usize, label: &str) {
    let w = to_wide_null(label);
    unsafe {
        AppendMenuW(menu, MF_STRING, id, w.as_ptr());
    }
}

fn append_separator(menu: HMENU) {
    unsafe {
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    }
}

pub fn attach_main_menu(hwnd: HWND) {
    unsafe {
        let bar = CreateMenu();
        if bar.is_null() {
            return;
        }

        let file_menu = CreatePopupMenu();
        append_item(file_menu, IDM_FILE_SAVE_LOG, "実行ログを保存(&L)...");
        append_item(
            file_menu,
            IDM_FILE_SAVE_GUIDE,
            "復元手順をテキスト保存(&S)...\tCtrl+S",
        );
        append_item(
            file_menu,
            IDM_FILE_PRINT_GUIDE,
            "復元手順を印刷(&P)...\tCtrl+P",
        );
        append_separator(file_menu);
        append_item(file_menu, IDM_FILE_EXIT, "終了(&X)\tAlt+F4");

        let view_menu = CreatePopupMenu();
        append_item(view_menu, IDM_VIEW_TAB1, "バックアップ作成(&1)\tAlt+1");
        append_item(view_menu, IDM_VIEW_TAB2, "既存バックアップ確認(&2)\tAlt+2");
        append_item(view_menu, IDM_VIEW_TAB3, "復元手順・印刷(&3)\tAlt+3");
        append_separator(view_menu);
        append_item(view_menu, IDM_VIEW_RESCAN, "ドライブを再スキャン(&R)\tF5");

        let help_menu = CreatePopupMenu();
        append_item(help_menu, IDM_HELP_PORTAL, "公開ポータルサイトを開く(&P)");
        append_item(
            help_menu,
            IDM_HELP_RELEASES,
            "ダウンロード・リリースページを開く(&R)",
        );
        append_separator(help_menu);
        append_item(help_menu, IDM_HELP_ABOUT, "バージョン情報(&A)...");

        let file_lbl = to_wide_null("ファイル(&F)");
        let view_lbl = to_wide_null("表示・操作(&V)");
        let help_lbl = to_wide_null("ヘルプ(&H)");
        AppendMenuW(bar, MF_POPUP, file_menu as usize, file_lbl.as_ptr());
        AppendMenuW(bar, MF_POPUP, view_menu as usize, view_lbl.as_ptr());
        AppendMenuW(bar, MF_POPUP, help_menu as usize, help_lbl.as_ptr());

        SetMenu(hwnd, bar);
        DrawMenuBar(hwnd);
    }
}

/// `https://` スキーム限定で外部 URL を既定ブラウザで開く。
pub fn open_https_url(hwnd: HWND, url: &str) {
    if !url.starts_with("https://") {
        dialogs::show_error(hwnd, "エラー", "安全でない URL は開けません。");
        return;
    }
    let op = to_wide_null("open");
    let target = to_wide_null(url);
    let res = unsafe {
        ShellExecuteW(
            hwnd,
            op.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOW,
        )
    };
    if (res as usize) <= 32 {
        dialogs::show_error(
            hwnd,
            "ブラウザ起動エラー",
            &format!("ページを開けませんでした:\n{url}"),
        );
    }
}

/// シンプルな 4 項目構成（ソフトウェア名・作成者・バージョン番号・ライセンス）＋OK ボタンのバージョン情報。
pub fn show_about_dialog(hwnd: HWND) {
    let msg = concat!(
        "ソフトウェア名: WindowsImageBackup GUI (WIB-GUI)\n",
        "作成者: NRO / Antigravity\n",
        "バージョン: v",
        env!("CARGO_PKG_VERSION"),
        "\n",
        "ライセンス: MIT License"
    );
    dialogs::show_info(hwnd, "バージョン情報", msg);
}
