//! 环形头像上的首字符与气泡文字：用系统字体做软件光栅化。
//!
//! 透明浮窗里没有 NSH 的文字栈，昵称可能是中文，所以直接读系统字体
//! 再交给 swash 出 alpha 蒙版；读不到就只画空底盘。

use std::sync::LazyLock;

use swash::scale::{Render, ScaleContext, Source};
use swash::FontRef;
use tiny_skia::Pixmap;

#[cfg(target_os = "windows")]
const CANDIDATES: [&str; 4] = [
    "C:/Windows/Fonts/msyh.ttc",
    "C:/Windows/Fonts/simhei.ttf",
    "C:/Windows/Fonts/Deng.ttf",
    "C:/Windows/Fonts/segoeui.ttf",
];

#[cfg(target_os = "macos")]
const CANDIDATES: [&str; 5] = [
    "/System/Library/Fonts/PingFang.ttc",
    "/System/Library/Fonts/STHeiti Medium.ttc",
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
];

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const CANDIDATES: [&str; 2] = [
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
];

fn font_bytes() -> Option<&'static Vec<u8>> {
    static BYTES: LazyLock<Option<Vec<u8>>> =
        LazyLock::new(|| CANDIDATES.iter().find_map(|path| std::fs::read(path).ok()));

    BYTES.as_ref()
}

/// 把 `text` 的第一个字符按指定颜色画在 (cx, cy) 的**中心**（设备像素）
pub fn draw(
    pixmap: &mut Pixmap,
    text: &str,
    cx: f32,
    cy: f32,
    size: f32,
    color: (u8, u8, u8),
) {
    let Some(bytes) = font_bytes() else {
        return;
    };
    let Some(font) = FontRef::from_index(bytes, 0) else {
        return;
    };
    let Some(ch) = text.chars().next() else {
        return;
    };

    let glyph = font.charmap().map(ch);

    // 0 号字形是 .notdef（方框），宁可不画
    if glyph == 0 {
        return;
    }

    let mut context = ScaleContext::new();
    let mut scaler = context.builder(font).size(size).hint(true).build();

    let Some(image) = Render::new(&[Source::Outline]).render(&mut scaler, glyph) else {
        return;
    };

    let placement = image.placement;
    // 按墨迹包围盒居中：`placement` 相对基线，直接用它会把字顶推上去
    let left = cx - placement.width as f32 / 2.0;
    let top = cy - placement.height as f32 / 2.0;

    blend(
        pixmap,
        &image.data,
        placement.width,
        placement.height,
        left.round() as i32,
        top.round() as i32,
        color,
    );
}

/// 单行文字宽度（设备像素）；字体里没有的字形按 0 宽算，与 `wrap` 保持一致
pub fn measure(text: &str, size: f32) -> f32 {
    let Some(bytes) = font_bytes() else {
        return 0.0;
    };
    let Some(font) = FontRef::from_index(bytes, 0) else {
        return 0.0;
    };

    let glyphs = font.glyph_metrics(&[]).scale(size);

    text.chars()
        .map(|ch| {
            let glyph = font.charmap().map(ch);

            if glyph == 0 {
                0.0
            } else {
                glyphs.advance_width(glyph)
            }
        })
        .sum()
}

/// 把 `text` 按 `max_width` 折成最多 `max_lines` 行（设备像素）。
///
/// 英文整词不拆，中文逐字断行；显式换行单独起行。末行放不下时补省略号。
/// 字体缺失的字形（emoji 等）宽度记 0，由 `line` 跳过，避免画成方框。
pub fn wrap(text: &str, size: f32, max_width: f32, max_lines: usize) -> Vec<String> {
    if max_lines == 0 || max_width <= 0.0 || text.trim().is_empty() {
        return Vec::new();
    }

    let Some(bytes) = font_bytes() else {
        return vec![text.trim().to_owned()];
    };
    let Some(font) = FontRef::from_index(bytes, 0) else {
        return vec![text.trim().to_owned()];
    };

    let glyphs = font.glyph_metrics(&[]).scale(size);
    let advance = |ch: char| -> f32 {
        let glyph = font.charmap().map(ch);

        if glyph == 0 {
            0.0
        } else {
            glyphs.advance_width(glyph)
        }
    };
    let measure_run = |run: &str| -> f32 { run.chars().map(advance).sum() };
    let ellipsis_width = advance('…');

    let mut lines: Vec<String> = Vec::new();

    for paragraph in text.split('\n') {
        let paragraph = paragraph.trim();

        if paragraph.is_empty() {
            continue;
        }

        // 行数已满：段落还没排完，给最后一行补省略号收尾
        if lines.len() >= max_lines {
            clip_last(&mut lines, &measure_run, max_width, ellipsis_width);
            return lines;
        }

        // 词法：连续 ASCII 非空白算一个词；中文/全角逐字；空白单独成 token
        let mut tokens: Vec<String> = Vec::new();
        let mut word = String::new();

        for ch in paragraph.chars() {
            if ch.is_control() {
                continue;
            }

            if ch.is_ascii() && !ch.is_whitespace() {
                word.push(ch);
                continue;
            }

            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
            }

            if ch.is_whitespace() {
                if !tokens.is_empty() {
                    tokens.push(" ".to_owned());
                }
            } else {
                tokens.push(ch.to_string());
            }
        }

        if !word.is_empty() {
            tokens.push(word);
        }

        let mut current = String::new();
        let mut width = 0.0;

        for token in tokens {
            let token_width = measure_run(&token);

            // 单个词比整行还宽：按字符硬切
            if token_width > max_width {
                for ch in token.chars() {
                    let ch_width = advance(ch);

                    if width + ch_width > max_width && !current.trim().is_empty() {
                        if lines.len() + 1 == max_lines {
                            lines.push(clip(&current, &measure_run, max_width, ellipsis_width));
                            return lines;
                        }

                        lines.push(current.trim_end().to_owned());
                        current.clear();
                        width = 0.0;
                    }

                    current.push(ch);
                    width += ch_width;
                }

                continue;
            }

            // 行首不保留空格
            if current.is_empty() && token == " " {
                continue;
            }

            if width + token_width > max_width {
                if lines.len() + 1 == max_lines {
                    lines.push(clip(&current, &measure_run, max_width, ellipsis_width));
                    return lines;
                }

                lines.push(current.trim_end().to_owned());
                current.clear();
                width = 0.0;

                if token == " " {
                    continue;
                }
            }

            current.push_str(&token);
            width += token_width;
        }

        if !current.trim().is_empty() {
            lines.push(current.trim_end().to_owned());
        }
    }

    lines
}

/// 截到能放下省略号的长度，再补 `…`
fn clip(text: &str, measure: &dyn Fn(&str) -> f32, max_width: f32, ellipsis: f32) -> String {
    let mut kept = text.trim_end().to_owned();

    while !kept.is_empty() && measure(&kept) + ellipsis > max_width {
        kept.pop();
    }

    kept.push('…');
    kept
}

fn clip_last(lines: &mut [String], measure: &dyn Fn(&str) -> f32, max_width: f32, ellipsis: f32) {
    if let Some(last) = lines.last_mut() {
        let clipped = clip(last, measure, max_width, ellipsis);
        *last = clipped;
    }
}

/// 画一行文字：`x` 是左边界、`y` 是垂直中心（设备像素）；超出 `max_width` 加省略号
pub fn line(
    pixmap: &mut Pixmap,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    max_width: f32,
    color: (u8, u8, u8),
) {
    let Some(bytes) = font_bytes() else {
        return;
    };
    let Some(font) = FontRef::from_index(bytes, 0) else {
        return;
    };

    if text.is_empty() {
        return;
    }

    let metrics = font.metrics(&[]).scale(size);
    // 让整行在 `y` 上垂直居中：基线 = 中心 + (ascent + descent) / 2
    let baseline = y + (metrics.ascent + metrics.descent) / 2.0;
    let glyphs = font.glyph_metrics(&[]).scale(size);

    let mut context = ScaleContext::new();
    let mut scaler = context.builder(font).size(size).hint(true).build();
    let render = Render::new(&[Source::Outline]);

    let limit = x + max_width;
    let mut cursor = x;

    fn paint(
        pixmap: &mut Pixmap,
        render: &Render,
        scaler: &mut swash::scale::Scaler<'_>,
        glyph: u16,
        cursor: f32,
        baseline: f32,
        color: (u8, u8, u8),
    ) -> bool {
        let Some(image) = render.render(scaler, glyph) else {
            return true;
        };

        if image.placement.width == 0 || image.placement.height == 0 {
            return true;
        }

        // swash 的 placement.top 从基线**向上**量：位图第 0 行在
        // 基线上方 placement.top 像素处，所以这里是减号
        let left = (cursor + image.placement.left as f32).round() as i32;
        let top = (baseline - image.placement.top as f32).round() as i32;

        blend(
            pixmap,
            &image.data,
            image.placement.width,
            image.placement.height,
            left,
            top,
            color,
        );

        true
    }

    for ch in text.chars() {
        let glyph = font.charmap().map(ch);

        // .notdef 不画，否则会冒出方框
        if glyph == 0 {
            continue;
        }

        let advance = glyphs.advance_width(glyph);

        if cursor + advance > limit {
            // 放不下就补一个省略号
            let ellipsis = font.charmap().map('…');
            let width = glyphs.advance_width(ellipsis);

            if ellipsis != 0 && cursor + width <= limit {
                let _ = paint(pixmap, &render, &mut scaler, ellipsis, cursor, baseline, color);
            }

            return;
        }

        let _ = paint(pixmap, &render, &mut scaler, glyph, cursor, baseline, color);
        cursor += advance;
    }
}

/// 把 8 位覆盖率蒙版按指定颜色混进 premultiplied RGBA 位图
fn blend(
    pixmap: &mut Pixmap,
    mask: &[u8],
    width: u32,
    height: u32,
    x0: i32,
    y0: i32,
    color: (u8, u8, u8),
) {
    let stride = pixmap.width() as i32;
    let rows = pixmap.height() as i32;
    let data = pixmap.data_mut();
    let source_rgb = [color.0 as f32, color.1 as f32, color.2 as f32];

    for row in 0..height as i32 {
        let y = y0 + row;

        if y < 0 || y >= rows {
            continue;
        }

        for column in 0..width as i32 {
            let x = x0 + column;

            if x < 0 || x >= stride {
                continue;
            }

            let coverage = mask[(row as u32 * width + column as u32) as usize] as f32 / 255.0;

            if coverage <= 0.0 {
                continue;
            }

            let index = ((y * stride + x) * 4) as usize;
            let rest = 1.0 - coverage;

            for (channel, base) in source_rgb.iter().enumerate() {
                let source = base * coverage;
                data[index + channel] =
                    (source + data[index + channel] as f32 * rest).round().min(255.0) as u8;
            }

            data[index + 3] = (255.0 * coverage + data[index + 3] as f32 * rest)
                .round()
                .min(255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_font() -> bool {
        measure("测", 13.0) > 0.0
    }

    #[test]
    fn wrap_breaks_long_text_and_marks_ellipsis() {
        if !has_font() {
            return;
        }

        let text = "这是一段很长很长的消息用来验证换行以后每一行都不会超出气泡宽度并且最多只显示三行";
        let lines = wrap(text, 13.0, 120.0, 3);

        assert_eq!(lines.len(), 3, "超长正文应只保留三行");
        assert!(lines.last().unwrap().ends_with('…'), "末行应有省略号");

        for line in &lines {
            assert!(
                measure(line, 13.0) <= 120.5,
                "「{line}」超出了行宽：{}",
                measure(line, 13.0)
            );
        }
    }

    #[test]
    fn wrap_keeps_explicit_newlines() {
        if !has_font() {
            return;
        }

        let lines = wrap("第一行\n第二行", 13.0, 200.0, 3);

        assert_eq!(lines, vec!["第一行".to_owned(), "第二行".to_owned()]);
    }

    #[test]
    fn wrap_does_not_split_ascii_words() {
        if !has_font() {
            return;
        }

        let lines = wrap("hello world", 13.0, 200.0, 3);

        assert_eq!(lines, vec!["hello world".to_owned()]);
    }
}
