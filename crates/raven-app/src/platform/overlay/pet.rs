//! 宠物的软件矢量绘制（与 `windows::pet::art` 同一份 96 单位几何）。
//!
//! 形状、先后次序、颜色都照抄 iced canvas 版本，只是把 `Frame::fill/stroke`
//! 换成 tiny-skia 的光栅化调用；这里是**造型配色**，不是界面 token。

use tiny_skia::{Pixmap, Transform};

use crate::pet::{Pose, Skin};

use super::paint::{mul, rotate_about};
use super::paint::gfx::*;

/* ---------- 袋鼠 ---------- */
const SAND: Rgba = (0xdf, 0xa1, 0x69, 0xff);
const SAND_DARK: Rgba = (0xd3, 0x92, 0x5a, 0xff);
const CREAM: Rgba = (0xf7, 0xcc, 0x9d, 0xff);
const MUZZLE: Rgba = (0xff, 0xf5, 0xe8, 0xff);
const INK: Rgba = (0x40, 0x34, 0x2b, 0xff);
const BLUSH: Rgba = (0xf0, 0x8f, 0x8f, 141);
const EAR_PINK: Rgba = (0xf2, 0xa8, 0xa0, 217);
const NOSE: Rgba = (0x5b, 0x46, 0x36, 0xff);
const POUCH: Rgba = (59, 130, 246, 242);
const WHITE_SOFT: Rgba = (255, 255, 255, 230);

/* ---------- 巨鲸 ---------- */
const WHALE_TOP: Rgba = (0x2b, 0x4a, 0x7d, 0xff);
const WHALE_BOTTOM: Rgba = (0x13, 0x24, 0x44, 0xff);
const WHALE_DEEP: Rgba = (0x1a, 0x30, 0x59, 0xff);
const BELLY_TOP: Rgba = (56, 189, 248, 140);
const BELLY_BOTTOM: Rgba = (34, 211, 238, 26);
const CYAN: Rgba = (34, 211, 238, 115);
const BUBBLE: Rgba = (125, 211, 252, 204);
const BUBBLE_SMALL: Rgba = (165, 243, 252, 166);
const NIGHT: Rgba = (0x10, 0x1d, 0x33, 0xff);
const SNOW: Rgba = (0xf8, 0xfb, 0xff, 0xff);

/* ---------- 飞舟 ---------- */
const WOOD_LIGHT: Rgba = (0xd9, 0xa0, 0x6a, 0xff);
const WOOD_DARK: Rgba = (0xa8, 0x6a, 0x3c, 0xff);
const WOOD_LINE: Rgba = (138, 90, 52, 140);
const WOOD_LINE_SOFT: Rgba = (138, 90, 52, 89);
const WOOD_EDGE: Rgba = (0x6b, 0x45, 0x26, 0xff);
const WING: Rgba = (244, 231, 211, 235);
const CLOUD_LIGHT: Rgba = (203, 213, 225, 128);
const CLOUD_DARK: Rgba = (148, 163, 184, 102);
const MAST: Rgba = (0x8a, 0x5a, 0x34, 0xff);
const FLAG: Rgba = (0x3b, 0x82, 0xf6, 0xff);
const STERN: Rgba = (0xb9, 0x7a, 0x4a, 0xff);
const BROW: Rgba = (107, 69, 38, 204);
const PADDLE_FILL: Rgba = (138, 90, 52, 89);
const PADDLE_STICK: Rgba = (0xf4, 0xe7, 0xd3, 0xff);

/* ---------- 渡鸦 ---------- */
/// 头顶与背部受光的一面
const RAVEN_TOP: Rgba = (0x3c, 0x43, 0x5b, 0xff);
/// 腹部与下缘的暗面
const RAVEN_BOTTOM: Rgba = (0x1b, 0x1f, 0x2c, 0xff);
/// 最深的一层：尾羽、腿脚、羽毛分缝
const RAVEN_DEEP: Rgba = (0x12, 0x15, 0x1f, 0xff);
/// 收在身侧的翅膀（受光面亮、边缘暗）
const RAVEN_WING: Rgba = (0x3a, 0x41, 0x56, 0xff);
const RAVEN_WING_DEEP: Rgba = (0x23, 0x28, 0x37, 0xff);
/// 翎羽亮边（轮廓、分缝、眉羽）
const RIM_SOFT: Rgba = (0x5a, 0x63, 0x82, 0x96);
const RIM_LINE: Rgba = (0x5a, 0x63, 0x82, 0xb4);
const RIM_WING: Rgba = (0x5a, 0x63, 0x82, 0x70);
/// 胸口的软光
const RAVEN_BELLY: Rgba = (0x4a, 0x53, 0x70, 0x40);
const EYE_INK: Rgba = (0x0c, 0x0f, 0x16, 0xff);
/// 灰喙：上喙亮、下喙暗，接缝更深
const BEAK_TOP: Rgba = (0xa8, 0xaf, 0xbe, 0xff);
const BEAK_LOW: Rgba = (0x7a, 0x82, 0x93, 0xff);
const BEAK_LINE: Rgba = (0x4d, 0x54, 0x62, 0xff);
/// 树枝：主色 + 受光 + 阴影
const BARK: Rgba = (0xa2, 0x6d, 0x38, 0xff);
const BARK_LIGHT: Rgba = (0xd2, 0x9a, 0x58, 0xff);
const BARK_DARK: Rgba = (0x5f, 0x3d, 0x1d, 0xff);
/// 绿叶与叶背
const LEAF: Rgba = (0x5c, 0xbf, 0x53, 0xff);
const LEAF_DARK: Rgba = (0x3d, 0x8b, 0x2c, 0xff);
/// 灰爪
const FOOT: Rgba = (0x4d, 0x54, 0x67, 0xff);
const CLAW: Rgba = (0x24, 0x28, 0x34, 0xff);

/* ---------- 未读红点 ---------- */
const BADGE: Rgba = (0xef, 0x44, 0x44, 0xff);
const BADGE_RING: Rgba = (0x16, 0x19, 0x20, 0xff);

pub fn draw(pixmap: &mut Pixmap, skin: Skin, pose: &Pose, base: Transform) {
    // 整体浮动（纵向平移）与倾斜（绕画布中心旋转）
    let root = mul(
        mul(base, Transform::from_translate(0.0, pose.bob)),
        rotate_about(48.0, 48.0, pose.tilt),
    );

    match skin {
        Skin::Raven => raven(pixmap, pose, root),
        Skin::Kangaroo => kangaroo(pixmap, pose, root),
        Skin::Whale => whale(pixmap, pose, root),
        Skin::Boat => boat(pixmap, pose, root),
    }
}

/* ---------- 渡鸦 ---------- */

fn raven(pixmap: &mut Pixmap, pose: &Pose, root: Transform) {
    // 尾羽：两片长羽从胯部向右下扫出，经过树枝时被枝干挡住（所以先画）
    let tail = mul(root, rotate_about(58.0, 58.0, pose.tail));
    fill(
        pixmap,
        &curved(
            (56.0, 50.0),
            &[
                [67.0, 55.0, 84.0, 69.0, 93.5, 80.0],
                [94.5, 84.0, 92.0, 88.0, 88.0, 87.0],
                [79.0, 77.0, 67.0, 64.0, 61.0, 61.0],
            ],
        ),
        RAVEN_BOTTOM,
        tail,
    );
    fill(
        pixmap,
        &curved(
            (61.0, 55.0),
            &[
                [70.0, 60.0, 81.0, 69.0, 88.0, 78.0],
                [88.5, 80.5, 85.0, 82.0, 82.0, 80.0],
                [73.0, 71.0, 65.0, 63.0, 62.0, 59.5],
            ],
        ),
        RAVEN_WING,
        tail,
    );
    // 羽毛分缝：把整片尾羽读成两三根叠着的长羽
    for (start, curve) in [
        ((64.0, 57.0), [72.0, 62.0, 80.0, 69.0, 87.0, 76.0]),
        ((66.0, 62.0), [73.0, 67.0, 79.0, 72.0, 84.0, 79.0]),
    ] {
        stroke(pixmap, &arc(start, &[curve]), 1.0, RAVEN_DEEP, tail);
    }

    // 树枝：左高右低的粗枝，右端露出断口、左端岔出一根小枝
    stroke(pixmap, &line((5.0, 82.5), (88.0, 87.5)), 10.0, BARK_DARK, root);
    stroke(pixmap, &line((5.0, 81.5), (87.0, 86.5)), 7.6, BARK, root);
    stroke(pixmap, &line((8.0, 79.2), (84.0, 84.2)), 2.4, BARK_LIGHT, root);
    fill(pixmap, &oval(87.0, 86.5, 2.6, 4.0), BARK_LIGHT, root);
    fill(pixmap, &oval(87.0, 86.5, 1.2, 2.0), BARK_DARK, root);

    stroke(pixmap, &line((26.0, 82.0), (15.0, 70.0)), 4.2, BARK_DARK, root);
    stroke(pixmap, &line((26.0, 81.0), (15.6, 70.6)), 2.2, BARK, root);

    // 叶子：枝上两片朝左上，枝下两片垂着
    for (cx, cy, rx, ry, angle, color) in [
        (13.6, 66.0, 5.8, 2.9, -0.66, LEAF),
        (21.0, 72.0, 5.2, 2.6, -0.34, LEAF_DARK),
        (16.0, 88.5, 5.4, 2.7, 0.38, LEAF),
        (26.0, 90.5, 4.6, 2.3, -0.20, LEAF_DARK),
    ] {
        fill(
            pixmap,
            &leaf(cx, cy, rx, ry),
            color,
            mul(root, rotate_about(cx, cy, angle)),
        );
    }

    // 腿与爪：灰色细腿抓在枝面，脚趾分开扣住树皮
    stroke(pixmap, &line((37.0, 66.0), (34.5, 79.0)), 3.0, FOOT, root);
    stroke(pixmap, &line((50.0, 67.0), (53.0, 80.0)), 3.0, FOOT, root);

    for (x0, y0, x1, y1) in [
        (34.5, 79.0, 30.0, 82.6),
        (34.5, 79.0, 33.8, 83.4),
        (34.5, 79.0, 38.6, 82.0),
        (53.0, 80.0, 48.5, 83.6),
        (53.0, 80.0, 52.8, 84.4),
        (53.0, 80.0, 57.6, 83.2),
    ] {
        stroke(pixmap, &line((x0, y0), (x1, y1)), 2.0, FOOT, root);
        fill(pixmap, &circle(x1, y1, 1.0), CLAW, root);
    }

    // 身体：圆胖的梨形，胸压在左下、背拱在右上，屁股正好坐在枝上
    fill_gradient(
        pixmap,
        &curved(
            (42.0, 34.0),
            &[
                [55.0, 35.0, 62.5, 46.0, 62.5, 57.0],
                [62.5, 67.0, 55.0, 75.5, 44.0, 76.5],
                [33.0, 77.5, 22.0, 71.0, 20.5, 60.0],
                [19.0, 48.0, 27.0, 35.0, 42.0, 34.0],
            ],
        ),
        ((42.0, 34.0), (42.0, 77.0)),
        (RAVEN_TOP, RAVEN_BOTTOM),
        root,
    );

    // 胸口软光与背脊亮边：把圆鼓的体积感提出来
    fill(
        pixmap,
        &oval(31.0, 51.0, 7.5, 10.5),
        RAVEN_BELLY,
        mul(root, rotate_about(31.0, 51.0, -0.32)),
    );
    stroke(
        pixmap,
        &arc((21.5, 62.0), &[[18.5, 50.0, 25.0, 38.0, 38.0, 35.0]]),
        2.4,
        RIM_SOFT,
        root,
    );

    // 翅膀：收在身侧的一块羽片，亮边勾出轮廓，随情绪微微扑动
    let wing = mul(root, rotate_about(45.0, 40.0, pose.ear * 0.5));
    let wing_path = curved(
        (44.0, 38.0),
        &[
            [54.0, 37.5, 61.0, 45.0, 61.0, 52.0],
            [61.0, 59.5, 56.0, 65.0, 50.5, 64.0],
            [44.5, 62.0, 40.0, 54.5, 40.5, 46.0],
            [41.0, 41.0, 42.0, 38.0, 44.0, 38.0],
        ],
    );

    fill_gradient(
        pixmap,
        &wing_path,
        ((44.0, 38.0), (50.0, 65.0)),
        (RAVEN_WING, RAVEN_WING_DEEP),
        wing,
    );
    stroke(pixmap, &wing_path, 0.8, RIM_WING, wing);

    // 头：Q 版大圆头，压在身体右上方
    fill_gradient(
        pixmap,
        &oval(45.0, 28.0, 15.0, 14.2),
        ((45.0, 14.0), (45.0, 42.0)),
        (RAVEN_TOP, RAVEN_BOTTOM),
        root,
    );

    // 呆毛：三撮从头顶支棱出来的短羽，根部压在头上
    for tuft in [
        [(36.0, 21.0), (42.0, 15.0), (33.5, 8.0)],
        [(41.0, 14.5), (46.0, 11.5), (41.5, 3.0)],
        [(46.0, 11.5), (50.5, 14.0), (50.0, 6.5)],
    ] {
        fill(
            pixmap,
            &triangle(tuft[0], tuft[1], tuft[2]),
            RAVEN_TOP,
            root,
        );
    }

    // 喙：厚实的灰喙，上喙压住下喙、尖端朝右下微钩
    fill(
        pixmap,
        &curved(
            (56.0, 24.0),
            &[
                [66.0, 24.0, 73.0, 27.0, 76.0, 31.0],
                [73.5, 32.5, 67.0, 31.0, 56.0, 31.5],
            ],
        ),
        BEAK_TOP,
        root,
    );
    fill(
        pixmap,
        &curved(
            (56.0, 31.5),
            &[
                [62.0, 32.0, 67.5, 32.8, 66.0, 34.5],
                [61.0, 34.0, 57.5, 33.2, 56.0, 32.8],
            ],
        ),
        BEAK_LOW,
        root,
    );
    // 喙脊高光、上下喙接缝、鼻孔
    stroke(
        pixmap,
        &arc((58.5, 25.2), &[[65.0, 25.6, 71.0, 28.0, 74.0, 31.2]]),
        0.9,
        (0xc6, 0xcd, 0xda, 0x88),
        root,
    );
    stroke(
        pixmap,
        &arc((56.5, 31.5), &[[62.0, 32.1, 67.5, 33.0, 71.5, 32.8]]),
        0.9,
        BEAK_LINE,
        root,
    );
    fill(pixmap, &circle(60.5, 26.6, 0.75), BEAK_LINE, root);

    // 眼睛：圆眼 + 两点高光，眨眼时纵向压扁
    let eye = squash(root, 50.0, 21.5, 1.0 - pose.blink * 0.9);
    fill(pixmap, &circle(50.0, 21.5, 4.9), EYE_INK, eye);
    fill(pixmap, &circle(48.3, 19.9, 1.45), SNOW, eye);
    fill(pixmap, &circle(52.0, 23.4, 0.65), SNOW, eye);

    // 眼上一道浅色眉羽，别让眼眶孤零零浮在头上
    stroke(
        pixmap,
        &arc((38.5, 18.0), &[[44.0, 15.0, 50.5, 16.0, 55.0, 19.5]]),
        1.4,
        RIM_LINE,
        root,
    );
}

/* ---------- 袋鼠 ---------- */

fn kangaroo(pixmap: &mut Pixmap, pose: &Pose, root: Transform) {
    // 尾巴：绕根部摆动
    let tail = mul(root, rotate_about(31.0, 66.0, pose.tail));
    fill(
        pixmap,
        &curved(
            (32.0, 70.0),
            &[
                [20.0, 76.0, 10.0, 68.0, 8.0, 57.0],
                [6.0, 48.0, 11.0, 42.0, 17.0, 44.0],
                [23.0, 46.0, 22.0, 55.0, 29.0, 59.0],
            ],
        ),
        SAND,
        tail,
    );

    // 后脚
    fill(pixmap, &oval(36.0, 84.0, 13.0, 6.0), SAND_DARK, root);
    fill(pixmap, &oval(59.0, 84.0, 13.0, 6.0), SAND_DARK, root);

    // 身体
    fill(
        pixmap,
        &curved(
            (48.0, 38.0),
            &[
                [62.0, 38.0, 70.0, 50.0, 70.0, 62.0],
                [70.0, 76.0, 60.0, 82.0, 48.0, 82.0],
                [36.0, 82.0, 26.0, 76.0, 26.0, 62.0],
                [26.0, 50.0, 34.0, 38.0, 48.0, 38.0],
            ],
        ),
        CREAM,
        root,
    );

    // 育袋（品牌蓝）+ 袋口微光
    fill(
        pixmap,
        &curved(
            (47.0, 58.0),
            &[
                [57.0, 58.0, 63.0, 64.0, 63.0, 71.0],
                [63.0, 78.0, 56.0, 80.0, 47.0, 80.0],
                [38.0, 80.0, 33.0, 77.0, 33.0, 71.0],
                [33.0, 64.0, 39.0, 58.0, 47.0, 58.0],
            ],
        ),
        POUCH,
        root,
    );
    fill(pixmap, &oval(48.0, 66.0, 6.0, 4.0), WHITE_SOFT, root);

    // 前臂（圆头粗线 = 4.5 圆角的胶囊）
    stroke(
        pixmap,
        &line((28.5, 56.5), (28.5, 68.5)),
        9.0,
        SAND,
        mul(root, rotate_about(28.0, 62.0, -0.21)),
    );
    stroke(
        pixmap,
        &line((67.5, 56.5), (67.5, 68.5)),
        9.0,
        SAND,
        mul(root, rotate_about(67.0, 62.0, 0.21)),
    );

    // 耳朵
    let left_ear = mul(root, rotate_about(33.0, 17.0, -0.31 + pose.ear));
    fill(pixmap, &oval(33.0, 17.0, 6.5, 12.0), CREAM, left_ear);
    fill(pixmap, &oval(33.0, 18.0, 3.0, 7.0), EAR_PINK, left_ear);

    let right_ear = mul(root, rotate_about(63.0, 17.0, 0.31 - pose.ear));
    fill(pixmap, &oval(63.0, 17.0, 6.5, 12.0), CREAM, right_ear);
    fill(pixmap, &oval(63.0, 18.0, 3.0, 7.0), EAR_PINK, right_ear);

    // 头、口鼻、鼻头
    fill(pixmap, &circle(48.0, 33.0, 17.0), CREAM, root);
    fill(pixmap, &oval(48.0, 40.0, 10.5, 7.0), MUZZLE, root);
    fill(
        pixmap,
        &triangle((48.0, 35.5), (51.6, 39.0), (44.4, 39.0)),
        NOSE,
        root,
    );

    eye(pixmap, 41.0, 31.0, 2.7, pose.blink, root);
    eye(pixmap, 55.0, 31.0, 2.7, pose.blink, root);

    fill(pixmap, &oval(34.0, 39.0, 3.4, 2.2), BLUSH, root);
    fill(pixmap, &oval(62.0, 39.0, 3.4, 2.2), BLUSH, root);

    if pose.blink > 0.6 {
        // 闭眼时补一条弧线，像真的眯起来
        stroke(
            pixmap,
            &curved((38.4, 31.0), &[[39.6, 32.4, 42.4, 32.4, 43.6, 31.0]]),
            1.4,
            INK,
            root,
        );
        stroke(
            pixmap,
            &curved((52.4, 31.0), &[[53.6, 32.4, 56.4, 32.4, 57.6, 31.0]]),
            1.4,
            INK,
            root,
        );
    }
}

/* ---------- 巨鲸 ---------- */

fn whale(pixmap: &mut Pixmap, pose: &Pose, root: Transform) {
    // 尾鳍
    let tail = mul(root, rotate_about(80.0, 50.0, pose.tail));
    fill(
        pixmap,
        &curved(
            (78.0, 50.0),
            &[
                [87.0, 42.0, 94.0, 39.0, 95.0, 44.0],
                [94.0, 51.0, 88.0, 56.0, 81.0, 57.0],
            ],
        ),
        WHALE_DEEP,
        tail,
    );
    fill(
        pixmap,
        &curved(
            (78.0, 50.0),
            &[
                [87.0, 58.0, 94.0, 61.0, 95.0, 56.0],
                [94.0, 49.0, 88.0, 44.0, 81.0, 43.0],
            ],
        ),
        WHALE_DEEP,
        tail,
    );

    // 身体
    fill_gradient(
        pixmap,
        &curved(
            (12.0, 50.0),
            &[
                [12.0, 33.0, 30.0, 23.0, 50.0, 23.0],
                [69.0, 23.0, 81.0, 34.0, 82.0, 45.0],
                [84.0, 58.0, 70.0, 70.0, 47.0, 70.0],
                [26.0, 70.0, 12.0, 64.0, 12.0, 50.0],
            ],
        ),
        ((48.0, 23.0), (48.0, 70.0)),
        (WHALE_TOP, WHALE_BOTTOM),
        root,
    );

    // 背鳍
    fill(
        pixmap,
        &curved(
            (53.0, 24.0),
            &[
                [57.0, 15.0, 63.0, 13.0, 68.0, 16.0],
                [63.0, 20.0, 59.0, 25.0, 57.0, 28.0],
            ],
        ),
        WHALE_DEEP,
        root,
    );

    // 腹部荧光
    fill_gradient(
        pixmap,
        &curved(
            (18.0, 54.0),
            &[
                [24.0, 65.0, 38.0, 70.0, 48.0, 70.0],
                [64.0, 70.0, 77.0, 61.0, 81.0, 47.0],
                [69.0, 58.0, 34.0, 62.0, 18.0, 54.0],
            ],
        ),
        ((48.0, 47.0), (48.0, 70.0)),
        (BELLY_TOP, BELLY_BOTTOM),
        root,
    );

    // 背部高光
    stroke(
        pixmap,
        &curved((16.0, 44.0), &[[22.0, 31.0, 36.0, 24.0, 49.0, 24.0]]),
        1.6,
        CYAN,
        root,
    );

    // 眼睛（半睁）
    let eye = squash(root, 29.0, 43.0, 1.0 - pose.blink * 0.85);
    fill(pixmap, &oval(29.0, 43.0, 6.4, 7.4), SNOW, eye);
    fill(pixmap, &circle(28.4, 44.0, 3.3), NIGHT, eye);
    fill(pixmap, &circle(27.4, 42.9, 1.1), (255, 255, 255, 255), eye);

    // 眉
    stroke(
        pixmap,
        &curved((22.0, 38.4), &[[26.0, 36.6, 32.0, 36.8, 35.6, 39.0]]),
        2.2,
        (16, 29, 51, 217),
        root,
    );

    // 腮
    fill(pixmap, &oval(22.0, 53.0, 4.0, 2.4), CYAN, root);

    // 气泡：随 puff 上浮
    let rise = pose.puff * 10.0;
    fill(pixmap, &circle(44.0, 17.0 - rise, 2.6), BUBBLE, root);
    fill(pixmap, &circle(50.0, 13.0 - rise * 0.7, 1.9), BUBBLE, root);
    fill(pixmap, &circle(40.0, 11.0 - rise * 0.4, 1.4), BUBBLE_SMALL, root);
}

/* ---------- 飞舟 ---------- */

fn boat(pixmap: &mut Pixmap, pose: &Pose, root: Transform) {
    // 云团
    let drift = pose.puff * 9.0;
    fill(
        pixmap,
        &oval(30.0 + drift, 82.0, 14.0, 4.4),
        CLOUD_LIGHT,
        root,
    );
    fill(
        pixmap,
        &oval(62.0 + drift * 0.6, 86.0, 17.0, 4.8),
        CLOUD_DARK,
        root,
    );

    // 双翼
    fill(
        pixmap,
        &curved(
            (34.0, 44.0),
            &[
                [24.0, 34.0, 16.0, 34.0, 12.0, 40.0],
                [18.0, 46.0, 26.0, 50.0, 34.0, 50.0],
            ],
        ),
        WING,
        mul(root, rotate_about(34.0, 47.0, pose.ear)),
    );
    fill(
        pixmap,
        &curved(
            (62.0, 44.0),
            &[
                [72.0, 34.0, 80.0, 34.0, 84.0, 40.0],
                [78.0, 46.0, 70.0, 50.0, 62.0, 50.0],
            ],
        ),
        WING,
        mul(root, rotate_about(62.0, 47.0, -pose.ear)),
    );

    // 桅杆
    stroke(pixmap, &line((48.0, 20.0), (48.0, 50.0)), 2.4, MAST, root);

    // 旗（品牌蓝）
    fill(
        pixmap,
        &triangle((48.0, 21.0), (64.0, 25.0), (48.0, 30.0)),
        FLAG,
        mul(root, rotate_about(48.0, 25.0, pose.flag)),
    );

    // 船体
    fill_gradient(
        pixmap,
        &{
            let mut builder = tiny_skia::PathBuilder::new();
            builder.move_to(10.0, 58.0);
            builder.cubic_to(22.0, 78.0, 74.0, 78.0, 86.0, 58.0);
            builder.line_to(79.0, 50.0);
            builder.cubic_to(62.0, 57.0, 34.0, 57.0, 17.0, 50.0);
            builder.close();
            builder.finish().expect("船体路径必须非空")
        },
        ((48.0, 50.0), (48.0, 78.0)),
        (WOOD_LIGHT, WOOD_DARK),
        root,
    );

    // 木板线
    stroke(
        pixmap,
        &curved((16.0, 52.0), &[[34.0, 59.0, 62.0, 59.0, 80.0, 52.0]]),
        1.6,
        WOOD_LINE,
        root,
    );
    stroke(
        pixmap,
        &curved((20.0, 62.0), &[[34.0, 70.0, 62.0, 70.0, 76.0, 62.0]]),
        1.4,
        WOOD_LINE_SOFT,
        root,
    );

    // 船尾小鳍
    fill(
        pixmap,
        &curved(
            (86.0, 58.0),
            &[
                [93.0, 53.0, 94.0, 45.0, 90.0, 40.0],
                [88.0, 46.0, 85.0, 50.0, 82.0, 52.0],
            ],
        ),
        STERN,
        root,
    );

    // 船头眼睛
    let face = squash(root, 78.0, 54.0, 1.0 - pose.blink * 0.85);
    fill(pixmap, &oval(74.0, 55.0, 4.2, 4.6), SNOW, face);
    fill(pixmap, &oval(82.0, 53.0, 4.2, 4.6), SNOW, face);
    fill(pixmap, &circle(75.0, 55.6, 2.1), NIGHT, face);
    fill(pixmap, &circle(83.0, 53.6, 2.1), NIGHT, face);
    fill(pixmap, &circle(74.3, 54.7, 0.7), (255, 255, 255, 255), face);
    fill(pixmap, &circle(82.3, 52.7, 0.7), (255, 255, 255, 255), face);

    // 眉
    stroke(
        pixmap,
        &curved((66.0, 47.0), &[[70.0, 44.6, 76.0, 44.2, 80.0, 46.0]]),
        1.8,
        BROW,
        root,
    );

    // 桨轮
    paddle(pixmap, 24.0, 64.0, 9.5, 2.4, pose.wheel, root);
    paddle(pixmap, 70.0, 68.0, 7.5, 2.2, pose.wheel * 1.15, root);
}

fn paddle(
    pixmap: &mut Pixmap,
    cx: f32,
    cy: f32,
    radius: f32,
    width: f32,
    angle: f32,
    root: Transform,
) {
    let transform = mul(root, rotate_about(cx, cy, angle));

    fill(pixmap, &circle(cx, cy, radius), PADDLE_FILL, transform);
    stroke(pixmap, &circle(cx, cy, radius), 2.0, WOOD_EDGE, transform);
    stroke(
        pixmap,
        &line((cx, cy - radius * 0.9), (cx, cy + radius * 0.9)),
        width,
        PADDLE_STICK,
        transform,
    );
    stroke(
        pixmap,
        &line((cx - radius * 0.9, cy), (cx + radius * 0.9, cy)),
        width,
        PADDLE_STICK,
        transform,
    );
}

/* ---------- 绘制工具 ---------- */

fn triangle(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> tiny_skia::Path {
    let mut builder = tiny_skia::PathBuilder::new();
    builder.move_to(a.0, a.1);
    builder.line_to(b.0, b.1);
    builder.line_to(c.0, c.1);
    builder.close();

    builder.finish().expect("三角形路径必须非空")
}

/// 不闭合的曲线：画羽毛分缝、眉羽这类开放弧线
fn arc(start: (f32, f32), curves: &[[f32; 6]]) -> tiny_skia::Path {
    let mut builder = tiny_skia::PathBuilder::new();
    builder.move_to(start.0, start.1);

    for curve in curves {
        builder.cubic_to(curve[0], curve[1], curve[2], curve[3], curve[4], curve[5]);
    }

    builder.finish().expect("弧线路径必须非空")
}

/// 两头尖的叶片：长度 2rx、最宽 2ry，中心在 (cx, cy)
fn leaf(cx: f32, cy: f32, rx: f32, ry: f32) -> tiny_skia::Path {
    curved(
        (cx - rx, cy),
        &[
            [
                cx - rx * 0.45,
                cy - ry * 1.9,
                cx + rx * 0.45,
                cy - ry * 1.7,
                cx + rx,
                cy,
            ],
            [
                cx + rx * 0.45,
                cy + ry * 1.7,
                cx - rx * 0.45,
                cy + ry * 1.9,
                cx - rx,
                cy,
            ],
        ],
    )
}

/// 眼睛：深色瞳孔 + 高光，眨眼时纵向压扁
fn eye(pixmap: &mut Pixmap, cx: f32, cy: f32, radius: f32, blink: f32, root: Transform) {
    let transform = squash(root, cx, cy, 1.0 - blink * 0.85);

    fill(pixmap, &circle(cx, cy, radius), INK, transform);
    fill(
        pixmap,
        &circle(cx + radius * 0.33, cy - radius * 0.33, radius * 0.31),
        (255, 255, 255, 255),
        transform,
    );
}

/// 未读红点：右上角，带一圈深色描边把图标与红点分开
pub fn badge(pixmap: &mut Pixmap, base: Transform) {
    fill(pixmap, &circle(78.0, 20.0, 8.0), BADGE_RING, base);
    fill(pixmap, &circle(78.0, 20.0, 6.5), BADGE, base);
}
