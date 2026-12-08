//! Level messages from the M4L audio tap, parsed with the shared OSC crate.

use mk3_osc::OscValue;

#[derive(Debug, Clone, PartialEq)]
pub struct OscMessage {
    pub address: String,
    pub floats: Vec<f32>,
}

pub fn parse(packet: &[u8]) -> Option<OscMessage> {
    let message = mk3_osc::parse(packet)?;
    let floats = message
        .values
        .into_iter()
        .filter_map(|value| match value {
            OscValue::Float(value) => Some(value),
            _ => None,
        })
        .collect();
    Some(OscMessage {
        address: message.address,
        floats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_float() {
        let packet = mk3_osc::encode("/mk3/audio/peakL", &[mk3_osc::OscArg::Float(0.5)]);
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
