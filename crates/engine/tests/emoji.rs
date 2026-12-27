//! Card 625: an emoji is one glyph of one font in a box of a fixed size, so nothing on the page moves
//! when the colour emoji font arrives. A program of its own: the font list is one for the process,
//! and these tests need it without and then with the colour font.
use std::sync::{Arc, OnceLock};
use wordcraft_doc::connector::ShapeExtra;
use wordcraft_doc::graphic::{Graphic, GraphicItem, GraphicKind, TextAlign};
use wordcraft_doc::math::{Math, parse_linear};
use wordcraft_doc::numbering::Level;
use wordcraft_doc::para::ShapeKind;
use wordcraft_doc::props::{CharProps, NumRef, Rgb, TabAlign, TabLeader, TabStop};
use wordcraft_doc::section::NumFormat;
use wordcraft_doc::wordart::TextWarp;
use wordcraft_doc::{Block, Document, InlineObject, Paragraph, PartKind, Pos, Revision, RevisionKind, StoryRef, para_block};
use wordcraft_engine::{Selection, io};
use wordcraft_fonts::FontDb;
use wordcraft_layout::display::{DisplayOptions, Draw, page_display};
use wordcraft_layout::{LayoutCache, LayoutOptions, layout};

const COLOR: &[u8] = include_bytes!("../../fonts/tests/emoji/ColorEmojiTest.ttf");
const MONO: &[u8] = include_bytes!("../../fonts/tests/emoji/MonoEmojiTest.ttf");

const GRIN: &str = "\u{1F600}";
const TONE: &str = "\u{1F44D}\u{1F3FD}";
const CODER: &str = "\u{1F469}\u{200D}\u{1F4BB}";
const FLAG: &str = "\u{1F1EC}\u{1F1E7}";
const KEYCAP: &str = "1\u{FE0F}\u{20E3}";
const HEART: &str = "\u{2764}\u{FE0F}";
const FIREWORKS: &str = "\u{1F386}";
const ALL: [&str; 7] = [GRIN, TONE, CODER, FLAG, KEYCAP, HEART, FIREWORKS];
/// Signs the colour font has too, but which are text without U+FE0F.
const SIGNS: [&str; 4] = ["\u{1F5A5}", "\u{2600}", "\u{2764}", "1"];

/// One piece of drawn text: what it says, where, in which font and how.
#[derive(Clone, Debug, PartialEq)]
struct Piece {
    page: usize,
    text: String,
    at: (f32, f32),
    size: f32,
    family: String,
    color: Rgb,
    synthetic: bool,
}

fn drawn(d: &Document) -> Vec<Piece> {
    let l = layout(d, &mut LayoutCache::new(), &LayoutOptions::default());
    let mut out = Vec::new();
    for (page, p) in l.pages.iter().enumerate() {
        for it in page_display(d, p, &DisplayOptions::default()) {
            let Draw::Glyphs { face, size, glyphs, text, ranges, color, synth_bold, synth_italic, .. } = it else { continue };
            for (i, ((_, x, y), r)) in glyphs.iter().zip(&ranges).enumerate() {
                // An empty glyph of the same character (U+FE0F in a black-and-white font) is no piece.
                if i > 0 && ranges.get(i - 1) == Some(r) {
                    continue;
                }
                let text = text[r.clone()].to_string();
                out.push(Piece { page, text, at: (*x, *y), size, family: face.family.clone(), color, synthetic: synth_bold || synth_italic });
            }
        }
    }
    out
}

fn para(parts: &[(&str, CharProps)]) -> Arc<Block> {
    let mut p = Paragraph::default();
    for (t, props) in parts {
        p.insert_text(p.len(), t, props).unwrap();
    }
    para_block(p)
}

fn doc(blocks: Vec<Arc<Block>>) -> Document {
    let mut d = Document::from_text("x");
    d.body = blocks;
    d
}

fn props(size: f32, bold: bool, italic: bool) -> CharProps {
    CharProps { size: Some(size), bold: Some(bold), italic: Some(italic), ..Default::default() }
}

/// Words around every emoji in several sizes, long enough to break lines and pages; an emoji whose
/// parts have different formatting; signs that stay text.
fn mixed() -> Document {
    let mut blocks = Vec::new();
    for (i, e) in ALL.iter().cycle().take(70).enumerate() {
        let words = format!("The {i}th line says hello {e} to everybody {e}{e} and goes on for a while, so that it has to break somewhere {e}.");
        blocks.push(para(&[(&words, props([11.0, 16.0, 26.0][i % 3], i % 4 == 1, i % 4 == 2))]));
    }
    blocks.push(para(&[
        ("half \u{1F469}\u{200D}", props(12.0, true, false)),
        ("\u{1F4BB} and \u{1F1EC}", props(12.0, false, false)),
        ("\u{1F1E7} end", props(12.0, true, true)),
    ]));
    blocks.push(para(&[(&format!("signs {} end", SIGNS.concat()), CharProps::default())]));
    doc(blocks)
}

fn plain(text: &str) -> Document {
    doc(vec![para(&[(text, CharProps::default())])])
}

/// A picture for the font has no single glyph for: a face and a skin tone, and a chain nobody drew.
const IN_PARTS: [&str; 2] = ["\u{1F600}\u{1F3FD}", "\u{1F469}\u{200D}\u{1F4BB}\u{200D}\u{1F600}"];

/// What can stand beside an emoji or end inside one.
fn beside() -> Vec<Document> {
    let small = CharProps { small_caps: Some(true), ..Default::default() };
    let gone = CharProps { del: Some(0), ..Default::default() };
    let mut out: Vec<Document> = SIGNS[..3].iter().map(|s| plain(&format!("a{GRIN}{s} b {s}{GRIN}{s}"))).collect();
    out.push(plain(&format!("\u{5E9}\u{5DC}\u{5D5}\u{5DD} {GRIN}{CODER} \u{5E9}\u{5DC} {FLAG}\u{2764}")));
    out.push(doc(vec![para(&[("a\u{2600}\u{FE0F}b \u{2139}\u{FE0F} c", small)])]));
    let mut half = doc(vec![para(&[("a\u{1F469}\u{200D}", gone), ("\u{1F4BB} b", CharProps::default())])]);
    half.revisions = vec![Revision { kind: RevisionKind::Delete, author: "Ada".into(), ..Default::default() }];
    out.push(half);
    let mut p = Paragraph::with_text(&format!("a{CODER} b"), CharProps::default());
    p.insert_object(8, InlineObject::CommentEnd { id: 1 }, &Default::default()).unwrap();
    p.insert_object(0, InlineObject::CommentStart { id: 1 }, &Default::default()).unwrap();
    out.push(doc(vec![para_block(p)]));
    out
}

/// `d` with a text box of `blocks`, its text bent as WordArt.
fn bent(mut d: Document, blocks: Vec<Arc<Block>>) -> Document {
    let story = d.add_part(PartKind::TextBox, blocks);
    let shape = InlineObject::Shape {
        kind: ShapeKind::TextBox,
        w: 300.0,
        h: 60.0,
        fill: None,
        stroke: None,
        stroke_width: 0.0,
        float: Default::default(),
        story: Some(story),
        freeform: None,
        effects: Default::default(),
        extra: ShapeExtra { warp: TextWarp::new("textArchUp"), ..Default::default() },
    };
    d.insert_object(&Pos::body(0, 0), shape, &Default::default()).unwrap();
    d
}

/// The bent outlines of `d` that show something, and the runs of text they stand for: what each says and
/// how many glyphs it has. Those runs are drawn unseen, for a PDF's text.
fn bent_runs(d: &Document) -> (Vec<String>, Vec<(String, usize)>) {
    let l = layout(d, &mut LayoutCache::new(), &LayoutOptions::default());
    let (mut seen, mut runs) = (Vec::new(), Vec::new());
    for it in page_display(d, &l.pages[0], &DisplayOptions::default()) {
        match it {
            Draw::Art { path, .. } if !path.elements().is_empty() => seen.push(path.to_svg()),
            Draw::Glyphs { alpha, text, glyphs, .. } if alpha == 0.0 && (text.is_empty() || !text.trim().is_empty()) => {
                runs.push((text, glyphs.len()))
            }
            _ => {}
        }
    }
    (seen, runs)
}

/// `d` with a list whose label is `label`, and a paragraph that is in it.
fn listed(label: &str, format: NumFormat) -> (Document, Arc<Block>) {
    let mut d = Document::from_text("x");
    let level = Level { text: label.into(), format, ..Default::default() };
    let num = Arc::make_mut(&mut d.numbering).try_add_levels(None, vec![level]).unwrap();
    let mut p = Paragraph::with_text("item", CharProps::default());
    p.props.numbering = Some(NumRef { num, level: 0 });
    (d, para_block(p))
}

/// An emoji the black and white font has and one it lacks, bent: as a word and as a list's bullet. Its
/// outlines, and how many there should be.
fn bent_emoji() -> Vec<(Vec<String>, usize)> {
    let word = |e| bent(Document::from_text("x"), vec![para(&[(e, CharProps::default())])]);
    let bullet = |e| {
        let (d, item) = listed(e, NumFormat::Bullet);
        bent(d, vec![item])
    };
    [(word(GRIN), 1), (word(FIREWORKS), 1), (bullet(GRIN), 2), (bullet(FIREWORKS), 2)].map(|(d, n)| (bent_runs(&d).0, n)).into()
}

/// [`bent_emoji`] without the colour font.
fn bent_before() -> &'static Vec<(Vec<String>, usize)> {
    static BENT: OnceLock<Vec<(Vec<String>, usize)>> = OnceLock::new();
    BENT.get_or_init(bent_emoji)
}

/// Text in drawings, which keeps its black and white signs: a chart's label, an equation, bent WordArt.
fn drawings() -> Vec<String> {
    let text = format!("Sun \u{2600} {GRIN} {HEART} {CODER} \u{2764}");
    let label = GraphicItem::Text {
        rect: [0.0, 100.0, 216.0, 20.0],
        text: text.clone(),
        size: 10.0,
        color: Rgb::BLACK,
        bold: false,
        align: TextAlign::Center,
        font: None,
    };
    let graphic = Arc::new(Graphic { kind: GraphicKind::Chart, items: vec![label], ..Default::default() });
    let chart = InlineObject::Graphic { w: 216.0, h: 144.0, alt: String::new(), float: Default::default(), graphic };
    let math = Math { nodes: parse_linear("\u{2600}+\u{1F600}=2"), ..Default::default() };
    let equation = InlineObject::Equation { linear: "\u{2600}+\u{1F600}=2".into(), display: false, math };
    let art = bent(Document::from_text("x"), vec![para(&[(&text, CharProps::default())])]);
    let (chart, equation) = [chart, equation]
        .map(|o| {
            let mut d = Document::from_text("x");
            d.insert_object(&Pos::body(0, 0), o, &Default::default()).unwrap();
            d
        })
        .into();
    [chart, equation, art]
        .into_iter()
        .map(|d| {
            let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
            let mut all = String::new();
            for it in page_display(&d, &l.pages[0], &DisplayOptions::default()) {
                match it {
                    // Unseen: there for a PDF's text.
                    Draw::Glyphs { alpha, .. } if alpha == 0.0 => {}
                    Draw::Art { path, .. } => all += &path.to_svg(),
                    other => all += &format!("{other:?}\n"),
                }
            }
            assert!(all.len() > 100, "{all}");
            all
        })
        .collect()
}

fn without_colour() -> &'static Vec<Piece> {
    &both().0
}

/// [`beside`] and [`drawings`] without the colour font.
fn others() -> &'static (Vec<Vec<Piece>>, Vec<String>) {
    static OTHERS: OnceLock<(Vec<Vec<Piece>>, Vec<String>)> = OnceLock::new();
    OTHERS.get_or_init(|| (beside().iter().map(drawn).collect(), drawings()))
}

/// The pieces while the colour font is on its way, and when it can't be had.
fn both() -> &'static (Vec<Piece>, Vec<Piece>) {
    static BEFORE: OnceLock<(Vec<Piece>, Vec<Piece>)> = OnceLock::new();
    BEFORE.get_or_init(|| {
        let db = FontDb::global();
        db.set_system_fallback(false);
        assert_eq!(db.add_document_fonts(vec![(MONO.to_vec(), "Noto Emoji".into())]), 1);
        let _ = drawn(&doc(vec![para(&[("Plain words, \u{2122} and 1 2 3 \u{2600}", CharProps::default())])]));
        assert!(!wordcraft_fonts::emoji::emoji_met(), "a document without emoji doesn't ask for the colour font");
        let before = drawn(&mixed());
        assert!(wordcraft_fonts::emoji::emoji_met(), "a document with emoji does");
        assert!(db.color_emoji().is_none());
        let laid_out = db.generation();
        db.set_color_emoji_missing(true);
        assert!(db.generation() > laid_out, "open pages are laid out again");
        let missing = drawn(&mixed());
        db.set_color_emoji_missing(false);
        assert_eq!(drawn(&mixed()), before);
        others();
        bent_before();
        (before, missing)
    })
}

fn colour() {
    static ADDED: OnceLock<()> = OnceLock::new();
    without_colour();
    ADDED.get_or_init(|| {
        assert_eq!(FontDb::global().add_document_fonts(vec![(COLOR.to_vec(), "Noto Color Emoji".into())]), 1);
        assert!(FontDb::global().color_emoji().is_some());
    });
}

/// A sign after an emoji must not go on in the emoji's font; an emoji cut in two by a tracked deletion or
/// a comment, one in small caps and one in right-to-left text stay where they are too.
#[test]
fn what_stands_beside_an_emoji_stays_as_it_was() {
    without_colour();
    colour();
    for (d, before) in beside().iter().zip(&others().0) {
        let after = drawn(d);
        assert_eq!(before.len(), after.len(), "as many pieces: {before:#?} {after:#?}");
        for (b, a) in before.iter().zip(&after) {
            if is_emoji(b) {
                assert!(b.text == a.text && (b.at.0 - a.at.0).abs() < b.size, "{b:?} {a:?}");
            } else {
                assert_eq!(b, a);
            }
            assert!(is_emoji(a) || a.family != "Noto Color Emoji", "{a:?}");
        }
    }
    let small = &others().0[4];
    assert_eq!(small.iter().filter(|p| p.text == "\u{2139}\u{FE0F}").count(), 1, "one sign, not split: {small:?}");
}

#[test]
fn text_in_drawings_keeps_its_signs() {
    without_colour();
    colour();
    for (b, a) in others().1.iter().zip(drawings()) {
        assert_eq!(*b, a);
    }
}

/// Runs that carry no text ranges (a list's number, the dots before a tab stop, a hyphen, an equation's
/// signs) are bent with the rest: every run that says something has its outline.
#[test]
fn numbers_leaders_hyphens_and_equations_are_drawn_in_bent_text() {
    without_colour();
    let (numbered, item) = listed("%1.", NumFormat::Decimal);
    let mut dots = Paragraph::with_text("a\tb", CharProps::default());
    dots.props.tabs = Some(vec![TabStop { pos: 150.0, align: TabAlign::Left, leader: TabLeader::Dot }]);
    let math = Math { nodes: parse_linear("(a/b)+\u{2211}=2"), ..Default::default() };
    let mut sum = Paragraph::default();
    sum.insert_object(0, InlineObject::Equation { linear: "(a/b)+\u{2211}=2".into(), display: false, math }, &Default::default()).unwrap();
    let mut long = Document::from_text("x");
    long.settings.auto_hyphenation = true;
    let words = para(&[("internationalization of characterization ".repeat(4).as_str(), props(16.0, false, false))]);
    let x = || Document::from_text("x");
    let all = [
        ("1.", bent(numbered, vec![item])),
        ("", bent(x(), vec![para_block(dots)])),
        ("", bent(x(), vec![para_block(sum)])),
        ("-", bent(long, vec![words])),
    ];
    for (says, d) in &all {
        let (seen, runs) = bent_runs(d);
        assert!(runs.iter().any(|r| r.0 == *says), "{says:?} is there: {runs:?}");
        assert_eq!(seen.len(), runs.len(), "each run has its outline: {runs:?}");
    }
}

/// Bent, an emoji is a black and white sign, or an empty box when no font has that; as a list's bullet too.
#[test]
fn a_bent_emoji_is_never_nothing() {
    without_colour();
    colour();
    for (before, after) in bent_before().iter().zip(bent_emoji()) {
        assert_eq!((before.0.len(), before.1), (before.1, after.1), "each run has its outline");
        assert_eq!(before.0, after.0, "the same signs when the colour font arrives");
    }
}

/// The parts stand beside each other and push on what follows, never over it.
#[test]
fn an_emoji_the_font_has_only_in_parts_covers_nothing() {
    colour();
    for e in IN_PARTS {
        let all = drawn(&doc(vec![para(&[(&format!("a{e}b"), props(20.0, false, false))])]));
        assert!(all.iter().any(|p| p.text == e && p.family == "Noto Color Emoji"), "{all:?}");
        let (first, last) = (all.first().unwrap(), all.last().unwrap());
        assert_eq!((first.text.as_str(), last.text.as_str()), ("a", "b"));
        let two = 2.0 * 20.0 * 1275.0 / 1024.0;
        assert!(last.at.0 - first.at.0 > two, "{e:?}: {all:?}");
    }
}

#[test]
fn an_emoji_with_a_mark_the_font_lacks_is_no_disc_for_good() {
    colour();
    let all = drawn(&plain(&format!("a{GRIN}\u{0301}b")));
    assert!(all.iter().all(|p| p.color != Rgb(0xB0, 0xB4, 0xBA)), "{all:?}");
}

#[test]
fn a_click_and_backspace_beside_an_emoji_take_it_whole() {
    colour();
    for e in ALL.into_iter().chain(IN_PARTS) {
        let d = plain(&format!("a{e}b"));
        let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
        let (left, right) = (Pos::body(0, 1), Pos::body(0, 1 + e.len()));
        let (a, b) = (l.caret(&left).unwrap(), l.caret(&right).unwrap());
        assert!(b.x > a.x + 5.0, "{e:?}");
        let at = |part: f32| l.hit(0, a.x + (b.x - a.x) * part, a.top + a.height / 2.0, StoryRef::Body).unwrap().off;
        assert_eq!((at(0.1), at(0.9)), (left.off, right.off), "{e:?}");
        let mut s = wordcraft_engine::Session::new(d);
        s.sel = Selection::caret(right);
        s.run("text.backspace", &serde_json::json!({})).unwrap();
        assert!(s.doc.plain_text(StoryRef::Body).starts_with('a'));
        s.run("edit.undo", &serde_json::json!({})).unwrap();
        assert_eq!(s.doc.plain_text(StoryRef::Body), format!("a{e}b"));
    }
}

/// A header, a comment (only when comments are printed), a tracked deletion (the same) and a list's label.
#[test]
fn a_pdf_is_asked_about_every_place_it_shows_an_emoji_in() {
    without_colour();
    let has = wordcraft_layout::emoji::document_has_emoji;
    let grin = |d: &mut Document, kind| d.add_part(kind, vec![para(&[(GRIN, CharProps::default())])]);
    let mut header = Document::from_text("x");
    header.last_section.headers.default = Some(grin(&mut header, PartKind::Header));
    assert!(has(&header, false));
    let mut comment = Document::from_text("x");
    let part = grin(&mut comment, PartKind::Comment);
    comment.comments.insert(1, wordcraft_doc::Comment { part, ..Default::default() });
    assert!(has(&comment, true) && !has(&comment, false));
    let mut deleted = Document::from_text("");
    deleted.revisions = vec![Revision { kind: RevisionKind::Delete, ..Default::default() }];
    let gone = CharProps { del: Some(0), ..Default::default() };
    deleted.para_mut(StoryRef::Body, &wordcraft_doc::Path::top(0)).unwrap().insert_text(0, GRIN, &gone).unwrap();
    assert!(has(&deleted, true) && !has(&deleted, false));
    let mut listed = Document::from_text("x");
    assert!(!has(&listed, true));
    let level = wordcraft_doc::numbering::Level { text: GRIN.into(), ..Default::default() };
    Arc::make_mut(&mut listed.numbering).abstracts.push(wordcraft_doc::numbering::AbstractNum { levels: vec![level], ..Default::default() });
    assert!(has(&listed, false));
}

fn is_emoji(p: &Piece) -> bool {
    wordcraft_fonts::emoji::is_emoji_cluster(&p.text)
}

#[test]
fn nothing_moves_when_the_colour_font_arrives() {
    let before = without_colour();
    colour();
    let after = drawn(&mixed());
    assert!(before.iter().any(|p| p.page > 0), "more than one page");
    assert_eq!(before.len(), after.len(), "as many pieces");
    for (b, a) in before.iter().zip(&after) {
        assert_eq!((b.page, &b.text, b.at.1), (a.page, &a.text, a.at.1));
        if is_emoji(b) {
            assert!((b.at.0 - a.at.0).abs() < b.size, "only inside its own box: {b:?} {a:?}");
        } else {
            assert_eq!(b, a, "other text stays exactly as it was");
        }
    }
}

#[test]
fn until_it_arrives_an_emoji_is_one_black_and_white_sign_or_a_grey_disc() {
    let before = without_colour();
    let of = |e: &str| before.iter().filter(|p| p.text == e).cloned().collect::<Vec<_>>();
    for e in ALL {
        assert_eq!(of(e).len(), 40, "{e:?} is drawn as one piece each time");
    }
    assert!(of(GRIN).iter().all(|p| p.family == "Noto Emoji" && p.color == Rgb::BLACK));
    for e in [TONE, CODER, FLAG, KEYCAP, FIREWORKS] {
        assert!(of(e).iter().all(|p| p.color == Rgb(0xB0, 0xB4, 0xBA)), "{e:?} is a grey disc");
    }
}

#[test]
fn without_a_colour_font_to_come_emoji_are_black_and_white_and_never_a_disc() {
    let missing = &both().1;
    assert!(missing.iter().all(|p| p.color != Rgb(0xB0, 0xB4, 0xBA)), "a disc");
    let grins = missing.iter().filter(|p| p.text == GRIN && p.family == "Noto Emoji" && p.color == Rgb::BLACK).count();
    assert_eq!(grins, 40);
}

#[test]
fn every_emoji_is_one_glyph_of_the_colour_font_with_the_same_width() {
    colour();
    for (bold, italic) in [(false, false), (true, false), (false, true)] {
        for e in ALL {
            let all = drawn(&doc(vec![para(&[(&format!("a{e}b"), props(20.0, bold, italic))])]));
            let [a, it, b] = all.as_slice() else { panic!("{e:?} in pieces: {all:?}") };
            assert_eq!((it.text.as_str(), it.family.as_str(), it.synthetic), (e, "Noto Color Emoji", false));
            let face = wordcraft_fonts::word::resolve(&Document::default().settings.minor_font, bold, italic).face;
            let a_width = face.advance(face.glyph_for('a')) as f32 * 20.0 / face.upem as f32;
            assert!((b.at.0 - a.at.0 - a_width - 20.0 * 1275.0 / 1024.0).abs() < 0.02, "{e:?}: {all:?}");
        }
    }
}

/// Decided 26 Dec: a sign that Unicode shows as text stays as it is today, unless U+FE0F follows.
#[test]
fn a_text_sign_becomes_colour_only_with_the_emoji_sign() {
    colour();
    for s in SIGNS {
        let text = drawn(&doc(vec![para(&[(s, CharProps::default())])]));
        assert!(text.iter().all(|p| p.family != "Noto Color Emoji"), "{s:?}: {text:?}");
    }
    for s in &SIGNS[..3] {
        let shown = drawn(&doc(vec![para(&[(&format!("{s}\u{FE0F}"), CharProps::default())])]));
        assert!(shown.iter().all(|p| p.family == "Noto Color Emoji"), "{s:?}: {shown:?}");
    }
}

/// Word files in and out keep the characters and get no font name for them.
#[test]
fn a_saved_file_has_the_same_emoji_and_no_emoji_font() {
    colour();
    let text = format!("so {} there", ALL.concat());
    let saved = io::save_bytes("x.docx", &doc(vec![para(&[(&text, CharProps::default())])])).unwrap();
    let back = io::open_bytes("x.docx", &saved).unwrap();
    let Some(Block::Para(p)) = back.body.first().map(|b| &**b) else { panic!("no paragraph") };
    assert_eq!(p.text, text);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(saved)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml).unwrap();
    assert!(!xml.contains("Emoji"), "{xml}");
}
