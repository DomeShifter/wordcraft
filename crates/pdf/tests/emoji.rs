//! Card 625: colour emoji in a PDF. Light ones are drawings; the few heavy ones are pictures, sharp on
//! paper, in the same place. Either way the text copies out whole. A program of its own: the font list is
//! one for the process.
use hayro_interpret::font::Glyph;
use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, GlyphDrawMode, Image, InterpreterCache, InterpreterSettings, Paint, PathDrawMode, SoftMask, interpret_page,
};
use kurbo::{Affine, BezPath, Point, Rect};
use wordcraft_doc::props::CharProps;
use wordcraft_doc::{Document, Paragraph, para_block};
use wordcraft_fonts::FontDb;
use wordcraft_pdf::{PdfOptions, export};

const GRIN: &str = "\u{1F600}";
const TONE: &str = "\u{1F44D}\u{1F3FD}";
const FIREWORKS: &str = "\u{1F386}";
const EL_SALVADOR: &str = "\u{1F1F8}\u{1F1FB}";

fn pdf(text: &str, size: f32, bold: bool, italic: bool) -> Vec<u8> {
    static FONT: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    FONT.get_or_init(|| {
        let font = include_bytes!("../../fonts/tests/emoji/ColorEmojiTest.ttf").to_vec();
        FontDb::global().set_system_fallback(false);
        assert_eq!(FontDb::global().add_document_fonts(vec![(font, "Noto Color Emoji".into())]), 1);
    });
    let mut d = Document::from_text("x");
    let props = CharProps { size: Some(size), bold: Some(bold), italic: Some(italic), ..Default::default() };
    d.body = vec![para_block(Paragraph::with_text(text, props))];
    export(&d, &PdfOptions::default()).unwrap()
}

/// What a reader sees: the text, and for each picture the pen and how its pixels are placed.
#[derive(Default)]
struct Seen {
    text: String,
    pen: Point,
    pictures: Vec<(Point, Affine)>,
}

impl<'a> Device<'a> for Seen {
    fn set_soft_mask(&mut self, _: Option<SoftMask<'a>>) {}
    fn set_blend_mode(&mut self, _: BlendMode) {}
    fn draw_path(&mut self, _: &BezPath, _: Affine, _: &Paint<'a>, _: &PathDrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph(&mut self, g: &Glyph<'a>, t: Affine, gt: Affine, paint: &Paint<'a>, mode: &GlyphDrawMode) {
        if matches!(mode, GlyphDrawMode::Stroke(_)) {
            return;
        }
        match g.as_unicode() {
            Some(hayro_cmap::BfString::Char(c)) => self.text.push(c),
            Some(hayro_cmap::BfString::String(s)) => self.text.push_str(&s),
            None => self.text.push('\u{FFFD}'),
        }
        if let Glyph::Type3(g) = g {
            self.pen = (t * gt) * Point::ORIGIN;
            g.interpret(self, t, gt, paint);
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, t: Affine) {
        self.pictures.push((self.pen, t));
    }
    fn pop_clip_path(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

fn read(bytes: &[u8]) -> Seen {
    let pdf = hayro_syntax::Pdf::new(bytes.to_vec()).expect("parse");
    let cache = InterpreterCache::new();
    let mut seen = Seen::default();
    for page in pdf.pages().iter() {
        let mut ctx = Context::new(Affine::IDENTITY, Rect::new(0.0, 0.0, 1.0, 1.0), &cache, pdf.xref(), InterpreterSettings::default());
        interpret_page(page, &mut ctx, &mut seen);
    }
    seen
}

#[test]
fn emoji_copy_out_whole_as_drawing_and_as_picture() {
    let text = format!("a{GRIN}b{FIREWORKS}{EL_SALVADOR}c{TONE}d{EL_SALVADOR}e");
    for (bold, italic) in [(false, false), (true, false), (false, true)] {
        let seen = read(&pdf(&text, 12.0, bold, italic));
        assert_eq!(seen.text, text);
        assert_eq!(seen.pictures.len(), 3, "the fireworks and both flags are pictures, the others are drawn");
    }
}

#[test]
fn a_picture_stands_where_the_drawing_would() {
    let (face, gid) = {
        pdf("x", 12.0, false, false);
        let f = FontDb::global().color_emoji().unwrap();
        let gid = wordcraft_fonts::shape(&f, FIREWORKS, &[], |c| c)[0].gid;
        (f, gid)
    };
    for (size, ppem) in [(12.0, 125.0), (40.0, 250.0)] {
        let seen = read(&pdf(&format!("a{FIREWORKS}"), size, false, false));
        let [(pen, placed)] = seen.pictures.as_slice() else { panic!("one picture") };
        let p = wordcraft_render::glyph_png(&face, gid, ppem).unwrap();
        let frame = placed.transform_rect_bbox(Rect::new(0.0, 0.0, f64::from(p.width), f64::from(p.height)));
        let px = f64::from(size) / ppem;
        let left = pen.x - f64::from(p.pen.0) * px;
        // Page space goes up.
        let top = pen.y + f64::from(p.pen.1) * px;
        let want = Rect::new(left, top - f64::from(p.height) * px, left + f64::from(p.width) * px, top);
        for (a, b) in [(frame.x0, want.x0), (frame.y0, want.y0), (frame.x1, want.x1), (frame.y1, want.y1)] {
            assert!((a - b).abs() < 0.05, "at {size} pt: {frame:?}, expected {want:?}");
        }
    }
}

#[test]
fn heavy_flags_make_a_small_file_and_large_text_keeps_the_drawing() {
    let plain = pdf("ab", 12.0, false, false).len();
    let one = pdf(&format!("a{EL_SALVADOR}b"), 12.0, false, false).len();
    let three = pdf(&format!("a{EL_SALVADOR}{EL_SALVADOR}{EL_SALVADOR}b"), 12.0, false, false).len();
    assert!(one - plain < 30_000, "one flag adds {} bytes", one - plain);
    assert!(three.abs_diff(one) < 500, "the picture is in the file once: {one} and {three}");
    let large = pdf(&format!("a{EL_SALVADOR}b"), 72.0, false, false);
    assert!(read(&large).pictures.is_empty());
    assert!(large.len() - plain > 100_000, "the drawing is the heavy one: {}", large.len());
}
