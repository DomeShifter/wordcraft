//! The dark page's colours (StarDocs 0074). The light page is drawn exactly as before.
use super::*;
use wordcraft_doc::para::{Anchor, Float, InlineObject, Wrap};
use wordcraft_doc::props::{TextColor, Underline};
use wordcraft_doc::{CharProps, Paragraph, para_block};

const NAVY: Rgb = Rgb(0x1F, 0x38, 0x64);

fn png(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbaImage::from_fn(w, h, |x, y| image::Rgba(f(x, y))).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

fn at_page(wrap: Wrap, x: f32, y: f32) -> Float {
    Float { wrap, h_rel: Anchor::Page, v_rel: Anchor::Page, x, y, ..Default::default() }
}

fn picture(d: &mut Document, bytes: Vec<u8>, (w, h): (f32, f32), float: Float) -> InlineObject {
    let media = d.add_media(bytes, "png");
    InlineObject::Image { media, w, h, alt: String::new(), float, crop: [0.0; 4], fx: Default::default(), ole: None }
}

fn text(t: &str, color: Option<Rgb>) -> Paragraph {
    Paragraph::with_text(t, CharProps { size: Some(24.0), bold: Some(true), color: color.map(TextColor::Rgb), ..Default::default() })
}

/// A table of one row, a cell for each fill, with `t` in it.
fn cells(fills: &[(Rgb, Paragraph)]) -> std::sync::Arc<wordcraft_doc::Block> {
    let mut t = wordcraft_doc::Table::new(1, fills.len(), 110.0 * fills.len() as f32);
    for (cell, (fill, p)) in t.rows[0].cells.iter_mut().zip(fills) {
        cell.props.shading = Some(*fill);
        cell.blocks = vec![para_block(p.clone())];
    }
    Arc::new(wordcraft_doc::Block::Table(t))
}

fn shot(d: &Document, scale: f32, dark: bool) -> Rendered {
    let l = layout(d, &mut LayoutCache::new(), &LayoutOptions::default());
    render_page(d, &l.pages[0], scale, &RenderOptions { dark, ..Default::default() })
}

fn rgb(p: [u8; 4]) -> Rgb {
    Rgb(p[0], p[1], p[2])
}

/// How many pixels of `img` in the box (pixels) are exactly `c`.
fn count(img: &Rendered, (x0, y0, x1, y1): (u32, u32, u32, u32), c: Rgb) -> usize {
    (x0..x1).flat_map(|x| (y0..y1).map(move |y| (x, y))).filter(|(x, y)| rgb(img.pixel(*x, *y)) == c).count()
}

/// A page with everything a dark page treats in its own way.
fn everything() -> Document {
    let mut d = Document::from_text("x");
    let mut first = text("Coloured letters", Some(Rgb(0, 0, 255)));
    let clear = png(40, 40, |x, y| if (x / 4 + y / 4) % 3 == 0 { [0, 0, 0, 255] } else { [0, 0, 0, 0] });
    let photo = png(40, 40, |x, y| [200 + (x as u8), 220, 180 + (y as u8), 255]);
    let o = picture(&mut d, clear, (60.0, 60.0), at_page(Wrap::InFrontOfText, 400.0, 100.0));
    first.insert_object(0, o, &Default::default()).unwrap();
    let o = picture(&mut d, photo, (200.0, 60.0), at_page(Wrap::BehindText, 60.0, 300.0));
    first.insert_object(0, o, &Default::default()).unwrap();
    let shape = InlineObject::Shape {
        kind: ShapeKind::Ellipse,
        w: 90.0,
        h: 50.0,
        fill: Some(wordcraft_doc::fill::Fill::Solid { color: Rgb(0x44, 0x72, 0xC4), transparency: 0.0 }),
        stroke: Some(NAVY),
        stroke_width: 1.5,
        float: at_page(Wrap::InFrontOfText, 420.0, 200.0),
        story: None,
        freeform: None,
        effects: Default::default(),
        extra: Default::default(),
    };
    first.insert_object(0, shape, &Default::default()).unwrap();
    let marked = CharProps {
        highlight: Some(wordcraft_doc::props::Highlight::Yellow),
        underline: Some(Underline::Wave),
        size: Some(20.0),
        ..Default::default()
    };
    d.body = vec![
        para_block(first),
        para_block(Paragraph::with_text("Marked words", marked)),
        cells(&[
            (NAVY, text("Head", Some(Rgb::WHITE))),
            (Rgb(255, 255, 0), text("Cell", None)),
            (Rgb(0xF2, 0xF2, 0xF2), text("Red", Some(Rgb(0xC0, 0, 0)))),
        ]),
    ];
    d
}

/// FNV-1a over a raster.
fn fingerprint(img: &Rendered) -> u64 {
    img.pixels.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// The light page is byte for byte what it was before 0074: these numbers were taken from the
/// drawing code of 0073.
#[test]
fn the_light_page_is_drawn_as_before() {
    let d = everything();
    let got: Vec<String> = [1.0f32, 1.7].iter().map(|s| format!("{:016x}", fingerprint(&shot(&d, *s, false)))).collect();
    assert_eq!(got, ["37794ba9b44db125", "ff3a46a7399a7b52"]);
}

/// The palettes of the colour menus: standard colours, highlights, theme colours, greys.
fn palette() -> Vec<Rgb> {
    let mut v: Vec<Rgb> = wordcraft_doc::props::Highlight::ALL.iter().filter_map(|h| h.rgb()).collect();
    v.extend([
        NAVY,
        Rgb::WHITE,
        Rgb::BLACK,
        Rgb(0xC0, 0, 0),
        Rgb(0xFF, 0xC0, 0),
        Rgb(0x92, 0xD0, 0x50),
        Rgb(0, 0xB0, 0x50),
        Rgb(0, 0x70, 0xC0),
        Rgb(0x70, 0x30, 0xA0),
        Rgb(0x44, 0x72, 0xC4),
        Rgb(0xED, 0x7D, 0x31),
        Rgb(0xF2, 0xF2, 0xF2),
        Rgb(0xD9, 0xD9, 0xD9),
        Rgb(0x7F, 0x7F, 0x7F),
        Rgb(0xDE, 0xEA, 0xF6),
        Rgb(0xFF, 0xF2, 0xCC),
    ]);
    v
}

/// Every text colour on every fill is as readable as it should be: 4.5, or what the author's own
/// colours had. On the fill of a cell, on the page and on a shape.
#[test]
fn every_text_colour_reads_on_every_fill() {
    let dark = RenderOptions { dark: true, ..Default::default() };
    for bg in palette() {
        for c in palette() {
            let target = contrast(c, bg).min(4.5);
            for (what, screen) in [("a cell", dark.ink_fill(bg)), ("a shape", dark.ink(bg))] {
                let got = dark.ink_over(c, Back::Colour { stored: bg, screen });
                let k = contrast(got, screen);
                assert!(k + 0.01 >= target, "{c:?} on {bg:?} in {what}: {got:?} on {screen:?} has {k:.2}, wanted {target:.2}");
            }
        }
    }
}

/// The papers of StarDocs' menu and a few that are just dark or just light enough.
const DARK_PAPERS: [Rgb; 6] = [Rgb::BLACK, Rgb(0x14, 0x21, 0x3D), Rgb(0x2B, 0x26, 0x22), Rgb(0x75, 0x75, 0x75), Rgb(0xD0, 0, 0), Rgb(0, 0, 0xFF)];
const LIGHT_PAPERS: [Rgb; 6] =
    [Rgb(0xFA, 0xF0, 0xDC), Rgb(0xCC, 0xE8, 0xCF), Rgb(0xE8, 0xEA, 0xED), Rgb(0x77, 0x77, 0x77), Rgb(0xFF, 0x66, 0), Rgb(0, 0xFF, 0)];

fn on(look: PageLook) -> RenderOptions {
    let mut o = RenderOptions::default();
    o.set_page(look);
    o
}

/// 0075: the same on every paper: on the page itself, in a cell and on a shape.
#[test]
fn every_text_colour_reads_on_every_paper() {
    let looks = DARK_PAPERS.map(PageLook::Dark).into_iter().chain(LIGHT_PAPERS.map(PageLook::Light));
    for look in looks {
        let o = on(look);
        for c in palette() {
            let (got, target) = (o.ink_text(c, None), contrast(c, Rgb::WHITE).min(4.5));
            let k = contrast(got, o.blank_paper());
            assert!(k + 0.01 >= target, "{c:?} on the page, {look:?}: {got:?} has {k:.2}, wanted {target:.2}");
            for bg in palette() {
                let target = contrast(c, bg).min(4.5);
                for screen in [o.ink_fill(bg), o.ink(bg)] {
                    let k = contrast(o.ink_over(c, Back::Colour { stored: bg, screen }), screen);
                    assert!(k + 0.01 >= target, "{c:?} on {bg:?}, {look:?}: {k:.2}, wanted {target:.2}");
                }
            }
        }
    }
}

/// 0075: a dark paper is the page and what was white; a light one is the page only.
#[test]
fn a_page_on_a_chosen_paper() {
    let mut d = everything();
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let corner = |d: &Document, look: PageLook| rgb(render_page(d, &l.pages[0], 1.0, &on(look)).pixel(5, 5));
    for (look, p) in DARK_PAPERS.map(|p| (PageLook::Dark(p), p)).into_iter().chain(LIGHT_PAPERS.map(|p| (PageLook::Light(p), p))) {
        assert_eq!(corner(&d, look), p);
        assert_eq!(background_at(&d, &l.pages[0], &on(look), 5.0, 5.0), p, "the caret's");
        let img = render_page(&d, &l.pages[0], 1.0, &on(look));
        assert_eq!(rgb(img.pixel(70, 305)), rgb(shot(&d, 1.0, false).pixel(70, 305)), "{look:?}: the photo keeps its colours");
    }
    let (midnight, cream) = (on(PageLook::Dark(DARK_PAPERS[1])), on(PageLook::Light(LIGHT_PAPERS[0])));
    assert_eq!(midnight.ink_fill(Rgb::WHITE), DARK_PAPERS[1]);
    for c in palette() {
        assert_eq!((cream.ink_fill(c), cream.ink(c)), (c, c), "fills keep their colours on a light paper");
    }
    assert_eq!(cream.ink_text(Rgb::BLACK, None), Rgb::BLACK);
    assert_eq!(cream.ink_text(Rgb(0xC0, 0, 0), None), Rgb(0xC0, 0, 0), "what reads stays as stored");
    // White as a page colour is no colour of its own.
    d.settings.page_color = Some(Rgb::WHITE);
    assert_eq!((corner(&d, PageLook::Dark(DARK_PAPERS[1])), corner(&d, PageLook::Light(LIGHT_PAPERS[0]))), (DARK_PAPERS[1], LIGHT_PAPERS[0]));
}

/// 0075: pale letters are made to read on a light paper; in a dark cell they stay.
#[test]
fn letters_on_a_light_paper() {
    let grey = Rgb(0x74, 0x74, 0x74); // 4.6 on white, 3.7 on soft green
    let mut d = Document::from_text("x");
    d.body = vec![para_block(text("WWWWWW", Some(grey))), cells(&[(NAVY, text("WWWWWW", Some(Rgb::WHITE)))])];
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let o = on(PageLook::Light(LIGHT_PAPERS[1]));
    let img = render_page(&d, &l.pages[0], 2.0, &o);
    let whole = (0, 0, img.width, img.height);
    let ink = o.ink_text(grey, None);
    assert!(contrast(ink, LIGHT_PAPERS[1]) >= 4.5 && ink != grey);
    assert!(count(&img, whole, ink) > 100, "the letters are drawn in {ink:?}");
    assert_eq!(count(&img, whole, grey), 0);
    assert!(count(&img, whole, Rgb::WHITE) > 100, "white letters in the navy cell");
}

/// The examples of the design.
#[test]
fn known_colours_on_a_dark_page() {
    let dark = RenderOptions { dark: true, ..Default::default() };
    let near = |a: Rgb, b: Rgb| [(a.0, b.0), (a.1, b.1), (a.2, b.2)].iter().all(|(x, y)| x.abs_diff(*y) <= 4);
    assert_eq!(dark.ink_text(Rgb::BLACK, None), Rgb::WHITE);
    for (c, want) in [(Rgb(0, 0, 255), Rgb(0x93, 0x93, 0xFF)), (Rgb(0xC0, 0, 0), Rgb(0xFF, 0x6A, 0x6A))] {
        let got = dark.ink_text(c, None);
        assert!(near(got, want), "{c:?} becomes {got:?}, wanted about {want:?}");
    }
    assert_eq!(dark.ink_fill(NAVY), NAVY, "a navy header stays");
    assert_eq!(dark.ink_text(Rgb::WHITE, Some(NAVY)), Rgb::WHITE, "and its white letters");
    assert_eq!(dark.ink_fill(Rgb(0xF2, 0xF2, 0xF2)), Rgb(0x3D, 0x3D, 0x3D));
    assert_eq!(dark.ink_fill(Rgb::BLACK), Rgb::BLACK, "a black cell does not turn white");
    assert!(near(dark.ink_fill(Rgb(255, 255, 0)), Rgb(0x4A, 0x4A, 0x10)));
    let light = RenderOptions::default();
    for c in palette() {
        assert_eq!((light.ink_fill(c), light.ink_text(c, Some(NAVY)), light.ink_over(c, Back::Picture)), (c, c, c), "a light page changes nothing");
    }
}

/// Letters take their colour from the cell they are in, also in a turned one.
#[test]
fn letters_in_filled_cells_read() {
    for turn in [wordcraft_doc::props::TextDirection::Horizontal, wordcraft_doc::props::TextDirection::Down] {
        let mut d = Document::from_text("x");
        let mut row = cells(&[(NAVY, text("WWW", Some(Rgb::WHITE))), (Rgb(255, 255, 0), text("WWW", None)), (Rgb::BLACK, text("WWW", None))]);
        if let wordcraft_doc::Block::Table(t) = Arc::make_mut(&mut row) {
            for c in &mut t.rows[0].cells {
                c.props.text_direction = turn;
            }
        }
        d.body = vec![row, para_block(Paragraph::new())];
        let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
        let opts = RenderOptions { dark: true, ..Default::default() };
        let img = render_page(&d, &l.pages[0], 2.0, &opts);
        let fills: Vec<(wordcraft_geom::Rect, Rgb)> = l.pages[0]
            .items
            .iter()
            .filter_map(|i| if let wordcraft_layout::Placed::Fill { rect, color } = i { Some((*rect, *color)) } else { None })
            .collect();
        assert_eq!(fills.len(), 3, "{turn:?}");
        for (r, c) in fills {
            let b = ((r.x * 2.0) as u32 + 4, (r.y * 2.0) as u32 + 4, (r.right() * 2.0) as u32 - 4, (r.bottom() * 2.0) as u32 - 4);
            assert!(count(&img, b, opts.ink_fill(c)) > 500, "{turn:?} {c:?}: the cell's own fill");
            assert!(count(&img, b, Rgb::WHITE) > 40, "{turn:?} {c:?}: white letters, {}", count(&img, b, Rgb::WHITE));
        }
    }
}

/// Black letters over a bright photo stay black; beside it, in the same line, they are white.
#[test]
fn letters_over_a_photo_keep_their_colour() {
    let mut d = Document::from_text("x");
    let mut p = text("WWWWWWWWWWWWWWWW", Some(Rgb::BLACK));
    let photo = png(20, 20, |_, _| [240, 230, 200, 255]);
    let o = picture(&mut d, photo, (150.0, 200.0), at_page(Wrap::BehindText, 0.0, 40.0));
    p.insert_object(0, o, &Default::default()).unwrap();
    d.body = vec![para_block(p)];
    let img = shot(&d, 2.0, true);
    let (over, beside) = ((150, 130, 290, 220), (320, 130, 600, 220));
    assert!(count(&img, over, Rgb::BLACK) > 100, "black on the photo: {}", count(&img, over, Rgb::BLACK));
    assert_eq!(count(&img, over, Rgb::WHITE), 0, "no white letters on the photo");
    assert!(count(&img, beside, Rgb::WHITE) > 100, "white on the dark page: {}", count(&img, beside, Rgb::WHITE));
    assert_eq!(rgb(img.pixel(20, 350)), Rgb(240, 230, 200), "the photo keeps its colours");
}

/// A see-through graph of black lines gets white behind it; a bright see-through logo and a photo
/// don't, and letters over the logo's clear part follow the page.
#[test]
fn a_black_see_through_picture_is_drawn_on_white() {
    let page = |bytes: Vec<u8>, dark: bool| {
        let mut d = Document::from_text("x");
        let mut p = text("WWWWWWWW", None);
        let o = picture(&mut d, bytes, (200.0, 200.0), at_page(Wrap::BehindText, 72.0, 60.0));
        p.insert_object(0, o, &Default::default()).unwrap();
        d.body = vec![para_block(p)];
        shot(&d, 1.0, dark)
    };
    let paper = Rgb(DARK_PAPER, DARK_PAPER, DARK_PAPER);
    let lines = |c: [u8; 4]| png(100, 100, move |x, _| if x % 10 < 2 { c } else { [0, 0, 0, 0] });
    let below = (80, 150, 260, 250); // on the picture, under the text
    let letters = (76, 74, 200, 100);
    let black = page(lines([0, 0, 0, 255]), true);
    assert!(count(&black, below, Rgb::WHITE) > 5000, "white behind the lines");
    assert_eq!(count(&black, below, paper), 0);
    assert!(count(&black, letters, paper) < 20, "only the soft edges of black letters");
    let bright = page(lines([255, 220, 0, 255]), true);
    assert!(count(&bright, below, paper) > 5000, "a bright one stands on the page");
    assert!(count(&bright, letters, Rgb::WHITE) > 20, "letters over its clear part are white");
    let photo = page(png(100, 100, |_, _| [20, 20, 20, 255]), true);
    assert_eq!(count(&photo, below, Rgb(20, 20, 20)), 180 * 100, "a dark photo is left alone");
    assert!(count(&page(lines([0, 0, 0, 255]), false), below, Rgb::WHITE) > 5000, "light page: as ever");
}

/// An equation's bar is drawn like its letters, not like a background.
#[test]
fn an_equations_bar_is_drawn_like_its_letters() {
    let bar = [Draw::Fill { rect: wordcraft_geom::Rect::new(5.0, 5.0, 20.0, 4.0), color: Rgb::BLACK, alpha: 1.0, text_bg: false, ink: true }];
    let area = wordcraft_geom::Rect::new(0.0, 0.0, 30.0, 14.0);
    let at = |dark: bool| rgb(render_items(&Document::new(), &bar, area, 1.0, &RenderOptions { dark, ..Default::default() }).pixel(10, 7));
    assert_eq!((at(false), at(true)), (Rgb::BLACK, Rgb::WHITE));
}

/// The page drawn in tiles is the page drawn whole.
#[test]
fn tiles_match_the_whole_dark_page() {
    tiles_match(PageLook::Dark(Rgb(DARK_PAPER, DARK_PAPER, DARK_PAPER)));
}

#[test]
fn tiles_match_the_whole_page_on_a_light_paper() {
    tiles_match(PageLook::Light(LIGHT_PAPERS[1]));
}

fn tiles_match(look: PageLook) {
    let d = everything();
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let opts = on(look);
    let whole = render_page(&d, &l.pages[0], 1.0, &opts);
    let (tw, th) = (102, 99);
    for (tx, ty) in (0..6).flat_map(|x| (0..8).map(move |y| (x * tw, y * th))) {
        let tile = render_region(&d, &l.pages[0], tw, th, Affine::translate((-f64::from(tx), -f64::from(ty))), &opts);
        for (x, y) in (0..tw).flat_map(|x| (0..th).map(move |y| (x, y))) {
            let (a, b) = (tile.pixel(x, y), whole.pixel(tx + x, ty + y));
            assert!(a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2), "({}, {}): {a:?} in the tile, {b:?} whole", tx + x, ty + y);
        }
    }
}

/// The caret's background is the fill as drawn.
#[test]
fn the_caret_sees_the_fill_as_drawn() {
    let mut d = Document::from_text("x");
    d.body = vec![cells(&[(Rgb(255, 255, 0), text("Cell", None)), (NAVY, text("Cell", None))]), para_block(Paragraph::new())];
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let opts = RenderOptions { dark: true, ..Default::default() };
    for item in &l.pages[0].items {
        let wordcraft_layout::Placed::Fill { rect, color } = item else { continue };
        let bg = background_at(&d, &l.pages[0], &opts, rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        assert_eq!(bg, opts.ink_fill(*color));
        assert!(contrast(bg, Rgb::WHITE) >= 4.5);
    }
}

/// White is no colour of its own; another colour or a picture is.
#[test]
fn a_document_with_its_own_page() {
    let mut d = Document::new();
    assert!(!has_own_page(&d));
    d.settings.page_color = Some(Rgb::WHITE);
    assert!(!has_own_page(&d));
    d.settings.page_color = Some(Rgb(0xFF, 0xCC, 0));
    assert!(has_own_page(&d));
    d.settings.page_color = None;
    d.settings.page_picture = Some(wordcraft_doc::PagePicture { media: "a".into(), fill_type: "tile".into(), title: String::new() });
    assert!(has_own_page(&d));
}
