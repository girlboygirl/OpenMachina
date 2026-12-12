//! Framebuffer and drawing helpers for the two 480x272 MK3 displays.
//!
//! `Canvas` stores sRGB pixels and keeps the last RGB565 words sent to the
//! device. `updates()` compares the encoded framebuffer with that copy and
//! returns merged dirty rectangles, so the caller only transfers the regions
//! that actually changed. `rect_pixels()` quantizes to RGB565 at the wire
//! boundary, which keeps on-screen previews free of display quantization.
//!
//! This keeps the bulk display path cheap enough for live meters.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use mk3_palette::Rgb;
use mk3_protocol::{DISPLAY_HEIGHT, DISPLAY_WIDTH, Rect};

const TILE: usize = 16;
const FONT_BYTES: &[u8] = include_bytes!("../assets/IBMPlexMono-Regular.ttf");

struct CachedGlyph {
    width: usize,
    height: usize,
    left: i32,
    top: i32,
    advance: f32,
    coverage: Vec<u8>,
}

pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pixels: Vec<Rgb>,
    sent: Vec<u16>,
    sent_valid: bool,
    font: FontVec,
    glyphs: RefCell<HashMap<(char, u32), Rc<CachedGlyph>>>,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        Self::with_font(width, height, FONT_BYTES)
            .expect("embedded IBM Plex Mono font must be valid")
    }

    pub fn mk3() -> Self {
        Self::new(DISPLAY_WIDTH, DISPLAY_HEIGHT)
    }

    /// Create a canvas with a custom TrueType/OpenType font.
    pub fn with_font(
        width: usize,
        height: usize,
        font_bytes: &[u8],
    ) -> Result<Self, ab_glyph::InvalidFont> {
        let font = FontVec::try_from_vec(font_bytes.to_vec())?;
        Ok(Self {
            width,
            height,
            pixels: vec![Rgb(0, 0, 0); width * height],
            sent: vec![0; width * height],
            sent_valid: false,
            font,
            glyphs: RefCell::new(HashMap::new()),
        })
    }

    pub fn mk3_with_font(font_bytes: &[u8]) -> Result<Self, ab_glyph::InvalidFont> {
        Self::with_font(DISPLAY_WIDTH, DISPLAY_HEIGHT, font_bytes)
    }

    pub fn pixels(&self) -> &[Rgb] {
        &self.pixels
    }

    /// Pack the framebuffer as RGBA8 for on-screen previews.
    pub fn rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.width * self.height * 4);
        for pixel in &self.pixels {
            out.extend_from_slice(&[pixel.0, pixel.1, pixel.2, 255]);
        }
        out
    }

    /// Force the next update to resend the complete frame.
    pub fn invalidate(&mut self) {
        self.sent_valid = false;
    }

    pub fn clear(&mut self, color: Rgb) {
        self.pixels.fill(color);
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: Rgb) {
        let start_x = x.max(0).min(self.width as i32);
        let start_y = y.max(0).min(self.height as i32);
        let end_x = (x + width).max(0).min(self.width as i32);
        let end_y = (y + height).max(0).min(self.height as i32);
        if start_x >= end_x || start_y >= end_y {
            return;
        }
        for row in start_y..end_y {
            let start = row as usize * self.width + start_x as usize;
            let end = row as usize * self.width + end_x as usize;
            self.pixels[start..end].fill(color);
        }
    }

    /// Draw text with the embedded IBM Plex Mono. `scale` maps to 10/20/30 px.
    pub fn draw_text(&mut self, text: &str, x: i32, y: i32, scale: i32, color: Rgb) {
        let size = 10.0 * scale.max(1) as f32;
        let ascent = self.font.as_scaled(PxScale::from(size)).ascent();
        let mut cursor = x as f32;
        let mut baseline = y as f32 + ascent;

        for character in text.chars() {
            if character == '\n' {
                cursor = x as f32;
                baseline += size * 1.25;
                continue;
            }
            let Some(glyph) = self.glyph(character, size) else {
                continue;
            };
            let glyph_x = (cursor + glyph.left as f32).round() as i32;
            let glyph_y = (baseline + glyph.top as f32).round() as i32;
            for row in 0..glyph.height {
                for column in 0..glyph.width {
                    let coverage = glyph.coverage[row * glyph.width + column];
                    if coverage != 0 {
                        self.blend_pixel(
                            glyph_x + column as i32,
                            glyph_y + row as i32,
                            color,
                            f32::from(coverage) / 255.0,
                        );
                    }
                }
            }
            cursor += glyph.advance;
        }
    }

    pub fn text_width(&self, text: &str, scale: i32) -> i32 {
        let size = 10.0 * scale.max(1) as f32;
        let scaled = self.font.as_scaled(PxScale::from(size));
        text.chars()
            .filter(|character| *character != '\n')
            .map(|character| scaled.h_advance(self.font.glyph_id(character)))
            .sum::<f32>() as i32
    }

    fn glyph(&self, character: char, size: f32) -> Option<Rc<CachedGlyph>> {
        let key = (character, size.to_bits());
        if let Some(glyph) = self.glyphs.borrow().get(&key) {
            return Some(glyph.clone());
        }

        let scaled = self.font.as_scaled(PxScale::from(size));
        let glyph_id = self.font.glyph_id(character);
        let advance = scaled.h_advance(glyph_id);
        let cached = if let Some(outline) = self.font.outline_glyph(scaled.scaled_glyph(character))
        {
            let bounds = outline.px_bounds();
            let left = bounds.min.x.floor() as i32;
            let top = bounds.min.y.floor() as i32;
            let width = (bounds.max.x.ceil() as i32 - left).max(0) as usize;
            let height = (bounds.max.y.ceil() as i32 - top).max(0) as usize;
            let mut coverage = vec![0u8; width * height];
            outline.draw(|glyph_x, glyph_y, value| {
                let x = glyph_x as usize;
                let y = glyph_y as usize;
                if x < width && y < height {
                    coverage[y * width + x] = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            });
            CachedGlyph {
                width,
                height,
                left,
                top,
                advance,
                coverage,
            }
        } else {
            CachedGlyph {
                width: 0,
                height: 0,
                left: 0,
                top: 0,
                advance,
                coverage: Vec::new(),
            }
        };

        let cached = Rc::new(cached);
        self.glyphs.borrow_mut().insert(key, cached.clone());
        Some(cached)
    }

    fn blend_pixel(&mut self, x: i32, y: i32, color: Rgb, alpha: f32) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let index = y as usize * self.width + x as usize;
        if alpha >= 0.99 {
            self.pixels[index] = color;
            return;
        }
        let background = self.pixels[index];
        let mix = |a: u8, b: u8| {
            (f32::from(a) * (1.0 - alpha) + f32::from(b) * alpha)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        self.pixels[index] = Rgb(
            mix(background.0, color.0),
            mix(background.1, color.1),
            mix(background.2, color.2),
        );
    }

    /// Return the merged dirty rectangles and mark those pixels as sent.
    pub fn updates(&mut self) -> Vec<Rect> {
        let columns = self.width.div_ceil(TILE);
        let rows = self.height.div_ceil(TILE);
        let mut dirty = vec![false; columns * rows];

        if self.sent_valid {
            for ty in 0..rows {
                for tx in 0..columns {
                    if self.tile_changed(tx, ty) {
                        dirty[ty * columns + tx] = true;
                    }
                }
            }
        } else {
            dirty.fill(true);
        }

        let runs = merge_tiles(&dirty, columns, rows);
        let mut rects = Vec::with_capacity(runs.len());
        if runs.len() > 1 {
            // Scattered updates are usually text glyphs. Sending one bounding
            // box is cheaper than many small bulk transfers.
            let min_tx = runs.iter().map(|run| run.tx).min().unwrap_or(0);
            let min_ty = runs.iter().map(|run| run.ty).min().unwrap_or(0);
            let max_tx = runs
                .iter()
                .map(|run| run.tx + run.tw)
                .max()
                .unwrap_or(columns);
            let max_ty = runs.iter().map(|run| run.ty + run.th).max().unwrap_or(rows);
            let x = min_tx * TILE;
            let y = min_ty * TILE;
            let width = (max_tx * TILE).min(self.width) - x;
            let height = (max_ty * TILE).min(self.height) - y;
            let rect = Rect {
                x: x as u16,
                y: y as u16,
                w: width as u16,
                h: height as u16,
            };
            self.copy_to_sent(rect);
            rects.push(rect);
        } else {
            for run in runs {
                let x = run.tx * TILE;
                let y = run.ty * TILE;
                let width = (run.tw * TILE).min(self.width - x);
                let height = (run.th * TILE).min(self.height - y);
                let rect = Rect {
                    x: x as u16,
                    y: y as u16,
                    w: width as u16,
                    h: height as u16,
                };
                self.copy_to_sent(rect);
                rects.push(rect);
            }
        }
        self.sent_valid = true;
        rects
    }

    /// Copy the pixels of a rectangle out of the framebuffer in row-major order,
    /// encoded as RGB565 for `mk3_protocol::display::encode_frame`.
    pub fn rect_pixels(&self, rect: Rect) -> Vec<u16> {
        let x = rect.x as usize;
        let y = rect.y as usize;
        let width = rect.w as usize;
        let height = rect.h as usize;
        let mut out = Vec::with_capacity(width * height);
        for row in y..y + height {
            let start = row * self.width + x;
            out.extend(
                self.pixels[start..start + width]
                    .iter()
                    .map(|pixel| pixel.rgb565()),
            );
        }
        out
    }

    fn tile_changed(&self, tx: usize, ty: usize) -> bool {
        let start_x = tx * TILE;
        let start_y = ty * TILE;
        let end_x = (start_x + TILE).min(self.width);
        let end_y = (start_y + TILE).min(self.height);
        for row in start_y..end_y {
            let start = row * self.width + start_x;
            let end = row * self.width + end_x;
            if self.pixels[start..end]
                .iter()
                .zip(&self.sent[start..end])
                .any(|(pixel, &sent)| pixel.rgb565() != sent)
            {
                return true;
            }
        }
        false
    }

    fn copy_to_sent(&mut self, rect: Rect) {
        let x = rect.x as usize;
        let y = rect.y as usize;
        let width = rect.w as usize;
        let height = rect.h as usize;
        for row in y..y + height {
            let start = row * self.width + x;
            let end = start + width;
            for (sent, pixel) in self.sent[start..end]
                .iter_mut()
                .zip(&self.pixels[start..end])
            {
                *sent = pixel.rgb565();
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct TileRun {
    tx: usize,
    ty: usize,
    tw: usize,
    th: usize,
}

/// Validate a font without constructing a canvas.
pub fn validate_font(font_bytes: &[u8]) -> Result<(), ab_glyph::InvalidFont> {
    FontVec::try_from_vec(font_bytes.to_vec()).map(|_| ())
}

fn merge_tiles(dirty: &[bool], columns: usize, rows: usize) -> Vec<TileRun> {
    let mut result = Vec::new();
    let mut active: Vec<TileRun> = Vec::new();

    for ty in 0..rows {
        let mut current: Vec<(usize, usize)> = Vec::new();
        let mut tx = 0;
        while tx < columns {
            if !dirty[ty * columns + tx] {
                tx += 1;
                continue;
            }
            let start = tx;
            while tx < columns && dirty[ty * columns + tx] {
                tx += 1;
            }
            current.push((start, tx - start));
        }

        let mut next_active = Vec::new();
        for run in active.drain(..) {
            if current
                .iter()
                .any(|(tx, tw)| *tx == run.tx && *tw == run.tw)
            {
                next_active.push(run);
            } else {
                result.push(TileRun {
                    th: ty - run.ty,
                    ..run
                });
            }
        }

        for (tx, tw) in current {
            if !next_active.iter().any(|run| run.tx == tx && run.tw == tw) {
                next_active.push(TileRun { tx, ty, tw, th: 1 });
            }
        }
        active = next_active;
    }

    for run in active {
        result.push(TileRun {
            th: rows - run.ty,
            ..run
        });
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_update_is_full_frame() {
        let mut canvas = Canvas::new(64, 32);
        let rects = canvas.updates();
        assert_eq!(rects.len(), 1);
        assert_eq!(
            rects[0],
            Rect {
                x: 0,
                y: 0,
                w: 64,
                h: 32
            }
        );
    }

    #[test]
    fn only_changed_tiles_are_reported() {
        let mut canvas = Canvas::new(64, 64);
        let _ = canvas.updates();
        canvas.fill_rect(20, 20, 4, 4, mk3_palette::TEXT);
        let rects = canvas.updates();
        assert_eq!(rects.len(), 1);
        assert!(rects[0].x <= 16 && rects[0].y <= 16);
        assert!(rects[0].x + rects[0].w >= 24);
        assert!(rects[0].y + rects[0].h >= 24);
        assert!(canvas.updates().is_empty());
    }

    #[test]
    fn scattered_updates_coalesce_to_one_rect() {
        let mut canvas = Canvas::new(64, 64);
        let _ = canvas.updates();
        canvas.fill_rect(0, 0, 4, 4, mk3_palette::TEXT);
        canvas.fill_rect(40, 40, 4, 4, mk3_palette::TEXT);
        let rects = canvas.updates();
        assert_eq!(
            rects,
            vec![Rect {
                x: 0,
                y: 0,
                w: 48,
                h: 48
            }]
        );
    }

    #[test]
    fn adjacent_tiles_merge() {
        let mut canvas = Canvas::new(64, 32);
        let _ = canvas.updates();
        assert_eq!(
            canvas
                .updates()
                .into_iter()
                .map(|rect| (rect.x, rect.y, rect.w, rect.h))
                .collect::<Vec<_>>(),
            Vec::<(u16, u16, u16, u16)>::new()
        );
        canvas.fill_rect(0, 0, 32, 32, mk3_palette::TEXT);
        let rects = canvas.updates();
        assert_eq!(rects.len(), 1);
        assert_eq!(
            rects[0],
            Rect {
                x: 0,
                y: 0,
                w: 32,
                h: 32
            }
        );
    }

    #[test]
    fn invalidate_forces_full_frame() {
        let mut canvas = Canvas::new(64, 32);
        let _ = canvas.updates();
        canvas.invalidate();
        let rects = canvas.updates();
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].w, 64);
        assert_eq!(rects[0].h, 32);
    }

    #[test]
    fn rgba_returns_source_srgb() {
        let mut canvas = Canvas::new(2, 1);
        canvas.fill_rect(0, 0, 1, 1, Rgb(255, 0, 0));
        canvas.fill_rect(1, 0, 1, 1, mk3_palette::PANEL);
        assert_eq!(canvas.rgba(), vec![255, 0, 0, 255, 21, 21, 23, 255]);
    }

    #[test]
    fn rect_pixels_encodes_to_rgb565() {
        let mut canvas = Canvas::new(2, 1);
        canvas.fill_rect(0, 0, 2, 1, mk3_palette::PANEL);
        let rect = Rect {
            x: 0,
            y: 0,
            w: 2,
            h: 1,
        };
        assert_eq!(
            canvas.rect_pixels(rect),
            vec![mk3_palette::PANEL.rgb565(); 2]
        );
    }

    #[test]
    fn updates_compare_wire_words() {
        let mut canvas = Canvas::new(16, 16);
        canvas.fill_rect(0, 0, 16, 16, mk3_palette::PANEL);
        let _ = canvas.updates();
        // RGB565(21,21,23) and RGB565(16,20,16) are the same wire word.
        canvas.fill_rect(0, 0, 16, 16, Rgb(16, 20, 16));
        assert!(canvas.updates().is_empty());
    }

    #[test]
    fn embedded_font_loads() {
        Canvas::mk3_with_font(FONT_BYTES).unwrap();
        validate_font(FONT_BYTES).unwrap();
    }

    #[test]
    fn invalid_font_is_rejected() {
        assert!(Canvas::mk3_with_font(b"not a font").is_err());
        assert!(validate_font(b"not a font").is_err());
    }
}
