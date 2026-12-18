//! 内置头像：20 枚 macOS 用户图库风格图片头像，随广播分发编号。
//!
//! 0 不在这里——0 表示「未设置」，按昵称首字符画头像（见 widgets::avatar）。
//! 原图为 96px 的 PNG8（调色板 + 全图 alpha，单张 2-6KB），经 include_bytes!
//! 嵌进二进制；渲染时按目标尺寸解码重采样，同一编号同一尺寸只解一次。

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use nsh_core::element::desktop::displays;
use nsh_core::element::{ImageSrc, image};
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;

/// 内置头像总数（编号 1..=COUNT）
pub const COUNT: u8 = 20;

/// 超采样倍数：与 icons.rs 一致，位图先取大再缩，边缘才不毛
const SUPERSAMPLE: f32 = 2.0;

/// 编号 1..=20 对应的嵌入 PNG
static AVATARS: [&[u8]; 20] = [
    include_bytes!("../assets/avatars/a01.png"), // 鹦鹉
    include_bytes!("../assets/avatars/a02.png"), // 企鹅
    include_bytes!("../assets/avatars/a03.png"), // 斑马
    include_bytes!("../assets/avatars/a04.png"), // 猫头鹰
    include_bytes!("../assets/avatars/a05.png"), // 鹰
    include_bytes!("../assets/avatars/a06.png"), // 向日葵
    include_bytes!("../assets/avatars/a07.png"), // 红玫瑰
    include_bytes!("../assets/avatars/a08.png"), // 莲花
    include_bytes!("../assets/avatars/a09.png"), // 罂粟
    include_bytes!("../assets/avatars/a10.png"), // 篮球
    include_bytes!("../assets/avatars/a11.png"), // 足球
    include_bytes!("../assets/avatars/a12.png"), // 棒球
    include_bytes!("../assets/avatars/a13.png"), // 保龄球
    include_bytes!("../assets/avatars/a14.png"), // 签语饼
    include_bytes!("../assets/avatars/a15.png"), // 奖牌
    include_bytes!("../assets/avatars/a16.png"), // 阴阳
    include_bytes!("../assets/avatars/a17.png"), // 吉他
    include_bytes!("../assets/avatars/a18.png"), // 钢琴
    include_bytes!("../assets/avatars/a19.png"), // 地球
    include_bytes!("../assets/avatars/a20.png"), // 仙人掌
];

/// 编号 `id`（1..=COUNT）的头像，`side` 是界面上的边长（逻辑点）
pub fn element(id: u8, side: f32) -> impl IntoElement {
    let dpr = displays()
        .first()
        .map(|display| display.scale_factor)
        .filter(|scale| *scale > 0.0)
        .unwrap_or(1.0);

    let pixels = (side * dpr * SUPERSAMPLE).round().max(1.0) as u32;
    let rgba = bitmap(id, pixels);

    image(ImageSrc::rgba(pixels, pixels, rgba).size(size(px(side), px(side))))
        .w(px(side))
        .h(px(side))
}

thread_local! {
    /// 同一编号、同一尺寸只解码一次
    static CACHE: RefCell<HashMap<(u8, u32), Arc<[u8]>>> = RefCell::new(HashMap::new());
    /// 预乘 alpha 版本：给软件光栅化（桌宠环形头像底图）直接喂给 tiny-skia
    static PREMUL: RefCell<HashMap<(u8, u32), Arc<[u8]>>> = RefCell::new(HashMap::new());
}

/// 编号 `id`（1..=COUNT）的预乘 RGBA 位图，`side` 为像素边长。
/// 分层窗口没有硬件合成，tiny-skia 需要预乘 alpha 的像素。
pub(crate) fn premultiplied(id: u8, side: u32) -> Arc<[u8]> {
    PREMUL.with(|cache| {
        cache
            .borrow_mut()
            .entry((id, side))
            .or_insert_with(|| Arc::from(premultiply(&bitmap(id, side))))
            .clone()
    })
}

fn premultiply(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len());

    for pixel in rgba.chunks_exact(4) {
        let alpha = pixel[3] as u32;

        out.push(((pixel[0] as u32 * alpha + 127) / 255) as u8);
        out.push(((pixel[1] as u32 * alpha + 127) / 255) as u8);
        out.push(((pixel[2] as u32 * alpha + 127) / 255) as u8);
        out.push(pixel[3]);
    }

    out
}

fn bitmap(id: u8, pixels: u32) -> Arc<[u8]> {
    CACHE.with(|cache| {
        cache
            .borrow_mut()
            .entry((id, pixels))
            .or_insert_with(|| Arc::from(raster(id, pixels)))
            .clone()
    })
}

fn raster(id: u8, side: u32) -> Vec<u8> {
    let index = (id.max(1) as usize - 1).min(AVATARS.len() - 1);
    let bytes = AVATARS[index];

    let Some(decoded) = image::load_from_memory(bytes).ok() else {
        return vec![0; (side * side * 4) as usize];
    };

    image::imageops::resize(
        &decoded.to_rgba8(),
        side,
        side,
        image::imageops::FilterType::Triangle,
    )
    .into_raw()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn premultiplied_bitmap_is_premultiplied_and_round() {
        for id in 1..=COUNT {
            let data = premultiplied(id, 96);

            assert_eq!(data.len(), 96 * 96 * 4);
            assert!(
                data.chunks_exact(4)
                    .all(|px| px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]),
                "头像 {id} 没有预乘 alpha"
            );

            // 圆形图标：四角透明，垫进环形圆盘不会露出方角
            for (x, y) in [(0usize, 0usize), (95, 0), (0, 95), (95, 95)] {
                assert_eq!(data[(y * 96 + x) * 4 + 3], 0, "头像 {id} 的角应透明");
            }
        }
    }

    #[test]
    fn all_avatars_decode_with_distinct_ink() {
        let mut first: Option<Vec<u8>> = None;

        for id in 1..=COUNT {
            let data = raster(id, 96);

            assert_eq!(data.len(), 96 * 96 * 4);
            assert!(
                data.chunks_exact(4).any(|px| px[3] > 0),
                "头像 {id} 全透明"
            );

            if let Some(prev) = &first {
                assert_ne!(prev, &data, "头像 1 与 {id} 图案重复");
            } else {
                first = Some(data);
            }
        }
    }
}
