//! Intel OemDisplayModeDxe (FFS c8d831a0): OemMagicVariable+98 is
//! the request; EC 072a[1:0] is the POST result, with a different encoding.
use crate::{entries, graphics::drives_panel, name, text};
use rustix::fs::{ioctl_getflags, IFlags};
use serde::Serialize;
use std::{fs, path::Path};

pub const HELPER: &str = "/usr/lib/mechrevo/mux";
pub const VARIABLE: &str =
    "/sys/firmware/efi/efivars/OemMagicVariable-9f33f85c-13ca-4fd1-9c4a-96217722c593";
pub const OFFSET: usize = 4 + 98; // efivarfs attributes + payload
                                  // OemOcDxe 0xaa2: OemMagicVariable+111 -> Setup+0xcbd, IFR question
                                  // 0x1243. Only controls CPU menu visibility, never its tuning values.
pub const MENU_OFFSET: usize = 4 + 111;

pub fn cpu_menu(bytes: &[u8]) -> Option<bool> {
    if bytes.len() != 184
        || bytes[..4] != [7, 0, 0, 0]
        || bytes[4 + 67] != 24
        || bytes[MENU_OFFSET - 1] != 1
    {
        return None;
    }
    match bytes[MENU_OFFSET] {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}
pub const RECORD: &str = "/var/lib/mechrevo-mux/request";
pub const BOOT: &str = "/proc/sys/kernel/random/boot_id";

#[derive(Serialize, Debug, PartialEq)]
pub struct State {
    pub active: u8,
    pub requested: u8,
    pub failed: bool,
    pub writable: bool,
}

fn decode(bytes: &[u8], ec: &[u8], sku: &[u8], board: &[u8], panel: u8) -> Option<(u8, u8)> {
    let &[route, project, module] = ec else {
        return None;
    };
    if bytes.len() != 184
        || bytes[..4] != [7, 0, 0, 0]
        || bytes[4..8] != *board
        || bytes[4 + 67] != 24
        || bytes[4 + 6] != project
        || matches!(project, 0 | 255)
        || !(1..31).contains(&module)
        || sku != [7, 0, 0, 0, module]
    {
        return None;
    }
    let active = match route {
        0 => 4,
        1 => 2,
        _ => return None,
    };
    let requested = bytes[OFFSET];
    (active == panel && matches!(requested, 2 | 4)).then_some((active, requested))
}

fn pci_hex(p: &Path, field: &str) -> Option<u16> {
    u16::from_str_radix(text(p.join(field))?.strip_prefix("0x")?, 16).ok()
}

pub fn probe() -> Option<(State, Vec<u8>)> {
    let devices: Vec<_> = entries(Path::new("/sys/bus/platform/drivers/mechrevo-inou"))
        .into_iter()
        .filter(|p| name(p).starts_with("INOU0000:"))
        .collect();
    let [dev] = devices.as_slice() else {
        return None;
    };
    let ec = text(dev.join("mux_status"))?
        .split_whitespace()
        .map(str::parse::<u8>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let mut board = None;
    let mut panel = None;
    let mut nvidia = false;
    for p in entries(Path::new("/sys/bus/pci/devices")) {
        let Some(class) = text(p.join("class")) else {
            continue;
        };
        if class == "0x060000" && pci_hex(&p, "vendor") == Some(0x8086) {
            let vendor = pci_hex(&p, "subsystem_vendor")?.to_le_bytes();
            let device = pci_hex(&p, "subsystem_device")?.to_le_bytes();
            board = Some([vendor[0], vendor[1], device[0], device[1]]);
        }
        if !class.starts_with("0x03") {
            continue;
        }
        let vendor = pci_hex(&p, "vendor")?;
        // A PCI display function alone does not establish a second panel
        // route. Require the DRM driver to expose its internal connector.
        nvidia |= vendor == 0x10de
            && entries(&p.join("drm")).iter().any(|card| {
                name(card).starts_with("card")
                    && entries(card)
                        .iter()
                        .any(|c| name(c).contains("-eDP-") && c.join("enabled").is_file())
            });
        if drives_panel(&p) {
            if panel.is_some() {
                return None;
            }
            panel = Some(match vendor {
                0x8086 => 4,
                0x10de => 2,
                _ => return None,
            });
        }
    }
    if !nvidia {
        return None;
    }
    let sku = fs::read(VARIABLE.replace("OemMagicVariable", "OemMagicGpuSku")).ok()?;
    let bytes = fs::read(VARIABLE).ok()?;
    let (active, requested) = decode(&bytes, &ec, &sku, &board?, panel?)?;
    let boot = text(BOOT)?;
    let failed = text(RECORD)
        .and_then(|s| {
            let (old, target) = s.split_once(' ')?;
            Some(old != boot && target.parse::<u8>().ok()? != active)
        })
        .unwrap_or(false);
    let writable = Path::new(HELPER).is_file()
        && crate::find_program("pkexec").is_some()
        && fs::File::open(VARIABLE)
            .is_ok_and(|f| ioctl_getflags(f).is_ok_and(|flags| flags.contains(IFlags::IMMUTABLE)))
        && fs::read_to_string("/proc/mounts").is_ok_and(|s| {
            s.lines()
                .any(|l| l.contains(" /sys/firmware/efi/efivars efivarfs rw,"))
        });
    Some((
        State {
            active,
            requested,
            failed,
            writable,
        },
        bytes,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn post_is_not_the_requested_mode() {
        let mut b = [0u8; 184];
        b[0] = 7;
        b[10] = 8;
        b[71] = 24;
        b[OFFSET] = 2;
        let read =
            |b: &[u8], route, panel| decode(b, &[route, 8, 7], &[7, 0, 0, 0, 7], &[0; 4], panel);
        assert_eq!(read(&b, 0, 4), Some((4, 2)));
        assert_eq!(read(&b, 1, 2), Some((2, 2)));
        assert_eq!(read(&b, 1, 4), None);
        assert_eq!(read(&b[..183], 0, 4), None);
        b[OFFSET] = 1;
        assert_eq!(read(&b, 0, 4), None);
        b[OFFSET] = 4;
        b[71] = 25;
        assert_eq!(read(&b, 0, 4), None);
    }
}
