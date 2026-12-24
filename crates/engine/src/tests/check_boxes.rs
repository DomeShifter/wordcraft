//! Check box controls are drawn by the page, not by a font (StarDocs 0063).

use serde_json::json;
use wordcraft_doc::control::ControlKind;
use wordcraft_doc::props::Rgb;
use wordcraft_doc::{InlineObject, StoryRef};
use wordcraft_layout::display::{DisplayOptions, Draw, page_display};

use crate::Session;

/// A paragraph "A☐B" whose check box control is `kind`, in text of `size` points.
fn with_box(kind: ControlKind, size: f32) -> Session {
    let mut s = Session::new(wordcraft_doc::Document::new());
    run(&mut s, "format.size", json!({ "size": size }));
    run(&mut s, "text.insert", json!({"text": "A"}));
    run(&mut s, "developer.checkBox", json!({"tag": "b"}));
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "text.insert", json!({"text": "B"}));
    let path = s.doc.para_paths(StoryRef::Body)[0].clone();
    let p = s.doc.para_mut(StoryRef::Body, &path).unwrap();
    for o in p.objects.iter_mut() {
        if let InlineObject::ControlStart { control } = o {
            control.kind = kind.clone();
        }
    }
    // Ticked and unticked again, so the text has the control's own symbol.
    tick(&mut s, true);
    tick(&mut s, false);
    s
}

fn run(s: &mut Session, id: &str, v: serde_json::Value) {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"));
}

fn tick(s: &mut Session, value: bool) {
    run(s, "developer.toggleCheckBox", json!({"control": "b", "value": value}));
}

fn symbols(checked: (char, &str), unchecked: (char, &str)) -> ControlKind {
    ControlKind::CheckBox {
        checked: false,
        checked_char: checked.0,
        checked_font: checked.1.into(),
        unchecked_char: unchecked.0,
        unchecked_font: unchecked.1.into(),
    }
}

fn draws(s: &mut Session) -> Vec<Draw> {
    let l = s.layout();
    page_display(&s.doc, &l.pages[0], &DisplayOptions::default())
}

/// The boxes drawn: left, top, side, ticked, colour.
fn boxes(s: &mut Session) -> Vec<([f32; 3], bool, Rgb)> {
    let one = |d: &Draw| match d {
        Draw::CheckBox { rect, checked, color, .. } => {
            assert!((rect.w - rect.h).abs() < 1e-4, "a square");
            Some(([rect.x, rect.y, rect.w], *checked, *color))
        }
        _ => None,
    };
    draws(s).iter().filter_map(one).collect()
}

/// Where the "B" after the box starts, and its baseline.
fn after(s: &mut Session) -> (f32, f32) {
    let find = |d: &Draw| match d {
        Draw::Glyphs { glyphs, text, ranges, .. } => {
            let k = ranges.iter().position(|r| text.get(r.clone()) == Some("B"))?;
            glyphs.get(k).map(|g| (g.1, g.2))
        }
        _ => None,
    };
    draws(s).iter().find_map(find).expect("the B is drawn")
}

fn no_missing_glyph(s: &mut Session) {
    let l = s.layout();
    let m = l.missing_glyphs(&s.doc, &DisplayOptions::default(), None);
    assert!(m.chars.is_empty(), "drawn as a missing character: {:?}", m.chars);
}

#[test]
fn a_box_is_the_same_ticked_and_unticked_at_every_size() {
    let mut sides = Vec::new();
    for size in [8.0, 11.0, 36.0] {
        let mut s = with_box(ControlKind::check_box(), size);
        let (empty, b) = (boxes(&mut s), after(&mut s));
        assert_eq!(empty.len(), 1, "one box at {size}");
        assert!(!empty[0].1);
        tick(&mut s, true);
        let ticked = boxes(&mut s);
        assert_eq!((ticked.len(), ticked[0].1), (1, true));
        assert_eq!(ticked[0].0, empty[0].0, "size and place at {size}");
        assert_eq!(after(&mut s), b, "nothing after it or on its line moves at {size}");
        assert!(empty[0].0[0] + empty[0].0[2] <= b.0, "the box ends before the next letter");
        no_missing_glyph(&mut s);
        sides.push(empty[0].0[2] / size);
    }
    assert!(sides.iter().all(|r| (r - sides[0]).abs() < 1e-3), "in step with the text: {sides:?}");
}

#[test]
fn the_document_keeps_words_symbols() {
    let mut s = with_box(ControlKind::check_box(), 11.0);
    tick(&mut s, true);
    let text = |s: &Session| s.doc.plain_text(StoryRef::Body);
    assert_eq!(text(&s), "A\u{2612}B");
    let bytes = crate::io::save_bytes("c.docx", &s.doc).unwrap();
    let mut back = Session::new(crate::io::open_bytes("c.docx", &bytes).unwrap());
    assert_eq!(text(&back), "A\u{2612}B");
    assert_eq!(boxes(&mut back).len(), 1);
    tick(&mut back, false);
    assert_eq!(text(&back), "A\u{2610}B");
}

/// A PDF takes its words from the glyphs. The box's own glyph is not a space's (every space in the
/// file would then read as a box), is not seen, and stands where the box does among the words.
#[test]
fn a_pdf_reads_the_box_once_and_in_its_place() {
    let mut s = with_box(ControlKind::check_box(), 11.0);
    run(&mut s, "text.insert", json!({"text": " C D"}));
    tick(&mut s, true);
    let (mut all, mut hidden) = (String::new(), Vec::new());
    for d in draws(&mut s) {
        let Draw::Glyphs { face, glyphs, text, alpha, .. } = d else { continue };
        if text == "\u{2612}" {
            hidden.push(alpha);
            assert!(glyphs.iter().all(|g| g.0 != 0 && g.0 != face.glyph_for(' ')));
        } else {
            assert!(!text.contains('\u{2612}'), "in a run of its own: {text}");
        }
        all.push_str(&text);
    }
    assert_eq!(all, "A\u{2612}B C D");
    assert_eq!(hidden, [0.0]);
}

#[test]
fn a_box_follows_the_texts_colour() {
    let mut s = with_box(ControlKind::check_box(), 11.0);
    run(&mut s, "select.all", json!({}));
    run(&mut s, "format.color", json!({"color": "C00000"}));
    assert_eq!(boxes(&mut s)[0].2, Rgb(0xC0, 0, 0));
    tick(&mut s, true);
    assert_eq!(boxes(&mut s)[0].2, Rgb(0xC0, 0, 0));
}

#[test]
fn a_done_items_box_is_as_grey_as_its_text() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    run(&mut s, "text.insert", json!({"text": "Milk"}));
    run(&mut s, "list.checklist", json!({}));
    assert_eq!(boxes(&mut s)[0].2, Rgb::BLACK);
    for (value, want) in [(true, Rgb(0x80, 0x80, 0x80)), (false, Rgb::BLACK)] {
        run(&mut s, "developer.toggleCheckBox", json!({"control": crate::cmd::checklist::TAG, "value": value}));
        let b = boxes(&mut s);
        assert_eq!((b.len(), b[0].1, b[0].2), (1, value, want));
    }
}

/// Word lets a control have symbols and fonts of its own.
#[test]
fn a_controls_own_symbols_show_something_sensible() {
    // Boxes, in a font for each state (Word's MS Gothic) or in Wingdings' codes: the drawn box.
    for kind in [
        symbols(('\u{2612}', "MS Gothic"), ('\u{2610}', "Segoe UI Symbol")),
        symbols(('\u{F0FE}', "Wingdings"), ('\u{F0A8}', "Wingdings")),
        // No font here has these: the drawn box again.
        symbols(('\u{E123}', "No Such Font"), ('\u{E124}', "No Such Font")),
        symbols(('\u{10FFFD}', ""), ('o', "")),
    ] {
        let mut s = with_box(kind.clone(), 11.0);
        let (empty, b) = (boxes(&mut s), after(&mut s));
        no_missing_glyph(&mut s);
        tick(&mut s, true);
        let ticked = boxes(&mut s);
        assert_eq!((empty.len(), ticked.len()), (1, 1), "{kind:?}");
        assert_eq!((empty[0].0, b), (ticked[0].0, after(&mut s)), "{kind:?}");
        no_missing_glyph(&mut s);
    }
    // Letters the fonts do have stay as chosen.
    let mut s = with_box(symbols(('x', ""), ('o', "")), 11.0);
    for value in [false, true] {
        tick(&mut s, value);
        assert!(boxes(&mut s).is_empty());
        no_missing_glyph(&mut s);
    }
}

/// The same characters outside a check box control are text, as before.
#[test]
fn a_ballot_box_typed_as_text_is_not_a_control() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    run(&mut s, "text.insert", json!({"text": "\u{2610}"}));
    assert!(boxes(&mut s).is_empty());
}
