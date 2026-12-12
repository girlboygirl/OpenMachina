use std::time::Instant;

use mk3_display::Canvas;

fn main() {
    let path = std::env::args().nth(1).expect("font path");
    let bytes = std::fs::read(&path).expect("read font");
    let text: String = (0x20u8..=0x7e)
        .map(char::from)
        .chain("\u{00b7}\u{2191}\u{2193}\u{2026}\u{2715}\u{2013}\u{2014}".chars())
        .collect();
    let started = Instant::now();
    let mut canvas = Canvas::mk3_with_font(&bytes).expect("parse font");
    println!("load {:?}", started.elapsed());
    for scale in [1, 2, 3] {
        let draw_started = Instant::now();
        canvas.draw_text(&text, 0, 0, scale, mk3_palette::TEXT);
        println!("draw scale={scale} {:?}", draw_started.elapsed());
        let update_started = Instant::now();
        let rects = canvas.updates();
        println!(
            "updates scale={scale} {:?} rects={}",
            update_started.elapsed(),
            rects.len()
        );
    }
    let wide_started = Instant::now();
    for _ in 0..100 {
        canvas.draw_text(
            "OPENMACHINA LIVE \u{00b7} C4 \u{00b7} 120.0 BPM",
            0,
            0,
            2,
            mk3_palette::TEXT,
        );
        let _ = canvas.updates();
    }
    println!("100 dashboard text frames {:?}", wide_started.elapsed());
}
