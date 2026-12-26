//! StarDocs 0078: what a command puts in at the caret is new text of whoever puts it in. While Suggesting it is that
//! person's tracked insertion, as typed text is; it never takes over the strike or the insertion it stands beside.

use serde_json::{Value, json};
use wordcraft_doc::para::OBJ;
use wordcraft_doc::{CharProps, Document, Paragraph, Path, StoryRef};

use crate::Session;

const TEXT: &str = "Keep gone end.";
const SITE: &str = "https://site.example/";

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// The same document in a session of its own.
fn copy(s: &Session) -> Session {
    Session::new(s.doc.clone())
}

fn first(doc: &Document) -> &Paragraph {
    doc.para(StoryRef::Body, &Path::top(0)).unwrap()
}

fn select(s: &mut Session, from: usize, to: usize) {
    run(s, "select.range", json!({"anchor": {"block": 0, "off": from}, "focus": {"block": 0, "off": to}}));
}

/// `text` with the bytes `struck` deleted by Ada while suggesting; then Bob has it, `suggesting` or not.
fn struck(text: &str, struck: (usize, usize), suggesting: bool) -> Session {
    let mut s = Session::new(Document::from_text(text));
    s.author = "Ada".into();
    run(&mut s, "review.trackChanges", json!({"value": true}));
    select(&mut s, struck.0, struck.1);
    run(&mut s, "text.delete", json!({}));
    assert_eq!(first(&s.doc).text, text, "a suggested deletion is still there");
    s.author = "Bob".into();
    run(&mut s, "review.trackChanges", json!({"value": suggesting}));
    s
}

fn png() -> String {
    let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([10, 20, 30, 255]));
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    crate::cmd::insert::base64_encode(&png)
}

/// Every command that puts one thing in the line at the caret.
fn commands() -> Vec<(&'static str, Value)> {
    vec![
        ("text.insert", json!({"text": "Typed"})),
        ("insert.link", json!({"url": SITE, "text": "Site"})),
        ("insert.link", json!({"top": true})),
        ("insert.picture", json!({"data": png()})),
        ("insert.icon", json!({"id": wordcraft_render::icon_lib::search("", None)[0].id})),
        ("insert.symbol", json!({"char": "Ω"})),
        ("insert.symbol", json!({"char": "\u{F0A8}", "font": "Wingdings"})),
        ("insert.shape", json!({"kind": "ellipse"})),
        ("insert.textBox", json!({"text": "Box"})),
        ("insert.wordArt", json!({"text": "Art"})),
        ("insert.canvas", json!({})),
        ("insert.chart", json!({"type": "pie"})),
        ("insert.smartArt", json!({})),
        ("insert.equation", json!({"linear": "a+b", "edit": false})),
        ("insert.field", json!({"instr": "AUTHOR", "result": "Ada"})),
        ("insert.pageNumber", json!({"position": "current"})),
        ("insert.dateTime", json!({"format": "yyyy", "update": true})),
        ("insert.dateTime", json!({"format": "yyyy"})),
        ("insert.docProperty", json!({"name": "Title"})),
        ("insert.crossReference", json!({"to": "bookmark", "target": "Mark"})),
        ("references.citation", json!({"source": {"tag": "Doe26", "title": "Sheds"}})),
        ("mailings.greetingLine", json!({})),
        ("format.enclose", json!({"shape": "circle", "text": "A"})),
    ]
}

/// What `now` has in one place that `before` has not.
fn added<'a>(before: &str, now: &'a str) -> (usize, &'a str) {
    let at = before.char_indices().zip(now.chars()).find(|((_, x), y)| x != y).map_or(before.len(), |((i, _), _)| i);
    let new = now.get(at..at + now.len() - before.len()).unwrap();
    assert_eq!(format!("{}{new}{}", &before[..at], &before[at..]), now);
    (at, new)
}

/// Runs each command at each place beside or on what Ada struck; `right` gets the document before, the one after, and
/// where the new thing is. All that are wrong are named together.
fn at_every_place(suggesting: bool, right: impl Fn(&Document, Session, (usize, usize)) -> bool) {
    let mut wrong = Vec::new();
    for (id, params) in commands() {
        // Behind the strike, before it at the start of the paragraph, and with the struck words selected.
        for (text, gone, sel) in [(TEXT, (5, 9), (9, 9)), ("gone end.", (0, 4), (0, 0)), (TEXT, (5, 9), (5, 9))] {
            if matches!(id, "insert.link" | "format.enclose") && sel.0 != sel.1 {
                continue; // The one links the words themselves, the other takes at most two letters.
            }
            if !suggesting && sel.0 != sel.1 {
                continue; // Replacing the struck words is a real deletion in Editing.
            }
            let mut s = struck(text, gone, suggesting);
            if id == "insert.crossReference" {
                let name = "Mark";
                select(&mut s, text.len(), text.len());
                run(&mut s, "insert.bookmark", json!({"name": name}));
            }
            select(&mut s, sel.0, sel.1);
            let before = s.doc.clone();
            run(&mut s, id, params.clone());
            let (at, new) = added(&first(&before).text, &first(&s.doc).text);
            let end = at + new.len();
            assert!(end > at, "{id}: something new");
            if !right(&before, s, (at, end)) {
                wrong.push(format!("{id} {} at {}..{}", params.to_string().chars().take(30).collect::<String>(), sel.0, sel.1));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong: {wrong:#?}", wrong.len());
}

fn who(doc: &Document, rev: Option<u32>) -> Option<&str> {
    rev.map(|r| doc.revisions[r as usize].author.as_str())
}

/// The words Ada struck.
fn gone(doc: &Document) -> String {
    let p = first(doc);
    p.run_ranges().filter(|(_, c)| who(doc, c.del) == Some("Ada")).map(|(r, _)| &p.text[r]).collect()
}

fn runs(doc: &Document, from: usize, to: usize) -> Vec<CharProps> {
    first(doc).run_ranges().filter(|(r, _)| r.start < to && r.end > from).map(|(_, c)| c.clone()).collect()
}

#[test]
fn what_a_command_puts_in_while_suggesting_is_this_persons_insertion() {
    at_every_place(true, |before, s, (from, to)| {
        let mine = runs(&s.doc, from, to).iter().all(|c| (who(&s.doc, c.ins), c.del) == (Some("Bob"), None));
        mine && gone(&s.doc) == gone(before)
    });
}

#[test]
fn accepting_everything_keeps_what_was_put_in_beside_a_strike() {
    at_every_place(true, |before, mut s, (from, to)| {
        let new = first(&s.doc).text[from..to].to_string();
        run(&mut s, "review.acceptAll", json!({}));
        first(&s.doc).text == first(before).text.replace("gone", &new)
    });
}

#[test]
fn rejecting_everything_takes_out_what_was_put_in_and_nothing_else() {
    at_every_place(true, |before, mut s, _| {
        run(&mut s, "review.rejectAll", json!({}));
        first(&s.doc).text == first(before).text && first(&s.doc).run_ranges().all(|(_, c)| c.ins.is_none() && c.del.is_none())
    });
}

#[test]
fn undo_takes_it_back_in_one_step() {
    at_every_place(true, |before, mut s, _| {
        run(&mut s, "edit.undo", json!({}));
        s.doc.same_content(before) && runs(&s.doc, 0, 99) == runs(before, 0, 99)
    });
}

#[test]
fn in_editing_it_is_ordinary_text_beside_a_strike() {
    at_every_place(false, |before, mut s, (from, to)| {
        let plain = runs(&s.doc, from, to).iter().all(|c| c.ins.is_none() && c.del.is_none());
        let new = first(&s.doc).text[from..to].to_string();
        run(&mut s, "review.acceptAll", json!({}));
        plain && first(&s.doc).text == first(before).text.replace("gone", &new)
    });
}

#[test]
fn beside_somebody_elses_insertion_it_is_still_this_persons() {
    let mut wrong = Vec::new();
    for (id, params) in commands() {
        if id == "insert.crossReference" {
            continue; // Needs a bookmark; the tests above have it.
        }
        let mut s = Session::new(Document::from_text("Keep end."));
        s.author = "Ada".into();
        run(&mut s, "review.trackChanges", json!({"value": true}));
        select(&mut s, 5, 5);
        run(&mut s, "text.insert", json!({"text": "added "}));
        s.author = "Bob".into();
        let before = first(&s.doc).text.to_string();
        run(&mut s, id, params);
        let (from, new) = added(&before, &first(&s.doc).text);
        if runs(&s.doc, from, from + new.len()).iter().any(|c| (who(&s.doc, c.ins), c.del) != (Some("Bob"), None)) {
            wrong.push(id);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_formula_in_a_table_cell_beside_a_strike_is_kept() {
    let mut s = Session::new(Document::from_text(""));
    run(&mut s, "insert.table", json!({"rows": 2, "cols": 1}));
    let at = s.sel.focus.clone();
    let sel = |s: &mut Session, from: usize, to: usize| {
        for (end, off) in [(0, from), (1, to)] {
            let mut p = at.clone();
            p.off = off;
            if end == 0 { s.sel.anchor = p } else { s.sel.focus = p }
        }
    };
    run(&mut s, "text.insert", json!({"text": "gone"}));
    run(&mut s, "review.trackChanges", json!({"value": true}));
    s.author = "Ada".into();
    sel(&mut s, 0, 4);
    run(&mut s, "text.delete", json!({}));
    s.author = "Bob".into();
    sel(&mut s, 4, 4);
    run(&mut s, "table.formula", json!({"formula": "=1+1"}));
    assert_eq!(s.doc.para_at(&at).unwrap().text, format!("gone{OBJ}"));
    let mut rejected = copy(&s);
    run(&mut s, "review.acceptAll", json!({}));
    assert_eq!(s.doc.para_at(&at).unwrap().text, OBJ.to_string());
    run(&mut rejected, "review.rejectAll", json!({}));
    assert_eq!(rejected.doc.para_at(&at).unwrap().text, "gone");
}

#[test]
fn it_is_still_a_suggestion_after_saving_and_opening() {
    let mut wrong = Vec::new();
    for (id, params) in commands() {
        if matches!(id, "insert.crossReference") {
            continue;
        }
        let mut s = struck(TEXT, (5, 9), true);
        select(&mut s, 9, 9);
        run(&mut s, id, params);
        let bytes = crate::io::save_bytes("a.docx", &s.doc).unwrap();
        let open = || Session::new(crate::io::open_bytes("a.docx", &bytes).unwrap());
        let (mut yes, mut no) = (open(), open());
        run(&mut yes, "review.acceptAll", json!({}));
        run(&mut no, "review.rejectAll", json!({}));
        let kept = first(&yes.doc).text.to_string();
        let right = kept.starts_with("Keep ") && kept.ends_with(" end.") && kept.len() > "Keep  end.".len() && !kept.contains("gone");
        if !right || first(&no.doc).text != TEXT {
            wrong.push(format!("{id}: accepted {kept:?}, rejected {:?}", first(&no.doc).text));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn links(s: &Session) -> Vec<(String, String)> {
    let p = first(&s.doc);
    p.run_ranges().filter_map(|(r, c)| Some((p.text[r].to_string(), c.link.as_ref()?.to_string()))).collect()
}

fn link(words: &str, to: &str) -> Vec<(String, String)> {
    vec![(words.to_string(), to.to_string())]
}

#[test]
fn a_link_put_in_behind_a_strike_is_a_link_once_accepted() {
    let mut s = struck(TEXT, (5, 9), true);
    select(&mut s, 9, 9);
    run(&mut s, "insert.link", json!({"url": SITE, "text": "Site"}));
    run(&mut s, "text.insert", json!({"text": "!"}));
    assert_eq!(first(&s.doc).text, "Keep goneSite! end.");
    run(&mut s, "review.acceptAll", json!({}));
    assert_eq!(first(&s.doc).text, "Keep Site! end.");
    assert_eq!(links(&s), link("Site", SITE), "and typing after it is not part of it");
}

#[test]
fn changing_the_words_of_a_link_while_suggesting_loses_neither() {
    let mut s = Session::new(Document::from_text("Keep shed end."));
    select(&mut s, 5, 9);
    run(&mut s, "insert.link", json!({"url": "https://old.example/"}));
    run(&mut s, "review.trackChanges", json!({"value": true}));
    select(&mut s, 5, 9);
    run(&mut s, "insert.link", json!({"url": SITE, "text": "Site"}));
    let (mut yes, mut no) = (copy(&s), copy(&s));
    run(&mut yes, "review.acceptAll", json!({}));
    assert_eq!((first(&yes.doc).text.as_str(), links(&yes)), ("Keep Site end.", link("Site", SITE)));
    run(&mut no, "review.rejectAll", json!({}));
    assert_eq!((first(&no.doc).text.as_str(), links(&no)), ("Keep shed end.", link("shed", "https://old.example/")));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((first(&s.doc).text.as_str(), links(&s)), ("Keep shed end.", link("shed", "https://old.example/")));
}

#[test]
fn a_link_over_words_and_its_removal_never_change_the_words() {
    for (cmd, params) in [("insert.link", json!({"url": SITE})), ("insert.removeLink", json!({}))] {
        let mut s = struck("Keep gone shed end.", (5, 9), true);
        if cmd == "insert.removeLink" {
            select(&mut s, 5, 14);
            run(&mut s, "insert.link", json!({"url": SITE}));
        }
        select(&mut s, 5, 14);
        run(&mut s, cmd, params);
        let (mut yes, mut no) = (copy(&s), copy(&s));
        run(&mut yes, "review.acceptAll", json!({}));
        assert_eq!(first(&yes.doc).text, "Keep  shed end.", "{cmd}");
        assert_eq!(links(&yes), if cmd == "insert.link" { link(" shed", SITE) } else { vec![] }, "{cmd}");
        run(&mut no, "review.rejectAll", json!({}));
        assert_eq!(first(&no.doc).text, "Keep gone shed end.", "{cmd}");
    }
}
