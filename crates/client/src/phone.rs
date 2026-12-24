//! A phone on a cable. Its camera folder (DCIM) is copied into a folder in
//! Pictures, which is then watched like any other. Only new things are copied
//! the next time. Nothing on the phone is changed.
//!
//! Windows reaches the phone through the shell, as File Explorer does; on
//! Linux the desktop makes it appear as a folder.

use crate::discover::Finding;
use crate::engine::Inner;
use anyhow::Result;
use reliquary_common::api::Level;
use std::path::Path;

fn finding(name: &str, id: String) -> Finding {
    Finding {
        name: format!("Photos on {name}"),
        path: id,
        place: "on the phone plugged in now".into(),
        count: 0,
        what: "what its camera took, to copy to this computer".into(),
        years: String::new(),
        level: Level::Family,
        kind: "phone".into(),
    }
}

/// "From Maria's iPhone"
pub fn folder_name(phone: &str) -> String {
    crate::platform::clean_name(&format!("From {}", phone.replace('/', "-")))
}

#[cfg(target_os = "linux")]
mod os {
    use super::*;
    use std::path::PathBuf;

    fn mounts() -> Vec<(String, PathBuf)> {
        let Ok(rt) = std::env::var("XDG_RUNTIME_DIR") else { return vec![] };
        let mut v = vec![];
        for x in std::fs::read_dir(Path::new(&rt).join("gvfs")).into_iter().flatten().flatten() {
            let n = x.file_name().to_string_lossy().into_owned();
            if !(n.starts_with("mtp:") || n.starts_with("gphoto2:") || n.starts_with("afc:")) {
                continue;
            }
            let label = n.split("host=").nth(1).unwrap_or("the phone").replace(['_', '%'], " ");
            // DCIM lies at the top or inside "Internal storage"
            let mut tops = vec![x.path()];
            tops.extend(std::fs::read_dir(x.path()).into_iter().flatten().flatten().map(|y| y.path()));
            if let Some(d) = tops.into_iter().map(|t| t.join("DCIM")).find(|d| d.is_dir()) {
                v.push((label, d));
            }
        }
        v
    }
    pub fn find() -> Vec<Finding> {
        mounts().into_iter().map(|(n, p)| finding(&n, p.to_string_lossy().into())).collect()
    }
    pub fn copy(e: &Inner, id: &str, to: &Path) -> Result<u64> {
        super::copy_tree(e, Path::new(id), to)
    }
}

/// Copy what is not there yet, judged by name and size.
#[cfg(any(target_os = "linux", test))]
fn copy_tree(e: &Inner, from: &Path, to: &Path) -> Result<u64> {
    let mut n = 0;
    for x in walkdir::WalkDir::new(from).into_iter().flatten() {
        if e.stopping() {
            break;
        }
        if !x.file_type().is_file() {
            continue;
        }
        let Some(rel) = x.path().strip_prefix(from).ok().and_then(|r| r.to_str()).map(|s| s.replace('\\', "/")) else { continue };
        let dest = crate::platform::join_rel(to, &rel);
        let m = x.metadata()?;
        if dest.metadata().is_ok_and(|d| d.len() == m.len()) {
            continue;
        }
        std::fs::create_dir_all(dest.parent().unwrap())?;
        let part = dest.with_file_name(format!("{}.reliquary-part", dest.file_name().unwrap().to_string_lossy()));
        std::fs::copy(x.path(), &part)?;
        if let (Ok(t), Ok(f)) = (m.modified(), std::fs::File::options().write(true).open(&part)) {
            let _ = f.set_modified(t);
        }
        if crate::platform::rename_new(&part, &dest)? {
            n += 1;
            e.progress(|l| l.looked += 1);
        } else {
            std::fs::remove_file(&part)?;
        }
    }
    Ok(n)
}

#[cfg(windows)]
mod os {
    use super::*;
    use anyhow::Context;
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
    use windows::Win32::System::SystemServices::SFGAO_FLAGS;
    use windows::Win32::UI::Shell::*;
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::core::{GUID, HSTRING, Interface};

    /// PKEY_Size
    const SIZE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac), pid: 12 };
    const FILESYSTEM: SFGAO_FLAGS = SFGAO_FLAGS(0x4000_0000);
    const FOLDER: SFGAO_FLAGS = SFGAO_FLAGS(0x2000_0000);

    fn name(i: &IShellItem) -> String {
        unsafe {
            let Ok(p) = i.GetDisplayName(SIGDN_NORMALDISPLAY) else { return String::new() };
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            s
        }
    }
    fn parsing(i: &IShellItem) -> String {
        unsafe {
            let Ok(p) = i.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING) else { return String::new() };
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            s
        }
    }
    fn children(i: &IShellItem) -> Vec<IShellItem> {
        let mut v = vec![];
        unsafe {
            let Ok(en) = i.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return v };
            loop {
                let mut one = [None];
                let mut got = 0;
                if en.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                    return v;
                }
                v.extend(one.into_iter().flatten());
            }
        }
    }
    fn is_folder(i: &IShellItem) -> bool {
        unsafe { i.GetAttributes(FOLDER) }.map(|a| a.0 & FOLDER.0 != 0).unwrap_or(false)
    }
    fn computer() -> windows::core::Result<IShellItem> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            SHGetKnownFolderItem(&FOLDERID_ComputerFolder, KF_FLAG_DEFAULT, None)
        }
    }
    /// The camera folders of everything in "This PC" that is not a disk.
    fn phones() -> Vec<(String, IShellItem)> {
        let Ok(pc) = computer() else { return vec![] };
        let mut v = vec![];
        for d in children(&pc) {
            let disk = unsafe { d.GetAttributes(FILESYSTEM) }.map(|a| a.0 & FILESYSTEM.0 != 0).unwrap_or(true);
            if disk {
                continue;
            }
            for store in children(&d) {
                if let Some(x) = children(&store).into_iter().find(|x| name(x).eq_ignore_ascii_case("DCIM")) {
                    v.push((name(&d), x));
                    break;
                }
                // iPhones show their camera folders straight away in newer versions
                if name(&store).len() >= 6 && name(&store).chars().take(6).all(|c| c.is_ascii_digit()) {
                    v.push((name(&d), d.clone()));
                    break;
                }
            }
        }
        v
    }
    pub fn find() -> Vec<Finding> {
        phones().into_iter().map(|(n, i)| finding(&n, parsing(&i))).collect()
    }
    fn tree(e: &Inner, from: &IShellItem, to: &Path, op: &IFileOperation, n: &mut u64) -> Result<()> {
        for x in children(from) {
            if e.stopping() {
                return Ok(());
            }
            let nm = crate::platform::clean_name(&name(&x));
            if is_folder(&x) {
                tree(e, &x, &to.join(&nm), op, n)?;
                continue;
            }
            let size = x.cast::<IShellItem2>().ok().and_then(|y| unsafe { y.GetUInt64(&SIZE) }.ok());
            let dest = to.join(&nm);
            if dest.metadata().is_ok_and(|m| size.is_none_or(|s| s == m.len())) {
                continue;
            }
            std::fs::create_dir_all(to)?;
            unsafe {
                let dir: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(to.as_os_str()), None)?;
                op.CopyItem(&x, &dir, &HSTRING::from(nm.as_str()), None)?;
            }
            *n += 1;
            e.progress(|l| l.looked += 1);
        }
        Ok(())
    }
    pub fn copy(e: &Inner, id: &str, to: &Path) -> Result<u64> {
        let from = phones().into_iter().find(|p| parsing(&p.1) == id).context("The phone is no longer plugged in, or it is locked.")?.1;
        let mut n = 0;
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            // no questions, no error boxes; never replace, add a number instead
            op.SetOperationFlags(FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_RENAMEONCOLLISION | FOF_NOCONFIRMMKDIR)?;
            tree(e, &from, to, &op, &mut n)?;
            if n > 0 {
                op.PerformOperations()?;
                if op.GetAnyOperationsAborted()?.as_bool() {
                    anyhow::bail!("Some photos could not be copied. Unlock the phone and try again.");
                }
            }
        }
        Ok(n)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod os {
    use super::*;
    pub fn find() -> Vec<Finding> {
        vec![]
    }
    pub fn copy(_: &Inner, _: &str, _: &Path) -> Result<u64> {
        Ok(0)
    }
}

pub fn find(declined: &[String]) -> Vec<Finding> {
    os::find().into_iter().filter(|f| !declined.contains(&f.path)).collect()
}
pub fn copy(e: &Inner, id: &str, to: &Path) -> Result<u64> {
    os::copy(e, id, to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discover::Places;
    use crate::engine::{Engine, Tuning};

    #[test]
    fn copies_only_what_is_new_and_never_replaces() {
        let d = tempfile::tempdir().unwrap();
        let (from, to) = (d.path().join("DCIM"), d.path().join("Pictures/From Phone"));
        std::fs::create_dir_all(from.join("100APPLE")).unwrap();
        std::fs::write(from.join("100APPLE/IMG_1.JPG"), "one").unwrap();
        std::fs::write(from.join("100APPLE/IMG_2.JPG"), "two").unwrap();
        let e = Engine::start(&d.path().join("app"), Places::under(d.path()), Tuning::default()).unwrap();
        assert_eq!(copy_tree(&e.inner, &from, &to).unwrap(), 2);
        assert_eq!(copy_tree(&e.inner, &from, &to).unwrap(), 0);
        std::fs::write(from.join("100APPLE/IMG_3.JPG"), "three").unwrap();
        std::fs::write(from.join("100APPLE/IMG_1.JPG"), "a different picture under an old number").unwrap();
        assert_eq!(copy_tree(&e.inner, &from, &to).unwrap(), 1);
        assert_eq!(std::fs::read(to.join("100APPLE/IMG_1.JPG")).unwrap(), b"one");
    }
}
