//! 品牌标识栅格化：渡鸦侧影 → RGBA 位图（托盘图标 / 窗口图标）。
//!
//! 64 视图里的渡鸦朝右：头身一体的剪影、重喙、圆眼留白、尾羽收向左下；
//! 剪影用多边形逼近，眼睛是负空间圆，小尺寸下依然读得出鸟形。

/// 头身剪影的顶点（64 视图坐标）
const BODY: [(f32, f32); 15] = [
    (38.0, 14.0), // 喙根上沿
    (32.0, 9.0),  // 头顶
    (24.0, 10.0), // 后脑
    (17.0, 17.0), // 后颈
    (13.0, 25.0), // 上背
    (12.0, 34.0), // 下背
    (13.0, 43.0), // 臀
    (15.0, 57.0), // 尾羽 1 尖
    (22.0, 48.0), // 尾凹
    (26.0, 58.0), // 尾羽 2 尖
    (31.0, 48.0), // 尾腹
    (34.0, 40.0), // 腹
    (37.0, 31.0), // 胸
    (39.0, 25.0), // 喉
    (36.0, 16.0), // 颊
];

/// 重喙：楔形，尖端朝右
const BEAK: [(f32, f32); 3] = [(36.0, 15.0), (58.0, 22.0), (36.0, 25.0)];

/// 眼睛：剪影上的负空间圆
const EYE_CENTER: (f32, f32) = (30.0, 19.5);
const EYE_RADIUS: f32 = 3.2;

const RED: (f32, f32, f32) = (0.937, 0.267, 0.267);
const DARK: (f32, f32, f32) = (0.039, 0.051, 0.075);

/// 把标识栅格化成 RGBA8，`size` 为像素边长（16 / 32 / 48）
pub fn raster(size: u32, color: [f32; 3], alert: bool) -> Vec<u8> {
    const SAMPLES: u32 = 4;

    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let step = 1.0 / SAMPLES as f32;

    for y in 0..size {
        for x in 0..size {
            let mut acc = [0.0f32; 4];

            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let px = (x as f32 + (sx as f32 + 0.5) * step) / size as f32 * 64.0;
                    let py = (y as f32 + (sy as f32 + 0.5) * step) / size as f32 * 64.0;

                    if let Some(rgb) = layer(px, py, color, alert) {
                        acc[0] += rgb.0;
                        acc[1] += rgb.1;
                        acc[2] += rgb.2;
                        acc[3] += 1.0;
                    }
                }
            }

            let total = (SAMPLES * SAMPLES) as f32;
            let index = ((y * size + x) * 4) as usize;

            if acc[3] > 0.0 {
                pixels[index] = ((acc[0] / acc[3]) * 255.0).round() as u8;
                pixels[index + 1] = ((acc[1] / acc[3]) * 255.0).round() as u8;
                pixels[index + 2] = ((acc[2] / acc[3]) * 255.0).round() as u8;
                pixels[index + 3] = ((acc[3] / total) * 255.0).round() as u8;
            }
        }
    }

    pixels
}

/// 某点（64 视图）最上层的颜色；没被覆盖返回 None
fn layer(x: f32, y: f32, color: [f32; 3], alert: bool) -> Option<(f32, f32, f32)> {
    if alert {
        const BADGE_CENTER: (f32, f32) = (48.0, 16.0);
        const BADGE_RADIUS: f32 = 7.0;
        const BADGE_RING: f32 = 9.0;

        let dx = x - BADGE_CENTER.0;
        let dy = y - BADGE_CENTER.1;
        let distance = (dx * dx + dy * dy).sqrt();

        if distance <= BADGE_RADIUS {
            return Some(RED);
        }
        if distance <= BADGE_RING {
            return Some(DARK);
        }
    }

    if covers_mark(x, y) {
        return Some((color[0], color[1], color[2]));
    }

    None
}

/// 渡鸦剪影：头身或喙被覆盖，眼睛挖空
fn covers_mark(x: f32, y: f32) -> bool {
    let dx = x - EYE_CENTER.0;
    let dy = y - EYE_CENTER.1;

    if dx * dx + dy * dy < EYE_RADIUS * EYE_RADIUS {
        return false;
    }

    in_polygon(x, y, &BODY) || in_polygon(x, y, &BEAK)
}

/// 射线法点内判定
fn in_polygon(x: f32, y: f32, points: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = points.len() - 1;

    for i in 0..points.len() {
        let (xi, yi) = points[i];
        let (xj, yj) = points[j];

        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }

        j = i;
    }

    inside
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(pixels: &[u8], size: u32, x: u32, y: u32) -> u8 {
        pixels[((y * size + x) * 4 + 3) as usize]
    }

    #[test]
    fn icon_has_transparent_corners_and_eye_gap() {
        let size = 32;
        let px = raster(size, [1.0, 1.0, 1.0], false);

        assert_eq!(alpha(&px, size, 0, 0), 0, "左上角应透明");
        assert_eq!(alpha(&px, size, 31, 31), 0, "右下角应透明");
        assert_eq!(alpha(&px, size, 15, 10), 0, "眼睛应是负空间");
        assert_eq!(alpha(&px, size, 16, 16), 255, "身体剪影应完全不透明");
        assert_eq!(alpha(&px, size, 20, 10), 255, "喙应完全不透明");
    }

    #[test]
    fn alert_adds_red_pixel_on_top_right() {
        let size = 32;
        let px = raster(size, [1.0, 1.0, 1.0], true);
        let index = ((8 * size + 24) * 4) as usize;

        assert!(px[index] > 200, "红点应以红色为主：{:?}", &px[index..index + 3]);
        assert_eq!(alpha(&px, size, 24, 8), 255);
    }
}
