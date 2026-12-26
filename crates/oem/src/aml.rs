//! Recognize the static INOU SystemMemory layout without executing AML.
//! ACPI spec §20: PkgLength, DefField, DefOpRegion, DefMethod.
//! Only the explicit ByteAcc layout is understood; never guess a missing offset.

#[derive(Debug, PartialEq)]
pub struct Layout {
    pub custom_mode: bool,
    pub base: u64,
    pub offset: u64,
    pub pwm: Vec<(u8, u64)>,
    pub gpu_temp: Option<u64>,
    pub fan_flags: bool,
    pub fan_versions: bool,
    pub writable: Vec<&'static str>,
}

fn unique<'a>(bytes: &'a [u8], marker: &[u8]) -> Option<&'a [u8]> {
    let mut hits = bytes
        .windows(marker.len())
        .enumerate()
        .filter(|(_, s)| *s == marker);
    let (pos, _) = hits.next()?;
    hits.next()
        .is_none()
        .then_some(&bytes[pos + marker.len()..])
}

fn take<'a>(bytes: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
    let (data, rest) = bytes.split_at_checked(count)?;
    *bytes = rest;
    Some(data)
}

fn integer(bytes: &mut &[u8]) -> Option<u64> {
    let count = match take(bytes, 1)?[0] {
        0x0a => 1,
        0x0b => 2,
        0x0c => 4,
        0x0e => 8,
        _ => return None,
    };
    let mut raw = [0; 8];
    raw[..count].copy_from_slice(take(bytes, count)?);
    Some(u64::from_le_bytes(raw))
}

fn length(bytes: &mut &[u8]) -> Option<usize> {
    let lead = take(bytes, 1)?[0];
    let extra = (lead >> 6) as usize;
    if extra == 0 {
        return Some(lead as usize);
    }
    if lead & 0x30 != 0 {
        return None;
    }
    let mut value = (lead & 15) as usize;
    for (i, byte) in take(bytes, extra)?.iter().enumerate() {
        value |= (*byte as usize) << (4 + i * 8);
    }
    Some(value)
}

fn package(mut bytes: &[u8]) -> Option<&[u8]> {
    let start = bytes.len();
    let count = length(&mut bytes)?;
    bytes.get(..count.checked_sub(start - bytes.len())?)
}

struct ModeFields {
    custom_mode: bool,
    fan_flags: bool,
    fan_versions: bool,
    offset: u64,
    pwm: Vec<(u8, u64)>,
    gpu_temp: Option<u64>,
}
fn mode_offset(mut fields: &[u8], size: u64) -> Option<ModeFields> {
    let mut bit = 0u64;
    let mut turbo = None;
    let mut quiet = None;
    let mut occupied = Vec::new();
    let mut fans = Vec::new();
    let mut gpu_temp = None;
    let mut seen_gpu = false;
    let mut custom_mode = false;
    let mut flags_free = true;
    let mut versions_free = true;
    while !fields.is_empty() {
        let name = match fields[0] {
            0 => take(&mut fields, 1)?,
            b'A'..=b'Z' | b'_' => take(&mut fields, 4)?,
            _ => return None,
        };
        let width = length(&mut fields)? as u64;
        let end = bit.checked_add(width)?;
        if width == 0 || end > size.checked_mul(8)? {
            return None;
        }
        if name != [0] {
            let overlaps = |&(addr, shift): &(u64, u64)| (bit..end).contains(&(addr * 8 + shift));
            flags_free &= !FAN_FLAGS.iter().any(overlaps);
            versions_free &= !FAN_VERSIONS.iter().any(overlaps);
        }
        // Linux uniwill-acpi.c: EC_ADDR_PWM_1/2. Recognize each channel
        // separately by its fan field in the corresponding INOU register map.
        match (name, bit / 8, bit % 8, width) {
            (b"CUME", 0x727, 6, 1) => custom_mode = true,
            (b"VGAT", offset, alignment, bits) => {
                gpu_temp = (!seen_gpu && alignment == 0 && bits == 8).then_some(offset);
                seen_gpu = true;
            }
            (b"FFAN", 0x460, 0, 4) => fans.push((1, 0x75b)),
            (b"SDAN", 0x468, 0, 4) => fans.push((2, 0x75c)),
            _ => (),
        }
        match name {
            b"TBME" if width == 1 && turbo.is_none() => turbo = Some(bit),
            b"UFME" if width == 1 && quiet.is_none() => quiet = Some(bit),
            b"TBME" | b"UFME" => return None,
            [0] => (),
            _ => occupied.push((bit / 8, (end - 1) / 8)),
        }
        bit = end;
    }
    let byte = turbo? / 8;
    if turbo? % 8 != 4
        || quiet? != turbo? + 3
        || occupied
            .iter()
            .any(|&(first, last)| (first..=last).contains(&byte))
    {
        return None;
    }
    fans.retain(|&(_, addr)| {
        byte == 0x751
            && addr < size
            && !occupied
                .iter()
                .any(|&(first, last)| (first..=last).contains(&addr))
    });
    let fan_flags = flags_free && size > 0x7c6 && fans == [(1, 0x75b), (2, 0x75c)];
    Some(ModeFields {
        custom_mode,
        fan_flags,
        fan_versions: fan_flags && versions_free,
        offset: byte,
        pwm: fans,
        gpu_temp,
    })
}

// uniwill-acpi.c: UNIVERSAL_FAN_CTRL, SPLIT_TABLES, ENABLE_UNIVERSAL_FAN_CTRL.
// Adjacent bits in these bytes can belong to unrelated ACPI controls.
pub const FAN_FLAGS: [(u64, u64); 3] = [(0x78e, 6), (0x7c5, 7), (0x7c6, 2)];
// uniwill-acpi.c: FAN_V2_NEW, FAN_V3, FAN3P5. Independent hints, not an enum.
pub const FAN_VERSIONS: [(u64, u64); 3] = [(0x782, 0), (0x782, 3), (0x78e, 1)];

// Require the byte accessors to use the same physical base as the field.
fn accessor(device: &[u8], base: u64, write: bool) -> bool {
    device
        .iter()
        .enumerate()
        .filter(|(_, op)| **op == 0x14)
        .any(|(i, _)| {
            let Some(body) = package(&device[i + 1..]) else {
                return false;
            };
            let (prefix, tail): (&[u8], &[u8]) = if write {
                (b"ECRW\x02\x72", b"\x68\x60MMRW\x60\x01\x00\x69")
            } else {
                (
                    b"ECRR\x01\x72",
                    b"\x68\x60\x70MMRW\x60\x00\x00\x00\x61\xa4\x61",
                )
            };
            let Some(mut arg) = body.strip_prefix(prefix) else {
                return false;
            };
            integer(&mut arg) == Some(base) && arg == tail
        })
}

// PMSC is the firmware's mode dispatcher. Only expose combinations for
// which it compares both TBME and UFME; a byte writer alone proves nothing.
fn mode_choices(aml: &[u8]) -> Vec<&'static str> {
    let mut methods = aml
        .iter()
        .enumerate()
        .filter(|(_, op)| **op == 0x14)
        .filter_map(|(i, _)| package(&aml[i + 1..]))
        .filter_map(|body| body.strip_prefix(b"PMSC\x00"));
    let Some(body) = methods.next() else {
        return vec![];
    };
    if methods.next().is_some() {
        return vec![];
    }
    [
        ("balanced", 0, 0),
        ("performance", 1, 0),
        ("power-saver", 0, 1),
    ]
    .into_iter()
    .filter_map(|(name, turbo, quiet)| {
        // LAnd (LEqual (TBME, ...), LEqual (UFME, ...))
        let mut pair = *b"\x90\x93TBME\x00\x93UFME\x00";
        pair[6] = turbo;
        pair[12] = quiet;
        body.windows(pair.len()).any(|s| s == pair).then_some(name)
    })
    .collect()
}

pub fn layout(table: &[u8]) -> Option<Layout> {
    if !table.starts_with(b"DSDT")
        || u32::from_le_bytes(table.get(4..8)?.try_into().ok()?) as usize != table.len()
        || table.iter().fold(0u8, |a, b| a.wrapping_add(*b)) != 0
    {
        return None;
    }
    let aml = table.get(36..)?;
    let mut devices = aml
        .windows(2)
        .enumerate()
        .filter(|(_, op)| *op == b"\x5b\x82")
        .filter_map(|(i, _)| package(&aml[i + 2..]))
        .filter(|body| {
            body.get(4..)
                .is_some_and(|s| s.starts_with(b"\x08_HID\x0dINOU0000\x00"))
        });
    let device = devices.next()?;
    if devices.next().is_some() {
        return None;
    }
    let mut region = unique(aml, b"\x08ECMA")?;
    let base = integer(&mut region)?;
    region = region.strip_prefix(b"\x08ECMS")?;
    let size = integer(&mut region)?;
    let field = package(region.strip_prefix(b"\x5b\x80ECMG\x00ECMAECMS\x5b\x81")?)?;
    let ModeFields {
        custom_mode,
        fan_flags,
        fan_versions,
        offset,
        pwm,
        gpu_temp,
    } = mode_offset(field.strip_prefix(b"ECMG\x11")?, size)?;
    if base == 0 || !accessor(device, base, false) {
        return None;
    }
    let writable = if accessor(device, base, true) {
        mode_choices(aml)
    } else {
        vec![]
    };
    Some(Layout {
        custom_mode,
        fan_flags,
        fan_versions,
        base,
        offset,
        pwm,
        gpu_temp,
        writable,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(op: &[u8], body: &[u8]) -> Vec<u8> {
        let n = body.len() + 2;
        [op, &[0x40 | (n & 15) as u8, (n >> 4) as u8], body].concat()
    }

    fn table(base: u32, offset: u16, writer: bool) -> Vec<u8> {
        let mut bytes = vec![0; 36];
        bytes[..4].copy_from_slice(b"DSDT");
        let mut device = b"CTRL\x08_HID\x0dINOU0000\x00".to_vec();
        let mut reader = b"ECRR\x01\x72\x0c".to_vec();
        reader.extend(base.to_le_bytes());
        reader.extend(b"\x68\x60\x70MMRW\x60\x00\x00\x00\x61\xa4\x61");
        device.extend(block(&[0x14], &reader));
        if writer {
            let mut write = b"ECRW\x02\x72\x0c".to_vec();
            write.extend(base.to_le_bytes());
            write.extend(b"\x68\x60MMRW\x60\x01\x00\x69");
            device.extend(block(&[0x14], &write));
        }
        bytes.extend(block(b"\x5b\x82", &device));
        bytes.extend(b"\x08ECMA\x0c");
        bytes.extend(base.to_le_bytes());
        bytes.extend(b"\x08ECMS\x0b\x00\x10\x5b\x80ECMG\x00ECMAECMS");
        let mut fields = b"ECMG\x11\x00".to_vec();
        let skip = offset * 8 + 4;
        fields.extend([0x40 | (skip & 15) as u8, (skip >> 4) as u8]);
        fields.extend(b"TBME\x01\x00\x02UFME\x01");
        bytes.extend(block(b"\x5b\x81", &fields));
        bytes.extend(block(&[0x14], b"PMSC\x00\x90\x93TBME\x01\x93UFME\x00"));
        let size = bytes.len() as u32;
        bytes[4..8].copy_from_slice(&size.to_le_bytes());
        bytes[9] = bytes.iter().fold(0u8, |n, b| n.wrapping_sub(*b));
        bytes
    }

    #[test]
    fn relocates_without_dmi_and_exposes_only_declared_modes() {
        for (base, offset) in [(0x12000, 0x52), (0x234000, 0x166)] {
            let map = layout(&table(base, offset, true)).unwrap();
            assert_eq!((map.base, map.offset), (u64::from(base), u64::from(offset)));
            assert_eq!(map.writable, ["performance"]);
            assert!(layout(&table(base, offset, false))
                .unwrap()
                .writable
                .is_empty());
        }
    }

    #[test]
    fn fan_flags_require_matching_channels_and_unclaimed_bits() {
        let mut fields = Vec::new();
        let mut cursor = 0;
        let mut add = |bit: usize, name: &[u8], width: u8| {
            let skip = bit - cursor;
            fields.push(0);
            if skip < 64 {
                fields.push(skip as u8);
            } else {
                fields.extend([
                    0x80 | (skip & 15) as u8,
                    (skip >> 4) as u8,
                    (skip >> 12) as u8,
                ]);
            }
            fields.extend(name);
            fields.push(width);
            cursor = bit + width as usize;
        };
        add(0x460 * 8, b"FFAN", 4);
        add(0x468 * 8, b"SDAN", 4);
        add(0x751 * 8 + 4, b"TBME", 1);
        add(0x751 * 8 + 7, b"UFME", 1);
        add(0x782 * 8, b"TEST", 1);
        add(0x7c5 * 8 + 5, b"WHMS", 1);
        add(0x7c6 * 8, b"WMS0", 2);
        assert!(mode_offset(&fields, 0x1000).unwrap().fan_flags);
        assert!(!mode_offset(&fields, 0x1000).unwrap().fan_versions);
        let mut missing = fields.clone();
        let i = missing.windows(4).position(|n| n == b"SDAN").unwrap();
        missing[i] = b'X';
        assert!(!mode_offset(&missing, 0x1000).unwrap().fan_flags);
        *fields.last_mut().unwrap() = 3;
        assert!(!mode_offset(&fields, 0x1000).unwrap().fan_flags);
    }

    #[test]
    fn gpu_sensor_requires_unique_aligned_byte() {
        let fields = |bytes: &[u8]| mode_offset(bytes, 16).unwrap().gpu_temp;
        assert_eq!(
            fields(b"\x00\x18VGAT\x08\x00\x04TBME\x01\x00\x02UFME\x01"),
            Some(3)
        );
        assert_eq!(
            fields(b"VGAT\x08VGAT\x08\x00\x04TBME\x01\x00\x02UFME\x01"),
            None
        );
        assert_eq!(
            fields(b"\x00\x01VGAT\x08\x00\x0bTBME\x01\x00\x02UFME\x01"),
            None
        );
    }

    #[test]
    fn rejects_damaged_or_conflicting_fields() {
        let bytes = table(0x9000, 0x37, true);
        for n in 0..bytes.len() {
            assert!(layout(&bytes[..n]).is_none());
        }
        assert!(mode_offset(b"TEST\x04TBME\x01\x00\x02UFME\x01", 8).is_none());
        assert!(mode_offset(b"\x00\x04TBME\x01\x00\x03UFME\x01", 8).is_none());
        assert!(mode_offset(b"\x00\x04TBME\x01\x00\x02UFME\x01", 0).is_none());
        assert!(mode_offset(b"\x00\x80", 8).is_none());
    }
}
