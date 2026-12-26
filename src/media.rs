//! Pictures and videos people put into a chat. All of them become small jpegs, which every agent
//! can look at. Of a video that is a handful of moments, and the file itself is shared like any other.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageReader, Limits, codecs::jpeg::JpegEncoder, imageops::FilterType};

/// How many pictures fit into one message, and how many of them one video gets.
pub const most: usize = 8;
const moments: u64 = 6;

/// Something waiting to be sent with the next message.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    pub name: String,
    pub pics: Vec<PathBuf>,
    /// the video they are from, and its length in seconds
    pub video: Option<(PathBuf, u64)>,
}

fn kind(f: &Path) -> String {
    f.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase())
}

pub fn video(f: &Path) -> bool {
    matches!(kind(f).as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi" | "wmv" | "m4v")
}

pub fn picture(f: &Path) -> bool {
    matches!(kind(f).as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp")
}

fn decode(b: &[u8]) -> Result<DynamicImage, String> {
    let mut r = ImageReader::new(Cursor::new(b)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut l = Limits::default();
    (l.max_image_width, l.max_image_height, l.max_alloc) = (Some(16_000), Some(16_000), Some(400_000_000));
    r.limits(l);
    r.decode().map_err(|_| "This picture can't be read".into())
}

/// Shrinks it to what agents see anyway and keeps it with the sessions.
fn save(i: DynamicImage) -> Result<PathBuf, String> {
    let i = if i.width().max(i.height()) > 1568 { i.resize(1568, 1568, FilterType::Triangle) } else { i };
    // a jpeg can't be see-through, so it goes on white
    let mut out = image::RgbImage::new(i.width(), i.height());
    for (to, from) in out.pixels_mut().zip(i.to_rgba8().pixels()) {
        let a = from[3] as u32;
        to.0 = [0, 1, 2].map(|n| ((from[n] as u32 * a + 255 * (255 - a)) / 255) as u8);
    }
    let mut b = vec![];
    JpegEncoder::new_with_quality(&mut b, 82).encode_image(&out).map_err(|e| e.to_string())?;
    let dir = crate::store::root().join("media");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let f = dir.join(format!("{}.jpg", &blake3::hash(&b).to_hex()[..32]));
    std::fs::write(&f, b).map_err(|e| e.to_string())?;
    Ok(f)
}

pub fn paste(w: usize, h: usize, rgba: Vec<u8>) -> Result<Clip, String> {
    let i = image::RgbaImage::from_raw(w as u32, h as u32, rgba).ok_or("This picture can't be read")?;
    Ok(Clip { name: "Pasted picture".into(), pics: vec![save(i.into())?], video: None })
}

pub fn open(f: &Path) -> Result<Clip, String> {
    let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if video(f) {
        let (secs, all) = frames(f)?;
        let pics = all.iter().map(|b| save(decode(b)?)).collect::<Result<Vec<_>, _>>()?;
        return Ok(Clip { name, pics, video: Some((f.into(), secs)) });
    }
    let b = std::fs::read(f).map_err(|e| e.to_string())?;
    Ok(Clip { name, pics: vec![save(decode(&b)?)?], video: None })
}

/// A picture the way it crosses the wire.
pub fn pack(f: &Path) -> Option<String> {
    std::fs::read(f).ok().map(|b| data_encoding::BASE64.encode(&b))
}

/// One that came over the wire. It is drawn anew, so nothing but the picture itself is kept.
pub fn unpack(s: &str) -> Option<PathBuf> {
    let b = data_encoding::BASE64.decode(s.as_bytes()).ok()?;
    save(decode(&b).ok()?).ok()
}

/// The pixels, to show it.
pub fn pixels(b: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let i = decode(b).ok()?.into_rgba8();
    Some((i.width() as usize, i.height() as usize, i.into_raw()))
}

/// Evenly spread, and never the very end, which is often black.
fn spread(ms: u64) -> Vec<u64> {
    let n = (ms / 1000).clamp(2, moments);
    (0..n).map(|i| ms * (2 * i + 1) / (2 * n)).collect()
}

/// The length in seconds, and moments of it as pictures.
#[cfg(windows)]
fn frames(f: &Path) -> Result<(u64, Vec<Vec<u8>>), String> {
    film(f).map_err(|_| "Windows can't open this video. It may need a codec from the Microsoft Store".into())
}

#[cfg(windows)]
fn film(f: &Path) -> windows::core::Result<(u64, Vec<Vec<u8>>)> {
    use windows::Foundation::TimeSpan;
    use windows::Media::Editing::{MediaClip, MediaComposition, VideoFramePrecision};
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};
    use windows::core::HSTRING;
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(f.as_os_str()))?.join()?;
    let clip = MediaClip::CreateFromFileAsync(&file)?.join()?;
    let size = clip.GetVideoEncodingProperties()?;
    let (w, h) = (size.Width()?.max(1) as f64, size.Height()?.max(1) as f64);
    let k = (1280.0 / w.max(h)).min(1.0);
    let ms = clip.OriginalDuration()?.Duration as u64 / 10_000;
    let all = MediaComposition::new()?;
    all.Clips()?.Append(&clip)?;
    let mut out = vec![];
    for at in spread(ms) {
        let at = TimeSpan { Duration: at as i64 * 10_000 };
        let pic = all.GetThumbnailAsync(at, (w * k) as i32, (h * k) as i32, VideoFramePrecision::NearestFrame)?.join()?;
        let n = pic.Size()? as u32;
        let raw = pic.ReadAsync(&Buffer::Create(n)?, n, InputStreamOptions::None)?.join()?;
        let mut b = vec![0; raw.Length()? as usize];
        DataReader::FromBuffer(&raw)?.ReadBytes(&mut b)?;
        out.push(b);
    }
    Ok((ms / 1000, out))
}

#[cfg(not(windows))]
fn frames(f: &Path) -> Result<(u64, Vec<Vec<u8>>), String> {
    use std::process::Command;
    let none = |_| "Videos need ffmpeg, which is not installed on this PC".to_owned();
    let long = ["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"];
    let o = Command::new("ffprobe").args(long).arg(f).output().map_err(none)?;
    let secs: f64 = String::from_utf8_lossy(&o.stdout).trim().parse().map_err(|_| "This video can't be read")?;
    let mut out = vec![];
    for ms in spread((secs * 1000.0) as u64) {
        let mut c = Command::new("ffmpeg");
        c.args(["-v", "error", "-ss", &format!("{:.3}", ms as f64 / 1000.0), "-i"]).arg(f);
        let o = c.args(["-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "-"]).output().map_err(none)?;
        out.push(o.stdout);
    }
    Ok((secs as u64, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_survives_the_trip() {
        let c = paste(2000, 1000, [10u8, 200, 30, 255].repeat(2_000_000)).unwrap();
        let f = unpack(&pack(&c.pics[0]).unwrap()).unwrap();
        let (w, h, px) = pixels(&std::fs::read(f).unwrap()).unwrap();
        assert_eq!((w, h), (1568, 784));
        assert!(px[1] > 180 && px[0] < 40);
        assert_eq!(unpack("bm90IGEgcGljdHVyZQ=="), None);
    }

    #[test]
    fn moments_of_a_video() {
        assert_eq!(spread(60_000), [5000, 15_000, 25_000, 35_000, 45_000, 55_000]);
        assert_eq!(spread(900).len(), 2);
    }
}
