//! Minimal OSC encoder/parser for the OpenMachina Remote Script.

#[derive(Debug, Clone, PartialEq)]
pub enum OscArg {
    Int(i32),
    Float(f32),
    Str(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum OscValue {
    Int(i32),
    Float(f32),
    Str(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct OscMessage {
    pub address: String,
    pub values: Vec<OscValue>,
}

impl OscMessage {
    pub fn first_string(&self) -> Option<&str> {
        match self.values.first() {
            Some(OscValue::Str(value)) => Some(value),
            _ => None,
        }
    }
}

pub fn encode(address: &str, args: &[OscArg]) -> Vec<u8> {
    let mut out = Vec::new();
    write_string(&mut out, address);
    let mut tags = String::from(",");
    for arg in args {
        tags.push(match arg {
            OscArg::Int(_) => 'i',
            OscArg::Float(_) => 'f',
            OscArg::Str(_) => 's',
        });
    }
    write_string(&mut out, &tags);
    for arg in args {
        match arg {
            OscArg::Int(value) => out.extend_from_slice(&value.to_be_bytes()),
            OscArg::Float(value) => out.extend_from_slice(&value.to_be_bytes()),
            OscArg::Str(value) => write_string(&mut out, value),
        }
    }
    out
}

pub fn parse(packet: &[u8]) -> Option<OscMessage> {
    let mut offset = 0;
    let address = read_string(packet, &mut offset)?.to_string();
    if !address.starts_with('/') {
        return None;
    }
    let tags = read_string(packet, &mut offset)?;
    if !tags.starts_with(',') {
        return Some(OscMessage {
            address,
            values: Vec::new(),
        });
    }
    let mut values = Vec::new();
    for tag in tags.chars().skip(1) {
        match tag {
            'i' => {
                if offset + 4 > packet.len() {
                    break;
                }
                let value = i32::from_be_bytes([
                    packet[offset],
                    packet[offset + 1],
                    packet[offset + 2],
                    packet[offset + 3],
                ]);
                offset += 4;
                values.push(OscValue::Int(value));
            }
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
                values.push(OscValue::Float(value));
            }
            's' => {
                let value = read_string(packet, &mut offset)?.to_string();
                values.push(OscValue::Str(value));
            }
            _ => break,
        }
    }
    Some(OscMessage { address, values })
}

fn write_string(out: &mut Vec<u8>, value: &str) {
    out.extend_from_slice(value.as_bytes());
    out.push(0);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn read_string<'a>(buffer: &'a [u8], offset: &mut usize) -> Option<&'a str> {
    if *offset >= buffer.len() {
        return None;
    }
    let start = *offset;
    let end = start + buffer[start..].iter().position(|byte| *byte == 0)?;
    *offset = (end + 1 + 3) & !3;
    std::str::from_utf8(&buffer[start..end]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_mixed_arguments() {
        let packet = encode(
            "/live/test",
            &[
                OscArg::Int(7),
                OscArg::Float(0.25),
                OscArg::Str("hello".to_string()),
            ],
        );
        let message = parse(&packet).unwrap();
        assert_eq!(message.address, "/live/test");
        assert_eq!(message.values[0], OscValue::Int(7));
        assert_eq!(message.values[1], OscValue::Float(0.25));
        assert_eq!(message.values[2], OscValue::Str("hello".to_string()));
    }

    #[test]
    fn rejects_non_osc() {
        assert!(parse(b"nope").is_none());
    }
}
