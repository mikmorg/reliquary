//! Small copies of pictures: for Claude, and for the page on which the
//! organiser looks a batch over.

use anyhow::{Context, Result};
use image::{DynamicImage, ImageDecoder};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Longer than any sound picture takes. A damaged one could keep the program
/// that unpacks it busy for ever, and everything behind it waiting.
const PATIENCE: Duration = Duration::from_secs(60);

/// The most memory one picture may take.
pub const MOST: u64 = 1 << 30;
pub fn too_big(e: &anyhow::Error) -> bool {
    matches!(e.downcast_ref(), Some(image::ImageError::Limits(_)))
}

/// The picture as a JPEG no wider or higher than `side`, the right way up, and
/// without what the camera wrote into it, such as the place.
/// Unpacking it may take `most` bytes of memory.
pub fn small(blob: &Path, side: u32, quality: u8, most: u64) -> Result<Vec<u8>> {
    // by what is in it: phones and programs give these files either name
    let mut head = [0; 12];
    let heic = File::open(blob)?.read_exact(&mut head).is_ok() && &head[4..8] == b"ftyp";
    let dir = heic.then(|| unpack_heic(blob)).transpose()?;
    let from = dir.as_ref().map_or(blob.to_path_buf(), |d| d.0.join("out.jpg"));
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(most);
    let mut r = image::ImageReader::open(&from)?.with_guessed_format()?;
    r.limits(limits.clone());
    let mut d = r.into_decoder()?;
    limits.reserve(d.total_bytes())?;
    d.set_limits(limits)?;
    // the program that unpacks HEIC has turned it already
    let turn = if heic { image::metadata::Orientation::NoTransforms } else { d.orientation().unwrap_or(image::metadata::Orientation::NoTransforms) };
    let p = DynamicImage::from_decoder(d)?;
    let mut p = if p.width().max(p.height()) > side { p.thumbnail(side, side) } else { p };
    p.apply_orientation(turn);
    let mut out = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(&p.to_rgb8())?;
    Ok(out)
}

struct Gone(PathBuf);
impl Drop for Gone {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
/// Most iPhones write HEIC, which needs a program of its own (the package
/// libheif-examples; it is in the Docker image).
fn unpack_heic(blob: &Path) -> Result<Gone> {
    let dir = Gone(std::env::temp_dir().join(format!("reliquary-{:016x}", rand::random::<u64>())));
    std::fs::create_dir(&dir.0)?;
    for program in ["heif-dec", "heif-convert"] {
        if done_within(Command::new(program).arg("-q").arg("80").arg(blob).arg(dir.0.join("out.jpg")), PATIENCE) && dir.0.join("out.jpg").exists() {
            return Ok(dir);
        }
    }
    Err(anyhow::anyhow!("not unpacked")).context("heic")
}

/// Whether the program did its work in time. If not, it is stopped.
fn done_within(c: &mut Command, limit: Duration) -> bool {
    let Ok(mut p) = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return false };
    let begun = Instant::now();
    loop {
        match p.try_wait() {
            Ok(Some(s)) => return s.success(),
            Ok(None) if begun.elapsed() < limit => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = p.kill();
                let _ = p.wait();
                return false;
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn a_program_that_never_ends_is_stopped() {
        let t = Instant::now();
        assert!(!done_within(Command::new("sleep").arg("30"), Duration::from_millis(100)));
        assert!(t.elapsed() < Duration::from_secs(5));
        assert!(done_within(&mut Command::new("true"), PATIENCE) && !done_within(&mut Command::new("false"), PATIENCE));
        assert!(!done_within(&mut Command::new("no such program"), PATIENCE));
    }
}
