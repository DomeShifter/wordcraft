//! Heavy colour glyphs (card 625). Krilla writes a colour glyph as a drawing. That is small for most
//! emoji, but some flags with a coat of arms take 250 KB each. Those go in as a picture: a font with
//! that one picture is made here, so the glyph stays text that can be selected and copied.

use wordcraft_fonts::FontFace;
use wordcraft_fonts::color::{ColorGlyph, ColorOp, ColorPaint, GlyphColor, Stop};

/// Drawings expected to take more bytes than this in the file go in as a picture.
const HEAVY: usize = 20_000;

/// Pixels per em of the picture of a glyph in text of `size` points: at least 300 for each inch.
/// None: larger text, which keeps the drawing. 125 and its double give whole pixels in [`font_of`].
pub(crate) fn picture_ppem(size: f32) -> Option<u16> {
    match size {
        s if s <= 30.0 => Some(125),
        s if s <= 60.0 => Some(250),
        _ => None,
    }
}

/// About how many bytes the drawing of glyph `gid` takes in the file. Fitted to the 3,963 emoji of
/// Noto Color Emoji, each exported alone: every one over 30 KB is over [`HEAVY`] here.
fn weight(face: &FontFace, gid: u32) -> usize {
    match face.color_glyph(gid, 125.0) {
        Some(ColorGlyph::Layers(ops)) => ops_weight(&ops),
        _ => 0,
    }
}

fn ops_weight(ops: &[ColorOp]) -> usize {
    let see_through = |stops: &[Stop]| stops.iter().any(|s| matches!(s.color, GlyphColor::Rgba([.., a]) if a < 255));
    // Path pieces of the open clips; each fill writes them again.
    let mut open: Vec<usize> = Vec::new();
    let mut bytes = 0usize;
    for op in ops {
        match op {
            ColorOp::PushClip(p) => open.push(p.elements().len()),
            ColorOp::PushLayer(_) => open.push(0),
            ColorOp::PopClip | ColorOp::PopLayer => {
                open.pop();
            }
            ColorOp::Fill(paint) => {
                bytes += 6 * open.iter().sum::<usize>();
                bytes +=
                    match paint {
                        ColorPaint::Solid(_) => 0,
                        ColorPaint::Linear { stops, .. } | ColorPaint::Radial { stops, .. } | ColorPaint::Sweep { stops, .. } => {
                            if see_through(stops) { 2000 } else { 1000 }
                        }
                    };
            }
            ColorOp::PushTransform(_) | ColorOp::PopTransform => {}
        }
    }
    bytes
}

/// The glyph [`font_of`]'s font has its picture in.
pub(crate) const PICTURE_GLYPH: u32 = 1;

/// [`font_of`] when the drawing of glyph `gid` is too heavy.
pub(crate) fn font_if_heavy(face: &FontFace, gid: u32, ppem: u16) -> Option<Vec<u8>> {
    (weight(face, gid) > HEAVY).then(|| font_of(face, gid, ppem)).flatten()
}

/// A font file whose glyph [`PICTURE_GLYPH`] is glyph `gid` of `face` as a picture, as wide as the
/// original (tables `head`, `hhea`, `hmtx`, `maxp`, `sbix`).
fn font_of(face: &FontFace, gid: u32, ppem: u16) -> Option<Vec<u8>> {
    let p = wordcraft_render::glyph_png(face, gid, f64::from(ppem))?;
    let upem = face.units_per_em().round() as u16;
    let advance = face.advance(gid).round() as u16;
    // Krilla places an `sbix` picture 0.128 em lower than the font says, as macOS does, and takes the
    // left offset the other way round: both are undone here, and a test looks where it lands.
    let shift = f64::from(ppem) * 0.128;
    let x = i16::try_from(p.pen.0).ok()?;
    let y = i16::try_from(i64::from(p.pen.1) - i64::from(p.height) + shift.round() as i64).ok()?;

    let mut head = Vec::new();
    head.extend([0, 1, 0, 0, 0, 1, 0, 0]);
    // Krilla tells fonts apart by this checksum, so it names the glyph and the size.
    head.extend((face.id().wrapping_mul(0x9E37_79B1) ^ (gid << 12) ^ u32::from(ppem)).to_be_bytes());
    head.extend(0x5F0F_3CF5u32.to_be_bytes());
    head.extend([0, 0]);
    head.extend(upem.to_be_bytes());
    head.extend([0; 16]);
    for v in [0, -(upem as i32) / 4, i32::from(advance), i32::from(upem)] {
        head.extend((v as i16).to_be_bytes());
    }
    head.extend([0, 0, 0, 8, 0, 2, 0, 0, 0, 0]);

    let mut hhea = vec![0, 1, 0, 0];
    hhea.extend((upem as i16).to_be_bytes());
    hhea.extend((-(upem as i32) / 4).to_be_bytes().iter().skip(2));
    hhea.extend([0; 2]);
    hhea.extend(advance.to_be_bytes());
    hhea.extend([0; 22]);
    hhea.extend(2u16.to_be_bytes());

    let mut hmtx = Vec::new();
    for _ in 0..2 {
        hmtx.extend(advance.to_be_bytes());
        hmtx.extend([0, 0]);
    }

    let mut sbix = vec![0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 0, 12];
    sbix.extend(ppem.to_be_bytes());
    sbix.extend(72u16.to_be_bytes());
    // Offsets of the two glyphs and the end, from the start of the strike.
    let first = 4 + 3 * 4u32;
    let end = first.checked_add(8)?.checked_add(u32::try_from(p.png.len()).ok()?)?;
    for v in [first, first, end] {
        sbix.extend(v.to_be_bytes());
    }
    sbix.extend(x.to_be_bytes());
    sbix.extend(y.to_be_bytes());
    sbix.extend(b"png ");
    sbix.extend(&p.png);

    Some(sfnt(&[(b"head", head), (b"hhea", hhea), (b"hmtx", hmtx), (b"maxp", vec![0, 0, 0x50, 0, 0, 2]), (b"sbix", sbix)]))
}

/// A font file of `tables`, which are in the order of their names.
fn sfnt(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0, 1, 0, 0];
    out.extend((tables.len() as u16).to_be_bytes());
    out.extend([0; 6]);
    let mut at = 12 + 16 * tables.len();
    for (tag, data) in tables {
        out.extend(*tag);
        out.extend([0; 4]);
        out.extend((at as u32).to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        at += data.len().next_multiple_of(4);
    }
    for (_, data) in tables {
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{Rect, Shape};

    fn stops(alpha: u8) -> Vec<Stop> {
        [0.0, 1.0].map(|offset| Stop { offset, color: GlyphColor::Rgba([9, 9, 9, alpha]) }).to_vec()
    }

    fn sweep(alpha: u8) -> ColorOp {
        let extend = wordcraft_fonts::color::Extend::Pad;
        ColorOp::Fill(ColorPaint::Sweep { c0: (0.0, 0.0).into(), start_angle: 0.0, end_angle: 90.0, stops: stops(alpha), extend })
    }

    #[test]
    fn the_weight_counts_the_outlines_of_every_fill_and_the_gradients() {
        let clip = || ColorOp::PushClip(Rect::new(0.0, 0.0, 9.0, 9.0).to_path(0.1));
        let n = Rect::new(0.0, 0.0, 9.0, 9.0).to_path(0.1).elements().len();
        let solid = ColorOp::Fill(ColorPaint::Solid(GlyphColor::Rgba([1, 2, 3, 255])));
        assert_eq!(ops_weight(&[clip(), solid.clone(), ColorOp::PopClip]), 6 * n);
        assert_eq!(
            ops_weight(&[clip(), clip(), solid.clone(), ColorOp::PopClip, solid, ColorOp::PopClip]),
            18 * n,
            "the outer clip is written twice"
        );
        assert_eq!(ops_weight(&[sweep(255)]), 1000);
        assert_eq!(ops_weight(&[sweep(80)]), 2000);
    }

    #[test]
    fn large_text_keeps_the_drawing_and_small_text_is_sharp_on_paper() {
        for size in [8.0, 11.0, 30.0, 30.1, 60.0f32] {
            let ppem = f32::from(picture_ppem(size).unwrap());
            assert!(ppem * 72.0 / size >= 299.0, "{size} pt: {} dots per inch", ppem * 72.0 / size);
        }
        assert_eq!(picture_ppem(61.0), None);
    }
}
