use ab_glyph::{Font, FontVec, Glyph, GlyphId, PxScale, ScaleFont, point};

fn main() {
    let path = std::env::args().nth(1).expect("font path");
    let bytes = std::fs::read(&path).expect("read font");
    let font = FontVec::try_from_vec(bytes).expect("parse font");
    let count = font.glyph_count();
    println!("glyph_count={count}");
    let mut worst = (0usize, 0.0f32, 0.0f32);
    let started = std::time::Instant::now();
    for size in [10.0f32, 20.0, 30.0] {
        let scaled = font.as_scaled(PxScale::from(size));
        for id in 0..count {
            let glyph = Glyph {
                id: GlyphId(id as u16),
                scale: PxScale::from(size),
                position: point(0.0, 0.0),
            };
            if let Some(outline) = font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                let area = bounds.width().max(0.0) * bounds.height().max(0.0);
                if area > worst.1 {
                    worst = (id, area, size);
                }
                outline.draw(|_, _, _| {});
            }
            let _ = scaled.h_advance(GlyphId(id as u16));
        }
    }
    println!(
        "scanned in {:?}; largest glyph id={} area={:.1} size={}",
        started.elapsed(),
        worst.0,
        worst.1,
        worst.2
    );
}
