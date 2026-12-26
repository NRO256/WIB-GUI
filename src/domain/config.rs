//! ウィンドウ配置設定（`WIB-GUI.ini`）の純粋なパース・生成・クランプ計算。

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowGeometry {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub maximized: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectBounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// INI テキストからウィンドウ配置を解析する（UTF-8 BOM・未知キー・不正値に耐性あり）。
pub fn parse_window_geometry_ini(content: &str) -> WindowGeometry {
    let body = content.strip_prefix('\u{FEFF}').unwrap_or(content);
    let mut geom = WindowGeometry::default();
    let mut in_window_section = false;

    for raw_line in body.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let section = line[1..line.len() - 1].trim();
            in_window_section = section.eq_ignore_ascii_case("Window");
            continue;
        }
        if !in_window_section {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "x" => geom.x = val.parse::<i32>().ok(),
            "y" => geom.y = val.parse::<i32>().ok(),
            "width" => geom.width = val.parse::<i32>().ok().filter(|&w| w > 0),
            "height" => geom.height = val.parse::<i32>().ok().filter(|&h| h > 0),
            "maximized" => {
                geom.maximized = val == "1" || val.eq_ignore_ascii_case("true");
            }
            _ => {}
        }
    }
    geom
}

/// ウィンドウ配置を INI テキストへ直列化する。
pub fn serialize_window_geometry_ini(geom: &WindowGeometry) -> String {
    let mut out = String::from("[Window]\r\n");
    if let Some(x) = geom.x {
        out.push_str(&format!("x={x}\r\n"));
    }
    if let Some(y) = geom.y {
        out.push_str(&format!("y={y}\r\n"));
    }
    if let Some(w) = geom.width {
        out.push_str(&format!("width={w}\r\n"));
    }
    if let Some(h) = geom.height {
        out.push_str(&format!("height={h}\r\n"));
    }
    out.push_str(&format!(
        "maximized={}\r\n",
        if geom.maximized { 1 } else { 0 }
    ));
    out
}

/// 保存済み配置をワークエリア内に安全にクランプした `(x, y, width, height)` を返す。
pub fn clamp_window_to_work_area(
    geom: &WindowGeometry,
    work: RectBounds,
    default_w: i32,
    default_h: i32,
    min_w: i32,
    min_h: i32,
) -> (i32, i32, i32, i32) {
    let avail_w = (work.right - work.left).max(200);
    let avail_h = (work.bottom - work.top).max(200);

    let eff_min_w = min_w.min(avail_w);
    let eff_min_h = min_h.min(avail_h);

    let w = geom.width.unwrap_or(default_w).clamp(eff_min_w, avail_w);
    let h = geom.height.unwrap_or(default_h).clamp(eff_min_h, avail_h);

    let default_x = work.left + (avail_w - w) / 2;
    let default_y = work.top + (avail_h - h) / 2;

    let max_x = (work.right - w).max(work.left);
    let max_y = (work.bottom - h).max(work.top);

    let x = geom.x.unwrap_or(default_x).clamp(work.left, max_x);
    let y = geom.y.unwrap_or(default_y).clamp(work.top, max_y);

    (x, y, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_roundtrip_window_geometry_ini() {
        let geom = WindowGeometry {
            x: Some(120),
            y: Some(80),
            width: Some(1024),
            height: Some(860),
            maximized: true,
        };
        let ini = serialize_window_geometry_ini(&geom);
        let parsed = parse_window_geometry_ini(&format!("\u{FEFF}{ini}"));
        assert_eq!(parsed, geom);
    }

    #[test]
    fn test_parse_ignores_invalid_values() {
        let raw = "[Other]\nx=999\n[Window]\nx=abc\ny=50\nwidth=-10\nheight=750\nmaximized=true\n";
        let parsed = parse_window_geometry_ini(raw);
        assert_eq!(parsed.x, None);
        assert_eq!(parsed.y, Some(50));
        assert_eq!(parsed.width, None);
        assert_eq!(parsed.height, Some(750));
        assert!(parsed.maximized);
    }

    #[test]
    fn test_clamp_window_to_work_area_offscreen_and_narrow() {
        let work = RectBounds {
            left: 0,
            top: 40,
            right: 1920,
            bottom: 1080,
        };
        let offscreen = WindowGeometry {
            x: Some(3000),
            y: Some(-500),
            width: Some(1000),
            height: Some(800),
            maximized: false,
        };
        let (x, y, w, h) = clamp_window_to_work_area(&offscreen, work, 960, 810, 820, 710);
        assert_eq!((x, y, w, h), (920, 40, 1000, 800));

        // 狭小ワークエリアでもパニックせず収まること
        let tiny = RectBounds {
            left: 0,
            top: 0,
            right: 640,
            bottom: 480,
        };
        let (tx, ty, tw, th) = clamp_window_to_work_area(&offscreen, tiny, 960, 810, 820, 710);
        assert_eq!((tx, ty, tw, th), (0, 0, 640, 480));
    }
}
