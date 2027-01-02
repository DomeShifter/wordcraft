//! StarDocs card 497: an image change, columns and the page can't be a suggestion. While
//! suggesting they are refused in words that say where they can be made, and leave no trace, also
//! on an image the person suggested a moment ago. What has a mark (an image put in, pasted,
//! deleted or copied) still works.

use std::sync::Arc;

use serde_json::{Value, json};
use wordcraft_doc::{Block, Document, InlineObject, Path, Pos, StoryRef};

use self::refused::{IMAGE, OBJECT, PAGE, why_not_a_suggestion};
use crate::cmd::table::NOT_A_SUGGESTION as TABLE;
use crate::{CommandSpec, Registry, Selection, Session};

/// Until there are refusals: nothing is refused.
mod refused {
    use super::{Session, Value};
    pub const IMAGE: &str = "This image change can't be a suggestion. Switch to Editing to make it.";
    pub const PAGE: &str = "Columns and page setup can't be a suggestion. Switch to Editing to change them.";
    pub const OBJECT: &str = "This change can't be a suggestion. Switch to Editing to make it.";
    pub fn is_refusal(said: &str) -> bool {
        [IMAGE, PAGE, OBJECT].contains(&said)
    }
    pub fn why_not_a_suggestion(_: &mut Session, _: &str, _: &Value) -> Option<&'static str> {
        None
    }
    pub fn reason(_: &mut Session, _: &str, _: &Value) -> Option<&'static str> {
        None
    }
}

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id} {v}: {e}"))
}

fn png(shade: u8) -> String {
    let img = image::RgbaImage::from_pixel(8, 8, image::Rgba([shade, 20, 30, 255]));
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    crate::cmd::insert::base64_encode(&png)
}

fn caret(s: &mut Session, block: u32, off: usize) {
    s.sel = Selection::caret(Pos { story: StoryRef::Body, path: Path(vec![block]), off });
}

/// Where the first image is, or the first drawing.
fn place(s: &Session) -> Pos {
    crate::cmd::objects::all_objects(s).swap_remove(0).0
}

fn select(s: &mut Session, pos: &Pos) {
    let end = Pos { off: pos.off + wordcraft_doc::para::OBJ.len_utf8(), ..pos.clone() };
    s.sel = Selection { anchor: pos.clone(), focus: end };
}

/// Two lines with an image between "Before " and " after" in the first, selected.
fn with_image(floats: bool) -> Session {
    let mut s = Session::new(Document::from_text("Before  after\nSecond line"));
    s.view.proofing = false;
    s.author = "Ana".into();
    caret(&mut s, 0, 7);
    run(&mut s, "insert.picture", json!({"data": png(10), "width": 100}));
    let at = place(&s);
    select(&mut s, &at);
    if floats {
        run(&mut s, "arrange.wrap", json!({"wrap": "square"}));
        let at = place(&s);
        select(&mut s, &at);
    }
    s
}

fn suggesting(mut s: Session, author: &str) -> Session {
    s.author = author.into();
    s.doc.settings.track_changes = true;
    s
}

fn images(s: &Session) -> Vec<InlineObject> {
    crate::cmd::objects::all_objects(s).into_iter().map(|o| o.1).collect()
}

fn text(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}

/// Each change of the selected image in Docs, the ones of a floating image apart.
fn image_changes(floats: bool) -> Vec<(&'static str, Value)> {
    let mut v = vec![
        ("picture.size", json!({"width": 50})),
        ("picture.crop", json!({"left": 0.1})),
        ("picture.altText", json!({"text": "a shed"})),
        ("object.altText", json!({"text": "a shed"})),
        ("object.altText", json!({"decorative": true})),
        ("picture.corrections", json!({"brightness": 20})),
        ("picture.color", json!({"mode": "grayscale"})),
        ("picture.effects", json!({"effect": "blur"})),
        ("picture.transparency", json!({"percent": 30})),
        ("picture.change", json!({"data": png(200)})),
        ("picture.style", json!({"style": "simpleFrame"})),
        ("picture.border", json!({"color": "FF0000"})),
        ("arrange.rotate", json!({"direction": "right"})),
        ("arrange.rotation", json!({"degrees": 30})),
        ("arrange.wrap", json!({"wrap": "topAndBottom"})),
        ("arrange.bounds", json!({"width": 40, "height": 40})),
        ("arrange.bounds", json!({"x": 200, "y": 200})),
    ];
    if floats {
        v.extend([
            ("arrange.wrapText", json!({"side": "left"})),
            ("arrange.moveWithText", json!({"value": false})),
            ("arrange.position", json!({"preset": "bottomRight"})),
            ("arrange.align", json!({"value": "right"})),
            ("arrange.nudge", json!({"dx": 5})),
        ]);
    } else {
        v.push(("arrange.bounds", json!({"to": {"block": 1, "off": 3}})));
    }
    v
}

/// Each change of the page in Docs.
fn page_changes() -> Vec<(&'static str, Value)> {
    vec![
        ("layout.columns", json!({"count": 2})),
        ("layout.margins", json!({"left": 30})),
        ("layout.orientation", json!({"value": "landscape"})),
        ("layout.size", json!({"width": 400, "height": 500})),
        ("layout.applyPage", json!({"target": "document", "patch": {"left": 30}})),
        ("layout.verticalAlign", json!({"value": "center"})),
        ("layout.sectionRtl", json!({"value": true})),
        ("layout.textDirection", json!({"value": "down"})),
        ("layout.lineNumbers", json!({"value": "continuous"})),
        ("layout.hyphenation", json!({"value": true})),
        ("layout.differentFirstPage", json!({"value": true})),
        ("layout.differentOddEven", json!({"value": true})),
        ("layout.pageNumberFormat", json!({"start": 5})),
        ("design.pageColor", json!({"color": "FFEE00"})),
        ("design.pageBorders", json!({"kind": "box"})),
        ("design.watermark", json!({"text": "DRAFT"})),
    ]
}

/// The error is `why` alone, and the document, the selection, Undo, Redo, Repeat and a macro being
/// recorded are as they were. A front end that asks first gets the same words.
fn leaves_no_trace(s: &mut Session, id: &str, v: &Value, why: &str) {
    let sel = s.sel.clone();
    caret(s, 1, 0);
    run(s, "text.insert", json!({"text": "x"}));
    run(s, "edit.undo", json!({}));
    s.sel = sel;
    assert!(s.can_redo());
    s.recording = Some(("steps".into(), Vec::new()));
    let (doc, sel, undo, last, dirty) = (s.doc.clone(), s.sel.clone(), s.undo_depth(), s.last_command.clone(), s.dirty);
    let e = s.run(id, v).expect_err(&format!("{id} {v} was not refused"));
    assert_eq!(e.to_string(), why, "{id} {v}");
    assert!(s.doc.same_content(&doc), "{id} {v} changed the document");
    assert_eq!(s.sel, sel, "{id} {v} moved the selection");
    assert_eq!((s.undo_depth(), s.can_redo(), s.dirty), (undo, true, dirty), "{id} {v}");
    assert_eq!(s.last_command, last, "{id} {v} would be repeated");
    assert_eq!(s.recording.take().map(|r| r.1.len()), Some(0), "{id} {v} was recorded");
    assert_eq!(why_not_a_suggestion(s, id, v), Some(why), "{id} {v}, asked before");
}

#[test]
fn an_image_change_is_refused_while_suggesting_and_works_while_editing() {
    for floats in [false, true] {
        for (id, v) in image_changes(floats) {
            leaves_no_trace(&mut suggesting(with_image(floats), "Bo"), id, &v, IMAGE);
            let mut s = with_image(floats);
            let before = s.doc.clone();
            assert_eq!(why_not_a_suggestion(&mut s, id, &v), None, "{id} {v}");
            run(&mut s, id, v.clone());
            assert!(!s.doc.same_content(&before), "{id} {v} did nothing in Editing");
        }
    }
}

/// Also on an image the same person suggested a moment ago (decided by the owner).
#[test]
fn an_image_one_suggested_oneself_is_not_changed_either() {
    for (id, v) in image_changes(false) {
        let mut s = suggesting(Session::new(Document::from_text("Before  after\nSecond line")), "Bo");
        caret(&mut s, 0, 7);
        run(&mut s, "insert.picture", json!({"data": png(10), "width": 100}));
        let at = place(&s);
        select(&mut s, &at);
        leaves_no_trace(&mut s, id, &v, IMAGE);
    }
}

/// The other side of it: taking one's own suggested image away is taking the suggestion back.
#[test]
fn ones_own_suggested_image_can_be_deleted_cut_and_pasted_over() {
    let put = || {
        let mut s = suggesting(Session::new(Document::from_text("Before  after\nSecond line")), "Bo");
        caret(&mut s, 0, 7);
        run(&mut s, "insert.picture", json!({"data": png(10), "width": 100}));
        let at = place(&s);
        select(&mut s, &at);
        s
    };
    for (id, v) in [("text.delete", json!({})), ("text.backspace", json!({})), ("edit.cut", json!({})), ("text.insert", json!({"text": "word"}))] {
        let mut s = put();
        run(&mut s, id, v);
        assert!(images(&s).is_empty(), "{id}: one's own suggestion goes at once");
    }
    let mut s = put();
    run(&mut s, "edit.paste", json!({"text": "words instead"}));
    assert!(images(&s).is_empty() && text(&s).contains("words instead"), "{}", text(&s));
    run(&mut s, "review.rejectAll", json!({}));
    assert_eq!(text(&s), text(&Session::new(Document::from_text("Before  after\nSecond line"))));
}

#[test]
fn columns_and_page_setup_are_refused_while_suggesting_and_work_while_editing() {
    for (id, v) in page_changes() {
        let plain = || Session::new(Document::from_text("First line\nSecond line"));
        leaves_no_trace(&mut suggesting(plain(), "Bo"), id, &v, PAGE);
        let mut s = plain();
        let before = s.doc.clone();
        run(&mut s, id, v.clone());
        assert!(!s.doc.same_content(&before), "{id} {v} did nothing in Editing");
    }
}

/// A section break leaves no mark, so Reject couldn't take it back; the other breaks have one.
#[test]
fn a_section_break_is_refused_and_the_other_breaks_are_suggestions() {
    for kind in ["nextPage", "continuous", "evenPage", "oddPage"] {
        let mut s = suggesting(Session::new(Document::from_text("First line\nSecond line")), "Bo");
        leaves_no_trace(&mut s, "layout.break", &json!({"kind": kind}), OBJECT);
    }
    for v in [json!({}), json!({"kind": "page"}), json!({"kind": "column"}), json!({"kind": "textWrapping"})] {
        let mut s = suggesting(Session::new(Document::from_text("First line\nSecond line")), "Bo");
        let was = s.doc.body.clone();
        caret(&mut s, 0, 5);
        run(&mut s, "layout.break", v.clone());
        assert_ne!(s.doc.body, was, "{v}");
        run(&mut s, "review.rejectAll", json!({}));
        assert_eq!(text(&s), "First line\nSecond line", "{v}");
    }
}

/// Removing a header deletes at once, without a mark. Opening one and typing in it has marks.
#[test]
fn removing_a_header_is_refused_and_writing_one_is_not() {
    for (make, remove) in [("insert.createHeader", "insert.removeHeader"), ("insert.createFooter", "insert.removeFooter")] {
        let mut s = suggesting(Session::new(Document::from_text("First line\nSecond line")), "Bo");
        run(&mut s, make, json!({}));
        run(&mut s, "text.insert", json!({"text": "Kept"}));
        leaves_no_trace(&mut s, remove, &json!({}), OBJECT);
    }
}

/// In a table's cell it turns the cell, so the words are the table's.
#[test]
fn text_direction_in_a_cell_says_the_tables_words() {
    let mut s = Session::new(Document::from_text("First line\nSecond line"));
    caret(&mut s, 1, 0);
    run(&mut s, "insert.table", json!({"rows": 2, "cols": 2}));
    let at = s.doc.body.iter().position(|b| b.as_table().is_some()).unwrap() as u32;
    let mut s = suggesting(s, "Bo");
    s.sel = Selection::caret(Pos { story: StoryRef::Body, path: Path(vec![at, 0, 0, 0]), off: 0 });
    let e = s.run("layout.textDirection", &json!({"value": "down"})).unwrap_err();
    assert_eq!(e.to_string(), TABLE);
}

/// Drawings and charts are refused like images, in words that don't call them one.
#[test]
fn drawings_and_charts_are_refused_too() {
    for (insert, v, changes) in [
        ("insert.shape", json!({"kind": "ellipse"}), vec![("shape.fill", json!({"color": "FF0000"})), ("arrange.rotation", json!({"degrees": 30}))]),
        ("insert.textBox", json!({"text": "Box"}), vec![("shape.outline", json!({"color": "FF0000"})), ("shape.alignText", json!({"anchor": "ctr"}))]),
        ("insert.chart", json!({"type": "pie"}), vec![("chart.title", json!({"text": "Sheds"})), ("object.altText", json!({"text": "pie"}))]),
        ("insert.smartArt", json!({}), vec![("smartArt.addShape", json!({}))]),
        ("insert.canvas", json!({}), vec![("canvas.scale", json!({"factor": 0.5}))]),
    ] {
        for (id, change) in changes {
            let mut s = Session::new(Document::from_text("Before  after\nSecond line"));
            caret(&mut s, 0, 7);
            run(&mut s, insert, v.clone());
            let at = place(&s);
            select(&mut s, &at);
            leaves_no_trace(&mut suggesting(s, "Bo"), id, &change, OBJECT);
        }
    }
}

/// Word's own reason stays where a command can't run at all: an arrow key beside an image that
/// stands in the text moves the caret, and nothing selected is nothing selected.
#[test]
fn what_cant_run_at_all_says_its_own_reason() {
    let mut s = suggesting(with_image(false), "Bo");
    assert_eq!(why_not_a_suggestion(&mut s, "arrange.nudge", &json!({"dx": 5})), None);
    assert!(!refused::is_refusal(&s.run("arrange.nudge", &json!({"dx": 5})).unwrap_err().to_string()));
    caret(&mut s, 1, 3);
    assert_eq!(why_not_a_suggestion(&mut s, "picture.size", &json!({"width": 50})), None);
    assert!(!refused::is_refusal(&s.run("picture.size", &json!({"width": 50})).unwrap_err().to_string()));
    s.view.viewing = true;
    assert_eq!(why_not_a_suggestion(&mut s, "layout.columns", &json!({"count": 2})), None, "a reader is told nothing");
}

/// A document that only allows suggestions refuses them too, whatever its Track Changes says.
#[test]
fn a_document_that_only_allows_suggestions_refuses_them() {
    let mut s = with_image(false);
    s.doc.settings.protection = Some("trackedChanges".into());
    for (id, v, why) in [("picture.size", json!({"width": 50}), IMAGE), ("layout.columns", json!({"count": 2}), PAGE)] {
        assert_eq!(why_not_a_suggestion(&mut s, id, &v), Some(why));
        assert_eq!(s.run(id, &v).unwrap_err().to_string(), why);
    }
}

/// An image put in, pasted, deleted or cut is a suggestion, and Reject gives the old text back.
#[test]
fn an_image_that_comes_or_goes_is_a_suggestion() {
    let other = json!({"data": png(200), "width": 60});
    let cases: [(&str, &[(&str, Value)]); 6] = [
        ("put in beside it", &[("caret.docEnd", json!({})), ("insert.picture", other.clone())]),
        ("put in its place", &[("insert.picture", other)]),
        ("copied and pasted", &[("edit.copy", json!({})), ("caret.docEnd", json!({})), ("edit.paste", json!({}))]),
        ("cut and pasted", &[("edit.cut", json!({})), ("caret.docEnd", json!({})), ("edit.paste", json!({}))]),
        ("deleted", &[("text.delete", json!({}))]),
        ("pasted over", &[("edit.paste", json!({"text": "words"}))]),
    ];
    for floats in [false, true] {
        for (what, steps) in &cases {
            let first = with_image(floats);
            let was = (images(&first), text(&first));
            let mut s = suggesting(first, "Bo");
            for (id, v) in *steps {
                run(&mut s, id, v.clone());
            }
            assert!(images(&s).len() > 1 || what.contains("over") || *what == "deleted", "{what}: nothing came");
            assert_eq!(images(&s)[0], was.0[0], "{what}: Ana's image stays, as it was");
            run(&mut s, "review.rejectAll", json!({}));
            assert_eq!((images(&s), text(&s)), was, "{what}, floats: {floats}");
        }
    }
}

/// Ctrl+drag copies: the copy has a mark, in the text and floating, and the first one stays.
#[test]
fn a_copied_image_is_a_suggestion() {
    for (floats, to) in [(false, json!({"to": {"block": 1, "off": 3}})), (true, json!({"x": 250, "y": 300})), (false, json!({"x": 250, "y": 300}))] {
        let first = with_image(floats);
        let was = (images(&first), text(&first));
        let mut s = suggesting(first, "Bo");
        run(&mut s, "arrange.copyTo", to.clone());
        let all = crate::cmd::objects::all_objects(&s);
        assert_eq!(all.len(), 2, "{to}");
        let suggested = |at: &Pos| {
            let ins = s.doc.para(at.story, &at.path).unwrap().props_of_char(at.off).ins;
            ins.is_some_and(|r| s.doc.revisions[r as usize].author == "Bo")
        };
        assert_eq!(all.iter().filter(|o| suggested(&o.0)).count(), 1, "{to}: the copy, and only it");
        run(&mut s, "review.rejectAll", json!({}));
        assert_eq!((images(&s), text(&s)), was, "{to}");
    }
}

/// Words around an image are suggestions as ever: Enter before it, and typing beside it.
#[test]
fn enter_and_typing_beside_an_image_pass() {
    for floats in [false, true] {
        let first = with_image(floats);
        let was = (images(&first), text(&first));
        let at = place(&first);
        let mut s = suggesting(first, "Bo");
        caret(&mut s, 0, at.off);
        run(&mut s, "text.newParagraph", json!({}));
        run(&mut s, "text.insert", json!({"text": "more "}));
        caret(&mut s, 0, 0);
        run(&mut s, "text.newParagraph", json!({}));
        run(&mut s, "select.all", json!({}));
        run(&mut s, "format.bold", json!({}));
        assert_eq!(images(&s), was.0);
        run(&mut s, "review.rejectAll", json!({}));
        assert_eq!((images(&s), text(&s)), was);
    }
}

/// What a paste answers with when it left a section break out.
const LEFT_OUT: &str = "sectionBreakLeftOut";

/// Pasted text with a section break comes without it, and the paste says so.
#[test]
fn a_pasted_section_break_is_left_out_and_said() {
    let copied = || {
        let mut s = Session::new(Document::from_text("First line\nSecond line"));
        caret(&mut s, 1, 0);
        run(&mut s, "layout.break", json!({"kind": "nextPage"}));
        run(&mut s, "select.all", json!({}));
        run(&mut s, "edit.copy", json!({}));
        s.clipboard.clone()
    };
    let sections = |s: &Session| s.doc.body.iter().filter(|b| matches!(&***b, Block::Para(p) if p.section.is_some())).count();
    for (id, v) in [("edit.paste", json!({})), ("edit.pasteMerge", json!({})), ("edit.pasteSpecial", json!({"as": "formatted"}))] {
        for track in [false, true] {
            let mut s = Session::new(Document::from_text("Old words"));
            s.author = "Bo".into();
            s.doc.settings.track_changes = track;
            s.clipboard = copied();
            caret(&mut s, 0, 4);
            let said = run(&mut s, id, v.clone());
            assert_eq!(said.get(LEFT_OUT).is_some(), track, "{id}");
            assert_eq!(sections(&s), usize::from(!track), "{id}");
            assert!(text(&s).contains("Second line"), "{id}");
            if track {
                run(&mut s, "review.rejectAll", json!({}));
                assert_eq!(text(&s), "Old words", "{id}");
            }
        }
    }
    // Nothing was left out of this one, so nothing is said.
    let mut s = suggesting(Session::new(Document::from_text("Old words")), "Bo");
    let said = run(&mut s, "edit.paste", json!({"text": "plain"}));
    assert!(said.get(LEFT_OUT).is_none());
}

/// What was done in Editing goes and comes back while suggesting; Repeat is a new change.
#[test]
fn undo_and_redo_pass_and_repeat_is_refused() {
    for (id, v, why) in [("picture.size", json!({"width": 50}), IMAGE), ("layout.columns", json!({"count": 2}), PAGE)] {
        let mut s = with_image(false);
        let was = s.doc.clone();
        run(&mut s, id, v);
        let changed = s.doc.clone();
        s.doc.settings.track_changes = true;
        assert_eq!(s.run("edit.repeat", &json!({})).unwrap_err().to_string(), why);
        run(&mut s, "edit.undo", json!({}));
        assert_eq!((&s.doc.body, &s.doc.last_section), (&was.body, &was.last_section), "{id}");
        s.doc.settings.track_changes = true;
        run(&mut s, "edit.redo", json!({}));
        assert_eq!((&s.doc.body, &s.doc.last_section), (&changed.body, &changed.last_section), "{id}");
    }
}

/// A refused step of a drag is not the start of a group: the next typing is its own undo step.
#[test]
fn a_refused_drag_leaves_no_join_behind() {
    let mut s = suggesting(Session::new(Document::from_text("First line")), "Bo");
    caret(&mut s, 0, 0);
    run(&mut s, "text.insert", json!({"text": "one "}));
    run(&mut s, "caret.docEnd", json!({}));
    s.join_next_undo();
    assert!(why_not_a_suggestion(&mut s, "layout.margins", &json!({"left": 30})).is_some());
    run(&mut s, "text.insert", json!({"text": " two"}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s), "one First line");
}

/// The net: commands of a name nobody thought of, which change an image or the page all the same.
#[test]
fn a_command_nobody_listed_is_caught_afterwards() {
    fn narrower(s: &mut Session, _: &Value) -> crate::CmdResult {
        let at = place(s);
        let p = s.doc.para_mut(at.story, &at.path)?;
        if let Some(InlineObject::Image { w, .. } | InlineObject::Shape { w, .. }) = p.object_at_mut(at.off) {
            *w /= 2.0;
        }
        p.touch();
        crate::cmd::sel_result(s)
    }
    fn two_columns(s: &mut Session, _: &Value) -> crate::CmdResult {
        s.doc.last_section.columns.count = 2;
        crate::cmd::sel_result(s)
    }
    fn page_colour(s: &mut Session, _: &Value) -> crate::CmdResult {
        s.doc.settings.page_color = wordcraft_doc::props::Rgb::parse("FFEE00");
        crate::cmd::sel_result(s)
    }
    let add = |s: &mut Session| {
        let mut all = s.registry.all().to_vec();
        all.extend([
            CommandSpec::new("test.narrower", "Narrower", "Test", narrower),
            CommandSpec::new("test.twoColumns", "Two Columns", "Test", two_columns),
            CommandSpec::new("test.pageColour", "Page Colour", "Test", page_colour),
        ]);
        s.registry = Arc::new(Registry::new(all));
    };
    for (id, why) in [("test.narrower", IMAGE), ("test.twoColumns", PAGE), ("test.pageColour", PAGE)] {
        let mut s = with_image(false);
        add(&mut s);
        let mut editing = with_image(false);
        add(&mut editing);
        run(&mut editing, id, json!({}));
        let mut s = suggesting(s, "Bo");
        let (doc, undo) = (s.doc.clone(), s.undo_depth());
        assert_eq!(s.run(id, &json!({})).unwrap_err().to_string(), why, "{id}");
        assert!(s.doc.same_content(&doc), "{id} left something");
        assert_eq!(s.undo_depth(), undo, "{id}");
    }
}

/// The families in which every command that changes the document is refused.
const FAMILIES: &[&str] = &["picture", "arrange", "object", "shape", "chart", "smartArt", "wordArt", "canvas", "draw", "layout"];
/// The families whose changes are words, looks or settings. The net is behind them.
const ELSEWHERE: &[&str] = &[
    "caret", "developer", "document", "edit", "equation", "fields", "file", "font", "format", "hf", "link", "list", "mailings", "outline", "para",
    "proof", "readAloud", "references", "review", "select", "styles", "text", "tools", "view",
];
/// What stays allowed in `design` and `insert`.
const ALLOWED: &[&str] = &[
    "design.effects",
    "design.paragraphSpacing",
    "design.scaleFontSizes",
    "design.styleSet",
    "design.theme",
    "design.themeColors",
    "design.themeFonts",
    "insert.autoText",
    "insert.blankPage",
    "insert.bookmark",
    "insert.canvas",
    "insert.chart",
    "insert.coverPage",
    "insert.createFooter",
    "insert.createHeader",
    "insert.crossReference",
    "insert.dateField",
    "insert.dateTime",
    "insert.deleteBookmark",
    "insert.docProperty",
    "insert.dropCap",
    "insert.equation",
    "insert.field",
    "insert.footer",
    "insert.header",
    "insert.horizontalLine",
    "insert.icon",
    "insert.link",
    "insert.object",
    "insert.pageBreak",
    "insert.pageField",
    "insert.pageNumber",
    "insert.picture",
    "insert.quickParts",
    "insert.removeEmptyHeaders",
    "insert.removeLink",
    "insert.shape",
    "insert.signatureLine",
    "insert.smartArt",
    "insert.spreadsheet",
    "insert.symbol",
    "insert.table",
    "insert.textBox",
    "insert.textFromFile",
    "insert.timeField",
    "insert.wordArt",
];

/// A new command that changes the document has to say on which side it stands.
#[test]
fn every_command_is_on_one_side() {
    let mut s = suggesting(with_image(false), "Bo");
    let all: Vec<&str> = s.registry.all().iter().filter(|c| c.mutates).map(|c| c.id).collect();
    let mut wrong = Vec::new();
    for id in all {
        let family = id.split('.').next().unwrap();
        let refuses = refused::reason(&mut s, id, &json!({})).is_some();
        let right = match family {
            "table" => true, // `table_refused.rs` has them.
            _ if matches!(id, "layout.break" | "arrange.copyTo") || ALLOWED.contains(&id) => !refuses,
            _ if FAMILIES.contains(&family) || matches!(family, "design" | "insert") => refuses,
            _ => ELSEWHERE.contains(&family) && !refuses,
        };
        if !right {
            wrong.push(id);
        }
    }
    assert!(wrong.is_empty(), "say in cmd/refused.rs and here whether these can be a suggestion: {wrong:?}");
}
