//! The few things that differ between Windows and Linux.

use std::fs::Metadata;
use std::path::{Path, PathBuf};

/// Move a finished file into place without ever replacing one that is there.
/// Returns false if the name is taken.
pub fn rename_new(from: &Path, to: &Path) -> std::io::Result<bool> {
    #[cfg(unix)]
    {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
            Ok(()) => return Ok(true),
            Err(rustix::io::Errno::EXIST) => return Ok(false),
            // some network and FAT file systems cannot do it in one step
            Err(rustix::io::Errno::INVAL | rustix::io::Errno::NOSYS | rustix::io::Errno::NOTSUP) => {}
            Err(e) => return Err(e.into()),
        }
        if to.symlink_metadata().is_ok() {
            return Ok(false);
        }
        std::fs::rename(from, to)?;
        Ok(true)
    }
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS};
        use windows::Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW};
        match unsafe { MoveFileExW(&wide(from), &wide(to), MOVE_FILE_FLAGS(0)) } {
            Ok(()) => Ok(true),
            Err(e) if e.code() == ERROR_ALREADY_EXISTS.to_hresult() || e.code() == ERROR_FILE_EXISTS.to_hresult() => Ok(false),
            Err(e) => Err(std::io::Error::other(e.message())),
        }
    }
}

#[cfg(windows)]
pub fn wide(p: &Path) -> windows::core::HSTRING {
    use std::os::windows::ffi::OsStrExt;
    let mut v: Vec<u16> = p.as_os_str().encode_wide().collect();
    // Windows gives up at 260 characters unless a path is marked as long
    let marked = v.starts_with(&[92, 92]);
    if v.len() > 240 && !marked && p.is_absolute() {
        v = r"\\?\".encode_utf16().chain(v.into_iter().map(|c| if c == 47 { 92 } else { c })).collect();
    }
    windows::core::HSTRING::from_wide(&v)
}

/// Is this a stand-in whose content is still in the cloud? Reading it would
/// make iCloud or OneDrive download it, so the app does not touch it.
pub fn is_stand_in(m: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const OFFLINE: u32 = 0x1000;
        const RECALL_ON_OPEN: u32 = 0x4_0000;
        const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
        m.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
    }
    #[cfg(not(windows))]
    {
        let _ = m;
        false
    }
}

pub fn is_hidden(m: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x6 != 0 // hidden or system
    }
    #[cfg(not(windows))]
    {
        let _ = m;
        false
    }
}

/// Which disk something is on. Tells an unplugged drive from an emptied folder.
pub fn device(p: &Path) -> i64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(p).map(|m| m.dev() as i64).unwrap_or(0)
    }
    #[cfg(windows)]
    {
        // a drive letter with nothing in it does not exist, so the path itself tells
        if p.exists() { 1 } else { 0 }
    }
}

/// When the file last arrived or changed here, whichever is later.
pub fn arrived(m: &Metadata) -> i64 {
    let secs = |t: std::io::Result<std::time::SystemTime>| {
        t.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0)
    };
    #[cfg(unix)]
    let c = {
        use std::os::unix::fs::MetadataExt;
        m.ctime()
    };
    #[cfg(windows)]
    let c = secs(m.created());
    secs(m.modified()).max(c)
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Power {
    pub low_battery: bool,
    pub metered: bool,
}

/// Running on battery with less than half left, or on a connection that costs money.
pub fn power() -> Power {
    #[cfg(target_os = "linux")]
    {
        let mut on_battery = false;
        let mut charge = 100u32;
        if let Ok(d) = std::fs::read_dir("/sys/class/power_supply") {
            for e in d.flatten() {
                let read = |f: &str| std::fs::read_to_string(e.path().join(f)).unwrap_or_default().trim().to_string();
                if read("type") == "Battery" && read("scope") != "Device" {
                    on_battery |= read("status") == "Discharging";
                    charge = charge.min(read("capacity").parse().unwrap_or(100));
                }
            }
        }
        // NetworkManager: 1 = yes, 3 = guess-yes
        let metered = std::process::Command::new("busctl")
            .args(["--timeout=2", "get-property", "org.freedesktop.NetworkManager", "/org/freedesktop/NetworkManager", "org.freedesktop.NetworkManager", "Metered"])
            .output()
            .map(|o| matches!(String::from_utf8_lossy(&o.stdout).trim(), "u 1" | "u 3"))
            .unwrap_or(false);
        Power { low_battery: on_battery && charge < 50, metered }
    }
    #[cfg(windows)]
    {
        use windows::Networking::Connectivity::{NetworkCostType, NetworkInformation};
        use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut s = SYSTEM_POWER_STATUS::default();
        let ok = unsafe { GetSystemPowerStatus(&mut s) }.is_ok();
        let low = ok && s.ACLineStatus == 0 && s.BatteryLifePercent < 50;
        let metered = NetworkInformation::GetInternetConnectionProfile()
            .and_then(|p| p.GetConnectionCost())
            .and_then(|c| c.NetworkCostType())
            .map(|t| t == NetworkCostType::Fixed || t == NetworkCostType::Variable)
            .unwrap_or(false);
        Power { low_battery: low, metered }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    Power::default()
}

pub fn free_space(p: &Path) -> u64 {
    let mut p = p;
    loop {
        if p.exists() {
            return fs2::available_space(p).unwrap_or(u64::MAX);
        }
        match p.parent() {
            Some(q) => p = q,
            None => return u64::MAX,
        }
    }
}

pub fn computer_name() -> String {
    let n = if cfg!(windows) {
        std::env::var("COMPUTERNAME").unwrap_or_default()
    } else {
        std::fs::read_to_string("/etc/hostname").unwrap_or_default()
    };
    let n = n.trim();
    if n.is_empty() { "Computer".into() } else { n.into() }
}

pub fn os_name() -> &'static str {
    if cfg!(windows) { "Windows" } else { "Linux" }
}

/// Other drives worth looking at: (name to show, where it is).
pub fn other_drives() -> Vec<(String, PathBuf)> {
    let mut v = vec![];
    #[cfg(windows)]
    {
        use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
        let system = std::env::var("SystemDrive").unwrap_or("C:".into()).to_uppercase();
        let mask = unsafe { GetLogicalDrives() };
        for i in 0..26u32 {
            let l = (b'A' + i as u8) as char;
            let root = format!("{l}:\\");
            if mask & (1 << i) == 0 || system.starts_with(l) {
                continue;
            }
            // 2 removable, 3 fixed
            let t = unsafe { GetDriveTypeW(&windows::core::HSTRING::from(root.as_str())) };
            if t == 2 || t == 3 {
                v.push((format!("drive {l}:"), PathBuf::from(root)));
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        let user = std::env::var("USER").unwrap_or_default();
        for base in [format!("/media/{user}"), format!("/run/media/{user}"), "/mnt".into()] {
            for e in std::fs::read_dir(base).into_iter().flatten().flatten() {
                if e.path().is_dir() && device(&e.path()) != device(Path::new("/")) {
                    v.push((format!("the drive \"{}\"", e.file_name().to_string_lossy()), e.path()));
                }
            }
        }
    }
    v
}

/// A file name this system accepts.
pub fn clean_name(n: &str) -> String {
    if !cfg!(windows) {
        return n.to_string();
    }
    let mut s: String = n.chars().map(|c| if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '\\') || c < ' ' { '_' } else { c }).collect();
    while s.ends_with(['.', ' ']) {
        s.pop();
        s.push('_');
    }
    let stem = s.split('.').next().unwrap_or("").to_uppercase();
    if ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit())
    {
        s.insert(0, '_');
    }
    s
}

pub fn join_rel(root: &Path, rel: &str) -> PathBuf {
    let mut p = root.to_path_buf();
    for c in rel.split('/') {
        p.push(clean_name(c));
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_paths() {
        let d = tempfile::tempdir().unwrap();
        let deep = (0..12).fold(d.path().to_path_buf(), |p, i| p.join(format!("a folder with quite a long name {i}")));
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("a"), "a").unwrap();
        assert!(rename_new(&deep.join("a"), &deep.join("b")).unwrap());
        std::fs::write(deep.join("a"), "other").unwrap();
        assert!(!rename_new(&deep.join("a"), &deep.join("b")).unwrap());
        assert_eq!(std::fs::read(deep.join("b")).unwrap(), b"a");
    }

    #[test]
    fn never_replaces() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        std::fs::write(&a, "new").unwrap();
        std::fs::write(&b, "old").unwrap();
        assert!(!rename_new(&a, &b).unwrap());
        assert_eq!(std::fs::read(&b).unwrap(), b"old");
        assert!(rename_new(&a, &d.path().join("c")).unwrap());
    }
}
