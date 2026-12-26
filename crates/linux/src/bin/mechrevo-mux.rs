use mechrevo_linux::mux::{cpu_menu, probe, BOOT, MENU_OFFSET, OFFSET, RECORD, VARIABLE};
use rustix::fs::{ioctl_getflags, ioctl_setflags, IFlags};
use std::{
    fs::{self, File},
    io::{self, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::ExitCode,
};

fn require(ok: bool) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other("MUX verification failed"))
    }
}

// efivarfs requires a single full-size write, including the attributes.
// Never truncate, create or remove a firmware variable.
fn write_once(bytes: &[u8]) -> io::Result<()> {
    let mut file = File::options().write(true).open(VARIABLE)?;
    require(file.write(bytes)? == bytes.len())
}

fn update(
    before: &[u8],
    after: &[u8],
    offset: usize,
    read: impl Fn() -> io::Result<Vec<u8>>,
    write: impl Fn(&[u8]) -> io::Result<()>,
) -> io::Result<()> {
    require(
        matches!(offset, OFFSET | MENU_OFFSET)
            && before.len() == after.len()
            && before.len() > offset
            && before[..offset] == after[..offset]
            && before[offset + 1..] == after[offset + 1..],
    )?;
    require(read()? == before)?;
    let result = write(after);
    let actual = read()?;
    if result.is_ok() && actual == after {
        return Ok(());
    }
    // Do not undo a concurrent change to an unrelated setting.
    if actual != before
        && actual.len() == before.len()
        && actual[..offset] == before[..offset]
        && actual[offset + 1..] == before[offset + 1..]
    {
        write(before)?;
        require(read()? == before)?;
    }
    Err(io::Error::other("MUX readback mismatch"))
}

fn commit(file: &File, before: &[u8], offset: usize, target: u8) -> io::Result<()> {
    let mut after = before.to_vec();
    after[offset] = target;
    let flags = ioctl_getflags(file)?;
    require(flags.contains(IFlags::IMMUTABLE))?;
    ioctl_setflags(file, flags - IFlags::IMMUTABLE)?;
    let result = update(before, &after, offset, || fs::read(VARIABLE), write_once);
    ioctl_setflags(file, flags)?;
    require(ioctl_getflags(file)? == flags)?;
    result
}

fn apply(action: &str) -> io::Result<()> {
    let file = File::open(VARIABLE)?;
    file.try_lock()?;
    let (state, before) = probe().ok_or_else(|| io::Error::other("unsupported"))?;
    require(state.writable)?;
    if matches!(action, "menu-on" | "menu-off") {
        let target = action == "menu-on";
        require(cpu_menu(&before) == Some(!target))?;
        return commit(&file, &before, MENU_OFFSET, u8::from(target));
    }
    let target = match (action, state.active, state.requested) {
        ("dgpu", 4, 4) => 2,
        ("hybrid", 2, 2) => 4,
        ("cancel", active, requested) if active != requested => active,
        _ => return Err(io::Error::other("stale request")),
    };
    let dir = Path::new(RECORD).parent().unwrap();
    fs::create_dir_all(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755))?;
    let boot = fs::read_to_string(BOOT)?;
    let temp = dir.join("request.new");
    fs::write(&temp, format!("{} {target}\n", boot.trim()))?;
    fs::set_permissions(&temp, fs::Permissions::from_mode(0o644))?;
    File::open(&temp)?.sync_all()?;
    commit(&file, &before, OFFSET, target)?;
    fs::rename(temp, RECORD)?;
    File::open(dir)?.sync_all()
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [action] = args.as_slice() else {
        return ExitCode::FAILURE;
    };
    if action == "status" {
        println!("{:?}", probe().map(|(state, _)| state));
        return ExitCode::SUCCESS;
    }
    match apply(action) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_is_independent_of_display_and_voltage() {
        let mut b = vec![0; 184];
        b[0] = 7;
        b[71] = 24;
        b[OFFSET] = 2;
        assert_eq!(cpu_menu(&b), None);
        b[MENU_OFFSET - 1] = 1;
        assert_eq!(cpu_menu(&b), Some(false));
        let mut a = b.clone();
        a[MENU_OFFSET] = 1;
        assert_eq!(cpu_menu(&a), Some(true));
        let device = std::cell::RefCell::new(b.clone());
        update(
            &b,
            &a,
            MENU_OFFSET,
            || Ok(device.borrow().clone()),
            |v| {
                *device.borrow_mut() = v.to_vec();
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(device.borrow()[OFFSET], 2);
        a[OFFSET] = 4;
        assert!(update(&b, &a, MENU_OFFSET, || Ok(b.clone()), |_| panic!()).is_err());
        a[MENU_OFFSET] = 2;
        assert_eq!(cpu_menu(&a), None);
    }
    #[test]
    fn stale_and_false_success() {
        let before = vec![4; 184];
        let mut after = before.clone();
        after[OFFSET] = 2;
        assert!(update(&before, &after, OFFSET, || Ok(after.clone()), |_| panic!()).is_err());
        assert!(update(&before, &after, OFFSET, || Ok(before.clone()), |_| Ok(())).is_err());
        let device = std::cell::RefCell::new(before.clone());
        assert!(update(
            &before,
            &after,
            OFFSET,
            || Ok(device.borrow().clone()),
            |b| {
                *device.borrow_mut() = b.to_vec();
                if b == after {
                    device.borrow_mut()[OFFSET] = 0xff;
                }
                Ok(())
            }
        )
        .is_err());
        assert_eq!(*device.borrow(), before);
    }
}
