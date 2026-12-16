//! 品牌标识栅格化：枝头小渡鸦（Q 版侧身朝右）→ RGBA 位图。
//!
//! 64 视图里一只圆头胖身的小渡鸦站在带叶的斜枝上：大脑袋、灰喙、
//! 大眼带高光、翅膀收在身侧、尾羽朝右下方扫出枝外。整体是深蓝黑
//! 配浅紫翎羽高光，外圈留一圈浅色描边，深色任务栏上也看得清。
//! 几何全部用椭圆 + 多边形拼合，16px 下仍读得出「小渡鸦」而不是黑块。

/// 头：Q 版大头，位于身体右上方
const HEAD: (f32, f32, f32, f32) = (36.0, 22.0, 10.5, 10.0);
/// 身体：饱满的竖椭圆，底部正好压在枝上
const BODY: (f32, f32, f32, f32) = (29.0, 38.5, 13.5, 14.0);
/// 头顶三撮短呆毛
const CREST: [[(f32, f32); 3]; 3] = [
    [(28.6, 13.2), (32.2, 12.2), (29.6, 6.9)],
    [(31.6, 12.4), (35.6, 11.9), (34.0, 5.4)],
    [(35.0, 11.9), (38.8, 12.4), (38.2, 6.9)],
];
/// 尾羽：朝右下方扫出枝外的短尖羽
const TAIL: [(f32, f32); 5] = [
    (37.0, 42.5),
    (58.5, 54.5),
    (61.0, 60.5),
    (57.5, 61.5),
    (35.0, 49.5),
];
/// 喙：上喙厚实、下喙短一截，尖端朝右
const BEAK_TOP: [(f32, f32); 3] = [(45.0, 18.8), (55.2, 23.8), (45.0, 24.8)];
const BEAK_LOWER: [(f32, f32); 4] = [(45.0, 24.8), (55.2, 23.8), (52.8, 27.8), (45.0, 28.4)];
/// 眼睛：大圆眼 + 高光
const EYE: (f32, f32, f32) = (41.0, 19.8, 4.2);
const EYE_GLINT: (f32, f32, f32) = (39.6, 18.2, 1.5);
const EYE_SPARK: (f32, f32, f32) = (42.6, 21.6, 0.7);
/// 翅膀：收在身侧，下缘两片羽毛
const WING: [(f32, f32); 9] = [
    (33.5, 31.0),
    (25.5, 34.0),
    (22.0, 40.5),
    (22.5, 47.0),
    (25.5, 49.5),
    (28.0, 46.0),
    (30.5, 49.5),
    (33.5, 45.0),
    (35.5, 37.5),
];
/// 双腿
const LEGS: [[(f32, f32); 4]; 2] = [
    [(26.5, 49.5), (28.9, 49.5), (28.6, 54.0), (26.2, 54.0)],
    [(32.3, 49.0), (34.7, 49.3), (34.5, 53.6), (32.2, 53.4)],
];
/// 两对爪子
const FEET: [[(f32, f32); 4]; 2] = [
    [(24.3, 51.8), (30.6, 51.6), (30.8, 53.6), (24.5, 53.8)],
    [(31.9, 51.4), (38.2, 51.6), (38.0, 53.6), (31.7, 53.4)],
];
/// 树枝：微微右扬的粗枝
const BRANCH: [(f32, f32); 4] = [(4.0, 51.5), (61.0, 48.5), (61.0, 55.0), (4.0, 58.0)];
/// 枝上的高光条
const BRANCH_LIGHT: [(f32, f32); 4] = [(6.0, 52.7), (59.5, 50.1), (59.5, 50.9), (6.0, 53.5)];
/// 三片叶子：中心、半径、倾斜角（贴着枝面）
const LEAVES: [(f32, f32, f32, f32, f32); 3] = [
    (11.5, 48.6, 4.4, 2.3, -38.0),
    (18.0, 45.6, 4.0, 2.1, -22.0),
    (54.0, 46.6, 3.8, 1.9, 34.0),
];
/// 头顶的浅紫翎羽高光
const CROWN: (f32, f32, f32, f32, f32) = (31.5, 15.5, 6.0, 2.3, -25.0);
const CROWN_COLOR: (f32, f32, f32) = (0.235, 0.271, 0.361);

/// 外圈浅色描边比本体大出来的一圈
const RIM_HEAD: (f32, f32, f32, f32) = (36.0, 22.0, 12.0, 11.5);
const RIM_BODY: (f32, f32, f32, f32) = (29.0, 38.5, 15.4, 15.9);
const RIM_TAIL: [(f32, f32); 5] = [
    (36.2, 41.7),
    (59.4, 53.9),
    (62.2, 60.9),
    (57.6, 62.7),
    (34.2, 50.3),
];
const RIM_CREST: [[(f32, f32); 3]; 3] = [
    [(27.9, 12.6), (32.9, 11.5), (29.0, 5.6)],
    [(31.0, 11.9), (36.3, 11.2), (33.6, 4.2)],
    [(34.6, 11.2), (39.6, 12.6), (38.9, 6.0)],
];
const RIM_BEAK: [(f32, f32); 5] = [
    (44.2, 17.9),
    (56.2, 23.4),
    (56.6, 24.4),
    (52.9, 28.9),
    (44.2, 29.4),
];

const BODY_TOP: (f32, f32, f32) = (0.208, 0.239, 0.318);
const BODY_BOTTOM: (f32, f32, f32) = (0.114, 0.133, 0.180);
const WING_COLOR: (f32, f32, f32) = (0.239, 0.275, 0.365);
const BEAK: (f32, f32, f32) = (0.651, 0.675, 0.741);
const BEAK_LOW: (f32, f32, f32) = (0.478, 0.505, 0.576);
const EYE_INK: (f32, f32, f32) = (0.043, 0.055, 0.082);
const HILITE: (f32, f32, f32) = (1.0, 1.0, 1.0);
const BRANCH_COLOR: (f32, f32, f32) = (0.635, 0.447, 0.247);
const BRANCH_LOW: (f32, f32, f32) = (0.400, 0.271, 0.157);
const LEAF: (f32, f32, f32) = (0.361, 0.749, 0.325);
const FEET_COLOR: (f32, f32, f32) = (0.133, 0.153, 0.208);
const RIM: (f32, f32, f32) = (0.871, 0.902, 0.965);
const RED: (f32, f32, f32) = (0.937, 0.267, 0.267);

/// 把标识栅格化成 RGBA8，`size` 为像素边长（16 / 32 / 48）
pub fn raster(size: u32, dim: bool, alert: bool) -> Vec<u8> {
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

                    if let Some(rgb) = layer(px, py, dim, alert) {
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
fn layer(x: f32, y: f32, dim: bool, alert: bool) -> Option<(f32, f32, f32)> {
    let color = if alert {
        const BADGE_CENTER: (f32, f32) = (54.0, 10.0);
        const BADGE_RADIUS: f32 = 6.0;
        const BADGE_RING: f32 = 8.0;

        let dx = x - BADGE_CENTER.0;
        let dy = y - BADGE_CENTER.1;
        let distance = (dx * dx + dy * dy).sqrt();

        match distance {
            d if d <= BADGE_RADIUS => Some(RED),
            d if d <= BADGE_RING => Some(RIM),
            _ => bird(x, y),
        }
    } else {
        bird(x, y)
    }?;

    // 明暗交替：闪烁时整体压暗，形状不动
    Some(if dim {
        (color.0 * 0.38, color.1 * 0.38, color.2 * 0.38)
    } else {
        color
    })
}

/// 小鸟本体，按「后画的先判」叠色：眼高光 → 眼 → 喙 → 呆毛 → 头 →
/// 翅膀 → 身 → 尾 → 爪 → 叶 → 枝，都没盖住的地方才落到外圈描边
fn bird(x: f32, y: f32) -> Option<(f32, f32, f32)> {
    if in_circle(x, y, EYE_GLINT) || in_circle(x, y, EYE_SPARK) {
        return Some(HILITE);
    }
    if in_oval(x, y, (EYE.0, EYE.1, EYE.2, EYE.2)) {
        return Some(EYE_INK);
    }

    if in_polygon(x, y, &BEAK_TOP) {
        return Some(BEAK);
    }
    if in_polygon(x, y, &BEAK_LOWER) {
        return Some(BEAK_LOW);
    }

    let head = in_oval(x, y, HEAD) || CREST.iter().any(|spike| in_polygon(x, y, spike));
    if head {
        // 头顶留一片浅紫翎羽高光
        if in_rotated_oval(x, y, CROWN.0, CROWN.1, CROWN.2, CROWN.3, CROWN.4) {
            return Some(CROWN_COLOR);
        }

        return Some(shade(y, 12.0, 32.0, BODY_TOP, BODY_BOTTOM));
    }

    if in_oval(x, y, BODY) {
        // 翅膀收在身体左侧
        return Some(if in_polygon(x, y, &WING) {
            WING_COLOR
        } else {
            shade(y, 24.5, 52.5, BODY_TOP, BODY_BOTTOM)
        });
    }

    if in_polygon(x, y, &TAIL) {
        return Some(BODY_BOTTOM);
    }

    if LEGS.iter().any(|leg| in_polygon(x, y, leg)) || FEET.iter().any(|foot| in_polygon(x, y, foot))
    {
        return Some(FEET_COLOR);
    }

    if in_leaf(x, y) {
        return Some(LEAF);
    }

    if in_polygon(x, y, &BRANCH) {
        return Some(if in_polygon(x, y, &BRANCH_LIGHT) || y < 53.2 {
            BRANCH_COLOR
        } else {
            BRANCH_LOW
        });
    }

    if covers_rim(x, y) {
        return Some(RIM);
    }

    None
}

/// 外圈描边：本体轮廓整体放大一圈
fn covers_rim(x: f32, y: f32) -> bool {
    in_oval(x, y, RIM_HEAD)
        || in_oval(x, y, RIM_BODY)
        || in_polygon(x, y, &RIM_TAIL)
        || in_polygon(x, y, &RIM_BEAK)
        || RIM_CREST.iter().any(|spike| in_polygon(x, y, spike))
}

fn in_leaf(x: f32, y: f32) -> bool {
    LEAVES
        .iter()
        .any(|&(cx, cy, rx, ry, deg)| in_rotated_oval(x, y, cx, cy, rx, ry, deg))
}

/// 竖向渐变：`y0` 处取 `top`，`y1` 处取 `bottom`
fn shade(y: f32, y0: f32, y1: f32, top: (f32, f32, f32), bottom: (f32, f32, f32)) -> (f32, f32, f32) {
    let t = ((y - y0) / (y1 - y0)).clamp(0.0, 1.0);

    (
        top.0 + (bottom.0 - top.0) * t,
        top.1 + (bottom.1 - top.1) * t,
        top.2 + (bottom.2 - top.2) * t,
    )
}

/// 椭圆内判定（圆是 rx=ry 的特例）
fn in_oval(x: f32, y: f32, oval: (f32, f32, f32, f32)) -> bool {
    let dx = (x - oval.0) / oval.2;
    let dy = (y - oval.1) / oval.3;

    dx * dx + dy * dy <= 1.0
}

fn in_circle(x: f32, y: f32, circle: (f32, f32, f32)) -> bool {
    let dx = x - circle.0;
    let dy = y - circle.1;

    dx * dx + dy * dy <= circle.2 * circle.2
}

/// 旋转椭圆内判定，`deg` 顺时针为正
fn in_rotated_oval(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32, deg: f32) -> bool {
    let (sin, cos) = deg.to_radians().sin_cos();
    let dx = x - cx;
    let dy = y - cy;
    let u = (dx * cos + dy * sin) / rx;
    let v = (dy * cos - dx * sin) / ry;

    u * u + v * v <= 1.0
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

    fn pixel(pixels: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let index = ((y * size + x) * 4) as usize;

        [pixels[index], pixels[index + 1], pixels[index + 2], pixels[index + 3]]
    }

    #[test]
    fn icon_has_transparent_corners_and_colored_parts() {
        let size = 32;
        let px = raster(size, false, false);

        assert_eq!(pixel(&px, size, 0, 0)[3], 0, "左上角应透明");
        assert_eq!(pixel(&px, size, 31, 31)[3], 0, "右下角应透明");

        let eye = pixel(&px, size, 19, 10);
        assert_eq!(eye[3], 255, "眼睛应完全不透明");
        assert!(eye[0] < 40 && eye[1] < 40, "眼睛应是近黑色：{eye:?}");

        let head = pixel(&px, size, 17, 11);
        assert_eq!(head[3], 255, "头部应完全不透明");
        assert!(head[2] > head[0], "头部应是偏蓝的深灰：{head:?}");

        let beak = pixel(&px, size, 24, 11);
        assert!(beak[0] > 120 && beak[0] < 200, "喙应是中灰：{beak:?}");

        let branch = pixel(&px, size, 3, 26);
        assert!(
            branch[0] > branch[2] + 40,
            "树枝应偏暖色：{branch:?}"
        );

        let leaf = pixel(&px, size, 5, 23);
        assert!(leaf[1] > leaf[2] + 40, "叶子应偏绿：{leaf:?}");
    }

    #[test]
    fn alert_adds_red_pixel_on_top_right() {
        let size = 32;
        let px = raster(size, false, true);
        let index = ((5 * size + 26) * 4) as usize;

        assert!(px[index] > 200, "红点应以红色为主：{:?}", &px[index..index + 3]);
        assert_eq!(pixel(&px, size, 27, 5)[3], 255);
    }

    #[test]
    fn dim_keeps_shape_but_darkens() {
        let size = 32;
        let bright = raster(size, false, false);
        let dim = raster(size, true, false);
        let index = ((19 * size + 13) * 4) as usize;

        assert_eq!(bright[index + 3], dim[index + 3], "明暗交替不应改形状");
        assert!(dim[index] < bright[index], "暗态应更暗");
    }

}
