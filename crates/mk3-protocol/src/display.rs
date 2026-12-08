//! Display command-stream encoders for the two 480x272 RGB565 screens.
//!
//! Two layouts exist in the public research:
//!
//! * [`DisplayFormat::Legacy16`] â€” 16-byte header, 4-byte command chunks. This
//!   is the layout used by the working `ni-controllers-lib` display test and is
//!   the first format the hardware lab tries.
//! * [`DisplayFormat::Padded32`] â€” 32-byte header, 8-byte command chunks, as
//!   documented by `openmk3`/the cabl Mk3 notes. Retained as an alternative format.
//!
//! Both are sent as one bulk transfer to interface 5, endpoint `0x04`. The
//! Both formats are supported; Legacy16 is the default used by the hardware lab.

use crate::{DISPLAY_HEIGHT, DISPLAY_WIDTH, ProtoError};

pub const LEGACY_HEADER_LEN: usize = 16;
pub const LEGACY_CMD_LEN: usize = 4;
pub const PADDED_HEADER_LEN: usize = 32;
pub const PADDED_CMD_LEN: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayFormat {
    Legacy16,
    Padded32,
}

impl DisplayFormat {
    pub fn header_len(self) -> usize {
        match self {
            Self::Legacy16 => LEGACY_HEADER_LEN,
            Self::Padded32 => PADDED_HEADER_LEN,
        }
    }

    pub fn command_len(self) -> usize {
        match self {
            Self::Legacy16 => LEGACY_CMD_LEN,
            Self::Padded32 => PADDED_CMD_LEN,
        }
    }
}

impl std::str::FromStr for DisplayFormat {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "legacy" | "legacy16" | "16" => Ok(Self::Legacy16),
            "padded" | "padded32" | "openmk3" | "32" => Ok(Self::Padded32),
            other => Err(format!("unknown display format: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayId {
    Left,
    Right,
}

impl DisplayId {
    pub const fn index(self) -> u8 {
        match self {
            Self::Left => 0,
            Self::Right => 1,
        }
    }
}

impl std::str::FromStr for DisplayId {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "left" | "l" | "0" => Ok(Self::Left),
            "right" | "r" | "1" => Ok(Self::Right),
            other => Err(format!("unknown display: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

impl Rect {
    pub const FULL: Self = Self {
        x: 0,
        y: 0,
        w: DISPLAY_WIDTH as u16,
        h: DISPLAY_HEIGHT as u16,
    };

    pub fn validate(self) -> Result<(), ProtoError> {
        if self.w == 0
            || self.h == 0
            || u32::from(self.x) + u32::from(self.w) > DISPLAY_WIDTH as u32
            || u32::from(self.y) + u32::from(self.h) > DISPLAY_HEIGHT as u32
        {
            return Err(ProtoError::BadRect {
                x: self.x,
                y: self.y,
                w: self.w,
                h: self.h,
            });
        }
        if (u32::from(self.w) * u32::from(self.h)) % 2 != 0 {
            return Err(ProtoError::BadRect {
                x: self.x,
                y: self.y,
                w: self.w,
                h: self.h,
            });
        }
        Ok(())
    }

    pub fn pixel_count(self) -> usize {
        self.w as usize * self.h as usize
    }
}

/// Convert 8-bit RGB to the MK3's RGB565 word.
pub const fn rgb565(red: u8, green: u8, blue: u8) -> u16 {
    (((red as u16) & 0xf8) << 8) | (((green as u16) & 0xfc) << 3) | ((blue as u16) >> 3)
}

/// Encode one display update.
///
/// `pixels` is row-major RGB565 in native order; the encoder byte-swaps it to
/// the big-endian wire order.
pub fn encode_frame(
    format: DisplayFormat,
    display: DisplayId,
    rect: Rect,
    pixels: &[u16],
) -> Result<Vec<u8>, ProtoError> {
    rect.validate()?;
    if pixels.len() != rect.pixel_count() {
        return Err(ProtoError::Config(format!(
            "pixel count {} does not match rectangle {}x{}",
            pixels.len(),
            rect.w,
            rect.h
        )));
    }

    let header_len = format.header_len();
    let cmd_len = format.command_len();
    let data_len = pixels.len() * 2;
    let mut out = vec![0u8; header_len + cmd_len + data_len + cmd_len * 2];

    match format {
        DisplayFormat::Legacy16 => {
            out[0] = 0x84;
            out[2] = display.index();
            out[3] = 0x60;
            out[8..10].copy_from_slice(&rect.x.to_be_bytes());
            out[10..12].copy_from_slice(&rect.y.to_be_bytes());
            out[12..14].copy_from_slice(&rect.w.to_be_bytes());
            out[14..16].copy_from_slice(&rect.h.to_be_bytes());

            let pairs = (pixels.len() / 2) as u32;
            out[16] = 0x00;
            out[17] = ((pairs >> 16) & 0xff) as u8;
            out[18] = ((pairs >> 8) & 0xff) as u8;
            out[19] = (pairs & 0xff) as u8;

            let data_start = header_len + cmd_len;
            for (i, pixel) in pixels.iter().enumerate() {
                out[data_start + i * 2..data_start + i * 2 + 2]
                    .copy_from_slice(&pixel.to_be_bytes());
            }

            let flush = data_start + data_len;
            out[flush..flush + 4].copy_from_slice(&[0x03, 0, 0, 0]);
            out[flush + 4..flush + 8].copy_from_slice(&[0x40, 0, 0, 0]);
        }
        DisplayFormat::Padded32 => {
            out[0] = 0x84;
            out[2] = display.index();
            out[3] = 0x60;
            out[16..18].copy_from_slice(&rect.x.to_be_bytes());
            out[18..20].copy_from_slice(&rect.y.to_be_bytes());
            out[20..22].copy_from_slice(&rect.w.to_be_bytes());
            out[22..24].copy_from_slice(&rect.h.to_be_bytes());

            let pairs = (pixels.len() / 2) as u32;
            out[32] = 0x00;
            out[33] = ((pairs >> 16) & 0xff) as u8;
            out[34] = ((pairs >> 8) & 0xff) as u8;
            out[35] = (pairs & 0xff) as u8;

            let data_start = header_len + cmd_len;
            for (i, pixel) in pixels.iter().enumerate() {
                out[data_start + i * 2..data_start + i * 2 + 2]
                    .copy_from_slice(&pixel.to_be_bytes());
            }

            let flush = data_start + data_len;
            out[flush] = 0x03;
            out[flush + 8] = 0x40;
        }
    }

    Ok(out)
}

/// Build a solid-colour full-frame image.
pub fn solid_frame(
    format: DisplayFormat,
    display: DisplayId,
    color: u16,
) -> Result<Vec<u8>, ProtoError> {
    let pixels = vec![color; DISPLAY_WIDTH * DISPLAY_HEIGHT];
    encode_frame(format, display, Rect::FULL, &pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_header_and_lengths() {
        let pixels = [0x1234u16, 0xabcd, 0x0001, 0xffff];
        let frame = encode_frame(
            DisplayFormat::Legacy16,
            DisplayId::Right,
            Rect {
                x: 10,
                y: 20,
                w: 2,
                h: 2,
            },
            &pixels,
        )
        .unwrap();

        assert_eq!(frame.len(), 16 + 4 + 8 + 8);
        assert_eq!(frame[0], 0x84);
        assert_eq!(frame[2], 1);
        assert_eq!(frame[3], 0x60);
        assert_eq!(&frame[8..10], &[0x00, 0x0a]);
        assert_eq!(&frame[10..12], &[0x00, 0x14]);
        assert_eq!(&frame[12..14], &[0x00, 0x02]);
        assert_eq!(&frame[14..16], &[0x00, 0x02]);
        // Two pixel pairs.
        assert_eq!(&frame[16..20], &[0x00, 0x00, 0x00, 0x02]);
        assert_eq!(&frame[20..24], &[0x12, 0x34, 0xab, 0xcd]);
        assert_eq!(&frame[28..32], &[0x03, 0, 0, 0]);
        assert_eq!(&frame[32..36], &[0x40, 0, 0, 0]);
    }

    #[test]
    fn padded_header_offsets() {
        let pixels = [0x1234u16; 4];
        let frame = encode_frame(
            DisplayFormat::Padded32,
            DisplayId::Left,
            Rect {
                x: 1,
                y: 2,
                w: 2,
                h: 2,
            },
            &pixels,
        )
        .unwrap();
        assert_eq!(frame.len(), 32 + 8 + 8 + 16);
        assert_eq!(frame[0], 0x84);
        assert_eq!(&frame[16..18], &[0x00, 0x01]);
        assert_eq!(&frame[18..20], &[0x00, 0x02]);
        assert_eq!(&frame[32..36], &[0x00, 0x00, 0x00, 0x02]);
        assert_eq!(
            &frame[40..48],
            &[0x12, 0x34, 0x12, 0x34, 0x12, 0x34, 0x12, 0x34]
        );
    }

    #[test]
    fn rejects_odd_pixel_count() {
        let pixels = [0u16; 3];
        assert!(
            encode_frame(
                DisplayFormat::Legacy16,
                DisplayId::Left,
                Rect {
                    x: 0,
                    y: 0,
                    w: 3,
                    h: 1
                },
                &pixels
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_out_of_bounds_rect() {
        let pixels = [0u16; 4];
        assert!(
            encode_frame(
                DisplayFormat::Legacy16,
                DisplayId::Left,
                Rect {
                    x: 479,
                    y: 0,
                    w: 2,
                    h: 2
                },
                &pixels
            )
            .is_err()
        );
    }
}
