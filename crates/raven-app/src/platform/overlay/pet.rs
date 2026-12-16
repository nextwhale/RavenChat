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

/* ---------- 巨鲸 ---------- */
const WHALE_TOP: Rgba = (0x2b, 0x4a, 0x7d, 0xff);
const WHALE_BOTTOM: Rgba = (0x13, 0x24, 0x44, 0xff);
const WHALE_DEEP: Rgba = (0x1a, 0x30, 0x59, 0xff);
const BELLY_TOP: Rgba = (56, 189, 248, 140);
const BELLY_BOTTOM: Rgba = (34, 211, 238, 26);
const CYAN: Rgba = (34, 211, 238, 115);
const NIGHT: Rgba = (0x10, 0x1d, 0x33, 0xff);
const SNOW: Rgba = (0xf8, 0xfb, 0xff, 0xff);

/* ---------- 飞舟 ---------- */
const WOOD_LIGHT: Rgba = (0xd9, 0xa0, 0x6a, 0xff);
const WOOD_DARK: Rgba = (0xa8, 0x6a, 0x3c, 0xff);
const WOOD_LINE: Rgba = (138, 90, 52, 140);
const WOOD_LINE_SOFT: Rgba = (138, 90, 52, 89);
const WOOD_EDGE: Rgba = (0x6b, 0x45, 0x26, 0xff);
/// 帆布本色与鼓风后的暗面
const SAIL: Rgba = (0xf6, 0xea, 0xd4, 0xff);
const SAIL_SHADE: Rgba = (0xd7, 0xc2, 0x9d, 0xff);
/// 帆布接缝
const SAIL_LINE: Rgba = (0xb3, 0x9c, 0x79, 0xff);
const CLOUD_LIGHT: Rgba = (203, 213, 225, 128);
const CLOUD_DARK: Rgba = (148, 163, 184, 102);
const MAST: Rgba = (0x8a, 0x5a, 0x34, 0xff);
const FLAG: Rgba = (0x3b, 0x82, 0xf6, 0xff);
const STERN: Rgba = (0xb9, 0x7a, 0x4a, 0xff);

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
    // 尾巴：从胯部长出来一路扫到地面，越往尾尖越细；落地那截就是第三条腿
    let tail = mul(root, rotate_about(38.0, 60.0, pose.tail * 0.5));
    fill(
        pixmap,
        &curved(
            (40.0, 58.0),
            &[
                [30.0, 64.0, 20.0, 74.0, 12.0, 84.0],
                [7.0, 89.0, 12.0, 90.5, 16.0, 85.0],
                [25.0, 76.0, 36.0, 68.0, 42.0, 62.0],
            ],
        ),
        SAND_DARK,
        tail,
    );

    // 远侧后腿：大腿藏在内侧，脚掌落在尾巴后面
    fill(pixmap, &oval(42.0, 68.0, 8.0, 9.0), SAND_DARK, root);
    stroke(pixmap, &line((44.5, 74.0), (45.5, 85.0)), 5.4, SAND_DARK, root);
    fill(pixmap, &oval(49.0, 88.0, 9.5, 3.2), SAND_DARK, root);

    // 远侧胳膊：垂在身侧
    stroke(pixmap, &line((41.0, 36.0), (34.0, 44.0)), 5.0, SAND_DARK, root);
    stroke(pixmap, &line((34.0, 44.0), (38.0, 49.0)), 4.6, SAND_DARK, root);
    fill(pixmap, &circle(37.5, 50.0, 3.0), SAND_DARK, root);

    // 躯干：宽胯细腰、胸口往前顶，像街边斜着支起来站着
    fill_gradient(
        pixmap,
        &curved(
            (50.0, 28.0),
            &[
                [61.0, 28.0, 66.0, 38.0, 65.0, 48.0],
                [64.0, 58.0, 61.0, 66.0, 52.0, 68.5],
                [42.0, 71.0, 35.0, 62.0, 36.0, 50.0],
                [37.0, 37.0, 41.0, 28.0, 50.0, 28.0],
            ],
        ),
        ((50.0, 28.0), (50.0, 69.0)),
        (SAND, SAND_DARK),
        root,
    );

    // 浅色胸腹
    fill(pixmap, &oval(48.0, 50.0, 8.5, 13.0), CREAM, root);

    // 育袋：只留一道张开的袋口弧，袋里是品牌蓝
    fill(pixmap, &oval(46.0, 64.0, 7.6, 5.2), POUCH, root);
    stroke(
        pixmap,
        &arc((38.4, 61.4), &[[42.5, 57.0, 50.5, 56.8, 53.6, 61.4]]),
        2.0,
        SAND_DARK,
        root,
    );

    // 近侧后腿：厚大腿 + 细小腿 + 长脚掌，脚趾抓地
    fill(pixmap, &oval(56.0, 66.0, 11.0, 12.0), SAND, root);
    stroke(pixmap, &line((57.0, 74.0), (56.0, 85.0)), 6.0, SAND, root);
    fill(pixmap, &oval(62.0, 88.0, 11.5, 3.6), SAND, root);
    stroke(
        pixmap,
        &arc((52.0, 88.6), &[[57.0, 90.6, 66.0, 90.6, 73.0, 88.0]]),
        1.0,
        SAND_DARK,
        root,
    );

    // 近侧胳膊：屈起来把爪子护在胸前，街头站相
    stroke(pixmap, &line((60.0, 36.0), (66.0, 44.0)), 6.0, SAND, root);
    stroke(pixmap, &line((66.0, 44.0), (60.0, 48.0)), 5.6, SAND, root);
    fill(pixmap, &circle(59.0, 49.0, 3.2), SAND, root);
    fill(pixmap, &oval(58.2, 47.8, 1.3, 2.0), SAND_DARK, root);

    // 耳朵：两只长耳向后上方支棱，随情绪轻抖
    let far_ear = mul(root, rotate_about(50.0, 14.0, -0.26 + pose.ear * 0.55));
    fill(pixmap, &oval(50.0, 9.5, 4.0, 8.5), SAND_DARK, far_ear);
    fill(pixmap, &oval(50.0, 10.0, 1.9, 6.0), EAR_PINK, far_ear);

    let near_ear = mul(root, rotate_about(58.0, 14.0, -0.06 - pose.ear * 0.8));
    fill(pixmap, &oval(58.0, 8.5, 4.2, 9.0), SAND, near_ear);
    fill(pixmap, &oval(58.0, 9.0, 2.0, 6.4), EAR_PINK, near_ear);

    // 头
    fill(pixmap, &circle(54.0, 19.5, 9.4), SAND, root);

    // 长口鼻、鼻头、嘴
    fill(
        pixmap,
        &curved(
            (53.0, 22.0),
            &[
                [62.0, 21.0, 69.0, 23.5, 70.5, 27.0],
                [70.0, 30.0, 64.0, 31.5, 56.0, 30.5],
            ],
        ),
        MUZZLE,
        root,
    );
    fill(
        pixmap,
        &oval(69.5, 26.5, 2.3, 1.8),
        NOSE,
        mul(root, rotate_about(69.5, 26.5, -0.15)),
    );
    stroke(
        pixmap,
        &arc((60.0, 30.6), &[[63.5, 32.2, 67.0, 31.6, 69.6, 29.6]]),
        1.0,
        NOSE,
        root,
    );

    // 眼睛、眉、腮红
    eye(pixmap, 57.5, 18.5, 2.9, pose.blink, root);
    stroke(
        pixmap,
        &arc((54.6, 14.8), &[[56.6, 13.2, 59.8, 13.4, 61.4, 15.2]]),
        1.2,
        SAND_DARK,
        root,
    );
    fill(pixmap, &oval(60.5, 24.0, 3.2, 1.9), BLUSH, root);

    if pose.blink > 0.6 {
        // 闭眼时补一条弧线，像真的眯起来
        stroke(
            pixmap,
            &arc((54.9, 18.5), &[[55.9, 19.9, 58.9, 19.9, 60.1, 18.5]]),
            1.3,
            INK,
            root,
        );
    }
}

/* ---------- 巨鲸 ---------- */

fn whale(pixmap: &mut Pixmap, pose: &Pose, root: Transform) {
    // 缓慢来回游：整体横向平移一个来回约 14 秒，朝游动方向微微低头
    let swim = mul(
        root,
        mul(
            Transform::from_translate(pose.swim * 7.0, 0.0),
            rotate_about(48.0, 48.0, -pose.swim * 0.08),
        ),
    );

    // 尾鳍：两片又厚又圆的扇形尾叶，绕尾柄上下扇
    let tail = mul(swim, rotate_about(74.0, 44.0, pose.tail * 1.3));
    fill(
        pixmap,
        &curved(
            (74.0, 46.0),
            &[
                [77.0, 34.0, 84.0, 28.0, 88.0, 34.0],
                [86.0, 42.0, 80.0, 47.0, 73.0, 48.0],
            ],
        ),
        WHALE_DEEP,
        tail,
    );
    fill(
        pixmap,
        &curved(
            (74.0, 42.0),
            &[
                [77.0, 54.0, 84.0, 60.0, 88.0, 54.0],
                [86.0, 46.0, 80.0, 41.0, 73.0, 40.0],
            ],
        ),
        WHALE_DEEP,
        tail,
    );

    // 身体
    fill_gradient(
        pixmap,
        &curved(
            (17.0, 46.0),
            &[
                [17.0, 33.0, 33.0, 24.5, 51.0, 25.0],
                [66.0, 26.0, 74.0, 35.0, 75.5, 44.0],
                [77.0, 53.0, 68.0, 62.0, 52.0, 63.0],
                [33.0, 65.0, 17.0, 57.0, 17.0, 46.0],
            ],
        ),
        ((48.0, 24.0), (48.0, 64.0)),
        (WHALE_TOP, WHALE_BOTTOM),
        swim,
    );

    // 背鳍
    fill(
        pixmap,
        &curved(
            (53.0, 27.0),
            &[
                [56.0, 21.5, 61.0, 20.5, 64.5, 22.5],
                [60.5, 24.0, 57.5, 26.5, 56.5, 28.5],
            ],
        ),
        WHALE_DEEP,
        swim,
    );

    // 腹部荧光
    fill_gradient(
        pixmap,
        &curved(
            (22.0, 50.0),
            &[
                [27.0, 59.0, 38.0, 64.0, 50.0, 63.5],
                [64.0, 63.0, 73.0, 56.0, 76.0, 46.0],
                [66.0, 54.0, 36.0, 58.0, 22.0, 50.0],
            ],
        ),
        ((48.0, 48.0), (48.0, 64.0)),
        (BELLY_TOP, BELLY_BOTTOM),
        swim,
    );

    // 背部高光
    stroke(
        pixmap,
        &arc((20.0, 42.0), &[[25.0, 30.0, 38.0, 25.5, 50.0, 25.5]]),
        1.6,
        CYAN,
        swim,
    );

    // 胸鳍：随情绪轻轻划水
    fill(
        pixmap,
        &oval(38.0, 55.5, 7.4, 3.0),
        WHALE_DEEP,
        mul(swim, rotate_about(38.0, 55.5, 0.55 + pose.ear * 0.35)),
    );

    // 眼睛（半睁）
    let eye = squash(swim, 28.0, 43.0, 1.0 - pose.blink * 0.85);
    fill(pixmap, &oval(28.0, 43.0, 6.2, 7.2), SNOW, eye);
    fill(pixmap, &circle(27.2, 44.2, 3.2), NIGHT, eye);
    fill(pixmap, &circle(26.2, 42.8, 1.1), (255, 255, 255, 255), eye);

    // 眉
    stroke(
        pixmap,
        &arc((21.5, 38.0), &[[25.0, 36.2, 31.0, 36.2, 34.5, 38.4]]),
        2.0,
        (16, 29, 51, 217),
        swim,
    );

    // 腮与嘴角：嘴线顺到下颌，再补一道喉腹褶
    fill(pixmap, &oval(21.0, 52.0, 4.0, 2.4), CYAN, swim);
    stroke(
        pixmap,
        &arc((17.0, 48.0), &[[22.0, 55.0, 30.0, 56.5, 38.0, 53.0]]),
        1.4,
        CYAN,
        swim,
    );
    stroke(
        pixmap,
        &arc((19.0, 52.5), &[[25.0, 58.5, 32.0, 59.0, 39.0, 56.0]]),
        1.0,
        (34, 211, 238, 80),
        swim,
    );

    // 喷气孔
    fill(
        pixmap,
        &oval(46.0, 25.6, 2.6, 1.1),
        NIGHT,
        mul(swim, rotate_about(46.0, 25.6, -0.12)),
    );

    // 吐泡泡：三个相位错开，越往上越淡、越大
    for (dx, offset, size) in [(-1.5f32, 0.0f32, 3.0f32), (3.0, 0.33, 2.2), (-4.5, 0.66, 1.5)] {
        let p = (pose.puff + offset) % 1.0;
        let alpha = ((1.0 - p) * 220.0) as u8;

        fill(
            pixmap,
            &circle(46.0 + dx + p * 4.0, 24.0 - p * 17.0, size * (0.75 + p * 0.4)),
            (0x8a, 0xd8, 0xf8, alpha),
            swim,
        );
    }
}

/* ---------- 飞舟 ---------- */

fn boat(pixmap: &mut Pixmap, pose: &Pose, root: Transform) {
    // 云海：船底两团软云缓缓横向漂
    let drift = pose.puff * 8.0;
    fill(
        pixmap,
        &oval(32.0 + drift, 89.0, 16.0, 4.0),
        CLOUD_LIGHT,
        root,
    );
    fill(
        pixmap,
        &oval(64.0 - drift * 0.7, 91.5, 17.0, 3.5),
        CLOUD_DARK,
        root,
    );

    // 船尾的高翘尾鳍
    fill(
        pixmap,
        &curved(
            (15.0, 47.0),
            &[
                [9.0, 43.0, 5.5, 34.0, 8.5, 26.5],
                [12.5, 32.0, 15.5, 40.0, 19.0, 46.0],
            ],
        ),
        STERN,
        root,
    );

    // 桅杆
    stroke(pixmap, &line((46.0, 58.0), (46.0, 9.0)), 3.0, MAST, root);

    // 主帆：兜满风鼓起的大肚子，上下缘都往外涨
    let sail = curved(
        (19.0, 26.0),
        &[
            [15.0, 35.0, 18.0, 44.0, 26.0, 48.0],
            [41.0, 44.0, 58.0, 41.0, 70.0, 45.0],
            [75.0, 37.0, 76.0, 30.0, 74.0, 23.5],
        ],
    );
    fill_gradient(
        pixmap,
        &sail,
        ((19.0, 24.0), (46.0, 48.0)),
        (SAIL, SAIL_SHADE),
        root,
    );
    stroke(pixmap, &sail, 1.0, SAIL_LINE, root);

    // 竖帆缝：三道从帆顶缝到帆脚，布面才读成一块布而不是一卷纸
    for (start, curve) in [
        ((32.0, 24.8), [31.2, 33.0, 31.6, 41.0, 33.6, 46.8]),
        ((46.0, 24.2), [45.2, 33.0, 45.6, 41.0, 47.2, 45.8]),
        ((60.0, 23.8), [59.2, 32.0, 59.6, 40.0, 61.2, 45.0]),
    ] {
        stroke(pixmap, &arc(start, &[curve]), 1.0, SAIL_LINE, root);
    }

    // 横桁压在帆顶：帆是挂在杆上的
    stroke(pixmap, &line((17.0, 27.0), (77.0, 23.0)), 2.6, MAST, root);

    // 桅顶旗
    fill(
        pixmap,
        &triangle((46.0, 9.0), (64.0, 13.5), (46.0, 18.0)),
        FLAG,
        mul(root, rotate_about(46.0, 13.5, pose.flag)),
    );

    // 两侧木翼：扇动时翼尖上下摆，翼根压在船体后面
    wooden_wing(pixmap, -1.0, pose.ear, root);
    wooden_wing(pixmap, 1.0, -pose.ear, root);

    // 船体：船首尖在右、船尾高翘在左
    let hull = curved(
        (91.0, 50.0),
        &[
            [86.0, 64.0, 74.0, 74.0, 58.0, 77.0],
            [40.0, 80.0, 22.0, 76.0, 13.0, 66.0],
            [8.0, 60.0, 9.0, 52.0, 12.0, 46.0],
        ],
    );
    fill_gradient(
        pixmap,
        &hull,
        ((48.0, 48.0), (48.0, 79.0)),
        (WOOD_LIGHT, WOOD_DARK),
        root,
    );

    // 甲板压条与舷板缝
    stroke(
        pixmap,
        &arc((12.0, 47.0), &[[30.0, 53.0, 62.0, 54.0, 90.0, 50.0]]),
        2.4,
        WOOD_EDGE,
        root,
    );
    stroke(
        pixmap,
        &arc((13.0, 62.0), &[[30.0, 68.0, 58.0, 70.0, 84.0, 63.0]]),
        1.4,
        WOOD_LINE,
        root,
    );
    stroke(
        pixmap,
        &arc((18.0, 71.0), &[[34.0, 76.0, 56.0, 77.0, 74.0, 71.0]]),
        1.2,
        WOOD_LINE_SOFT,
        root,
    );

    // 船首斜桁
    stroke(pixmap, &line((86.0, 50.0), (95.0, 38.0)), 2.2, MAST, root);

    // 舷窗
    for (wx, wy) in [(32.0, 64.0), (58.0, 66.0)] {
        fill(pixmap, &circle(wx, wy, 2.6), WOOD_EDGE, root);
        fill(pixmap, &circle(wx, wy, 1.5), (0xf2, 0xc9, 0x7a, 0xff), root);
    }

    // 船头的脸
    let face = squash(root, 82.0, 58.0, 1.0 - pose.blink * 0.85);
    fill(pixmap, &oval(78.0, 60.0, 3.4, 4.0), SNOW, face);
    fill(pixmap, &oval(86.0, 57.0, 3.4, 4.0), SNOW, face);
    fill(pixmap, &circle(79.0, 60.6, 1.7), NIGHT, face);
    fill(pixmap, &circle(86.8, 57.6, 1.7), NIGHT, face);
    fill(pixmap, &circle(78.3, 59.8, 0.65), SNOW, face);
    fill(pixmap, &circle(86.1, 56.8, 0.65), SNOW, face);

    // 眉
    stroke(
        pixmap,
        &arc((75.0, 53.5), &[[78.0, 51.5, 84.0, 51.0, 88.0, 52.8]]),
        1.6,
        WOOD_EDGE,
        root,
    );
}

/// 一侧木翼：翼根在舷侧上沿，宽膜面 + 扇开的木骨，`side` 取 -1 是左翼、+1 是右翼
fn wooden_wing(pixmap: &mut Pixmap, side: f32, angle: f32, root: Transform) {
    let x = |v: f32| 48.0 + side * (48.0 - v);
    let pivot = (x(24.0), 45.0);
    let wing = mul(root, rotate_about(pivot.0, pivot.1, angle));

    // 膜面：又宽又鼓的一片，翼尖比翼根更靠上
    let membrane = curved(
        (x(24.0), 39.0),
        &[
            [x(17.0), 33.0, x(9.0), 29.0, x(2.0), 27.0],
            [x(6.0), 36.0, x(14.0), 45.0, x(21.0), 51.0],
            [x(23.0), 54.0, x(24.5), 50.0, x(24.0), 45.0],
        ],
    );

    fill(pixmap, &membrane, WOOD_DARK, wing);
    stroke(pixmap, &membrane, 1.2, WOOD_EDGE, wing);

    // 主骨 + 两根扇骨：从翼根扇形摊开
    stroke(
        pixmap,
        &line((x(24.0), 42.0), (x(5.0), 28.0)),
        2.2,
        WOOD_LIGHT,
        wing,
    );
    stroke(
        pixmap,
        &line((x(24.0), 46.0), (x(8.0), 36.0)),
        1.8,
        WOOD_LIGHT,
        wing,
    );
    stroke(
        pixmap,
        &line((x(24.0), 50.0), (x(14.0), 47.0)),
        1.4,
        WOOD_LIGHT,
        wing,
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
