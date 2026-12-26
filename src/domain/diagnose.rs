//! `wbadmin` の終了コードや出力ログから、よくある原因と対処ヒントを補足する純粋ロジック。

/// エラー終了時のログ内容と終了コードから、利用者向けの日本語ヒントを返す。
pub fn diagnose_wbadmin_error(exit_code: i32, log_text: &str) -> Option<&'static str> {
    let lower = log_text.to_ascii_lowercase();

    if log_text.contains("十分な空き領域がありません")
        || log_text.contains("ディスク領域が不足")
        || lower.contains("not enough space")
        || lower.contains("insufficient disk space")
    {
        return Some(
            "原因候補: 保存先ドライブの空き容量が不足しています。不要なファイルを整理するか、より大容量の NTFS ドライブを指定してください。",
        );
    }

    if log_text.contains("ボリューム シャドウ コピー")
        || log_text.contains("シャドウ コピー")
        || lower.contains("volume shadow copy")
        || lower.contains("vss")
    {
        return Some(
            "原因候補: ボリューム シャドウ コピー サービス（VSS）でエラーが発生しました。ウイルス対策ソフトの一時停止や、Windows 再起動後の再実行をお試しください。",
        );
    }

    if log_text.contains("アクセスが拒否")
        || log_text.contains("ログオン失敗")
        || log_text.contains("ユーザー名またはパスワード")
        || lower.contains("access is denied")
        || lower.contains("logon failure")
        || lower.contains("bad username or password")
    {
        return Some(
            "原因候補: 保存先へのアクセス権限またはネットワーク資格情報（ユーザー名・パスワード）が不足しています。共有フォルダの書き込み権限と資格情報をご確認ください。",
        );
    }

    if log_text.contains("ネットワーク パスが見つかりません")
        || log_text.contains("指定されたネットワーク名")
        || lower.contains("network path was not found")
        || lower.contains("network name cannot be found")
    {
        return Some(
            "原因候補: ネットワーク共有パスに接続できません。LAN 接続、NAS/サーバーの稼働状態、共有パス表記（\\\\サーバー名\\共有名）をご確認ください。",
        );
    }

    if log_text.contains("デバイスが準備できていません")
        || log_text.contains("指定されたドライブが見つかりません")
        || lower.contains("device is not ready")
        || lower.contains("cannot find the drive")
    {
        return Some(
            "原因候補: 保存先ドライブが認識できないか取り外されました。USB ケーブルの接続を確認し、「再スキャン」後にやり直してください。",
        );
    }

    if exit_code == 1 {
        return Some(
            "ヒント: 終了コード 1 は一般的なコマンド失敗です。実行ログ末尾のエラーメッセージをご確認のうえ、空き容量・NTFS 形式・他ソフトによるファイルロックを点検してください。",
        );
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_diagnose_space_error() {
        let hint = diagnose_wbadmin_error(-1, "保存先に十分な空き領域がありません。");
        assert!(hint.is_some_and(|s| s.contains("空き容量")));
    }

    #[test]
    fn test_diagnose_vss_and_auth_and_network() {
        assert!(
            diagnose_wbadmin_error(-1, "VSS writer failed")
                .is_some_and(|s| s.contains("シャドウ コピー"))
        );
        assert!(
            diagnose_wbadmin_error(-1, "アクセスが拒否されました。")
                .is_some_and(|s| s.contains("アクセス権限"))
        );
        assert!(
            diagnose_wbadmin_error(-1, "The network path was not found.")
                .is_some_and(|s| s.contains("ネットワーク共有パス"))
        );
        assert!(
            diagnose_wbadmin_error(1, "不明な失敗").is_some_and(|s| s.contains("終了コード 1"))
        );
        assert_eq!(diagnose_wbadmin_error(-2, "unmatched error"), None);
    }
}
