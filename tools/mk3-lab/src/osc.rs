//! Minimal OSC message parser for the M4L tap.
//!
//! The tap sends messages of the form:
//!   /mk3/audio/peakL <float>
//! encoded as a standard OSC message with a `,f` type tag.

#[derive(Debug, Clone, PartialEq)]
pub struct OscMessage {
    pub address: String,
    pub floats: Vec<f32>,
}

pub fn parse(packet: &[u8]) -> Option<OscMessage> {
    let mut offset = 0usize;
    let address = read_padded_string(packet, &mut offset)?.to_string();
    if !address.starts_with('/') {
        return None;
    }

    let mut floats = Vec::new();
    if offset < packet.len() && packet[offset] == b',' {
        let tags = read_padded_string(packet, &mut offset)?;
        for tag in tags.chars().skip(1) {
            match tag {
                'f' => {
                    if offset + 4 > packet.len() {
                        break;
                    }
                    let value = f32::from_be_bytes([
                        packet[offset],
                        packet[offset + 1],
                        packet[offset + 2],
                        packet[offset + 3],
                    ]);
                    offset += 4;
                    floats.push(value);
                }
                'i' => {
                    if offset + 4 > packet.len() {
                        break;
                    }
                    offset += 4;
                }
                's' => {
                    read_padded_string(packet, &mut offset)?;
                }
                'b' => {
                    if offset + 4 > packet.len() {
                        break;
                    }
                    let length = u32::from_be_bytes([
                        packet[offset],
                        packet[offset + 1],
                        packet[offset + 2],
                        packet[offset + 3],
                    ]) as usize;
                    offset = (offset + 4 + length).min(packet.len());
                    offset = (offset + 3) & !3;
                }
                _ => break,
            }
        }
    } else {
        // Be permissive: some senders omit the type tag for single floats.
        while offset + 4 <= packet.len() {
            let value = f32::from_be_bytes([
                packet[offset],
                packet[offset + 1],
                packet[offset + 2],
                packet[offset + 3],
            ]);
            offset += 4;
            if value.is_finite() {
                floats.push(value);
            }
        }
    }

    Some(OscMessage { address, floats })
}

fn read_padded_string<'a>(buffer: &'a [u8], offset: &mut usize) -> Option<&'a str> {
    if *offset >= buffer.len() {
        return None;
    }
    let start = *offset;
    let length = buffer[start..].iter().position(|byte| *byte == 0)?;
    let end = start + length;
    let value = std::str::from_utf8(&buffer[start..end]).ok()?;
    *offset = (end + 1 + 3) & !3;
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn osc_message(address: &str, value: f32) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(address.as_bytes());
        out.push(0);
        while out.len() % 4 != 0 {
            out.push(0);
        }
        out.extend_from_slice(b",f\0\0");
        out.extend_from_slice(&value.to_be_bytes());
        out
    }

    #[test]
    fn parses_single_float() {
        let packet = osc_message("/mk3/audio/peakL", 0.5);
        let message = parse(&packet).unwrap();
        assert_eq!(message.address, "/mk3/audio/peakL");
        assert_eq!(message.floats, vec![0.5]);
    }

    #[test]
    fn rejects_non_osc() {
        assert!(parse(b"hello").is_none());
        assert!(parse(b"list\0\0\0\0,f\0\0").is_none());
    }
}
