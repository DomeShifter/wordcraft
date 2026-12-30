//! StarDocs card 497: Accept and Reject at the selection settle the one change that is shown, that
//! person's and of that kind only; one by one comes to the same as all at once.

use std::io::Write;
use std::sync::Arc;

use serde_json::json;
use wordcraft_doc::props::{Align, PropChange};
use wordcraft_doc::{Block, Document, Paragraph, Path, Pos, RevisionKind, SectionProps, StoryRef};

use super::open_changes_tests::{KINDS, Kind, by, change, fixture, letters, revision, revision_of, run, table, tracked};
use super::{go_to_next_other, open_changes};
use crate::cmd::{fmt_revisions, pos_json};
use crate::{Selection, Session};

fn command(accept: bool) -> &'static str {
    if accept { "review.accept" } else { "review.reject" }
}

/// Accept or Reject as the menu does.
fn settle(s: &mut Session, accept: bool) {
    run(s, command(accept), json!({"group": true}));
}

fn total(s: &Session) -> usize {
    open_changes(s).total()
}

fn go_to(s: &mut Session) {
    let open = open_changes(s);
    assert!(go_to_next_other(s, &open), "somewhere to go: {open:?}");
}

/// The document without the list of revisions, which only Accept all and Reject all empty.
fn content(s: &Session) -> Document {
    let mut doc = s.doc.clone();
    doc.revisions.clear();
    doc
}

/// What Accept all or Reject all makes of the document `s` has now.
fn all_at_once(s: &Session, accept: bool) -> Document {
    let mut s = Session::new(s.doc.clone());
    s.view.proofing = false;
    run(&mut s, if accept { "review.acceptAll" } else { "review.rejectAll" }, json!({}));
    content(&s)
}

/// Settle everything one by one: what has no card through "Go to", then the cards. Each step
/// settles exactly one change.
fn one_by_one(s: &mut Session, accept: bool, what: &str) {
    run(s, "caret.docStart", json!({}));
    let mut left = total(s);
    while open_changes(s).has_place() {
        go_to(s);
        settle(s, accept);
        assert_eq!(total(s), left - 1, "{what}: only the change shown is settled, {left} were open");
        left -= 1;
    }
    while let Some(g) = open_changes(s).cards.into_iter().next() {
        run(s, command(accept), json!({"pos": pos_json(&g.start)}));
        assert_eq!(total(s), left - 1, "{what}: only the card clicked is settled, {left} were open");
        left -= 1;
    }
    assert_eq!(left, 0, "{what}: everything is settled");
}

fn para(s: &Session, block: usize) -> &Paragraph {
    s.doc.para(StoryRef::Body, &Path::top(block)).unwrap()
}

fn para_mut(s: &mut Session, block: usize) -> &mut Paragraph {
    s.doc.para_mut(StoryRef::Body, &Path::top(block)).unwrap()
}

/// Each paragraph's text and style.
fn styles(doc: &Document) -> Vec<(String, Option<String>)> {
    doc.body.iter().filter_map(|b| b.as_para()).map(|p| (p.text.clone(), p.props.style.clone())).collect()
}

/// Ana centred the paragraph, then Bo wrote a word in it.
fn centred_with_a_word() -> Session {
    let mut s = tracked("One line.\nTwo lines.");
    let before = s.doc.clone();
    para_mut(&mut s, 0).props.align = Some(Align::Center);
    fmt_revisions::record(&mut s, "x", &before);
    s.author = "Bo".into();
    run(&mut s, "caret.set", json!({"pos": {"block": 0, "off": 4}}));
    run(&mut s, "text.insert", json!({"text": "long "}));
    assert_eq!(total(&s), 2);
    s
}

#[test]
fn go_to_then_accept_or_reject_settles_only_what_is_shown() {
    for accept in [true, false] {
        let mut s = centred_with_a_word();
        let before = content(&s);
        go_to(&mut s);
        settle(&mut s, accept);
        let open = open_changes(&s);
        assert_eq!((open.cards.len(), open.others.len()), (1, 0), "accept {accept}: Bo's word is still a suggestion");
        assert_eq!(open.cards[0].author, "Bo");
        assert_eq!((para(&s, 0).text.as_str(), para(&s, 0).props.align), ("One long line.", accept.then_some(Align::Center)));
        run(&mut s, "edit.undo", json!({}));
        assert!(content(&s).same_content(&before), "accept {accept}: one Undo brings it back");
    }
}

/// The words cover the same place as the formatting: the selection alone can't tell them apart.
#[test]
fn go_to_tells_formatting_from_the_words_in_the_same_place() {
    for accept in [true, false] {
        let mut s = tracked("One line.\nTwo lines.");
        let words = revision(&mut s.doc, RevisionKind::Insert, "Bo", None);
        let centred = revision(&mut s.doc, RevisionKind::Format, "Ana", None);
        let p = para_mut(&mut s, 0);
        let len = p.len();
        p.format(0, len, &|c| c.ins = Some(words)).unwrap();
        p.props.align = Some(Align::Center);
        p.props.fmt_change = PropChange::boxed(centred, Default::default());
        p.touch();
        go_to(&mut s);
        settle(&mut s, accept);
        let open = open_changes(&s);
        assert_eq!((open.cards.len(), open.others.len()), (1, 0), "accept {accept}: the words stay open");
        assert_eq!((para(&s, 0).text.as_str(), para(&s, 0).props.align), ("One line.", accept.then_some(Align::Center)));
    }
}

/// Every kind of change by Ana, in every story a reader sees, among changes of other people.
#[test]
fn one_by_one_comes_to_the_same_as_all_at_once() {
    let (s, stories) = fixture();
    let clean = s.doc;
    let shown = clean.shown_stories();
    for (name, story) in stories.into_iter().filter(|(_, st)| shown.contains(st)) {
        for kind in KINDS {
            let mut made = vec![(kind, "Ana"), (if kind == Kind::Letters { Kind::Paragraph } else { Kind::Letters }, "Bo")];
            if !matches!(kind, Kind::WordsAdded | Kind::WordsRemoved) {
                made.push((Kind::WordsAdded, "Cy"));
            }
            match kind {
                Kind::Cell => made.push((Kind::Row, "Di")),
                Kind::Row => made.push((Kind::Table, "Di")),
                Kind::Table => made.push((Kind::Cell, "Di")),
                _ => {}
            }
            let mut start = Session::new(clean.clone());
            for (kind, who) in &made {
                let rev = revision_of(&mut start.doc, *kind, who);
                change(start.doc.story_mut(story).unwrap(), *kind, rev);
            }
            assert_eq!(total(&start), made.len(), "{kind:?} in the {name}");
            for accept in [true, false] {
                let what = format!("{kind:?} in the {name}, accept {accept}");
                let mut s = Session::new(start.doc.clone());
                s.view.proofing = false;
                one_by_one(&mut s, accept, &what);
                assert!(content(&s).same_content(&all_at_once(&start, accept)), "{what}: as all at once");
            }
        }
    }
}

#[test]
fn the_last_section_is_settled_alone() {
    for accept in [true, false] {
        let mut s = tracked("One line.\nLast.");
        let section = revision(&mut s.doc, RevisionKind::Format, "Ana", None);
        s.doc.last_section.landscape = true;
        s.doc.last_section.fmt_change = PropChange::boxed(section, SectionProps::default());
        let centred = revision(&mut s.doc, RevisionKind::Format, "Bo", None);
        para_mut(&mut s, 1).props.fmt_change = PropChange::boxed(centred, Default::default());
        let start = Session::new(s.doc.clone());
        one_by_one(&mut s, accept, "the last section");
        assert_eq!(s.doc.last_section.landscape, accept);
        assert!(content(&s).same_content(&all_at_once(&start, accept)));
    }
}

/// The menu on a selection that has several suggestions: the first, and the next one next time.
#[test]
fn a_selection_over_several_suggestions_settles_the_first() {
    for accept in [true, false] {
        let mut s = tracked("One line.\nTwo lines.");
        for (block, author) in [(0, "Ana"), (1, "Bo")] {
            s.author = author.into();
            run(&mut s, "caret.set", json!({"pos": {"block": block, "off": 3}}));
            run(&mut s, "text.insert", json!({"text": " new"}));
        }
        for left in ["Bo", ""] {
            run(&mut s, "select.all", json!({}));
            settle(&mut s, accept);
            let authors: Vec<String> = open_changes(&s).cards.into_iter().map(|g| g.author).collect();
            assert_eq!(authors.concat(), left, "accept {accept}: one at a time");
        }
    }
}

/// The cell, its row and its table were each formatted by somebody else.
#[test]
fn a_caret_in_a_cell_settles_the_innermost_change_only() {
    let (mut s, _) = fixture();
    for (kind, who) in [(Kind::Table, "Ana"), (Kind::Row, "Bo"), (Kind::Cell, "Cy")] {
        let rev = revision_of(&mut s.doc, kind, who);
        change(&mut s.doc.body, kind, rev);
    }
    let table = s.doc.body.iter().position(|b| matches!(&**b, Block::Table(_))).unwrap();
    let in_cell = Pos { story: StoryRef::Body, path: Path(vec![table as u32, 0, 1, 0]), off: 1 };
    let mut open = Vec::new();
    for _ in 0..3 {
        s.sel = Selection::caret(in_cell.clone());
        settle(&mut s, true);
        let Block::Table(t) = &*s.doc.body[table] else { panic!("table") };
        let row = &t.rows[0];
        open.push((row.cells[1].props.fmt_change.is_some(), row.props.fmt_change.is_some(), t.props.fmt_change.is_some()));
    }
    assert_eq!(open, [(false, true, true), (false, false, true), (false, false, false)]);
}

/// "Go to", and then a click somewhere else: that is what the menu settles.
#[test]
fn after_go_to_another_place_counts() {
    let mut s = centred_with_a_word();
    go_to(&mut s);
    run(&mut s, "caret.set", json!({"pos": {"block": 0, "off": 6}}));
    settle(&mut s, false);
    let open = open_changes(&s);
    assert_eq!((open.cards.len(), open.others.len()), (0, 1), "Bo's word went, Ana's centring is open");
    assert_eq!((para(&s, 0).text.as_str(), para(&s, 0).props.align), ("One line.", Some(Align::Center)));
}

#[test]
fn without_a_change_at_the_selection_the_next_one_is_selected_and_nothing_settled() {
    let mut s = tracked("One line.\nTwo lines.");
    run(&mut s, "caret.set", json!({"pos": {"block": 1, "off": 3}}));
    run(&mut s, "text.insert", json!({"text": " new"}));
    run(&mut s, "caret.docStart", json!({}));
    settle(&mut s, false);
    assert_eq!(total(&s), 1);
    assert_eq!(s.sel.ordered(), (Pos::body(1, 3), Pos::body(1, 7)), "the next change is selected");
}

/// `n` headings moved from below "First one." to above it, as a cut and paste records it: the text
/// and the paragraph marks. The paragraph after them has no style.
fn moved_headings(n: usize) -> Session {
    let names = ["Second one.", "And its rest."];
    let moved = &names[..n];
    let text = [moved, &["First one."], moved, &["Third one."]].concat().join("\n");
    let mut s = tracked(&text);
    let to = revision(&mut s.doc, RevisionKind::Insert, "Ana", Some("move1"));
    let from = revision(&mut s.doc, RevisionKind::Delete, "Ana", Some("move1"));
    for i in 0..n {
        for (block, ins, del) in [(i, Some(to), None), (n + 1 + i, None, Some(from))] {
            let p = para_mut(&mut s, block);
            let len = p.len();
            p.format(0, len, &|c| (c.ins, c.del) = (ins, del)).unwrap();
            (p.mark.ins, p.mark.del) = (ins, del);
            p.props.style = Some("Heading1".into());
            p.touch();
        }
    }
    s
}

#[test]
fn settling_a_move_leaves_the_next_paragraphs_style() {
    for n in [1, 2] {
        for accept in [true, false] {
            let mut s = moved_headings(n);
            assert_eq!(total(&s), 1, "a move of {n} is one change");
            let all = all_at_once(&s, accept);
            run(&mut s, "caret.set", json!({"pos": {"block": 0, "off": 3}}));
            settle(&mut s, accept);
            let got = styles(&s.doc);
            assert_eq!(got.len(), n + 2);
            for (text, style) in &got {
                let plain = text == "First one." || text == "Third one.";
                assert_eq!(style.is_none(), plain, "{n} moved, accept {accept}: {got:?}");
            }
            assert!(content(&s).same_content(&all), "{n} moved, accept {accept}: as all at once");
        }
    }
}

/// The moved paragraph ended a section: the section goes on to the next one, as all at once.
#[test]
fn settling_a_move_with_a_section_break_is_as_all_at_once() {
    let mut s = moved_headings(1);
    para_mut(&mut s, 2).section = Some(Box::new(SectionProps { landscape: true, ..Default::default() }));
    para_mut(&mut s, 2).touch();
    let all = all_at_once(&s, true);
    run(&mut s, "caret.set", json!({"pos": {"block": 0, "off": 3}}));
    settle(&mut s, true);
    assert_eq!(styles(&s.doc), styles(&all));
    assert!(content(&s).same_content(&all));
}

/// Somebody else's formatting of the moved words is a change of its own.
#[test]
fn a_move_and_the_formatting_in_it_are_settled_one_by_one() {
    for accept in [true, false] {
        let mut s = moved_headings(1);
        let bold = revision(&mut s.doc, RevisionKind::Format, "Bo", None);
        para_mut(&mut s, 0).format(0, 3, &|c| c.fmt_change = PropChange::boxed(bold, Default::default())).unwrap();
        assert_eq!(total(&s), 2);
        let start = Session::new(s.doc.clone());
        go_to(&mut s);
        settle(&mut s, accept);
        assert_eq!(total(&s), 1, "accept {accept}: one of the two");
        while open_changes(&s).has_place() {
            go_to(&mut s);
            settle(&mut s, accept);
        }
        assert!(content(&s).same_content(&all_at_once(&start, accept)), "accept {accept}");
    }
}

/// Somebody else's deletion inside moved words has no card while the move is open; settling the
/// move leaves it open, as a card.
#[test]
fn a_deletion_inside_a_move_is_open_after_the_move() {
    let mut s = moved_headings(1);
    let gone = revision(&mut s.doc, RevisionKind::Delete, "Bo", None);
    letters(para_mut(&mut s, 0), &|c| c.del = Some(gone));
    para_mut(&mut s, 0).touch();
    run(&mut s, "caret.set", json!({"pos": {"block": 0, "off": 3}}));
    settle(&mut s, true);
    let open = open_changes(&s);
    assert_eq!((open.cards.len(), open.others.len()), (1, 0), "{open:?}");
    assert_eq!((open.cards[0].author.as_str(), open.cards[0].old.as_str()), ("Bo", "ne."));
}

#[derive(Clone, Copy, Debug)]
enum Format {
    Letters,
    Mark,
    Paragraph,
    Section,
    Table,
    Row,
    Cell,
}

/// One paragraph with a section of its own, and a table.
fn plain() -> Session {
    let mut s = tracked("First words here.\nAfter.");
    s.doc.body.insert(1, Arc::new(table()));
    para_mut(&mut s, 0).section = Some(Box::default());
    para_mut(&mut s, 0).touch();
    s
}

/// Turn the first or the second of two settings of `at` on or off.
fn set(s: &mut Session, at: Format, second: bool, on: bool) {
    if let Format::Table | Format::Row | Format::Cell = at {
        let t = s.doc.table_mut(StoryRef::Body, &Path::top(1)).unwrap();
        let row = &mut t.rows[0];
        match (at, second) {
            (Format::Table, false) => t.props.align = on.then_some(Align::Center),
            (Format::Table, true) => t.props.caption = on.then(|| "Rates".into()),
            (Format::Row, false) => row.props.cant_split = on,
            (Format::Row, true) => row.props.header = on,
            (_, false) => row.cells[0].props.no_wrap = on,
            (_, true) => row.cells[0].props.hide_mark = on,
        }
        return;
    }
    let p = para_mut(s, 0);
    let on_off = on.then_some(true);
    match (at, second) {
        (Format::Letters, false) => p.format(0, 3, &|c| c.bold = on_off).unwrap(),
        (Format::Letters, true) => p.format(0, 3, &|c| c.italic = on_off).unwrap(),
        (Format::Mark, false) => p.mark.bold = on_off,
        (Format::Mark, true) => p.mark.italic = on_off,
        (Format::Paragraph, false) => p.props.align = on.then_some(Align::Center),
        (Format::Paragraph, true) => p.props.keep_next = on_off,
        (_, false) => p.section.as_mut().unwrap().landscape = on,
        (_, true) => p.section.as_mut().unwrap().title_page = on,
    }
    p.touch();
}

/// `who` formats while Track Changes is on.
fn formats(s: &mut Session, who: &str, at: Format, second: bool, on: bool) {
    s.author = who.into();
    let before = s.doc.clone();
    set(s, at, second, on);
    fmt_revisions::record(s, "x", &before);
}

const FORMATS: [Format; 7] = [Format::Letters, Format::Mark, Format::Paragraph, Format::Section, Format::Table, Format::Row, Format::Cell];

/// Nobody accepted Ana's formatting: refusing what is open after Bo's gives back what was before
/// both.
#[test]
fn a_second_persons_formatting_does_not_accept_the_first_ones() {
    for at in FORMATS {
        let mut s = plain();
        let clean = content(&s);
        formats(&mut s, "Ana", at, false, true);
        assert_eq!(total(&s), 1, "{at:?}: Ana's change");
        formats(&mut s, "Bo", at, true, true);
        assert_eq!(total(&s), 1, "{at:?}: one change in one place");
        assert_eq!(s.doc.revisions.last().map(|r| r.author.as_str()), Some("Bo"), "{at:?}: under the last person's name");
        run(&mut s, "review.rejectAll", json!({}));
        assert!(content(&s).same_content(&clean), "{at:?}: Reject all brings back what was before both");
    }
}

#[test]
fn a_second_person_undoing_the_formatting_leaves_no_change() {
    for at in FORMATS {
        let mut s = plain();
        let clean = content(&s);
        formats(&mut s, "Ana", at, false, true);
        formats(&mut s, "Bo", at, false, false);
        assert_eq!(total(&s), 0, "{at:?}: it is as it was");
        assert!(content(&s).same_content(&clean), "{at:?}");
    }
}

/// Compare Documents measures against how the original looks, whatever was open in it.
#[test]
fn comparing_goes_by_the_originals_present_formatting() {
    let mut s = plain();
    formats(&mut s, "Ana", Format::Letters, false, true);
    formats(&mut s, "Ana", Format::Paragraph, false, true);
    let old = para(&s, 0).clone();
    let mut new = Paragraph::with_text(&old.text, Default::default());
    let mut revisions = Vec::new();
    fmt_revisions::compare_formatting(&old, &mut new, &mut revisions, "Cy", "2026-03-01T10:00:00Z");
    assert_eq!(new.runs[0].props.fmt_change.as_ref().map(|c| c.old.bold), Some(Some(true)));
    assert_eq!(new.props.fmt_change.as_ref().map(|c| c.old.align), Some(Some(Align::Center)));
}

/// A file with this body, as Word writes it.
fn word_file(body: &str) -> Session {
    const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#;
    const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let document = format!("<w:document {NS}><w:body>{body}<w:p/><w:sectPr/></w:body></w:document>");
    for (name, text) in [("_rels/.rels", RELS), ("word/document.xml", document.as_str())] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    let mut s = Session::new(wordcraft_docx::read(&zip.finish().unwrap().into_inner()).unwrap());
    s.view.proofing = false;
    s
}

/// A limit, not a wish: the reader drops these marks, so the count can't have them. The README
/// says so; when this fails, change it there too.
#[test]
fn known_limit_words_changes_to_cells_and_formulas_are_not_counted() {
    let cell = |mark: &str| {
        let cell = format!("<w:tc><w:tcPr>{mark}</w:tcPr><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc>");
        format!("<w:tbl><w:tblGrid><w:gridCol/></w:tblGrid><w:tr>{cell}</w:tr></w:tbl>")
    };
    let formula = format!("<w:p><m:oMath><w:ins {}><m:r><m:t>x</m:t></m:r></w:ins></m:oMath></w:p>", by("Ana", 4));
    for (what, body) in [
        ("an added cell", cell(&format!("<w:cellIns {}/>", by("Ana", 1)))),
        ("a deleted cell", cell(&format!("<w:cellDel {}/>", by("Ana", 2)))),
        ("a merged cell", cell(&format!(r#"<w:cellMerge {} w:vMerge="rest"/>"#, by("Ana", 3)))),
        ("a formula", formula),
    ] {
        assert_eq!(total(&word_file(&body)), 0, "{what}");
    }
}

/// Without the range marks that name the two ends, they are a deletion and an insertion.
#[test]
fn known_limit_a_move_without_a_name_is_two_suggestions() {
    let words = "<w:r><w:t>Moved.</w:t></w:r>";
    let end = |tag: &str, n: u32| format!("<w:p><w:{tag} {}>{words}</w:{tag}><w:r><w:t> Stays.</w:t></w:r></w:p>", by("Ana", n));
    let s = word_file(&[end("moveFrom", 1), end("moveTo", 2)].concat());
    let open = open_changes(&s);
    assert_eq!((open.cards.len(), open.others.len()), (2, 0), "{open:?}");
}

#[test]
fn a_change_without_a_name_or_date_counts() {
    let mut s = word_file(r#"<w:p><w:r><w:t>Old </w:t></w:r><w:ins w:id="1"><w:r><w:t>new</w:t></w:r></w:ins></w:p>"#);
    assert_eq!(open_changes(&s).cards.len(), 1);
    one_by_one(&mut s, false, "nobody's word");
    assert_eq!(para(&s, 0).text, "Old ");
}

/// Word's times have whole minutes: what one person formatted in touching paragraphs within the
/// same minute looks like one command, and is counted and settled as one.
#[test]
fn known_limit_formatting_in_the_same_minute_is_one_change() {
    let centred = |t: &str| {
        let change = format!("<w:pPrChange {}><w:pPr/></w:pPrChange>", by("Ana", 1));
        format!(r#"<w:p><w:pPr><w:jc w:val="center"/>{change}</w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>"#)
    };
    let mut s = word_file(&[centred("One"), centred("Two")].concat());
    assert_eq!(total(&s), 1);
    go_to(&mut s);
    settle(&mut s, false);
    assert_eq!((total(&s), para(&s, 0).props.align, para(&s, 1).props.align), (0, None, None));
}
