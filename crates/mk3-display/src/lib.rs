//! Framebuffer and drawing helpers for the two 480x272 MK3 displays.
//!
//! `Canvas` keeps a "last sent" copy of the pixels. `updates()` compares the
//! current framebuffer with that copy and returns merged dirty rectangles, so
//! the caller only transfers the regions that actually changed. This keeps the
//! bulk display path cheap enough for live meters.

use font8x8::{BASIC_FONTS, UnicodeFonts};
use mk3_protocol::{DISPLAY_HEIGHT, DISPLAY_WIDTH, Rect};

const TILE: usize = 16;

pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pixels: Vec<u16>,
    sent: Vec<u16>,
    sent_valid: bool,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; width * height],
            sent: vec![0; width * height],
            sent_valid: false,
        }
    }

    pub fn mk3() -> Self {
        Self::new(DISPLAY_WIDTH, DISPLAY_HEIGHT)
    }

    pub fn pixels(&self) -> &[u16] {
        &self.pixels
    }

    /// Force the next update to resend the complete frame.
    pub fn invalidate(&mut self) {
        self.sent_valid = false;
    }

    pub fn clear(&mut self, color: u16) {
        self.pixels.fill(color);
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: u16) {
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

    pub fn draw_text(&mut self, text: &str, x: i32, y: i32, scale: i32, color: u16) {
        let mut cursor = x;
        for character in text.chars() {
            let Some(glyph) = BASIC_FONTS.get(character) else {
                cursor += 8 * scale;
                continue;
            };
            for (row, bits) in glyph.iter().enumerate() {
                for column in 0..8 {
                    if bits & (1 << column) != 0 {
                        self.fill_rect(
                            cursor + column * scale,
                            y + row as i32 * scale,
                            scale,
                            scale,
                            color,
                        );
                    }
                }
            }
            cursor += 8 * scale;
        }
    }

    pub fn text_width(text: &str, scale: i32) -> i32 {
        text.chars().count() as i32 * 8 * scale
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
        if runs.len() > 4 {
            // Many small, scattered updates are usually text glyphs. Sending one
            // bounding box is cheaper than many tiny bulk transfers.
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
    /// ready for `mk3_protocol::display::encode_frame`.
    pub fn rect_pixels(&self, rect: Rect) -> Vec<u16> {
        let x = rect.x as usize;
        let y = rect.y as usize;
        let width = rect.w as usize;
        let height = rect.h as usize;
        let mut out = Vec::with_capacity(width * height);
        for row in y..y + height {
            let start = row * self.width + x;
            out.extend_from_slice(&self.pixels[start..start + width]);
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
            if self.pixels[start..end] != self.sent[start..end] {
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
            self.sent[start..end].copy_from_slice(&self.pixels[start..end]);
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
        canvas.fill_rect(20, 20, 4, 4, 0x1234);
        let rects = canvas.updates();
        assert_eq!(rects.len(), 1);
        assert!(rects[0].x <= 16 && rects[0].y <= 16);
        assert!(rects[0].x + rects[0].w >= 24);
        assert!(rects[0].y + rects[0].h >= 24);
        assert!(canvas.updates().is_empty());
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
        canvas.fill_rect(0, 0, 32, 32, 1);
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
}
