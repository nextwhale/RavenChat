//! 品牌标识栅格化：枝头渡鸦（侧面回头、瘦长凶悍）→ RGBA 位图。
//!
//! 64 视图里的渡鸦瘦长地立在一根右扬的粗枝上：胸朝右上、胯接长尾，
//! 脖子拧回、头朝向镜头（朝右）——喙是细长匕首形，眼睛是一条下倾的
//! 负空间窄缝（眉高缝低即怒视），长尾羽向左扫出枝外。剪影用椭圆 +
//! 多边形拼合，16px 下读得出「立枝回望、尖喙窄眼的狠鸟」。

/// 头：回头朝向镜头，位于身体右上方
const HEAD: (f32, f32, f32, f32) = (46.0, 23.0, 8.5, 8.0);
/// 身体：瘦长竖椭圆侧影，底部落在枝上
const BODY: (f32, f32, f32, f32) = (34.0, 40.0, 9.0, 12.5);
/// 脖子：连接身体与回头脑袋的四边形
const NECK: [(f32, f32); 4] = [(33.0, 31.0), (40.0, 23.0), (47.0, 27.0), (40.0, 36.0)];
/// 眼睛：下倾的窄缝负空间——上缘高、喙侧低，显出凶相
const EYE: [(f32, f32); 4] = [(41.0, 18.5), (49.0, 20.8), (50.5, 24.0), (43.0, 22.5)];

/// 尾羽：身体后方向左下方扫出枝外的长尖楔形
const TAIL: [(f32, f32); 4] = [(32.0, 29.0), (3.0, 44.0), (6.0, 50.0), (30.0, 41.0)];
/// 喙：细长的匕首形，尖端朝右（朝镜头），与头右缘相接
const BEAK: [(f32, f32); 3] = [(52.5, 19.5), (63.5, 23.0), (52.5, 26.0)];
/// 树枝：一根微微右扬的粗枝
const BRANCH: [(f32, f32); 4] = [(2.0, 54.0), (62.0, 47.0), (62.0, 52.5), (2.0, 59.5)];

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

/// 枝头渡鸦剪影：头颈身喙尾枝任一覆盖即算，窄缝眼挖空
fn covers_mark(x: f32, y: f32) -> bool {
    if in_polygon(x, y, &EYE) {
        return false;
    }

    in_oval(x, y, HEAD)
        || in_oval(x, y, BODY)
        || in_polygon(x, y, &NECK)
        || in_polygon(x, y, &TAIL)
        || in_polygon(x, y, &BEAK)
        || in_polygon(x, y, &BRANCH)
}

/// 椭圆内判定（圆是 rx=ry 的特例）
fn in_oval(x: f32, y: f32, oval: (f32, f32, f32, f32)) -> bool {
    let dx = (x - oval.0) / oval.2;
    let dy = (y - oval.1) / oval.3;

    dx * dx + dy * dy <= 1.0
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
        assert_eq!(alpha(&px, size, 22, 10), 0, "窄缝眼应是负空间");
        assert_eq!(alpha(&px, size, 16, 19), 255, "身体剪影应完全不透明");
        assert_eq!(alpha(&px, size, 29, 11), 255, "尖喙应完全不透明");
        assert_eq!(alpha(&px, size, 6, 22), 255, "长尾应完全不透明");
        assert_eq!(alpha(&px, size, 4, 28), 255, "树枝应完全不透明");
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
