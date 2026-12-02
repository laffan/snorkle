//! SECURITY-REVIEW: pictures dragged onto the notebook from elsewhere
//! (owner request 2026-12-02: "dragged images to be accepted by the
//! notebook"; until then only drags that began in a page were taken).
//!
//! A dropped file is untrusted bytes, and image decoders are a classic
//! exploit target, so neither the chrome (which can call the app's
//! commands) nor the app process decodes one. As for favicons ("sandboxed
//! snapshot", 2026-10-30):
//! - The chrome reads the file's bytes (never as an image: no `<img>`, no
//!   canvas) and passes them base64-encoded, at most
//!   [`MAX_PICTURE_BYTES`] once decoded ([`decode_dropped`]).
//! - [`sniff`] recognizes the format from its first bytes (PNG, JPEG, GIF,
//!   WebP, HEIF/AVIF; nothing else, no SVG) and reads the size its header
//!   declares with bounded reads of a few fields (no pixels are decoded);
//!   a picture over [`MAX_PICTURE_PIXELS`] is refused.
//! - [`document`] is a fixed page whose only content is that picture, as a
//!   data: URL of the sniffed type that the app encodes again itself, drawn
//!   at the size [`fit`] chose; a content security policy allows nothing
//!   else. The host loads it in a throwaway web view (no JavaScript, its
//!   own non-persistent data store, only that `about:blank` document),
//!   where WebKit decodes the picture in its sandboxed WebContent process,
//!   and snapshots it as JPEG.
//! - Only that app-made JPEG reaches the notebook, checked as page clips
//!   are (JPEG header, `CLIP_MAX_BYTES`).

use crate::storage::data_url;

/// Largest dropped file accepted (decoded).
pub const MAX_PICTURE_BYTES: usize = 15 * 1024 * 1024;
/// Most pixels a dropped picture may declare (a 48-megapixel photo fits).
pub const MAX_PICTURE_PIXELS: u64 = 50_000_000;
/// Widest and tallest a picture is drawn, in points (as wide as a page
/// clip, `CLIP_MAX_WIDTH` in snorkle-content).
pub const PICTURE_MAX_WIDTH: f64 = 900.0;
pub const PICTURE_MAX_HEIGHT: f64 = 2400.0;

/// What [`sniff`] found: the type the picture is loaded as and its size in
/// pixels, turned as it is shown (EXIF orientation, HEIF rotation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture {
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
}

/// The bytes of a dropped file from the chrome's base64, or why not.
pub fn decode_dropped(b64: &str) -> Result<Vec<u8>, &'static str> {
    if b64.len() > MAX_PICTURE_BYTES.div_ceil(3) * 4 + 4 {
        return Err("This picture is too large for the notebook.");
    }
    let bytes = crate::later::base64_decode(b64.trim()).ok_or("This file isn't a picture.")?;
    if bytes.is_empty() {
        return Err("This file isn't a picture.");
    }
    Ok(bytes)
}

/// The picture's type and declared size, or why it is refused.
pub fn sniff(b: &[u8]) -> Result<Picture, &'static str> {
    if b.len() > MAX_PICTURE_BYTES {
        return Err("This picture is too large for the notebook.");
    }
    let (mime, width, height) = png(b)
        .or_else(|| gif(b))
        .or_else(|| jpeg(b))
        .or_else(|| webp(b))
        .or_else(|| heif(b))
        .ok_or("Only PNG, JPEG, GIF, WebP and HEIC pictures can be added to the notebook.")?;
    if width == 0 || height == 0 {
        return Err("This file isn't a picture.");
    }
    if u64::from(width) * u64::from(height) > MAX_PICTURE_PIXELS {
        return Err("This picture is too large for the notebook.");
    }
    Ok(Picture { mime, width, height })
}

/// The size, in points, a picture is drawn at: at most
/// [`PICTURE_MAX_WIDTH`] wide and [`PICTURE_MAX_HEIGHT`] tall, never
/// enlarged, whole points, at least 1 × 1.
pub fn fit(p: &Picture) -> (f64, f64) {
    let (w, h) = (f64::from(p.width), f64::from(p.height));
    let k = (PICTURE_MAX_WIDTH / w).min(PICTURE_MAX_HEIGHT / h).min(1.0);
    ((w * k).round().max(1.0), (h * k).round().max(1.0))
}

/// The page the sandboxed web view draws: the picture alone (`bytes`,
/// whose type [`sniff`] found), `w` × `h` points, on white.
pub fn document(p: &Picture, bytes: &[u8], w: f64, h: f64) -> String {
    let (w, h) = (w.round() as u32, h.round() as u32);
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\">\
<meta name=\"viewport\" content=\"width={w},initial-scale=1\">\
<style>html,body{{margin:0;padding:0;background:#fff;overflow:hidden}}\
img{{display:block;width:{w}px;height:{h}px;object-fit:contain}}</style></head>\
<body><img alt=\"\" decoding=\"sync\" src=\"{}\"></body></html>",
        data_url(p.mime, bytes)
    )
}

fn be16(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?)))
}
fn le16(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?)))
}
fn be32(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
fn le24(b: &[u8], i: usize) -> Option<u32> {
    let s = b.get(i..i + 3)?;
    Some(u32::from(s[0]) | u32::from(s[1]) << 8 | u32::from(s[2]) << 16)
}

fn png(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    (b.starts_with(b"\x89PNG\r\n\x1a\n") && b.get(12..16)? == b"IHDR").then_some(())?;
    Some(("image/png", be32(b, 16)?, be32(b, 20)?))
}

fn gif(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    (b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a")).then_some(())?;
    Some(("image/gif", le16(b, 6)?, le16(b, 8)?))
}

/// A JPEG's frame size (its first SOF marker), turned by its EXIF
/// orientation (5–8 swap width and height).
fn jpeg(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    b.starts_with(&[0xFF, 0xD8, 0xFF]).then_some(())?;
    let mut i = 2;
    let mut turned = false;
    // At most this many segments are read.
    for _ in 0..512 {
        if *b.get(i)? != 0xFF {
            return None;
        }
        while *b.get(i)? == 0xFF {
            i += 1;
        }
        let marker = *b.get(i)?;
        i += 1;
        if matches!(marker, 0x01 | 0xD0..=0xD7) {
            continue;
        }
        if matches!(marker, 0xD9 | 0xDA) {
            return None;
        }
        let len = be16(b, i)? as usize;
        if len < 2 {
            return None;
        }
        if marker == 0xE1 {
            turned |= exif_turned(b.get(i + 2..i + len)?);
        }
        if matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            let (h, w) = (be16(b, i + 3)?, be16(b, i + 5)?);
            return Some(if turned { ("image/jpeg", h, w) } else { ("image/jpeg", w, h) });
        }
        i += len;
    }
    None
}

/// Whether an APP1 segment's EXIF orientation turns the picture a
/// quarter (values 5–8).
fn exif_turned(seg: &[u8]) -> bool {
    let Some(tiff) = seg.strip_prefix(b"Exif\0\0") else { return false };
    let big = match tiff.get(0..2) {
        Some(b"MM") => true,
        Some(b"II") => false,
        _ => return false,
    };
    let u16_at = |i: usize| tiff.get(i..i + 2).map(|s| if big { u16::from_be_bytes([s[0], s[1]]) } else { u16::from_le_bytes([s[0], s[1]]) });
    let u32_at = |i: usize| {
        tiff.get(i..i + 4).map(|s| {
            let a = [s[0], s[1], s[2], s[3]];
            if big {
                u32::from_be_bytes(a)
            } else {
                u32::from_le_bytes(a)
            }
        })
    };
    let Some(ifd) = u32_at(4).map(|o| o as usize) else { return false };
    let Some(count) = u16_at(ifd) else { return false };
    (0..usize::from(count).min(64)).any(|k| {
        let e = ifd + 2 + k * 12;
        u16_at(e) == Some(0x0112) && matches!(u16_at(e + 8), Some(5..=8))
    })
}

fn webp(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    (b.get(0..4)? == b"RIFF" && b.get(8..12)? == b"WEBP").then_some(())?;
    let (w, h) = match b.get(12..16)? {
        b"VP8 " => {
            (b.get(23..26)? == [0x9D, 0x01, 0x2A]).then_some(())?;
            (le16(b, 26)? & 0x3FFF, le16(b, 28)? & 0x3FFF)
        }
        b"VP8L" => {
            (*b.get(20)? == 0x2F).then_some(())?;
            let n = u32::from_le_bytes(b.get(21..25)?.try_into().ok()?);
            ((n & 0x3FFF) + 1, ((n >> 14) & 0x3FFF) + 1)
        }
        b"VP8X" => (le24(b, 24)? + 1, le24(b, 27)? + 1),
        _ => return None,
    };
    Some(("image/webp", w, h))
}

/// HEIF (HEIC) and AVIF: the largest image size (`ispe`) in the file's
/// `meta` box (at most its first 256 KB; a photo's grid is larger than
/// its tiles and thumbnail), turned by a quarter rotation (`irot`).
fn heif(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    (b.get(4..8)? == b"ftyp").then_some(())?;
    let mime = match b.get(8..12)? {
        b"avif" | b"avis" => "image/avif",
        b"heic" | b"heix" | b"hevc" | b"hevx" | b"heim" | b"heis" | b"mif1" | b"msf1" => "image/heic",
        _ => return None,
    };
    let head = heif_meta(b)?;
    let mut best: Option<(u32, u32)> = None;
    let mut turned = false;
    for i in 0..head.len().saturating_sub(4) {
        match &head[i..i + 4] {
            b"ispe" => {
                if let (Some(w), Some(h)) = (be32(head, i + 8), be32(head, i + 12)) {
                    if best.is_none_or(|(bw, bh)| u64::from(w) * u64::from(h) > u64::from(bw) * u64::from(bh)) {
                        best = Some((w, h));
                    }
                }
            }
            b"irot" => turned |= head.get(i + 4).is_some_and(|a| a & 1 == 1),
            _ => {}
        }
    }
    let (w, h) = best?;
    Some(if turned { (mime, h, w) } else { (mime, w, h) })
}

/// The contents of a HEIF file's top-level `meta` box (at most 256 KB).
fn heif_meta(b: &[u8]) -> Option<&[u8]> {
    let mut i = 0usize;
    for _ in 0..64 {
        let size = u64::from(be32(b, i)?);
        let (len, head) = match size {
            0 => ((b.len() - i) as u64, 8),
            1 => ((u64::from(be32(b, i + 8)?) << 32) | u64::from(be32(b, i + 12)?), 16),
            n => (n, 8),
        };
        if len < head as u64 {
            return None;
        }
        let end = usize::try_from(len).ok().and_then(|l| i.checked_add(l)).unwrap_or(usize::MAX).min(b.len());
        if b.get(i + 4..i + 8)? == b"meta" {
            let start = i + head;
            return b.get(start..end.min(start + 256 * 1024));
        }
        if end >= b.len() {
            return None;
        }
        i = end;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_of(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([8, 6, 0, 0, 0]);
        b
    }

    #[test]
    fn formats_are_recognized_by_their_headers() {
        assert_eq!(sniff(&png_of(1200, 800)), Ok(Picture { mime: "image/png", width: 1200, height: 800 }));
        assert_eq!(sniff(b"GIF89a\x40\x01\xf0\x00rest").unwrap(), Picture { mime: "image/gif", width: 320, height: 240 });
        // JPEG: APP0, then SOF0 (height 480, width 640).
        let mut j = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x4A, 0x46];
        j.extend([0xFF, 0xC0, 0x00, 0x11, 0x08, 0x01, 0xE0, 0x02, 0x80, 0x03]);
        assert_eq!(sniff(&j).unwrap(), Picture { mime: "image/jpeg", width: 640, height: 480 });
        // The same with an EXIF orientation of 6 (turned a quarter).
        let mut exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01".to_vec();
        exif.extend([0x01, 0x12, 0x00, 0x03, 0x00, 0x00, 0x00, 0x01, 0x00, 0x06, 0x00, 0x00]);
        let mut t = vec![0xFF, 0xD8, 0xFF, 0xE1];
        t.extend(((exif.len() + 2) as u16).to_be_bytes());
        t.extend(&exif);
        t.extend([0xFF, 0xC2, 0x00, 0x11, 0x08, 0x01, 0xE0, 0x02, 0x80, 0x03]);
        assert_eq!(sniff(&t).unwrap(), Picture { mime: "image/jpeg", width: 480, height: 640 });
        let mut w = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\x10\0\0\0".to_vec();
        w.extend([0x1F, 0x03, 0x00, 0x57, 0x02, 0x00]);
        assert_eq!(sniff(&w).unwrap(), Picture { mime: "image/webp", width: 800, height: 600 });
        let mut l = b"RIFF\0\0\0\0WEBPVP8L\0\0\0\0\x2f".to_vec();
        l.extend((99u32 | (49u32 << 14)).to_le_bytes());
        assert_eq!(sniff(&l).unwrap(), Picture { mime: "image/webp", width: 100, height: 50 });
        let heic = |boxes: &[u8]| {
            let mut h = b"\0\0\0\x18ftypheic\0\0\0\0mif1heic".to_vec();
            h.extend(((boxes.len() + 8) as u32).to_be_bytes());
            h.extend(b"meta");
            h.extend(boxes);
            // Picture data after the meta box is not read.
            h.extend(b"\0\0\0\x18mdatispe\0\0\0\0\x7f\0\0\0\x7f\0\0\0");
            h
        };
        let mut boxes = Vec::new();
        for (pw, ph) in [(512u32, 512u32), (4032, 3024), (320, 240)] {
            boxes.extend(b"\0\0\0\x14ispe\0\0\0\0");
            boxes.extend(pw.to_be_bytes());
            boxes.extend(ph.to_be_bytes());
        }
        assert_eq!(sniff(&heic(&boxes)).unwrap(), Picture { mime: "image/heic", width: 4032, height: 3024 });
        boxes.extend(b"\0\0\0\x09irot\x01");
        assert_eq!(sniff(&heic(&boxes)).unwrap(), Picture { mime: "image/heic", width: 3024, height: 4032 });
    }

    #[test]
    fn anything_else_is_refused() {
        for bad in [
            &b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>"[..],
            b"\x89PNG\r\n\x1a\n",
            b"GIF89a",
            &[0xFF, 0xD8, 0xFF, 0xDA, 0, 2][..],
            &[0xFF, 0xD8, 0xFF, 0xE0, 0xFF, 0xFF][..],
            b"RIFF\0\0\0\0WEBPVP8 ",
            b"\0\0\0\x18ftypqt  ",
            b"",
        ] {
            assert!(sniff(bad).is_err(), "{bad:?}");
        }
        assert!(sniff(&png_of(0, 10)).is_err());
        assert!(sniff(&png_of(20_000, 20_000)).is_err());
        assert!(sniff(&vec![0; MAX_PICTURE_BYTES + 1]).is_err());
    }

    #[test]
    fn pictures_are_drawn_no_larger_than_a_clip() {
        let p = |w, h| Picture { mime: "image/png", width: w, height: h };
        assert_eq!(fit(&p(1800, 1200)), (900.0, 600.0));
        assert_eq!(fit(&p(300, 200)), (300.0, 200.0));
        assert_eq!(fit(&p(1000, 10_000)), (240.0, 2400.0));
        assert_eq!(fit(&p(10_000, 1)), (900.0, 1.0));
    }

    #[test]
    fn the_document_holds_only_the_picture() {
        let bytes = png_of(2, 1);
        let p = sniff(&bytes).unwrap();
        let html = document(&p, &bytes, 2.0, 1.0);
        assert!(html.contains("default-src 'none'; img-src data:"));
        assert!(html.contains("src=\"data:image/png;base64,iVBORw0KGgo"));
        assert!(!html.contains("<script"));
        assert_eq!(html.matches("<img").count(), 1);
        assert_eq!(decode_dropped("iVBORw0KGgo=").unwrap(), b"\x89PNG\r\n\x1a\n");
        assert!(decode_dropped("not base64!").is_err());
        assert!(decode_dropped(&"A".repeat(MAX_PICTURE_BYTES / 3 * 4 + 100)).is_err());
    }
}
