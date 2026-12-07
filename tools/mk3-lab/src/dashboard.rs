//! OpenMachina dashboard drawing on top of the reusable `mk3-display` canvas.

use mk3_display::Canvas;
use mk3_palette as palette;
use mk3_protocol::DISPLAY_WIDTH;

// Shared with the desktop shell; see DESIGN.md and design/palette.json.
pub const BG: u16 = palette::BG.rgb565();
pub const PANEL: u16 = palette::PANEL.rgb565();
pub const BORDER: u16 = palette::LINE.rgb565();
pub const TEXT: u16 = palette::TEXT.rgb565();
pub const MUTED: u16 = palette::MUTED.rgb565();
pub const DIM: u16 = palette::DIM.rgb565();
pub const ACCENT: u16 = palette::ACCENT.rgb565();
pub const ACCENT_ALT: u16 = palette::ACCENT_ALT.rgb565();
pub const GOOD: u16 = palette::GOOD.rgb565();
pub const WARN: u16 = palette::WARN.rgb565();
pub const BAD: u16 = palette::BAD.rgb565();

// Aliases kept for the drawing code, mapped onto the shared palette.
pub const WHITE: u16 = TEXT;
pub const GRAY: u16 = MUTED;
pub const GREEN: u16 = GOOD;
pub const YELLOW: u16 = WARN;
pub const ORANGE: u16 = ACCENT;
pub const RED: u16 = BAD;
pub const CYAN: u16 = ACCENT_ALT;

pub struct Levels {
    pub peak_l: f32,
    pub peak_r: f32,
    pub rms_l: f32,
    pub rms_r: f32,
}

impl Default for Levels {
    fn default() -> Self {
        Self {
            peak_l: 0.0,
            peak_r: 0.0,
            rms_l: 0.0,
            rms_r: 0.0,
        }
    }
}

impl Levels {
    pub fn apply(&mut self, message: &crate::osc::OscMessage) {
        let Some(value) = message.floats.first().copied() else {
            return;
        };
        match message.address.as_str() {
            "/mk3/audio/peakL" => self.peak_l = value,
            "/mk3/audio/peakR" => self.peak_r = value,
            "/mk3/audio/rmsL" => self.rms_l = value,
            "/mk3/audio/rmsR" => self.rms_r = value,
            _ => {}
        }
    }
}

pub fn db(value: f32) -> f32 {
    if value <= 1.0e-6 {
        -120.0
    } else {
        20.0 * value.log10()
    }
}

fn level_norm(db: f32) -> f32 {
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

pub fn draw_dashboard(
    left: &mut Canvas,
    right: &mut Canvas,
    levels: &Levels,
    peak_hold_l: f32,
    peak_hold_r: f32,
    stale: bool,
) {
    left.clear(BG);
    right.clear(BG);

    left.fill_rect(0, 0, DISPLAY_WIDTH as i32, 48, PANEL);
    left.draw_text("OPENMACHINA", 18, 12, 3, WHITE);
    left.draw_text("MASTER", 18, 66, 2, GRAY);
    left.draw_text(
        if stale { "NO SIGNAL" } else { "LIVE TAP" },
        330,
        70,
        2,
        if stale { ORANGE } else { GREEN },
    );

    let peak_l_db = db(levels.peak_l);
    let peak_r_db = db(levels.peak_r);
    draw_meter(
        left,
        Meter {
            x: 66,
            y: 108,
            width: 120,
            height: 120,
            level_db: peak_l_db,
            peak_db: peak_hold_l,
            label: "L",
        },
    );
    draw_meter(
        left,
        Meter {
            x: 276,
            y: 108,
            width: 120,
            height: 120,
            level_db: peak_r_db,
            peak_db: peak_hold_r,
            label: "R",
        },
    );

    draw_value(left, 36, 238, "PEAK", peak_l_db, peak_r_db);
    draw_value(left, 268, 238, "RMS", db(levels.rms_l), db(levels.rms_r));

    right.fill_rect(0, 0, DISPLAY_WIDTH as i32, 48, PANEL);
    right.draw_text("MASTER LEVELS", 18, 12, 3, WHITE);
    right.draw_text("PEAK", 18, 70, 2, GRAY);
    right.draw_text("RMS", 18, 120, 2, GRAY);
    right.draw_text("STEREO", 18, 170, 2, GRAY);

    right.draw_text(
        &format!("L {:>6.1} dB", peak_l_db),
        150,
        64,
        3,
        peak_color(peak_l_db),
    );
    right.draw_text(
        &format!("R {:>6.1} dB", peak_r_db),
        150,
        98,
        3,
        peak_color(peak_r_db),
    );
    right.draw_text(
        &format!("L {:>6.1} dB", db(levels.rms_l)),
        150,
        132,
        2,
        CYAN,
    );
    right.draw_text(
        &format!("R {:>6.1} dB", db(levels.rms_r)),
        150,
        158,
        2,
        CYAN,
    );

    let width = if levels.rms_l + levels.rms_r > 1.0e-6 {
        (levels.rms_l - levels.rms_r) / (levels.rms_l + levels.rms_r)
    } else {
        0.0
    };
    right.draw_text(
        &format!("{width:+.2}"),
        150,
        190,
        2,
        if width.abs() > 0.5 { ORANGE } else { GREEN },
    );

    right.draw_text(
        if stale {
            "Waiting for /mk3/audio/*"
        } else {
            "Master tap connected"
        },
        18,
        238,
        2,
        if stale { ORANGE } else { GRAY },
    );
}

struct Meter<'a> {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    level_db: f32,
    peak_db: f32,
    label: &'a str,
}

fn draw_meter(canvas: &mut Canvas, meter: Meter<'_>) {
    let Meter {
        x,
        y,
        width,
        height,
        level_db,
        peak_db,
        label,
    } = meter;

    canvas.fill_rect(x - 2, y - 2, width + 4, height + 4, BORDER);
    canvas.fill_rect(x, y, width, height, PANEL);
    canvas.draw_text(label, x, y - 26, 2, WHITE);

    let segments = 24;
    let gap = 2;
    let segment_height = (height - gap * (segments - 1)) / segments;
    let lit = (level_norm(level_db) * segments as f32).round() as i32;
    for segment in 0..segments {
        let segment_y = y + height - (segment + 1) * segment_height - segment * gap;
        let color = match segment * 3 / segments {
            0 => GREEN,
            1 => YELLOW,
            _ => RED,
        };
        let color = if segment < lit { color } else { DIM };
        canvas.fill_rect(x, segment_y, width, segment_height, color);
    }

    let peak_y = y + height - (level_norm(peak_db) * height as f32).round() as i32;
    if peak_y >= y && peak_y < y + height {
        canvas.fill_rect(x, peak_y, width, 2, WHITE);
    }
}

fn draw_value(canvas: &mut Canvas, x: i32, y: i32, label: &str, left: f32, right: f32) {
    canvas.draw_text(label, x, y, 2, GRAY);
    canvas.draw_text(&format!("{left:>5.1}"), x, y + 22, 2, peak_color(left));
    canvas.draw_text(
        &format!("{right:>5.1}"),
        x + 74,
        y + 22,
        2,
        peak_color(right),
    );
}

fn peak_color(db: f32) -> u16 {
    if db >= -0.5 {
        RED
    } else if db >= -6.0 {
        YELLOW
    } else if db >= -24.0 {
        GREEN
    } else {
        GRAY
    }
}
