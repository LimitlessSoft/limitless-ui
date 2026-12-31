//! The system's fonts, through CoreText: apps should not count on reading
//! the files themselves, and the emoji in them are in a format of Apple's.

use objc2_core_text::{CTFont, CTFontTableOptions, CTFontUIFontType};

use crate::render::sfnt;

/// Fonts to draw text with, best first, each as the contents of a font file.
pub(crate) fn text_fonts() -> impl Iterator<Item = Vec<u8>> {
    let named = ["HelveticaNeue", "Helvetica", "ArialMT"].into_iter().map(Some);
    std::iter::once(None).chain(named).filter_map(|name| {
        // SAFETY: valid arguments; no matrix means none.
        let font = unsafe {
            match name {
                None => CTFont::new_ui_font_for_language(CTFontUIFontType::System, 17.0, None)?,
                Some(name) => {
                    CTFont::with_name(&objc2_core_foundation::CFString::from_static_str(name), 17.0, std::ptr::null())
                }
            }
        };
        contents(&font)
    })
}

/// `font` as a font file, put together from its tables.
fn contents(font: &CTFont) -> Option<Vec<u8>> {
    let options = CTFontTableOptions::NoOptions;
    // SAFETY: the list holds tags, not objects, and is only read within its
    // length.
    unsafe {
        let tags = font.available_tables(options)?;
        let tables = (0..tags.count()).filter_map(|i| {
            let tag = tags.value_at_index(i) as usize as u32;
            Some((tag, font.table(tag, options)?.to_vec()))
        });
        Some(sfnt::file(tables.collect()))
    }
}

#[cfg(feature = "emoji")]
pub(crate) mod emoji {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut, NonNull};

    use objc2_core_foundation::{CFAttributedString, CFDictionary, CFRange, CFRetained, CFString, CGPoint};
    use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo};
    use objc2_core_text::{kCTFontAttributeName, CTFont, CTFontOrientation, CTLine, CTRun};

    use crate::render::bitmap::Bitmap;
    use crate::render::emoji::{unmultiply, Picture};

    fn font(size: f32) -> CFRetained<CTFont> {
        // SAFETY: valid arguments; no matrix means none.
        unsafe { CTFont::with_name(&CFString::from_static_str("AppleColorEmoji"), size.into(), null()) }
    }

    /// The glyph for `cluster`, and how far it moves the pen in font sizes.
    pub(crate) fn find(cluster: &str) -> Option<(u16, f32)> {
        const SIZE: f32 = 100.0;
        /// What CoreText puts in place of characters that show nothing.
        const DELETED: u16 = 0xffff;
        let font = font(SIZE);
        // SAFETY: valid arguments of the types these functions ask for, and
        // buffers as long as they are told.
        unsafe {
            let attributes = CFDictionary::from_slices(&[kCTFontAttributeName], &[&*font]);
            let text = CFAttributedString::new(None, Some(&CFString::from_str(cluster)), Some(attributes.as_opaque()))?;
            let line = CTLine::with_attributed_string(&text);
            let runs = line.glyph_runs();
            let run = match runs.count() {
                1 => &*runs.value_at_index(0).cast::<CTRun>(),
                _ => return None,
            };
            // CoreText turns to other fonts for what isn't an emoji.
            let used = run.attributes();
            let used = used.cast_unchecked::<CFString, CTFont>().get(kCTFontAttributeName)?;
            if used.post_script_name().to_string() != font.post_script_name().to_string() {
                return None;
            }
            let count = usize::try_from(run.glyph_count()).ok()?;
            let mut glyphs = vec![0u16; count];
            let all = CFRange::new(0, 0);
            run.glyphs(all, NonNull::new(glyphs.as_mut_ptr())?);
            glyphs.retain(|g| *g != DELETED);
            let [glyph] = glyphs[..] else { return None };
            let advance = run.typographic_bounds(all, null_mut(), null_mut(), null_mut()) as f32 / SIZE;
            (glyph != 0).then_some((glyph, advance))
        }
    }

    /// `glyph` where the font size is `px` pixels.
    pub(crate) fn draw(glyph: u16, px: f32) -> Option<Picture> {
        let font = font(px);
        let glyph = NonNull::from(&glyph);
        // SAFETY: one glyph and one position, as said; `pixels` has the size
        // the context is told and outlives it.
        unsafe {
            // From the pen on the baseline, up being positive.
            let bounds = font.bounding_rects_for_glyphs(CTFontOrientation::Default, glyph, null_mut(), 1);
            // Pictures may be drawn a bit off from what the bounds say.
            let margin = (px / 4.0).ceil() as i32;
            let left = bounds.origin.x.floor() as i32 - margin;
            let bottom = bounds.origin.y.floor() as i32 - margin;
            let w = usize::try_from(bounds.size.width.ceil() as i32 + 2 * margin).ok()?;
            let h = usize::try_from(bounds.size.height.ceil() as i32 + 2 * margin).ok()?;
            let mut pixels = vec![0u8; w * h * 4];
            {
                let context = CGBitmapContextCreate(
                    pixels.as_mut_ptr().cast::<c_void>(),
                    w,
                    h,
                    8,
                    w * 4,
                    CGColorSpace::new_device_rgb().as_deref(),
                    CGImageAlphaInfo::PremultipliedLast.0,
                )?;
                CGContext::set_text_matrix(
                    Some(&context),
                    objc2_core_foundation::CGAffineTransform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 },
                );
                let pen = CGPoint::new(f64::from(-left), f64::from(-bottom));
                font.draw_glyphs(glyph, NonNull::from(&pen), 1, &context);
                CGContext::flush(Some(&context));
            }
            unmultiply(&mut pixels);
            Some(Picture { bitmap: Bitmap::from_rgba(w, h, pixels), x: left, y: -(bottom + h as i32) })
        }
    }
}
