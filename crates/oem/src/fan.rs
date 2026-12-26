//! Fan-table validation and capability reporting.
//! Validation is deliberately independent from the EC writer. A valid JSON
//! table is not evidence that this firmware accepts the same layout.
use serde::Deserialize;

const LEVELS: usize = 16;
const TABLE_BYTES: usize = LEVELS * 6;

#[derive(Debug, Deserialize)]
struct Point {
    up: Option<u8>,
    down: Option<u8>,
    duty: u8,
}

#[derive(Debug, Deserialize)]
struct Draft {
    version: u8,
    #[allow(dead_code)]
    source: String,
    cpu: Vec<Point>,
    gpu: Vec<Point>,
}

fn channel(points: &[Point]) -> Result<(), &'static str> {
    if points.len() != LEVELS {
        return Err("fanCurveNeeds16Levels");
    }
    if points
        .iter()
        .any(|p| p.duty > 100 || p.up.is_some_and(|v| v > 254) || p.down.is_some_and(|v| v > 254))
    {
        return Err("fanCurveRange");
    }
    Ok(())
}

fn encode_channel(points: &[Point], output: &mut [u8]) {
    for (index, point) in points.iter().enumerate() {
        output[index] = point.up.unwrap_or(255);
        output[LEVELS + index] = point.down.unwrap_or(255);
        output[LEVELS * 2 + index] = point.duty.saturating_mul(2);
    }
}

pub fn encode(json: &str) -> Result<[u8; TABLE_BYTES], &'static str> {
    let draft: Draft = serde_json::from_str(json).map_err(|_| "fanCurveInvalid")?;
    if draft.version != 1 {
        return Err("fanCurveVersion");
    }
    channel(&draft.cpu)?;
    channel(&draft.gpu)?;
    let mut table = [0xff; TABLE_BYTES];
    encode_channel(&draft.cpu, &mut table[..LEVELS * 3]);
    encode_channel(&draft.gpu, &mut table[LEVELS * 3..]);
    Ok(table)
}

#[cfg(test)]
fn validate(json: &str) -> Result<(), &'static str> {
    match encode(json) {
        Ok(_) => Err("fanWriteUnverified"),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(cpu: usize, gpu: usize) -> String {
        let point = || serde_json::json!({"up": 50, "down": 45, "duty": 50});
        serde_json::json!({
            "version": 1, "source": "test",
            "cpu": (0..cpu).map(|_| point()).collect::<Vec<_>>(),
            "gpu": (0..gpu).map(|_| point()).collect::<Vec<_>>()
        })
        .to_string()
    }

    #[test]
    fn validates_hardware_shape_before_refusing_unverified_write() {
        assert_eq!(validate(&draft(16, 16)), Err("fanWriteUnverified"));
        assert_eq!(validate(&draft(8, 16)), Err("fanCurveNeeds16Levels"));
        assert_eq!(validate(&draft(16, 15)), Err("fanCurveNeeds16Levels"));
        let mut value: serde_json::Value = serde_json::from_str(&draft(16, 16)).unwrap();
        value["cpu"][3]["duty"] = 101.into();
        assert_eq!(validate(&value.to_string()), Err("fanCurveRange"));
    }

    #[test]
    fn encodes_up_down_and_pwm_in_upstream_ec_layout() {
        let value = draft(16, 16);
        let table = encode(&value).unwrap();
        assert_eq!(&table[..16], &[50; 16]);
        assert_eq!(&table[16..32], &[45; 16]);
        assert_eq!(&table[32..48], &[100; 16]);
        assert_eq!(&table[48..64], &[50; 16]);
        assert_eq!(&table[64..80], &[45; 16]);
        assert_eq!(&table[80..96], &[100; 16]);
    }
}
