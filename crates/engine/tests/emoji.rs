//! Card 625: an emoji is one glyph of one font in a box of a fixed size, so nothing on the page moves
//! when the colour emoji font arrives. A program of its own: the font list is one for the process,
//! and these tests need it without and then with the colour font.
use std::sync::{Arc, OnceLock};
use wordcraft_doc::props::{CharProps, Rgb};
use wordcraft_doc::{Block, Document, Paragraph, para_block};
use wordcraft_engine::io;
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

fn without_colour() -> &'static Vec<Piece> {
    &both().0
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
