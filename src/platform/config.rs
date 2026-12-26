//! 実行ファイル同階層の `WIB-GUI.ini` に対するウィンドウ配置の読み込み・原子的保存。

use crate::domain::config::{
    WindowGeometry, parse_window_geometry_ini, serialize_window_geometry_ini,
};
use std::io::Write;
use std::path::PathBuf;

const CONFIG_FILENAME: &str = "WIB-GUI.ini";

pub fn config_file_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    Some(dir.join(CONFIG_FILENAME))
}

pub fn load_window_geometry() -> WindowGeometry {
    let Some(path) = config_file_path() else {
        return WindowGeometry::default();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return WindowGeometry::default();
    };
    parse_window_geometry_ini(&text)
}

/// 読み取り専用メディア上など書き込み不可な環境でもクラッシュせず静かに失敗を吸収する。
pub fn save_window_geometry(geom: &WindowGeometry) {
    let Some(path) = config_file_path() else {
        return;
    };
    let tmp_path = path.with_extension(format!("ini.{}.tmp", std::process::id()));
    let content = serialize_window_geometry_ini(geom);

    let write_res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp_path)?;
        f.write_all(content.as_bytes())?;
        f.sync_all()?;
        Ok(())
    })();

    if write_res.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
        return;
    }

    if std::fs::rename(&tmp_path, &path).is_err() {
        // 既存ファイル置換が rename で失敗する場合は直接上書きを試み、失敗時は一時ファイルを清掃
        let _ = std::fs::write(&path, content.as_bytes());
        let _ = std::fs::remove_file(&tmp_path);
    }
}
