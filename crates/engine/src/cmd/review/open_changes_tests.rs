//! StarDocs card 497: the open changes of the whole document are exactly what Accept all settles.
//!
//! No file that Word itself saved with tracked changes is at hand: [`word_like`] is written by hand
//! with the markup Word writes.

use std::io::Write;
use std::sync::Arc;

use serde_json::json;
use wordcraft_doc::props::{CellProps, CharProps, NumChange, ParaProps, PropChange, RowProps, TableProps};
use wordcraft_doc::{
    Block, Blocks, Cell, Document, Paragraph, PartKind, Path, Pos, Revision, RevisionKind, Row, SectionProps, StoryRef, Table, para_block,
};

use super::{go_to_next_other, open_changes};
use crate::{Selection, Session};

const DATE: &str = "2026-03-01T10:00:00Z";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    WordsAdded,
    WordsRemoved,
    MarkAdded,
    MarkRemoved,
    Letters,
    Mark,
    Paragraph,
    Numbering,
    Section,
    Table,
    Row,
    Cell,
    CellWords,
    RowAdded,
    RowRemoved,
    NestedCell,
}

pub(super) const KINDS: [Kind; 16] = [
    Kind::WordsAdded,
    Kind::WordsRemoved,
    Kind::MarkAdded,
    Kind::MarkRemoved,
    Kind::Letters,
    Kind::Mark,
    Kind::Paragraph,
    Kind::Numbering,
    Kind::Section,
    Kind::Table,
    Kind::Row,
    Kind::Cell,
    Kind::CellWords,
    Kind::RowAdded,
    Kind::RowRemoved,
    Kind::NestedCell,
];

impl Kind {
    fn in_table(self) -> bool {
        matches!(self, Kind::Table | Kind::Row | Kind::Cell | Kind::CellWords | Kind::RowAdded | Kind::RowRemoved | Kind::NestedCell)
    }

    /// The kinds of suggested text: cards in the body.
    pub(super) fn is_text(self) -> bool {
        matches!(self, Kind::WordsAdded | Kind::WordsRemoved | Kind::MarkAdded | Kind::MarkRemoved | Kind::CellWords)
    }
}

pub(super) fn run(s: &mut Session, id: &str, v: serde_json::Value) {
    if let Err(e) = s.run(id, &v) {
        panic!("{id}: {e:?}");
    }
}

pub(super) fn revision(doc: &mut Document, kind: RevisionKind, author: &str, move_name: Option<&str>) -> u32 {
    let mut r = Revision::new(kind, author, DATE);
    r.move_name = move_name.map(str::to_string);
    doc.revisions.push(r);
    doc.revisions.len() as u32 - 1
}

/// Two rows of two cells with a word in each; the last one also holds a table of one cell.
pub(super) fn table() -> Block {
    let row = |names: [&str; 2]| Row { cells: names.map(Cell::with_text).to_vec(), ..Default::default() };
    let mut rows = vec![row(["cell a", "cell b"]), row(["cell c", "cell d"])];
    let inner = Table { grid: vec![40.0], rows: vec![Row { cells: vec![Cell::with_text("inner")], ..Default::default() }], ..Default::default() };
    rows[1].cells[1].blocks.insert(0, Arc::new(Block::Table(inner)));
    Block::Table(Table { grid: vec![100.0, 100.0], rows, ..Default::default() })
}

/// A document with text and a table in every kind of story: the body, a header, a footer, a text
/// box, a footnote, an endnote, a comment and a header no page shows. Nothing in it is a change.
pub(super) fn fixture() -> (Session, Vec<(&'static str, StoryRef)>) {
    let mut s = Session::new(Document::new());
    s.view.proofing = false;
    s.author = "Ana".into();
    run(&mut s, "document.setText", json!({"text": "First words here.\nSecond line."}));
    let mut stories = vec![("body", StoryRef::Body)];
    for (name, id) in [
        ("header", "insert.header"),
        ("footer", "insert.footer"),
        ("text box", "insert.textBox"),
        ("footnote", "references.footnote"),
        ("endnote", "references.endnote"),
    ] {
        run(&mut s, "caret.docEnd", json!({}));
        run(&mut s, id, json!({"text": "some words"}));
        stories.push((name, s.sel.focus.story));
        run(&mut s, "insert.closeHeader", json!({}));
    }
    run(&mut s, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 5}}));
    run(&mut s, "review.newComment", json!({"text": "a remark"}));
    let comment = s.doc.comments.values().next().unwrap().part;
    stories.push(("comment", StoryRef::Part(comment)));
    let hidden = s.doc.add_part(PartKind::Header, vec![para_block(Paragraph::with_text("on no page", CharProps::default()))]);
    stories.push(("hidden header", StoryRef::Part(hidden)));
    for (name, story) in &stories {
        assert!(*name == "body" || *story != StoryRef::Body, "{name} is a story of its own");
        let blocks = s.doc.story_mut(*story).unwrap();
        blocks.push(Arc::new(table()));
        blocks.push(para_block(Paragraph::with_text("After.", CharProps::default())));
    }
    run(&mut s, "caret.docStart", json!({}));
    (s, stories)
}

fn first(blocks: &mut Blocks, table: bool) -> &mut Block {
    let at = blocks.iter().position(|b| matches!(&**b, Block::Table(_)) == table).unwrap();
    Arc::make_mut(&mut blocks[at])
}

/// Mark the last three letters (never the mark of the note itself) of `p`.
pub(super) fn letters(p: &mut Paragraph, f: &dyn Fn(&mut CharProps)) {
    let len = p.len();
    p.format(len - 3, len, f).unwrap();
}

/// Make one change of `kind` in `blocks`, of revision `rev`.
pub(super) fn change(blocks: &mut Blocks, kind: Kind, rev: u32) {
    let old_letters = || PropChange::boxed(rev, CharProps { bold: Some(true), ..Default::default() });
    match first(blocks, kind.in_table()) {
        Block::Para(p) => {
            match kind {
                Kind::WordsAdded => letters(p, &|c| c.ins = Some(rev)),
                Kind::WordsRemoved => letters(p, &|c| c.del = Some(rev)),
                Kind::MarkAdded => p.mark.ins = Some(rev),
                Kind::MarkRemoved => p.mark.del = Some(rev),
                Kind::Letters => letters(p, &|c| c.fmt_change = old_letters()),
                Kind::Mark => p.mark.fmt_change = old_letters(),
                Kind::Paragraph => p.props.fmt_change = PropChange::boxed(rev, ParaProps::default()),
                Kind::Numbering => p.props.num_change = Some(Box::new(NumChange { rev, original: "1.".into() })),
                Kind::Section => {
                    let fmt_change = PropChange::boxed(rev, SectionProps::default());
                    p.section = Some(Box::new(SectionProps { fmt_change, ..Default::default() }));
                }
                _ => panic!("{kind:?} is no change of a paragraph"),
            }
            p.touch();
        }
        Block::Table(t) => match kind {
            Kind::Table => t.props.fmt_change = PropChange::boxed(rev, TableProps::default()),
            Kind::Row => t.rows[0].props.fmt_change = PropChange::boxed(rev, RowProps::default()),
            Kind::Cell => t.rows[0].cells[1].props.fmt_change = PropChange::boxed(rev, CellProps { span: 1, ..Default::default() }),
            Kind::CellWords => change(&mut t.rows[0].cells[1].blocks, Kind::WordsAdded, rev),
            Kind::RowAdded => t.rows[0].props.ins = Some(rev),
            Kind::RowRemoved => t.rows[0].props.del = Some(rev),
            Kind::NestedCell => {
                let Block::Table(inner) = first(&mut t.rows[1].cells[1].blocks, true) else { panic!("inner table") };
                inner.rows[0].cells[0].props.fmt_change = PropChange::boxed(rev, CellProps { span: 1, ..Default::default() });
            }
            _ => panic!("{kind:?} is no change of a table"),
        },
    }
}

pub(super) fn revision_of(doc: &mut Document, kind: Kind, author: &str) -> u32 {
    let sort = match kind {
        Kind::WordsAdded | Kind::MarkAdded | Kind::CellWords | Kind::RowAdded => RevisionKind::Insert,
        Kind::WordsRemoved | Kind::MarkRemoved | Kind::RowRemoved => RevisionKind::Delete,
        _ => RevisionKind::Format,
    };
    revision(doc, sort, author, None)
}

/// Run `command`; whether it changed the content (the list of revisions aside, which it empties).
fn changes_content(s: &mut Session, command: &str) -> bool {
    let without = |s: &Session| {
        let mut doc = s.doc.clone();
        doc.revisions.clear();
        doc
    };
    let before = without(s);
    run(s, command, json!({}));
    !before.same_content(&without(s))
}

/// The count is `total`, and 0 exactly when Accept all has nothing to do; afterwards nothing is
/// left, and the same for Reject all.
fn agrees(s: &mut Session, total: usize, what: &str) {
    let open = open_changes(s);
    assert_eq!(open.total(), total, "{what}: {open:?}");
    assert_eq!(open.is_empty(), total == 0, "{what}");
    let start = s.doc.clone();
    for command in ["review.acceptAll", "review.rejectAll"] {
        s.doc = start.clone();
        let changed = changes_content(s, command);
        if command == "review.acceptAll" {
            assert_eq!(changed, total > 0, "{what}: Accept all changes something exactly when something is open");
        }
        assert_eq!(open_changes(s).total(), 0, "{what}: nothing is open after {command}");
        assert!(!changes_content(s, "review.acceptAll"), "{what}: nothing is left to accept after {command}");
    }
    s.doc = start;
}

#[test]
fn a_document_without_changes_has_none_open() {
    let (mut s, _) = fixture();
    agrees(&mut s, 0, "clean");
    // A revision that nothing refers to any more (its words were deleted) is no open change.
    revision(&mut s.doc, RevisionKind::Insert, "Ana", None);
    revision(&mut s.doc, RevisionKind::Format, "Bo", None);
    agrees(&mut s, 0, "left-over revisions");
    let mut empty = Session::new(Document::new());
    agrees(&mut empty, 0, "a new document");
}

/// Every kind of change, in every kind of story: counted once, and Accept all agrees.
#[test]
fn every_kind_in_every_story_counts_as_accept_all_settles_it() {
    let (s, stories) = fixture();
    let clean = s.doc;
    for (name, story) in stories {
        for kind in KINDS {
            let what = format!("{kind:?} in the {name}");
            let mut s = Session::new(clean.clone());
            s.view.proofing = false;
            let rev = revision_of(&mut s.doc, kind, "Ana");
            change(s.doc.story_mut(story).unwrap(), kind, rev);
            agrees(&mut s, 1, &what);
            let open = open_changes(&s);
            let body = story == StoryRef::Body;
            let expected = match kind {
                _ if body && kind.is_text() => (1, 0, 0),
                Kind::Letters | Kind::Mark | Kind::Paragraph if body => (0, 1, 0),
                _ => (0, 0, 1),
            };
            assert_eq!((open.cards.len(), open.formats.len(), open.others.len()), expected, "{what}: a card only for the text of the body");
            assert_eq!(open.has_place(), expected.2 == 1 && !matches!(name, "comment" | "hidden header"), "{what}: a place to go to");
        }
    }
}

#[test]
fn the_last_section_counts() {
    let (mut s, _) = fixture();
    let rev = revision(&mut s.doc, RevisionKind::Format, "Ana", None);
    s.doc.last_section.fmt_change = PropChange::boxed(rev, SectionProps::default());
    agrees(&mut s, 1, "the last section");
    assert!(open_changes(&s).has_place());
}

/// The lines above the notes are no stories, but Accept all settles them too.
#[test]
fn note_separators_count() {
    let (s, _) = fixture();
    let clean = s.doc;
    for kind in KINDS {
        // Accept all leaves the words in a separator's table alone (Word has no tables there).
        if kind == Kind::CellWords {
            continue;
        }
        for which in 0..3 {
            let what = format!("{kind:?} in note separator {which}");
            let mut s = Session::new(clean.clone());
            s.view.proofing = false;
            let rev = revision_of(&mut s.doc, kind, "Ana");
            let mut blocks = vec![para_block(Paragraph::with_text("the line", CharProps::default())), Arc::new(table())];
            change(&mut blocks, kind, rev);
            match which {
                0 => s.doc.footnote_separators.separator = Some(blocks),
                1 => s.doc.footnote_separators.continuation_separator = Some(blocks),
                _ => s.doc.endnote_separators.continuation_notice = Some(blocks),
            }
            agrees(&mut s, 1, &what);
            let open = open_changes(&s);
            assert!(open.cards.is_empty() && !open.has_place(), "{what}: nowhere to go");
        }
    }
}

/// Everything at once, each by somebody else: none hides another.
#[test]
fn all_kinds_together_count_one_by_one() {
    let (mut s, stories) = fixture();
    let mut total = 0;
    for (name, story) in stories {
        for kind in [Kind::WordsAdded, Kind::Mark, Kind::Paragraph, Kind::Table, Kind::Cell, Kind::RowAdded] {
            let rev = revision_of(&mut s.doc, kind, &format!("{kind:?} {name}"));
            change(s.doc.story_mut(story).unwrap(), kind, rev);
            total += 1;
        }
    }
    agrees(&mut s, total, "all together");
}

pub(super) fn tracked(text: &str) -> Session {
    let mut s = Session::new(Document::new());
    s.view.proofing = false;
    run(&mut s, "document.setText", json!({"text": text}));
    s.author = "Ana".into();
    run(&mut s, "review.trackChanges", json!({"value": true}));
    s
}

pub(super) fn select(s: &mut Session, (b0, o0): (usize, usize), (b1, o1): (usize, usize)) {
    run(s, "select.range", json!({"anchor": {"block": b0, "off": o0}, "focus": {"block": b1, "off": o1}}));
}

/// One command is one change, however many letters, paragraphs or cells it formatted.
#[test]
fn what_one_command_formatted_is_one_change() {
    let mut s = tracked("One line.\nTwo lines.\nThree lines.");
    select(&mut s, (0, 2), (2, 3));
    run(&mut s, "format.bold", json!({}));
    agrees(&mut s, 1, "bold over three paragraphs");

    let mut s = tracked("One line.\nTwo lines.\nThree lines.");
    let rev = revision(&mut s.doc, RevisionKind::Format, "Ana", None);
    for block in [0, 2] {
        letters(s.doc.para_mut(StoryRef::Body, &Path::top(block)).unwrap(), &|c| c.fmt_change = PropChange::boxed(rev, CharProps::default()));
    }
    agrees(&mut s, 2, "untouched text between them");

    let (mut s, _) = fixture();
    let rev = revision(&mut s.doc, RevisionKind::Format, "Ana", None);
    let Block::Table(t) = first(&mut s.doc.body, true) else { panic!("table") };
    for row in &mut t.rows {
        for cell in &mut row.cells {
            cell.props.fmt_change = PropChange::boxed(rev, CellProps { span: 1, ..Default::default() });
        }
    }
    agrees(&mut s, 1, "four shaded cells");

    let (mut s, _) = fixture();
    for author in ["Ana", "Bo"] {
        let rev = revision(&mut s.doc, RevisionKind::Format, author, None);
        let at = usize::from(author == "Bo");
        let Block::Table(t) = first(&mut s.doc.body, true) else { panic!("table") };
        t.rows[at].cells[0].props.fmt_change = PropChange::boxed(rev, CellProps { span: 1, ..Default::default() });
    }
    agrees(&mut s, 2, "cells shaded by two people");
}

/// A row goes with the words its author suggested in it: it isn't counted beside their card.
#[test]
fn a_row_with_its_authors_words_is_the_card_alone() {
    for (author, others) in [("Ana", 0), ("Bo", 1)] {
        let (mut s, _) = fixture();
        let words = revision(&mut s.doc, RevisionKind::Insert, "Ana", None);
        let row = revision(&mut s.doc, RevisionKind::Insert, author, None);
        change(&mut s.doc.body, Kind::CellWords, words);
        change(&mut s.doc.body, Kind::RowAdded, row);
        agrees(&mut s, 1 + others, author);
        let open = open_changes(&s);
        assert_eq!((open.cards.len(), open.others.len()), (1, others), "{author}'s row with Ana's words");
    }
}

/// A passage moved by cutting and pasting is one change, not two.
#[test]
fn a_move_is_one_change() {
    let mut s = tracked("First one.\nSecond one.\nThird one.");
    select(&mut s, (1, 0), (2, 0));
    run(&mut s, "edit.cut", json!({}));
    run(&mut s, "caret.set", json!({"pos": {"block": 0, "off": 0}}));
    run(&mut s, "edit.paste", json!({}));
    assert!(s.doc.revisions.iter().any(|r| r.move_name.is_some()), "it is a tracked move");
    agrees(&mut s, 1, "a moved paragraph");
    let open = open_changes(&s);
    assert_eq!((open.cards.len(), open.others.len(), open.has_place()), (0, 1, true));
}

/// A move from a place nobody can go to is found at its other end.
#[test]
fn a_move_out_of_a_hidden_story_leads_to_the_end_that_shows() {
    let (mut s, stories) = fixture();
    let footnote = stories.iter().find(|(n, _)| *n == "footnote").unwrap().1;
    let comment = stories.iter().find(|(n, _)| *n == "comment").unwrap().1;
    let from = revision(&mut s.doc, RevisionKind::Delete, "Ana", Some("move1"));
    let to = revision(&mut s.doc, RevisionKind::Insert, "Ana", Some("move1"));
    change(s.doc.story_mut(comment).unwrap(), Kind::WordsRemoved, from);
    change(s.doc.story_mut(footnote).unwrap(), Kind::WordsAdded, to);
    agrees(&mut s, 1, "a move between stories");
    let open = open_changes(&s);
    assert_eq!(open.others[0].at.as_ref().map(|(a, _)| a.story), Some(footnote));
}

/// "Go to" visits each change without a card that has a place, in reading order (as Next comment
/// does), and starts again after the last.
#[test]
fn go_to_visits_every_place_and_starts_again() {
    let (mut s, stories) = fixture();
    let mut total = 0;
    // Formatted letters have a card in the body: there, a changed list number.
    for (name, story) in &stories {
        let kind = if *story == StoryRef::Body { Kind::Numbering } else { Kind::Letters };
        let rev = revision_of(&mut s.doc, kind, name);
        change(s.doc.story_mut(*story).unwrap(), kind, rev);
        total += 1;
    }
    let open = open_changes(&s);
    assert_eq!(open.total(), total);
    let shown = s.doc.shown_stories();
    let expected: Vec<StoryRef> = shown.iter().copied().filter(|st| stories.iter().any(|(_, x)| x == st)).collect();
    assert_eq!(expected.len(), total - 2, "all but the comment's text and the header on no page");
    s.sel = Selection::caret(Pos::body(0, 0));
    let mut visited = Vec::new();
    for _ in 0..=expected.len() {
        assert!(go_to_next_other(&mut s, &open));
        let (a, b) = s.sel.ordered();
        if a.story == StoryRef::Body {
            assert!(a.off == 0 && b.off > 3, "the whole numbered paragraph is selected");
        } else {
            assert_eq!(b.off - a.off, 3, "the changed letters are selected");
        }
        visited.push(a.story);
    }
    assert_eq!(visited[..expected.len()], expected[..]);
    assert_eq!(visited.last(), expected.first(), "after the last comes the first again");
}

#[test]
fn go_to_goes_nowhere_without_a_place() {
    let (mut s, stories) = fixture();
    let before = s.sel.clone();
    let open = open_changes(&s);
    assert!(!open.has_place() && !go_to_next_other(&mut s, &open));
    let comment = stories.iter().find(|(n, _)| *n == "comment").unwrap().1;
    let rev = revision_of(&mut s.doc, Kind::Letters, "Ana");
    change(s.doc.story_mut(comment).unwrap(), Kind::Letters, rev);
    let open = open_changes(&s);
    assert!(open.total() == 1 && !open.has_place() && !go_to_next_other(&mut s, &open));
    assert_eq!(s.sel, before, "the selection stays");
    // The list is older than the document: the caret still lands in the text.
    let rev = revision_of(&mut s.doc, Kind::Numbering, "Ana");
    change(&mut s.doc.body, Kind::Numbering, rev);
    let old = open_changes(&s);
    run(&mut s, "document.setText", json!({"text": "x"}));
    assert!(go_to_next_other(&mut s, &old));
    assert!(s.sel.focus.off <= 1, "{:?}", s.sel);
}

/// `w:author` and `w:date` of the change made at minute `n`: no two of them are one change.
pub(super) fn by(author: &str, n: u32) -> String {
    format!(r#"w:id="{n}" w:author="{author}" w:date="2026-03-01T10:{n:02}:00Z""#)
}

/// A document with every kind of tracked change as Word writes it, in the body, a header, a footnote
/// and the line above the footnotes.
fn word_like() -> Vec<u8> {
    const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let words = |t: &str| format!(r#"<w:r><w:t xml:space="preserve">{t}</w:t></w:r>"#);
    let added = |a: &str, n: u32, t: &str| format!("<w:ins {}>{}</w:ins>", by(a, n), words(t));
    let removed = |a: &str, n: u32, t: &str| format!(r#"<w:del {}><w:r><w:delText xml:space="preserve">{t}</w:delText></w:r></w:del>"#, by(a, n));
    let paras = [
        // 1 card: a replace. 1 card: an added paragraph mark.
        format!("<w:p>{}{}{}{}</w:p>", words("Keep "), removed("Ana", 1, "old"), added("Ana", 1, "new"), words(" words.")),
        format!("<w:p><w:pPr><w:rPr><w:ins {}/></w:rPr></w:pPr>{}</w:p>", by("Bo", 2), words("Split here")),
        format!("<w:p>{}</w:p>", words("and on.")),
        // 3 cards: bold letters, a formatted paragraph mark, a centred paragraph. 1 other: a new number.
        format!(
            "<w:p><w:r><w:rPr><w:b/><w:rPrChange {}><w:rPr/></w:rPrChange></w:rPr><w:t>Bold</w:t></w:r><w:r><w:t> not</w:t></w:r></w:p>",
            by("Ana", 3)
        ),
        format!("<w:p><w:pPr><w:rPr><w:i/><w:rPrChange {}><w:rPr/></w:rPrChange></w:rPr></w:pPr>{}</w:p>", by("Ana", 4), words("Mark")),
        format!(r#"<w:p><w:pPr><w:jc w:val="center"/><w:pPrChange {}><w:pPr/></w:pPrChange></w:pPr>{}</w:p>"#, by("Bo", 5), words("Centred")),
        format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/><w:numberingChange {} w:original="1."/></w:numPr></w:pPr>{}</w:p>"#,
            by("Ana", 6),
            words("Numbered")
        ),
        // 1 other: a move, both ends.
        format!(
            r#"<w:p><w:moveFromRangeStart {0} w:name="move1"/><w:moveFrom {0}>{1}</w:moveFrom><w:moveFromRangeEnd w:id="7"/>{2}</w:p>"#,
            by("Bo", 7),
            words("Moved."),
            words("Stays.")
        ),
        format!(
            r#"<w:p>{2}<w:moveToRangeStart {0} w:name="move1"/><w:moveTo {0}>{1}</w:moveTo><w:moveToRangeEnd w:id="8"/></w:p>"#,
            by("Bo", 8),
            words("Moved."),
            words("Here: ")
        ),
    ];
    // 4 others: the table, a row and a cell formatted, and an empty row added. 1 card: Bo's words
    // in the row he added.
    let table = format!(
        r#"<w:tbl><w:tblPr><w:jc w:val="center"/><w:tblPrChange {}><w:tblPr/></w:tblPrChange></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:trPr><w:cantSplit/><w:trPrChange {}><w:trPr/></w:trPrChange></w:trPr><w:tc><w:tcPr><w:shd w:val="clear" w:color="auto" w:fill="FFFF00"/><w:tcPrChange {}><w:tcPr/></w:tcPrChange></w:tcPr><w:p>{}</w:p></w:tc></w:tr><w:tr><w:trPr><w:ins {}/></w:trPr><w:tc><w:tcPr/><w:p/></w:tc></w:tr><w:tr><w:trPr><w:ins {}/></w:trPr><w:tc><w:tcPr/><w:p>{}</w:p></w:tc></w:tr></w:tbl>"#,
        by("Ana", 9),
        by("Bo", 10),
        by("Ana", 11),
        words("cell"),
        by("Ana", 12),
        by("Bo", 13),
        added("Bo", 13, "a new row")
    );
    // 1 other: the page turned.
    let section = format!(
        r#"<w:sectPr><w:headerReference w:type="default" r:id="rId1"/><w:pgSz w:w="15840" w:h="12240" w:orient="landscape"/><w:sectPrChange {}><w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr></w:sectPrChange></w:sectPr>"#,
        by("Bo", 14)
    );
    let last = r#"<w:p><w:r><w:t>Noted</w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r></w:p>"#;
    let document = format!("<w:document {NS}><w:body>{}{table}{last}{section}</w:body></w:document>", paras.concat());
    // 3 others: a word in the header, one in the footnote, one in the line above the footnotes.
    let header = format!("<w:hdr {NS}><w:p>{}{}</w:p></w:hdr>", words("Head"), added("Ana", 15, "er"));
    let notes = format!(
        r#"<w:footnotes {NS}><w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r>{}</w:p></w:footnote><w:footnote w:id="1"><w:p><w:r><w:footnoteRef/></w:r>{}{}</w:p></w:footnote></w:footnotes>"#,
        added("Bo", 16, "line"),
        words("A note"),
        removed("Ana", 17, " too long")
    );
    let numbering = format!(
        r#"<w:numbering {NS}><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    );
    let rel = |id: &str, kind: &str, to: &str| format!(r#"<Relationship Id="{id}" Type="{REL}/{kind}" Target="{to}"/>"#);
    let rels = |all: &[String]| {
        format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}</Relationships>"#, all.concat())
    };
    let files = [
        ("_rels/.rels", rels(&[rel("rId1", "officeDocument", "word/document.xml")])),
        (
            "word/_rels/document.xml.rels",
            rels(&[rel("rId1", "header", "header1.xml"), rel("rId2", "footnotes", "footnotes.xml"), rel("rId3", "numbering", "numbering.xml")]),
        ),
        ("word/document.xml", document),
        ("word/header1.xml", header),
        ("word/footnotes.xml", notes),
        ("word/numbering.xml", numbering),
    ];
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in &files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn a_file_with_words_own_markup_counts_everything() {
    let mut s = Session::new(wordcraft_docx::read(&word_like()).unwrap());
    s.view.proofing = false;
    let open = open_changes(&s);
    assert_eq!((open.cards.len(), open.formats.len(), open.others.len()), (3, 3, 10), "{open:?}");
    assert_eq!(open.others.iter().filter(|o| o.at.is_none()).count(), 1, "only the line above the footnotes has no place");
    agrees(&mut s, 16, "every kind as Word writes it");
    // Saved here and opened again, it is the same.
    let back = Session::new(wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap());
    let again = open_changes(&back);
    assert_eq!((again.cards.len(), again.formats.len(), again.others.len()), (3, 3, 10), "after a save: {again:?}");
}
