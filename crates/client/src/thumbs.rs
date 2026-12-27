//! Small previews, made only for what is on screen and kept in a cache.

use anyhow::{Result, bail};
use reliquary_common::kinds::Kind;
use std::io::Cursor;
use std::path::{Path, PathBuf};

/// A JPEG no larger than `side`. Uses Windows' own previews where it can, so
/// iPhone photos, videos and documents show as they do in File Explorer.
pub fn make(src: &Path, side: u32) -> Result<Vec<u8>> {
    // the same on every computer: few have a preview for PDFs of their own
    if reliquary_common::kinds::ext(&src.to_string_lossy()) == "pdf" {
        return encode(crate::peek::pdf(src, side).map_err(|_| anyhow::anyhow!("no preview"))?);
    }
    // of a mailbox, a database or a zip file there is no picture to be had
    #[cfg(windows)]
    if !matches!(Kind::of(&src.to_string_lossy()), Kind::Other | Kind::Archive | Kind::Program)
        && let Ok(v) = shell(src, side) {
        return Ok(v);
    }
    if Kind::of(&src.to_string_lossy()) != Kind::Picture {
        bail!("no preview");
    }
    let mut r = image::ImageReader::open(src)?.with_guessed_format()?;
    let mut lim = image::Limits::default();
    lim.max_alloc = Some(1 << 30);
    r.limits(lim);
    let mut img = r.decode()?;
    img = img.thumbnail(side, side);
    let img = match orientation(src) {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    };
    encode(img.to_rgb8())
}

/// Is there a picture to be had of a file of this name, without trying?
pub fn can_show(name: &str) -> bool {
    let k = Kind::of(name);
    k == Kind::Picture || reliquary_common::kinds::ext(name) == "pdf" || (cfg!(windows) && k == Kind::Video)
}

fn encode(i: image::RgbImage) -> Result<Vec<u8>> {
    let mut out = Cursor::new(vec![]);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 82).encode_image(&i)?;
    Ok(out.into_inner())
}

fn orientation(p: &Path) -> u32 {
    std::fs::File::open(p)
        .ok()
        .and_then(|f| exif::Reader::new().read_from_container(&mut std::io::BufReader::new(f)).ok())
        .and_then(|e| e.get_field(exif::Tag::Orientation, exif::In::PRIMARY).and_then(|f| f.value.get_uint(0)))
        .unwrap_or(1)
}

pub fn cached(cache: &Path, key: &str, side: u32, src: impl FnOnce() -> Result<PathBuf>) -> Result<Vec<u8>> {
    let p = cache.join(format!("{key}-{side}.jpg"));
    if let Ok(v) = std::fs::read(&p) {
        if v.is_empty() {
            bail!("no preview");
        }
        return Ok(v);
    }
    std::fs::create_dir_all(cache)?;
    let v = make(&src()?, side);
    // remember failures too, as an empty file
    let _ = std::fs::write(&p, v.as_deref().unwrap_or(&[]));
    v
}

/// Keep the cache from growing without end: drop the oldest beyond 200 MB.
pub fn tidy(cache: &Path) {
    let mut v: Vec<_> = std::fs::read_dir(cache)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.metadata().ok().map(|m| (m.modified().ok(), m.len(), e.path())))
        .collect();
    let mut total: u64 = v.iter().map(|x| x.1).sum();
    v.sort();
    for (_, len, p) in v {
        if total < 200_000_000 {
            break;
        }
        total -= len;
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(windows)]
fn shell(src: &Path, side: u32) -> Result<Vec<u8>> {
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_RESIZETOFIT, SIIGBF_THUMBNAILONLY};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&crate::platform::wide(src), None)?;
        let bmp = f.GetImage(SIZE { cx: side as i32, cy: side as i32 }, SIIGBF_THUMBNAILONLY | SIIGBF_RESIZETOFIT)?;
        let mut b = BITMAP::default();
        GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _));
        let (w, h) = (b.bmWidth, b.bmHeight.abs());
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let got = GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(bmp.into());
        if got == 0 {
            bail!("no preview");
        }
        let rgb: Vec<u8> = px.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
        encode(image::RgbImage::from_raw(w as u32, h as u32, rgb).ok_or_else(|| anyhow::anyhow!("odd size"))?)
    }
}
