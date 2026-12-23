//! In-memory RGBA8 images, and decoders for a few file formats.
//!
//! Built in (no dependencies): BMP (uncompressed 1/4/8/24/32-bit) and
//! binary Netpbm (PPM `P6`, PGM `P5`, PAM `P7`). PNG needs the `png`
//! cargo feature.

use crate::base::color::Color;

/// A width x height grid of RGBA8 pixels (straight, not premultiplied
/// alpha), rows top to bottom.
#[derive(Clone, Debug)]
pub struct Bitmap {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
    /// `content_hash`, computed on first use (pixels never change).
    hash: std::cell::OnceCell<u64>,
}

impl PartialEq for Bitmap {
    fn eq(&self, other: &Self) -> bool {
        self.width == other.width && self.height == other.height && self.pixels == other.pixels
    }
}

impl Eq for Bitmap {}

impl Bitmap {
    /// Wrap raw RGBA8 pixels. Panics unless `pixels.len() == width * height * 4`.
    pub fn from_rgba(width: usize, height: usize, pixels: Vec<u8>) -> Self {
        assert_eq!(
            pixels.len(),
            width * height * 4,
            "RGBA8 pixel data must be width * height * 4 bytes"
        );
        Bitmap {
            width,
            height,
            pixels,
            hash: std::cell::OnceCell::new(),
        }
    }

    /// Fill a new bitmap by calling `f(x, y)` for each pixel.
    pub fn from_fn(width: usize, height: usize, mut f: impl FnMut(usize, usize) -> Color) -> Self {
        let mut pixels = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                let c = f(x, y);
                pixels.extend_from_slice(&[c.r, c.g, c.b, c.a]);
            }
        }
        Bitmap::from_rgba(width, height, pixels)
    }

    /// A hash of the size and pixels, so a redraw can tell whether the
    /// image changed. Computed once.
    pub fn content_hash(&self) -> u64 {
        *self.hash.get_or_init(|| {
            use std::hash::{Hash, Hasher};
            let mut h = crate::render::frame::FxHasher::default();
            (self.width, self.height).hash(&mut h);
            h.write(&self.pixels);
            h.finish()
        })
    }

    /// Decode a PNG (with the `png` feature), BMP, PPM, PGM or PAM file,
    /// whichever `bytes` turns out to be.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.starts_with(b"\x89PNG") {
            return decode_png(bytes);
        }
        if bytes.starts_with(b"BM") {
            return decode_bmp(bytes);
        }
        if bytes.len() > 2 && bytes[0] == b'P' && matches!(bytes[1], b'5' | b'6' | b'7') {
            return decode_pnm(bytes);
        }
        Err("unknown image format (supported: PNG, BMP, PPM, PGM, PAM)".into())
    }

    /// Read and decode an image file (see `decode`).
    pub fn load(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// The RGBA8 bytes, row by row.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// The pixel at `x`, `y` (must be in range).
    pub fn pixel(&self, x: usize, y: usize) -> Color {
        let i = (y * self.width + x) * 4;
        let p = &self.pixels[i..i + 4];
        Color {
            r: p[0],
            g: p[1],
            b: p[2],
            a: p[3],
        }
    }
}

#[cfg(feature = "png")]
fn decode_png(bytes: &[u8]) -> Result<Bitmap, String> {
    use png::ColorType;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let size = reader.output_buffer_size().ok_or("PNG too large")?;
    let mut buf = vec![0; size];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width as usize, info.height as usize);
    let mut out = Vec::with_capacity(w * h * 4);
    for row in buf.chunks(info.line_size).take(h) {
        match info.color_type {
            ColorType::Rgba => out.extend_from_slice(&row[..w * 4]),
            ColorType::Rgb => row[..w * 3]
                .chunks(3)
                .for_each(|p| out.extend_from_slice(&[p[0], p[1], p[2], 255])),
            ColorType::GrayscaleAlpha => row[..w * 2]
                .chunks(2)
                .for_each(|p| out.extend_from_slice(&[p[0], p[0], p[0], p[1]])),
            ColorType::Grayscale => row[..w]
                .iter()
                .for_each(|&g| out.extend_from_slice(&[g, g, g, 255])),
            ColorType::Indexed => return Err("unexpanded indexed PNG".into()),
        }
    }
    Ok(Bitmap::from_rgba(w, h, out))
}

#[cfg(not(feature = "png"))]
fn decode_png(_bytes: &[u8]) -> Result<Bitmap, String> {
    Err("PNG support needs the `png` cargo feature".into())
}

/// Uncompressed BMP: 1/4/8-bit palette, 24-bit, 32-bit (BI_RGB or BI_BITFIELDS).
fn decode_bmp(b: &[u8]) -> Result<Bitmap, String> {
    let err = || "truncated or invalid BMP".to_string();
    let u16_at = |i: usize| b.get(i..i + 2).map(|s| u16::from_le_bytes([s[0], s[1]]));
    let u32_at = |i: usize| {
        b.get(i..i + 4)
            .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    };
    let data_start = u32_at(10).ok_or_else(err)? as usize;
    let header = u32_at(14).ok_or_else(err)? as usize;
    if header < 40 {
        return Err("unsupported BMP header (OS/2)".into());
    }
    let w = u32_at(18).ok_or_else(err)? as i32;
    let h = u32_at(22).ok_or_else(err)? as i32;
    let bpp = u16_at(28).ok_or_else(err)?;
    let compression = u32_at(30).ok_or_else(err)?;
    if w <= 0 || h == 0 {
        return Err(err());
    }
    let (w, top_down, h) = (w as usize, h < 0, h.unsigned_abs() as usize);
    if w.checked_mul(h).is_none_or(|n| n > 1 << 28) {
        return Err("BMP too large".into());
    }

    // Channel masks for 32-bit images.
    let masks = match (bpp, compression) {
        (32, 0) => [0xFF0000, 0xFF00, 0xFF, 0xFF000000],
        // BI_BITFIELDS / BI_ALPHABITFIELDS: masks follow the 40-byte header.
        (32, 3 | 6) => [
            u32_at(54).ok_or_else(err)?,
            u32_at(58).ok_or_else(err)?,
            u32_at(62).ok_or_else(err)?,
            if header >= 56 || compression == 6 { u32_at(66).ok_or_else(err)? } else { 0 },
        ],
        (1 | 4 | 8 | 24, 0) => [0; 4],
        _ => return Err(format!("unsupported BMP ({bpp}-bit, compression {compression})")),
    };
    let palette: Vec<[u8; 3]> = if bpp <= 8 {
        let count = match u32_at(46).ok_or_else(err)? {
            0 => 1usize << bpp,
            n => n as usize,
        };
        let at = 14 + header;
        let raw = b.get(at..at + count * 4).ok_or_else(err)?;
        raw.chunks(4).map(|p| [p[2], p[1], p[0]]).collect()
    } else {
        Vec::new()
    };
    let channel = |v: u32, mask: u32| -> Option<u8> {
        if mask == 0 {
            return None;
        }
        let bits = (mask >> mask.trailing_zeros()) as u64;
        let x = ((v & mask) >> mask.trailing_zeros()) as u64;
        Some((x * 255 / bits) as u8)
    };

    let stride = (w * bpp as usize).div_ceil(32) * 4;
    let mut out = vec![0u8; w * h * 4];
    let mut any_alpha = false;
    for row in 0..h {
        let src = b
            .get(data_start + row * stride..data_start + (row + 1) * stride)
            .ok_or_else(err)?;
        let y = if top_down { row } else { h - 1 - row };
        for x in 0..w {
            let px = match bpp {
                1 | 4 | 8 => {
                    let bit = x * bpp as usize;
                    let byte = src[bit / 8];
                    let shift = 8 - bpp as usize - bit % 8;
                    let idx = (byte >> shift) as usize & ((1 << bpp) - 1);
                    let [r, g, bl] = *palette.get(idx).ok_or_else(err)?;
                    [r, g, bl, 255]
                }
                24 => [src[x * 3 + 2], src[x * 3 + 1], src[x * 3], 255],
                _ => {
                    let s = &src[x * 4..x * 4 + 4];
                    let v = u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
                    let a = channel(v, masks[3]);
                    any_alpha |= a.is_some_and(|a| a != 0);
                    [
                        channel(v, masks[0]).unwrap_or(0),
                        channel(v, masks[1]).unwrap_or(0),
                        channel(v, masks[2]).unwrap_or(0),
                        a.unwrap_or(255),
                    ]
                }
            };
            let i = (y * w + x) * 4;
            out[i..i + 4].copy_from_slice(&px);
        }
    }
    // Many 32-bit BMPs leave the alpha byte at zero, meaning "opaque".
    if bpp == 32 && !any_alpha {
        out.chunks_mut(4).for_each(|p| p[3] = 255);
    }
    Ok(Bitmap::from_rgba(w, h, out))
}

/// Binary Netpbm: P5 (gray), P6 (RGB), P7 (PAM, 1-4 channels). 8 or 16 bits.
fn decode_pnm(b: &[u8]) -> Result<Bitmap, String> {
    let err = || "truncated or invalid PPM/PGM/PAM".to_string();
    let mut pos = 2;
    // Next whitespace-separated token, skipping `#` comments.
    let mut token = || -> Option<&[u8]> {
        loop {
            match b.get(pos)? {
                b'#' => {
                    while *b.get(pos)? != b'\n' {
                        pos += 1;
                    }
                }
                c if c.is_ascii_whitespace() => pos += 1,
                _ => break,
            }
        }
        let start = pos;
        while b.get(pos).is_some_and(|c| !c.is_ascii_whitespace()) {
            pos += 1;
        }
        Some(&b[start..pos])
    };
    let num = |t: Option<&[u8]>| -> Option<usize> { std::str::from_utf8(t?).ok()?.parse().ok() };

    let (w, h, depth, maxval);
    if b[1] == b'7' {
        let (mut fw, mut fh, mut fd, mut fm) = (None, None, None, None);
        loop {
            match token().ok_or_else(err)? {
                b"WIDTH" => fw = num(token()),
                b"HEIGHT" => fh = num(token()),
                b"DEPTH" => fd = num(token()),
                b"MAXVAL" => fm = num(token()),
                b"TUPLTYPE" => {
                    token();
                }
                b"ENDHDR" => break,
                _ => return Err(err()),
            }
        }
        (w, h, depth, maxval) = (
            fw.ok_or_else(err)?,
            fh.ok_or_else(err)?,
            fd.ok_or_else(err)?,
            fm.ok_or_else(err)?,
        );
    } else {
        w = num(token()).ok_or_else(err)?;
        h = num(token()).ok_or_else(err)?;
        maxval = num(token()).ok_or_else(err)?;
        depth = if b[1] == b'5' { 1 } else { 3 };
    }
    // Exactly one whitespace byte separates the header from the data.
    let data = b.get(pos + 1..).ok_or_else(err)?;
    if !(1..=4).contains(&depth) || !(1..=65535).contains(&maxval) {
        return Err(err());
    }
    if w.checked_mul(h).is_none_or(|n| n > 1 << 28) {
        return Err("image too large".into());
    }
    let bytes = if maxval > 255 { 2 } else { 1 };
    let samples = w * h * depth;
    if data.len() < samples * bytes {
        return Err(err());
    }
    let sample = |i: usize| -> u8 {
        let v = if bytes == 2 {
            u16::from_be_bytes([data[i * 2], data[i * 2 + 1]]) as usize
        } else {
            data[i] as usize
        };
        (v.min(maxval) * 255 / maxval) as u8
    };
    let mut out = Vec::with_capacity(w * h * 4);
    for p in 0..w * h {
        let s = |c: usize| sample(p * depth + c);
        out.extend_from_slice(&match depth {
            1 => [s(0), s(0), s(0), 255],
            2 => [s(0), s(0), s(0), s(1)],
            3 => [s(0), s(1), s(2), 255],
            _ => [s(0), s(1), s(2), s(3)],
        });
    }
    Ok(Bitmap::from_rgba(w, h, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_ppm_and_pam() {
        let mut ppm = b"P6\n# comment\n2 1\n255\n".to_vec();
        ppm.extend_from_slice(&[255, 0, 0, 0, 0, 255]);
        let bmp = Bitmap::decode(&ppm).unwrap();
        assert_eq!((bmp.width(), bmp.height()), (2, 1));
        assert_eq!(bmp.pixel(0, 0), Color::rgb(0xFF0000));
        assert_eq!(bmp.pixel(1, 0), Color::rgb(0x0000FF));

        let mut pam =
            b"P7\nWIDTH 1\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n".to_vec();
        pam.extend_from_slice(&[10, 20, 30, 40]);
        assert_eq!(Bitmap::decode(&pam).unwrap().pixel(0, 0), Color::rgba(0x0A141E, 40));

        let mut pgm16 = b"P5 1 1 65535 ".to_vec();
        pgm16.extend_from_slice(&[0xFF, 0xFF]);
        assert_eq!(Bitmap::decode(&pgm16).unwrap().pixel(0, 0), Color::rgb(0xFFFFFF));

        assert!(Bitmap::decode(b"P6\n2 2\n255\n\x00").is_err());
    }

    /// A 24-bit, bottom-up BMP of `w` x `h` pixels.
    fn bmp24(w: usize, h: usize, px: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
        let stride = (w * 3).div_ceil(4) * 4;
        let mut b = Vec::new();
        b.extend_from_slice(b"BM");
        b.extend_from_slice(&((54 + stride * h) as u32).to_le_bytes());
        b.extend_from_slice(&[0; 4]);
        b.extend_from_slice(&54u32.to_le_bytes());
        b.extend_from_slice(&40u32.to_le_bytes());
        b.extend_from_slice(&(w as i32).to_le_bytes());
        b.extend_from_slice(&(h as i32).to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&24u16.to_le_bytes());
        b.extend_from_slice(&[0; 24]);
        for row in (0..h).rev() {
            for x in 0..w {
                let [r, g, bl] = px(x, row);
                b.extend_from_slice(&[bl, g, r]);
            }
            b.resize(b.len() + stride - w * 3, 0);
        }
        b
    }

    #[test]
    fn decodes_bmp24_bottom_up_with_padding() {
        let bytes = bmp24(3, 2, |x, y| [x as u8 * 100, y as u8 * 200, 7]);
        let bmp = Bitmap::decode(&bytes).unwrap();
        assert_eq!((bmp.width(), bmp.height()), (3, 2));
        assert_eq!(bmp.pixel(2, 0), Color::rgb(0xC80007));
        assert_eq!(bmp.pixel(1, 1), Color::rgb(0x64C807));
    }

    #[test]
    fn rejects_garbage() {
        assert!(Bitmap::decode(b"hello").is_err());
        assert!(Bitmap::decode(b"BM\x00\x00").is_err());
    }

    #[cfg(feature = "png")]
    #[test]
    fn decodes_png() {
        let mut bytes = Vec::new();
        let mut enc = png::Encoder::new(&mut bytes, 2, 1);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&[255, 0, 0, 0, 255, 0]).unwrap();
        w.finish().unwrap();
        let bmp = Bitmap::decode(&bytes).unwrap();
        assert_eq!(bmp.pixel(0, 0), Color::rgb(0xFF0000));
        assert_eq!(bmp.pixel(1, 0), Color::rgb(0x00FF00));
    }

    #[test]
    #[should_panic]
    fn from_rgba_checks_length() {
        Bitmap::from_rgba(2, 2, vec![0; 15]);
    }
}
