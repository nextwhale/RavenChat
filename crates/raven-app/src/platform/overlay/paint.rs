//! 分层窗口的软件绘制：把宠物与环形头像画成 premultiplied BGRA 位图。
//!
//! Windows 的 DXGI 交换链不向 DWM 透传 alpha（见 `platform::supports_window_alpha`），
//! iced 只能把窗口画成实心方块。桌宠因此改走 Win32 分层窗口（`super::win`），
//! 位图在这里用 tiny-skia 软件光栅化，逐像素 alpha 由 `UpdateLayeredWindow` 合成。
//!
//! 几何数据与 `windows::pet::art` 一一对应（同一份 96 单位 viewBox），
//! 只是这里直接产出像素，所以配色在本文件重贴一遍。

use std::f32::consts::TAU;

use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, Pixmap, Point, Rect, Stroke, Transform};

use crate::pet::{Mood, Skin};

/// 宠物窗口边长（逻辑像素）
pub const PET: f32 = 96.0;
/// 环形展开后的窗口边长（逻辑像素）
pub const RING: f32 = 340.0;
/// 环形里头像的直径（逻辑像素）
pub const AVATAR: f32 = 44.0;
/// 头像圆心到环形中心的距离（逻辑像素）
pub const ORBIT: f32 = 80.0;
/// 环形最多摆几个头像（在线设备 + 最近联系，超出按最近优先截断）
pub const RING_MAX: usize = 7;
/// alpha 低于这个值的地方，鼠标点击要穿透到桌面
const PASS_THROUGH_ALPHA: u8 = 96;
/// 按下与抬起位移不超过这个值算点击（逻辑像素）
const CLICK_SLOP: f32 = 4.0;

#[derive(Debug, Clone)]
pub struct Scene {
    pub skin: Skin,
    pub mood: Mood,
    /// 动画相位（秒），由窗口线程推进
    pub phase: f32,
    /// 有未读时右上角画红点
    pub badge: bool,
    /// `Some` 时画环形展开
    pub ring: Option<Ring>,
    /// `Some` 时在头顶冒一个提示气泡
    pub bubble: Option<Bubble>,
    /// 当前界面语言：原生右键菜单等宿主侧文案按它取词
    pub lang: raven_core::i18n::Lang,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            skin: Skin::Raven,
            mood: Mood::Idle,
            phase: 0.0,
            badge: false,
            ring: None,
            bubble: None,
            lang: raven_core::i18n::Lang::En,
        }
    }
}

/// 头顶气泡：发送人 + 最多三行正文，卡片大小随内容自适应。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bubble {
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Default)]
pub struct Ring {
    pub peers: Vec<Peer>,
    /// 拖文件悬停高亮的头像下标（窗口线程本地注入，不来自 App）
    pub hover: Option<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct Peer {
    pub initial: String,
    pub online: bool,
    /// 对方的内置头像编号（1..=20）；0 = 没有图片头像，只画首字符
    pub avatar: u8,
}

/// 按场景光栅化一帧。`scale` 是设备像素比，位图边长 = 逻辑边长 × scale。
pub fn render(scene: &Scene, scale: f32) -> Pixmap {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    // 环形与气泡都要比宠物本身更大的画布
    let expanded = scene.ring.is_some() || scene.bubble.is_some();
    let logical = if expanded { RING } else { PET };
    let side = (logical * scale).round().max(1.0) as u32;

    let mut pixmap = Pixmap::new(side, side).expect("分层窗口位图尺寸必须为正");

    let pose = crate::pet::pose(scene.skin, scene.mood, scene.phase);

    let mut base = Transform::from_scale(scale, scale);

    if expanded {
        base = mul(base, Transform::from_translate((RING - PET) / 2.0, (RING - PET) / 2.0));
    }

    super::pet::draw(&mut pixmap, scene.skin, &pose, base);

    if let Some(ring) = &scene.ring {
        draw_ring(&mut pixmap, ring, scale);
    }

    if let Some(bubble) = &scene.bubble {
        draw_bubble(&mut pixmap, bubble, scale);
    }

    if scene.badge {
        super::pet::badge(&mut pixmap, base);
    }

    // 展开态（环形/气泡）：把透明像素垫到 alpha=1。
    // 分层窗口的命中测试会跳过 alpha=0 的像素——OLE 拖文件时鼠标经过
    // 宠物与头像之间的透明间隙就找不到本窗口，DragLeave 立刻把环收走；
    // alpha=1 不可见（1/255 不透明度）但可命中，拖动全程保持在窗口内。
    if expanded {
        for px in pixmap.data_mut().chunks_exact_mut(4) {
            if px[3] == 0 {
                px[3] = 1;
            }
        }
    }

    pixmap
}

/// tiny-skia 内部就是 premultiplied RGBA；分层窗口要 premultiplied BGRA。
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn to_bgra(pixmap: &Pixmap) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixmap.data().len());

    for pixel in pixmap.data().chunks_exact(4) {
        out.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
    }

    out
}

/// 从 alpha 蒙版取一个像素（越界按透明算）
pub fn alpha_at(alpha: &[u8], width: u32, x: i32, y: i32) -> u8 {
    if x < 0 || y < 0 || x as u32 >= width || (y as u32) >= alpha.len() as u32 / width.max(1) {
        return 0;
    }

    alpha[(y as usize) * width as usize + x as usize]
}

/// 透明处让点击落到桌面
pub fn pass_through(alpha: u8) -> bool {
    alpha < PASS_THROUGH_ALPHA
}

/// 环形里第 `index` 个头像的圆心（逻辑坐标）。
/// 排列保持原来的圆周：第 1 个在正上方，之后顺时针依次排开；
/// 下标越小优先级越高，所以最近联系的人排在最上面。
pub fn avatar_center(index: usize, count: usize) -> (f32, f32) {
    let count = count.max(1) as f32;
    let angle = -std::f32::consts::FRAC_PI_2 + index as f32 * TAU / count;

    (
        RING / 2.0 + ORBIT * angle.cos(),
        RING / 2.0 + ORBIT * angle.sin(),
    )
}

/// 点在哪个头像上（逻辑坐标）
pub fn avatar_hit(count: usize, x: f32, y: f32) -> Option<usize> {
    for index in 0..count {
        let (cx, cy) = avatar_center(index, count);

        if (x - cx).powi(2) + (y - cy).powi(2) <= (AVATAR / 2.0).powi(2) {
            return Some(index);
        }
    }

    None
}

/// 按下与抬起的位移是否够不上拖动
pub fn is_click(from: (f32, f32), to: (f32, f32)) -> bool {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;

    (dx * dx + dy * dy).sqrt() <= CLICK_SLOP
}

/* ---------- 环形 ---------- */

/// 头像图片上首字符的白色半透明底：透明度压低，让底图透出来
const INITIAL_VEIL: gfx::Rgba = (255, 255, 255, 88);
/// 白色底上的首字符用深色，保证在浅色底图上仍然清晰
const INITIAL_INK: (u8, u8, u8) = (20, 23, 30);

/// 环形头像底图：把对方的内置头像图片按圆盘大小铺底（图片本身是圆形带透明角）
fn draw_avatar_image(pixmap: &mut Pixmap, cx: f32, cy: f32, id: u8, scale: f32) {
    let pixels = (AVATAR * scale).round().max(1.0) as u32;
    let rgba = crate::avatar::premultiplied(id, pixels);

    let Some(source) = tiny_skia::PixmapRef::from_bytes(&rgba, pixels, pixels) else {
        return;
    };

    let left = ((cx - AVATAR / 2.0) * scale).round() as i32;
    let top = ((cy - AVATAR / 2.0) * scale).round() as i32;

    let mut paint = tiny_skia::PixmapPaint::default();
    paint.quality = tiny_skia::FilterQuality::Bilinear;

    pixmap.draw_pixmap(left, top, source, &paint, Transform::identity(), None);
}

fn draw_ring(pixmap: &mut Pixmap, ring: &Ring, scale: f32) {
    let count = ring.peers.len();
    let transform = Transform::from_scale(scale, scale);
    let radius = AVATAR / 2.0;

    for (index, peer) in ring.peers.iter().enumerate() {
        let (cx, cy) = avatar_center(index, count);
        // 首字符颜色：有头像图片时用深色配白色半透明底；无图片时沿用深色盘配白字
        let mut ink = (255, 255, 255);

        if peer.avatar > 0 {
            // 实际头像图片铺底，再叠一层低不透明度白色底托住首字符，底图仍然可见
            draw_avatar_image(pixmap, cx, cy, peer.avatar, scale);
            gfx::fill(pixmap, &gfx::circle(cx, cy, radius), INITIAL_VEIL, transform);
            ink = INITIAL_INK;
        } else {
            // 深色玻璃底盘：桌面壁纸再花也不会吃掉首字符
            gfx::fill(pixmap, &gfx::circle(cx, cy, radius), (20, 23, 30, 236), transform);
        }

        gfx::stroke(
            pixmap,
            &gfx::circle(cx, cy, radius - 0.8),
            1.6,
            (59, 130, 246, 168),
            transform,
        );

        super::text::draw(pixmap, &peer.initial, cx * scale, cy * scale, 18.0 * scale, ink);

        // 拖文件悬停：亮绿色框线亮起
        if ring.hover == Some(index) {
            gfx::stroke(
                pixmap,
                &gfx::circle(cx, cy, radius + 2.2),
                2.6,
                (74, 222, 128, 255),
                transform,
            );
        }

        if peer.online {
            gfx::fill(
                pixmap,
                &gfx::circle(cx + 14.0, cy + 14.0, 5.0),
                (20, 23, 30, 255),
                transform,
            );
            gfx::fill(
                pixmap,
                &gfx::circle(cx + 14.0, cy + 14.0, 3.6),
                (34, 197, 94, 255),
                transform,
            );
        }
    }
}

/* ---------- 头顶气泡 ---------- */

/// 卡片最小宽度（逻辑坐标）：再短的消息也至少这么宽，避免卡片缩成一粒药丸
const BUBBLE_MIN_WIDTH: f32 = 104.0;
/// 卡片最大宽度：再长就折行
const BUBBLE_MAX_WIDTH: f32 = 224.0;
/// 卡片圆角
const BUBBLE_RADIUS: f32 = 16.0;
/// 尾巴长度：尾巴尖指向宠物头顶
const BUBBLE_TAIL: f32 = 12.0;
/// 尾巴尖离宠物上沿留一点空隙
const BUBBLE_GAP: f32 = 8.0;
/// 左右内边距：左边要多让出品牌色强调条的位置
const BUBBLE_PAD_X: f32 = 17.0;
/// 左侧品牌色强调条宽
const BUBBLE_ACCENT: f32 = 3.5;
const BUBBLE_PAD_TOP: f32 = 10.0;
const BUBBLE_PAD_BOTTOM: f32 = 11.0;
const TITLE_SIZE: f32 = 11.0;
const TITLE_HEIGHT: f32 = 14.0;
const BODY_SIZE: f32 = 13.0;
const BODY_HEIGHT: f32 = 18.0;
const BODY_GAP: f32 = 4.0;
/// 正文最多三行，再多就省略
const BODY_MAX_LINES: usize = 3;

/// 气泡的排版结果（逻辑坐标），绘制与命中测试共用，避免两处各算一遍
struct BubbleLayout {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    title: String,
    lines: Vec<String>,
}

fn bubble_layout(bubble: &Bubble, scale: f32) -> BubbleLayout {
    let scale = if scale > 0.0 { scale } else { 1.0 };

    let title = bubble.title.trim().to_owned();
    let max_text = (BUBBLE_MAX_WIDTH - BUBBLE_PAD_X * 2.0) * scale;
    let lines = super::text::wrap(&bubble.body, BODY_SIZE * scale, max_text, BODY_MAX_LINES);

    // 卡片宽度贴合内容：标题与正文里最宽的一行
    let body_width = lines
        .iter()
        .map(|line| super::text::measure(line, BODY_SIZE * scale))
        .fold(0.0, f32::max);
    let text_width = super::text::measure(&title, TITLE_SIZE * scale).max(body_width);
    let width = (text_width / scale + BUBBLE_PAD_X * 2.0)
        .clamp(BUBBLE_MIN_WIDTH, BUBBLE_MAX_WIDTH);

    let rows = lines.len().max(1) as f32;
    let height = BUBBLE_PAD_TOP + TITLE_HEIGHT + BODY_GAP + rows * BODY_HEIGHT + BUBBLE_PAD_BOTTOM;
    // 尾巴尖贴着宠物头顶，卡片从尾巴向上长
    let top = (RING - PET) / 2.0 - BUBBLE_GAP - BUBBLE_TAIL - height;

    BubbleLayout {
        left: (RING - width) / 2.0,
        top,
        width,
        height,
        title,
        lines,
    }
}

/// 点是否落在气泡卡片或尾巴上（逻辑坐标）
pub fn bubble_hit(bubble: &Bubble, x: f32, y: f32, scale: f32) -> bool {
    let layout = bubble_layout(bubble, scale);

    x >= layout.left
        && x <= layout.left + layout.width
        && y >= layout.top
        && y <= layout.top + layout.height + BUBBLE_TAIL
}

fn draw_bubble(pixmap: &mut Pixmap, bubble: &Bubble, scale: f32) {
    let layout = bubble_layout(bubble, scale);
    let transform = Transform::from_scale(scale, scale);
    let card_top = (30, 34, 44, 246);
    let card_bottom = (23, 26, 33, 246);
    let cx = layout.left + layout.width / 2.0;
    let bottom = layout.top + layout.height;
    // 尾巴从卡片下缘内收处起笔，尖端垂到宠物头顶
    let tail_top = bottom - 4.0;
    let tail_tip = bottom + BUBBLE_TAIL - 4.0;

    // ① 双层柔影：外层大扩散、内层贴近卡片，桌面壁纸再花也浮得起来
    gfx::fill(
        pixmap,
        &gfx::round_rect(
            layout.left - 3.0,
            layout.top + 6.0,
            layout.width + 6.0,
            layout.height + 6.0,
            BUBBLE_RADIUS + 4.0,
        ),
        (8, 10, 16, 46),
        transform,
    );
    gfx::fill(
        pixmap,
        &gfx::round_rect(
            layout.left - 1.0,
            layout.top + 3.0,
            layout.width + 2.0,
            layout.height + 2.0,
            BUBBLE_RADIUS + 2.0,
        ),
        (8, 10, 16, 60),
        transform,
    );

    // ② 尾巴：贝塞尔收腰的圆滑小三角，颜色跟卡片一致
    let mut builder = tiny_skia::PathBuilder::new();
    builder.move_to(cx - 10.0, tail_top);
    builder.cubic_to(cx - 4.0, tail_top + 6.0, cx - 3.0, tail_tip - 4.0, cx, tail_tip);
    builder.cubic_to(cx + 3.0, tail_tip - 4.0, cx + 4.0, tail_top + 6.0, cx + 10.0, tail_top);
    builder.close();

    if let Some(tail) = builder.finish() {
        gfx::fill(pixmap, &tail, (26, 30, 40, 246), transform);
    }

    // ③ 卡片本体：深灰微渐变玻璃底 + 高光描边
    gfx::fill_gradient(
        pixmap,
        &gfx::round_rect(
            layout.left,
            layout.top,
            layout.width,
            layout.height,
            BUBBLE_RADIUS,
        ),
        ((layout.left, layout.top), (layout.left, bottom)),
        (card_top, card_bottom),
        transform,
    );
    gfx::stroke(
        pixmap,
        &gfx::round_rect(
            layout.left + 0.75,
            layout.top + 0.75,
            layout.width - 1.5,
            layout.height - 1.5,
            BUBBLE_RADIUS - 0.75,
        ),
        1.5,
        (255, 255, 255, 52),
        transform,
    );

    // ④ 左侧品牌蓝强调条：贴左缘的圆角竖条，上下留呼吸
    gfx::fill(
        pixmap,
        &gfx::round_rect(
            layout.left + 7.0,
            layout.top + 12.0,
            BUBBLE_ACCENT,
            layout.height - 24.0,
            BUBBLE_ACCENT / 2.0,
        ),
        (96, 145, 255, 235),
        transform,
    );

    // ⑤ 文本：发送人（品牌蓝）+ 正文（亮白），正文最多三行，左缘避开强调条
    let text_x = (layout.left + BUBBLE_PAD_X) * scale;
    let text_w = (layout.width - BUBBLE_PAD_X * 2.0) * scale;
    let title_center = layout.top + BUBBLE_PAD_TOP + TITLE_HEIGHT / 2.0;

    super::text::line(
        pixmap,
        &layout.title,
        text_x,
        title_center * scale,
        TITLE_SIZE * scale,
        text_w,
        (126, 166, 255),
    );

    for (index, line) in layout.lines.iter().enumerate() {
        let center = layout.top
            + BUBBLE_PAD_TOP
            + TITLE_HEIGHT
            + BODY_GAP
            + BODY_HEIGHT * index as f32
            + BODY_HEIGHT / 2.0;

        super::text::line(
            pixmap,
            line,
            text_x,
            center * scale,
            BODY_SIZE * scale,
            text_w,
            (236, 240, 248),
        );
    }
}

/* ---------- 变换 ---------- */

/// 先应用 `inner`，再应用 `outer`
pub fn mul(outer: Transform, inner: Transform) -> Transform {
    Transform::from_row(
        outer.sx * inner.sx + outer.kx * inner.ky,
        outer.ky * inner.sx + outer.sy * inner.ky,
        outer.sx * inner.kx + outer.kx * inner.sy,
        outer.ky * inner.kx + outer.sy * inner.sy,
        outer.sx * inner.tx + outer.kx * inner.ty + outer.tx,
        outer.ky * inner.tx + outer.sy * inner.ty + outer.ty,
    )
}

/// 绕 (cx, cy) 旋转，弧度
pub fn rotate_about(cx: f32, cy: f32, radians: f32) -> Transform {
    let (sin, cos) = radians.sin_cos();

    Transform::from_row(
        cos,
        sin,
        -sin,
        cos,
        cx - cos * cx + sin * cy,
        cy - sin * cx - cos * cy,
    )
}

/// 画布级工具，`super::pet` 与环形共用
pub(crate) mod gfx {
    use super::*;

    pub type Rgba = (u8, u8, u8, u8);

    pub fn solid(color: Rgba) -> Paint<'static> {
        let mut paint = Paint::default();
        paint.set_color(tiny_skia::Color::from_rgba8(
            color.0, color.1, color.2, color.3,
        ));
        paint.anti_alias = true;
        paint
    }

    pub fn fill(pixmap: &mut Pixmap, path: &Path, color: Rgba, transform: Transform) {
        pixmap.fill_path(
            path,
            &solid(color),
            FillRule::Winding,
            transform,
            None,
        );
    }

    /// 线性渐变：端点跟着形状一起被 `transform` 映射
    pub fn fill_gradient(
        pixmap: &mut Pixmap,
        path: &Path,
        span: ((f32, f32), (f32, f32)),
        colors: (Rgba, Rgba),
        transform: Transform,
    ) {
        let stops = vec![
            tiny_skia::GradientStop::new(0.0, color_of(colors.0)),
            tiny_skia::GradientStop::new(1.0, color_of(colors.1)),
        ];

        let Some(shader) = tiny_skia::LinearGradient::new(
            Point::from_xy(span.0.0, span.0.1),
            Point::from_xy(span.1.0, span.1.1),
            stops,
            tiny_skia::SpreadMode::Pad,
            transform,
        ) else {
            return;
        };

        let mut paint = Paint::default();
        paint.shader = shader;
        paint.anti_alias = true;

        pixmap.fill_path(path, &paint, FillRule::Winding, transform, None);
    }

    fn color_of(color: Rgba) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba8(color.0, color.1, color.2, color.3)
    }

    pub fn stroke(pixmap: &mut Pixmap, path: &Path, width: f32, color: Rgba, transform: Transform) {
        let mut stroke = Stroke::default();
        stroke.width = width;
        stroke.line_cap = LineCap::Round;
        stroke.line_join = LineJoin::Round;

        pixmap.stroke_path(path, &solid(color), &stroke, transform, None);
    }

    pub fn circle(cx: f32, cy: f32, radius: f32) -> Path {
        let mut builder = tiny_skia::PathBuilder::new();
        builder.push_circle(cx, cy, radius);

        builder.finish().expect("圆的路径必须非空")
    }

    pub fn oval(cx: f32, cy: f32, rx: f32, ry: f32) -> Path {
        let mut builder = tiny_skia::PathBuilder::new();
        let rect = Rect::from_ltrb(cx - rx, cy - ry, cx + rx, cy + ry).expect("椭圆外框必须有效");
        builder.push_oval(rect);

        builder.finish().expect("椭圆的路径必须非空")
    }

    /// 圆角矩形
    pub fn round_rect(x: f32, y: f32, width: f32, height: f32, radius: f32) -> Path {
        const KAPPA: f32 = 0.552_284_8;

        let radius = radius.min(width / 2.0).min(height / 2.0);
        let curve = radius * KAPPA;
        let right = x + width;
        let bottom = y + height;

        let mut builder = tiny_skia::PathBuilder::new();

        builder.move_to(x + radius, y);
        builder.line_to(right - radius, y);
        builder.cubic_to(
            right - radius + curve,
            y,
            right,
            y + radius - curve,
            right,
            y + radius,
        );
        builder.line_to(right, bottom - radius);
        builder.cubic_to(
            right,
            bottom - radius + curve,
            right - radius + curve,
            bottom,
            right - radius,
            bottom,
        );
        builder.line_to(x + radius, bottom);
        builder.cubic_to(
            x + radius - curve,
            bottom,
            x,
            bottom - radius + curve,
            x,
            bottom - radius,
        );
        builder.line_to(x, y + radius);
        builder.cubic_to(x, y + radius - curve, x + radius - curve, y, x + radius, y);
        builder.close();

        builder.finish().expect("圆角矩形路径必须非空")
    }

    /// 从起点开始的一串三次贝塞尔
    pub fn curved(start: (f32, f32), curves: &[[f32; 6]]) -> Path {
        let mut builder = tiny_skia::PathBuilder::new();
        builder.move_to(start.0, start.1);

        for curve in curves {
            builder.cubic_to(curve[0], curve[1], curve[2], curve[3], curve[4], curve[5]);
        }

        builder.close();

        builder.finish().expect("曲线的路径必须非空")
    }

    pub fn line(from: (f32, f32), to: (f32, f32)) -> Path {
        let mut builder = tiny_skia::PathBuilder::new();
        builder.move_to(from.0, from.1);
        builder.line_to(to.0, to.1);

        builder.finish().expect("直线路径必须非空")
    }

    /// 以竖直方向压扁来表现眨眼
    pub fn squash(outer: Transform, cx: f32, cy: f32, sy: f32) -> Transform {
        mul(
            outer,
            mul(
                Transform::from_translate(cx, cy),
                mul(
                    Transform::from_scale(1.0, sy),
                    Transform::from_translate(-cx, -cy),
                ),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(skin: Skin) -> Scene {
        Scene {
            skin,
            ..Scene::default()
        }
    }

    #[test]
    fn pet_corners_are_transparent() {
        for skin in Skin::ALL {
            let pixmap = render(&scene(skin), 1.0);
            let width = pixmap.width();

            for (x, y) in [(0, 0), (width as i32 - 1, 0), (0, width as i32 - 1)] {
                let alpha = pixmap.pixel(x as u32, y as u32).unwrap().alpha();
                assert_eq!(alpha, 0, "{skin:?} 的 ({x},{y}) 应该是透明的");
            }
        }
    }

    #[test]
    fn pet_body_covers_the_center() {
        for skin in Skin::ALL {
            let pixmap = render(&scene(skin), 1.0);
            let alpha = pixmap.pixel(48, 48).unwrap().alpha();
            assert!(alpha > 200, "{skin:?} 中心应当不透明，实际 alpha={alpha}");
        }
    }

    #[test]
    fn pixels_are_premultiplied() {
        let bytes = to_bgra(&render(&scene(Skin::Kangaroo), 1.0));

        for pixel in bytes.chunks_exact(4) {
            let alpha = pixel[3];
            assert!(pixel[0] <= alpha, "B 通道没有预乘：{pixel:?}");
            assert!(pixel[1] <= alpha, "G 通道没有预乘：{pixel:?}");
            assert!(pixel[2] <= alpha, "R 通道没有预乘：{pixel:?}");
        }
    }

    #[test]
    fn high_dpi_scale_changes_bitmap_size() {
        let pixmap = render(&scene(Skin::Whale), 1.5);
        assert_eq!(pixmap.width(), 144);
    }

    #[test]
    fn ring_corners_are_transparent() {
        let scene = Scene {
            ring: Some(Ring {
                peers: (0..4)
                    .map(|index| Peer {
                        initial: format!("{index}"),
                        online: true,
                        avatar: 0,
                    })
                    .collect(),
                hover: None,
            }),
            ..Scene::default()
        };

        let pixmap = render(&scene, 1.0);
        assert_eq!(pixmap.width(), RING as u32);
        // 展开态会把 alpha=0 垫成 1 以便命中（肉眼不可见）
        assert!(
            pixmap.pixel(0, 0).unwrap().alpha() <= 1,
            "环形四角必须透明"
        );
        assert!(
            pixmap.pixel(170, 170).unwrap().alpha() > 200,
            "环形中心应当是宠物本体"
        );
    }

    #[test]
    fn bubble_card_is_opaque_inside_and_clear_outside() {
        let bubble = Bubble {
            title: "小王".into(),
            body: "这是一段很长很长的消息用来验证超宽时会不会省略后面的内容".into(),
        };
        let scene = Scene {
            bubble: Some(bubble.clone()),
            ..Scene::default()
        };

        let pixmap = render(&scene, 1.0);
        let layout = bubble_layout(&bubble, 1.0);

        let center_x = (layout.left + layout.width / 2.0) as u32;
        let center_y = (layout.top + layout.height / 2.0) as u32;

        assert!(
            pixmap.pixel(center_x, center_y).unwrap().alpha() > 200,
            "卡片中心应当不透明"
        );
        // 展开态会把 alpha=0 垫成 1 以便命中（肉眼不可见）
        assert!(
            pixmap.pixel(0, 0).unwrap().alpha() <= 1,
            "画布四角必须透明"
        );
        assert!(
            pixmap
                .pixel((layout.left - 10.0) as u32, center_y)
                .unwrap()
                .alpha()
                <= 1,
            "卡片左侧外应透明"
        );
    }

    #[test]
    fn bubble_hit_matches_card_bounds() {
        let bubble = Bubble {
            title: "小王".into(),
            body: "在吗".into(),
        };
        let layout = bubble_layout(&bubble, 1.0);
        let center_x = layout.left + layout.width / 2.0;

        assert!(
            bubble_hit(&bubble, center_x, layout.top + layout.height / 2.0, 1.0),
            "卡片中心应可点击"
        );
        assert!(
            bubble_hit(&bubble, center_x, layout.top + layout.height + 6.0, 1.0),
            "尾巴应可点击"
        );
        assert!(
            !bubble_hit(&bubble, layout.left - 10.0, layout.top + 10.0, 1.0),
            "卡片左侧外不应命中"
        );
        assert!(
            !bubble_hit(
                &bubble,
                center_x,
                layout.top + layout.height + BUBBLE_TAIL + 6.0,
                1.0
            ),
            "尾巴下方外不应命中"
        );
    }

    #[test]
    fn bubble_grows_with_wrapped_lines() {
        let short = bubble_layout(
            &Bubble {
                title: "小王".into(),
                body: "在吗".into(),
            },
            1.0,
        );
        let long = bubble_layout(
            &Bubble {
                title: "小王".into(),
                body: "第一行\n第二行\n第三行".into(),
            },
            1.0,
        );

        assert_eq!(long.lines.len(), 3, "三行正文应全部保留");
        assert!(long.height > short.height, "行数变多时卡片应变高");
        assert!(
            long.top >= 0.0,
            "卡片最高三行，不应长出画布，实际 top={}",
            long.top
        );
        assert!(
            long.top + long.height + BUBBLE_TAIL < (RING - PET) / 2.0,
            "尾巴不能戳进宠物本体"
        );
    }

    #[test]
    fn ring_draws_avatar_discs() {
        let scene = Scene {
            ring: Some(Ring {
                peers: vec![Peer {
                    initial: "很".into(),
                    online: true,
                    avatar: 0,
                }],
                hover: None,
            }),
            ..Scene::default()
        };

        let pixmap = render(&scene, 1.0);
        let (cx, cy) = avatar_center(0, 1);
        let alpha = pixmap.pixel(cx as u32, cy as u32).unwrap().alpha();

        assert!(alpha > 200, "头像底盘应当可见，实际 alpha={alpha}");
    }

    #[test]
    fn ring_avatar_layers_image_under_initial() {
        let ring_with = |avatar: u8| Scene {
            ring: Some(Ring {
                peers: vec![Peer {
                    initial: "大".into(),
                    online: false,
                    avatar,
                }],
                hover: None,
            }),
            ..Scene::default()
        };
        let plain = render(&ring_with(0), 1.0);
        let image = render(&ring_with(1), 1.0);
        let (cx, cy) = avatar_center(0, 1);

        // 圆盘内避开首字符的环带：有头像图片铺底时，颜色应与纯色底盘明显不同
        let mut diff = 0;

        for dy in -20..=20 {
            for dx in -20..=20 {
                let distance = ((dx * dx + dy * dy) as f32).sqrt();

                if !(14.0..=20.0).contains(&distance) {
                    continue;
                }

                let x = (cx as i32 + dx) as u32;
                let y = (cy as i32 + dy) as u32;
                let plain_px = plain.pixel(x, y).unwrap();
                let image_px = image.pixel(x, y).unwrap();

                if (plain_px.red(), plain_px.green(), plain_px.blue())
                    != (image_px.red(), image_px.green(), image_px.blue())
                {
                    diff += 1;
                }
            }
        }

        assert!(diff > 50, "头像图片应垫在首字符下层透出来，实际差异像素 {diff}");

        // 内置头像是圆形图标：圆盘外角仍应透明
        let corner = image.pixel((cx - 21.0) as u32, (cy - 21.0) as u32).unwrap();
        assert!(corner.alpha() <= 1, "头像图片四角应透明，实际 alpha={}", corner.alpha());
    }

    #[test]
    fn initial_veil_is_white_and_lets_avatar_through() {
        // 低不透明度白色底 + 深色首字符；底图仍要透出来
        assert_eq!((INITIAL_VEIL.0, INITIAL_VEIL.1, INITIAL_VEIL.2), (255, 255, 255));
        assert!(INITIAL_VEIL.3 > 0 && INITIAL_VEIL.3 < 128);
        assert!(INITIAL_INK.0 < 80 && INITIAL_INK.1 < 80 && INITIAL_INK.2 < 80);

        let ring = Scene {
            ring: Some(Ring {
                peers: vec![Peer {
                    initial: "大".into(),
                    online: false,
                    avatar: 1,
                }],
                hover: None,
            }),
            ..Scene::default()
        };
        let pixmap = render(&ring, 1.0);
        let raw = crate::avatar::premultiplied(1, AVATAR.round() as u32);
        let (cx, cy) = avatar_center(0, 1);
        let left = (cx - AVATAR / 2.0).round() as i32;
        let top = (cy - AVATAR / 2.0).round() as i32;
        let mut brightened = false;

        for dy in -20..=20 {
            for dx in -20..=20 {
                let distance = ((dx * dx + dy * dy) as f32).sqrt();

                if !(14.0..=20.0).contains(&distance) {
                    continue;
                }

                let sx = cx as i32 + dx - left;
                let sy = cy as i32 + dy - top;

                if sx < 0 || sy < 0 || sx >= AVATAR as i32 || sy >= AVATAR as i32 {
                    continue;
                }

                let index = ((sy as usize * AVATAR as usize + sx as usize) * 4);

                if raw[index + 3] < 200 {
                    continue;
                }

                let pixel = pixmap
                    .pixel((cx as i32 + dx) as u32, (cy as i32 + dy) as u32)
                    .unwrap();
                assert!(pixel.alpha() > 200, "头像圆盘应保持不透明");

                if pixel.red() as i32 > raw[index] as i32 + 10 {
                    brightened = true;
                }
            }
        }

        assert!(brightened, "白色半透明底应提亮头像图片而不是遮住它");
    }

    #[test]
    fn transparent_pixels_pass_clicks_through() {
        assert!(pass_through(0), "全透明处必须放过点击");
        assert!(!pass_through(255), "不透明处必须接住点击");
    }

    #[test]
    fn drop_hit_maps_screen_point_to_avatar() {
        // 与 win.rs 的 drop_hit 同一套公式（屏幕物理点 → 逻辑点）；state 是私有的，测试放这里
        struct State {
            pos: (f32, f32),
            scale: f32,
        }

        fn drop_hit(state: &State, count: usize, screen: (f32, f32)) -> Option<usize> {
            avatar_hit(
                count,
                (screen.0 - state.pos.0) / state.scale,
                (screen.1 - state.pos.1) / state.scale,
            )
        }

        let state = State {
            pos: (100.0, 100.0),
            scale: 2.0,
        };
        let (x, y) = avatar_center(2, 4);
        let hit = drop_hit(&state, 4, (100.0 + x * 2.0, 100.0 + y * 2.0));
        assert_eq!(hit, Some(2), "屏幕坐标换算后应命中第三个头像");
        assert_eq!(drop_hit(&state, 4, (100.0, 100.0)), None, "左上角不是头像");
    }

    #[test]
    fn avatar_hit_test_matches_layout() {
        let (x, y) = avatar_center(1, 4);
        assert_eq!(avatar_hit(4, x, y), Some(1), "点中第二个头像");
        assert_eq!(avatar_hit(4, 170.0, 170.0), None, "中心是宠物，不是头像");
    }

    #[test]
    fn ring_layout_keeps_circle_with_top_priority() {
        let (cx, cy) = (RING / 2.0, RING / 2.0);
        let points: Vec<(f32, f32)> = (0..6).map(|index| avatar_center(index, 6)).collect();

        // 排列仍是圆周：所有头像都落在 ORBIT 半径上
        for (x, y) in &points {
            let distance = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            assert!((distance - ORBIT).abs() < 0.01, "头像应落在圆周上");
        }

        // 优先级从上往下：第 1 个在正上方，之后顺时针依次经过右上、右下、正下、左下、左上
        assert!((points[0].0 - cx).abs() < 0.01 && points[0].1 < cy, "第 1 个在正上方");
        assert!(points[1].0 > cx && points[1].1 < cy, "第 2 个在右上");
        assert!(points[2].0 > cx && points[2].1 > cy, "第 3 个在右下");
        assert!((points[3].0 - cx).abs() < 0.01 && points[3].1 > cy, "第 4 个在正下");
        assert!(points[4].0 < cx && points[4].1 > cy, "第 5 个在左下");
        assert!(points[5].0 < cx && points[5].1 < cy, "第 6 个在左上");
    }

    #[test]
    fn tiny_moves_are_still_clicks() {
        assert!(is_click((10.0, 10.0), (12.0, 11.0)));
        assert!(!is_click((10.0, 10.0), (30.0, 10.0)));
    }

    #[test]
    fn transform_composition_applies_inner_first() {
        let outer = Transform::from_scale(2.0, 2.0);
        let inner = Transform::from_translate(1.0, 1.0);
        let mut point = Point::from_xy(0.0, 0.0);
        mul(outer, inner).map_point(&mut point);

        assert_eq!((point.x, point.y), (2.0, 2.0));
    }

    #[test]
    fn rotate_about_keeps_the_pivot_fixed() {
        let mut point = Point::from_xy(10.0, 20.0);
        rotate_about(10.0, 20.0, 0.7).map_point(&mut point);

        assert!((point.x - 10.0).abs() < 0.001 && (point.y - 20.0).abs() < 0.001);
    }
}
