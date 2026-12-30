//! StarDocs card 497: Accept and Reject at the selection settle the one change that is shown, that
//! person's and of that kind only; one by one comes to the same as all at once.

use std::io::Write;
use std::sync::Arc;

use serde_json::json;
use wordcraft_doc::props::{Align, Border, Borders, CellProps, CharProps, NumChange, ParaProps, PropChange, VAlign};
use wordcraft_doc::resolve::ResolvedPara;
use wordcraft_doc::{Block, Document, Paragraph, Path, Pos, RevisionKind, SectionProps, StoryRef};

use super::open_changes_tests::{KINDS, Kind, by, change, fixture, letters, revision, revision_of, run, select, table, tracked};
use super::{Card, CardId, go_to_next_other, open_changes};
use crate::cmd::para::selected_on_page;
use crate::cmd::{fmt_revisions, pos_json};
use crate::io::{open_bytes, save_bytes};
use crate::{Selection, Session};

pub(super) fn command(accept: bool) -> &'static str {
    if accept { "review.accept" } else { "review.reject" }
}

/// Accept or Reject as the menu does.
pub(super) fn settle(s: &mut Session, accept: bool) {
    run(s, command(accept), json!({"group": true}));
}

pub(super) fn total(s: &Session) -> usize {
    open_changes(s).total()
}

fn go_to(s: &mut Session) {
    let open = open_changes(s);
    assert!(go_to_next_other(s, &open), "somewhere to go: {open:?}");
}

/// Accept or Reject on the card `id`.
pub(super) fn on_card(s: &mut Session, id: &CardId, accept: bool) {
    run(s, command(accept), json!({"card": id}));
}

/// The first card for formatting.
pub(super) fn format_card(s: &Session) -> Option<CardId> {
    open_changes(s).formats.first().map(|f| Card::Format(f).id())
}

/// Settle one change that isn't suggested words: on its card, or where "Go to" shows it.
fn settle_one(s: &mut Session, accept: bool) {
    match format_card(s) {
        Some(id) => on_card(s, &id, accept),
        None => {
            go_to(s);
            settle(s, accept);
        }
    }
}

/// The document without the list of revisions, which only Accept all and Reject all empty.
pub(super) fn content(s: &Session) -> Document {
    let mut doc = s.doc.clone();
    doc.revisions.clear();
    doc
}

/// What Accept all or Reject all makes of the document `s` has now.
pub(super) fn all_at_once(s: &Session, accept: bool) -> Document {
    let mut s = Session::new(s.doc.clone());
    s.view.proofing = false;
    run(&mut s, if accept { "review.acceptAll" } else { "review.rejectAll" }, json!({}));
    content(&s)
}

/// Settle everything one by one: what has no card through "Go to", then formatting, which goes with
/// the words it is on when those are refused, then the words. Each step settles exactly one change.
fn one_by_one(s: &mut Session, accept: bool, what: &str) {
    run(s, "caret.docStart", json!({}));
    let mut left = total(s);
    while open_changes(s).has_place() {
        go_to(s);
        settle(s, accept);
        assert_eq!(total(s), left - 1, "{what}: only the change shown is settled, {left} were open");
        left -= 1;
    }
    while let Some(id) = format_card(s) {
        on_card(s, &id, accept);
        assert_eq!(total(s), left - 1, "{what}: only the formatting on the card is settled, {left} were open");
        left -= 1;
    }
    while let Some(g) = open_changes(s).cards.into_iter().next() {
        run(s, command(accept), json!({"pos": pos_json(&g.start)}));
        assert_eq!(total(s), left - 1, "{what}: only the card clicked is settled, {left} were open");
        left -= 1;
    }
    assert_eq!(left, 0, "{what}: everything is settled");
}

pub(super) fn para(s: &Session, block: usize) -> &Paragraph {
    s.doc.para(StoryRef::Body, &Path::top(block)).unwrap()
}

pub(super) fn para_mut(s: &mut Session, block: usize) -> &mut Paragraph {
    s.doc.para_mut(StoryRef::Body, &Path::top(block)).unwrap()
}

/// Each paragraph's text and style.
fn styles(doc: &Document) -> Vec<(String, Option<String>)> {
    doc.body.iter().filter_map(|b| b.as_para()).map(|p| (p.text.clone(), p.props.style.clone())).collect()
}

/// Ana changed the list number of the first paragraph: that has no card.
fn renumber(s: &mut Session) {
    let rev = revision(&mut s.doc, RevisionKind::Format, "Ana", None);
    para_mut(s, 0).props.num_change = Some(Box::new(NumChange { rev, original: "1.".into() }));
    para_mut(s, 0).touch();
}

fn renumbered(s: &Session) -> bool {
    para(s, 0).props.num_change.is_some()
}

/// Ana changed the paragraph's number, then Bo wrote a word in it.
fn renumbered_with_a_word() -> Session {
    let mut s = tracked("One line.\nTwo lines.");
    renumber(&mut s);
    s.author = "Bo".into();
    run(&mut s, "caret.set", json!({"pos": {"block": 0, "off": 4}}));
    run(&mut s, "text.insert", json!({"text": "long "}));
    assert_eq!(total(&s), 2);
    s
}

/// Ana put the words of the first cell at its bottom.
fn cell_at_the_bottom() -> Session {
    let mut s = tracked("One line.");
    s.doc.body.insert(0, Arc::new(table()));
    let rev = revision(&mut s.doc, RevisionKind::Format, "Ana", None);
    let Block::Table(t) = Arc::make_mut(&mut s.doc.body[0]) else { panic!("a table") };
    let cell = &mut t.rows[0].cells[0];
    cell.props.fmt_change = PropChange::boxed(rev, cell.props.clone());
    cell.props.valign = Some(VAlign::Bottom);
    s
}

fn in_cell(off: usize) -> Pos {
    Pos { story: StoryRef::Body, path: Path(vec![0, 0, 0, 0]), off }
}

/// The words of the first cell, and whether they are at its bottom.
fn cell_looks(s: &Session) -> (String, bool) {
    (s.doc.para_at(&in_cell(0)).unwrap().text.clone(), first_cell(s).props.valign == Some(VAlign::Bottom))
}

#[test]
fn go_to_then_accept_or_reject_settles_only_what_is_shown() {
    for accept in [true, false] {
        let mut s = cell_at_the_bottom();
        s.author = "Bo".into();
        s.sel = Selection::caret(in_cell(5));
        run(&mut s, "text.insert", json!({"text": "of "}));
        assert_eq!((total(&s), cell_looks(&s)), (2, ("cell of a".to_string(), true)));
        let before = content(&s);
        go_to(&mut s);
        settle(&mut s, accept);
        let open = open_changes(&s);
        assert_eq!((open.cards.len(), open.others.len()), (1, 0), "accept {accept}: Bo's word is still a suggestion");
        assert_eq!(open.cards[0].author, "Bo");
        assert_eq!(cell_looks(&s), ("cell of a".to_string(), accept), "Accept keeps the new place, Reject brings the old one back");
        run(&mut s, "edit.undo", json!({}));
        assert!(content(&s).same_content(&before), "accept {accept}: one Undo brings it back");
    }
}

/// The words fill the cell that was formatted: the selection alone can't tell them apart.
#[test]
fn go_to_tells_a_cells_formatting_from_the_words_in_the_same_place() {
    for accept in [true, false] {
        let mut s = cell_at_the_bottom();
        let words = revision(&mut s.doc, RevisionKind::Insert, "Bo", None);
        let p = s.doc.para_mut(StoryRef::Body, &in_cell(0).path).unwrap();
        let len = p.len();
        p.format(0, len, &|c| c.ins = Some(words)).unwrap();
        p.touch();
        assert_eq!(total(&s), 2);
        go_to(&mut s);
        settle(&mut s, accept);
        let open = open_changes(&s);
        assert_eq!((open.cards.len(), open.others.len()), (1, 0), "accept {accept}: the words stay open");
        assert_eq!(cell_looks(&s), ("cell a".to_string(), accept));
    }
}

/// Bo's words fill the first paragraph; Ana formatted the paragraph, or its last letters.
fn formatted_words(letters_only: bool) -> Session {
    let mut s = tracked("One line.\nTwo lines.");
    let words = revision(&mut s.doc, RevisionKind::Insert, "Bo", None);
    let format = revision(&mut s.doc, RevisionKind::Format, "Ana", None);
    let p = para_mut(&mut s, 0);
    let len = p.len();
    p.format(0, len, &|c| c.ins = Some(words)).unwrap();
    if letters_only {
        letters(p, &|c| {
            c.bold = Some(true);
            c.fmt_change = PropChange::boxed(format, Default::default());
        });
    } else {
        p.props.align = Some(Align::Center);
        p.props.fmt_change = PropChange::boxed(format, Default::default());
    }
    p.touch();
    s
}

/// "Next suggestion", "Previous suggestion" and the menu where there is nothing to settle select
/// the formatting inside somebody's words: Accept and Reject settle that, and never the words.
#[test]
fn next_and_previous_tell_formatting_from_the_words_in_the_same_place() {
    let to = |s: &mut Session, block: usize, off: usize| run(s, "caret.set", json!({"pos": {"block": block, "off": off}}));
    for accept in [true, false] {
        for (way, letters_only) in [("next", false), ("previous", true), ("nothing here", false)] {
            let mut s = formatted_words(letters_only);
            match way {
                "next" => {
                    to(&mut s, 0, 0);
                    run(&mut s, "review.nextChange", json!({}));
                }
                "previous" => {
                    to(&mut s, 1, 4);
                    run(&mut s, "review.previousChange", json!({}));
                }
                _ => {
                    to(&mut s, 1, 4);
                    settle(&mut s, accept);
                    assert_eq!(total(&s), 2, "nothing is settled there");
                }
            }
            let from = if letters_only { 6 } else { 0 };
            assert_eq!(s.sel.ordered(), (Pos::body(0, from), Pos::body(0, 9)), "{way}: the formatting is selected");
            settle(&mut s, accept);
            let open = open_changes(&s);
            assert_eq!((open.cards.len(), open.total()), (1, 1), "{way}, accept {accept}: only the formatting is settled");
            assert_eq!(para(&s, 0).text, "One line.", "{way}, accept {accept}");
        }
    }
}

/// "Go to" showed the changed number; the menu then goes on to the words, which cover the same place.
#[test]
fn after_go_to_previous_can_show_the_words_in_the_same_place() {
    let mut s = tracked("One line.\nTwo lines.");
    let words = revision(&mut s.doc, RevisionKind::Insert, "Bo", None);
    let len = para(&s, 0).len();
    para_mut(&mut s, 0).format(0, len, &|c| c.ins = Some(words)).unwrap();
    renumber(&mut s);
    go_to(&mut s);
    let shown = s.sel.clone();
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "review.previousChange", json!({}));
    assert!(s.sel == shown, "the same selection");
    settle(&mut s, false);
    let open = open_changes(&s);
    assert_eq!((open.cards.len(), para(&s, 0).text.contains("One")), (0, false), "the words are refused");
}

/// The words first and then the formatting on them comes to the same as all at once.
#[test]
fn the_words_and_then_the_formatting_on_them() {
    for letters_only in [true, false] {
        let mut s = formatted_words(letters_only);
        let all = all_at_once(&s, true);
        run(&mut s, "review.accept", json!({"pos": pos_json(&Pos::body(0, 3))}));
        let open = open_changes(&s);
        assert_eq!((open.cards.len(), open.total()), (0, 1), "the formatting is still open");
        settle_one(&mut s, true);
        assert_eq!(total(&s), 0);
        assert!(content(&s).same_content(&all));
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
    let mut s = renumbered_with_a_word();
    go_to(&mut s);
    run(&mut s, "caret.set", json!({"pos": {"block": 0, "off": 6}}));
    settle(&mut s, false);
    let open = open_changes(&s);
    assert_eq!((open.cards.len(), open.others.len()), (0, 1), "Bo's word went, Ana's number is open");
    assert_eq!((para(&s, 0).text.as_str(), renumbered(&s)), ("One line.", true));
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

#[test]
fn one_undo_brings_a_settled_move_or_row_back() {
    for accept in [true, false] {
        let mut moved = moved_headings(2);
        run(&mut moved, "caret.set", json!({"pos": {"block": 0, "off": 3}}));
        let (mut row, _) = fixture();
        let rev = revision_of(&mut row.doc, Kind::RowAdded, "Ana");
        change(&mut row.doc.body, Kind::RowAdded, rev);
        go_to(&mut row);
        for (what, mut s) in [("move", moved), ("row", row)] {
            let before = s.doc.clone();
            settle(&mut s, accept);
            assert_eq!(total(&s), 0, "{what}, accept {accept}");
            run(&mut s, "edit.undo", json!({}));
            assert!(s.doc.same_content(&before), "{what}, accept {accept}");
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
    // Refused, the moved words go from where they are now, and the formatting on them too.
    for (accept, bold_first) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut s = moved_headings(1);
        let bold = revision(&mut s.doc, RevisionKind::Format, "Bo", None);
        para_mut(&mut s, 0).format(0, 3, &|c| c.fmt_change = PropChange::boxed(bold, Default::default())).unwrap();
        assert_eq!(total(&s), 2);
        let start = Session::new(s.doc.clone());
        if bold_first {
            settle_one(&mut s, accept);
        } else {
            go_to(&mut s);
            settle(&mut s, accept);
        }
        assert_eq!(total(&s), usize::from(bold_first || accept), "accept {accept}, bold first {bold_first}");
        while total(&s) > 0 {
            settle_one(&mut s, accept);
        }
        assert!(content(&s).same_content(&all_at_once(&start, accept)), "accept {accept}, bold first {bold_first}");
    }
}

/// Bo's new words, which Cy put in italics, were then moved away by Ana: "Next suggestion" selects
/// the words, and Accept or Reject settles their move, not the formatting in the same place.
#[test]
fn next_on_added_words_that_were_moved_settles_the_move() {
    for accept in [true, false] {
        let what = format!("accept {accept}");
        let mut s = moved_headings(1);
        let added = revision(&mut s.doc, RevisionKind::Insert, "Bo", None);
        let slanted = revision(&mut s.doc, RevisionKind::Format, "Cy", None);
        let p = para_mut(&mut s, 2);
        let len = p.len();
        p.format(0, len, &|c| {
            c.ins = Some(added);
            c.italic = Some(true);
            c.fmt_change = PropChange::boxed(slanted, Default::default());
        })
        .unwrap();
        p.touch();
        let open = open_changes(&s);
        assert_eq!((open.cards.len(), open.formats.len(), open.others.len()), (0, 1, 1), "{what}: the formatting and the move: {open:?}");
        run(&mut s, "caret.set", json!({"pos": {"block": 1, "off": 10}}));
        run(&mut s, "review.nextChange", json!({}));
        assert_eq!(s.sel.ordered(), (Pos::body(2, 0), Pos::body(2, len)), "{what}: the words are selected");
        settle(&mut s, accept);
        let text: Vec<String> = styles(&s.doc).into_iter().map(|(text, _)| text).collect();
        let open = open_changes(&s);
        if accept {
            assert_eq!(text, ["Second one.", "First one.", "Third one."], "{what}");
            assert!(open.is_empty(), "{what}: the old place went with all that was on it: {open:?}");
        } else {
            assert_eq!(text, ["First one.", "Second one.", "Third one."], "{what}");
            assert_eq!((open.cards.len(), open.formats.len(), open.others.len()), (1, 1, 0), "{what}: Bo's words and Cy's formatting: {open:?}");
        }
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

/// `who` formats while Track Changes is off: that is no suggestion.
fn directly(s: &mut Session, who: &str, at: Format, second: bool, on: bool) {
    s.doc.settings.track_changes = false;
    formats(s, who, at, second, on);
    s.doc.settings.track_changes = true;
}

/// Ana suggests one setting and Bo sets another one, in either order: refusing Ana's leaves Bo's.
#[test]
fn a_direct_change_stays_whatever_becomes_of_the_suggestion_there() {
    for at in FORMATS {
        for ana_first in [true, false] {
            for accept in [true, false] {
                let what = format!("{at:?}, Ana first {ana_first}, accept {accept}");
                let mut s = plain();
                if ana_first {
                    formats(&mut s, "Ana", at, false, true);
                    directly(&mut s, "Bo", at, true, true);
                } else {
                    directly(&mut s, "Bo", at, true, true);
                    formats(&mut s, "Ana", at, false, true);
                }
                assert_eq!(total(&s), 1, "{what}: Ana's change is open");
                assert_eq!(s.doc.revisions.last().map(|r| r.author.as_str()), Some("Ana"), "{what}: under her name");
                settle_one(&mut s, accept);
                let mut want = plain();
                set(&mut want, at, false, accept);
                set(&mut want, at, true, true);
                assert_eq!(total(&s), 0, "{what}");
                assert!(content(&s).same_content(&content(&want)), "{what}");
            }
        }
    }
}

/// Both changed the same setting: Bo's counts, and nothing is suggested for it any more.
#[test]
fn a_direct_change_of_the_same_setting_ends_the_suggestion_for_it() {
    for at in FORMATS {
        let mut s = plain();
        let clean = content(&s);
        formats(&mut s, "Ana", at, false, true);
        directly(&mut s, "Bo", at, false, false);
        assert_eq!(total(&s), 0, "{at:?}: nothing is left of it");
        assert!(content(&s).same_content(&clean), "{at:?}");
        for accept in [true, false] {
            let mut s = plain();
            formats(&mut s, "Ana", at, false, true);
            formats(&mut s, "Ana", at, true, true);
            directly(&mut s, "Bo", at, false, false);
            assert_eq!(total(&s), 1, "{at:?}: Ana's other setting is still a suggestion");
            settle_one(&mut s, accept);
            let mut want = plain();
            set(&mut want, at, true, accept);
            assert!(content(&s).same_content(&content(&want)), "{at:?}, accept {accept}");
        }
    }
}

/// What a command formats, as a test asks for it.
type Shows = fn(&Session) -> bool;

/// Ana's command, Bo's command, and whether each one's formatting shows.
type Pair = ((&'static str, serde_json::Value, Shows), (&'static str, serde_json::Value, Shows));

fn first_cell(s: &Session) -> &wordcraft_doc::Cell {
    let table = s.doc.body.iter().find_map(|b| if let Block::Table(t) = &**b { Some(t) } else { None });
    &table.unwrap().rows[0].cells[0]
}

fn pairs() -> Vec<Pair> {
    let bold: Shows = |s| para(s, 0).runs[0].props.bold == Some(true);
    let red: Shows = |s| para(s, 0).runs[0].props.color.is_some();
    let centred: Shows = |s| para(s, 0).props.align == Some(Align::Center);
    let spaced: Shows = |s| para(s, 0).props.space_before == Some(12.0);
    let heading: Shows = |s| para(s, 0).props.style.as_deref() == Some("Heading1");
    let shaded: Shows = |s| first_cell(s).props.shading.is_some();
    let lower: Shows = |s| first_cell(s).props.valign == Some(VAlign::Bottom);
    let bold = ("format.bold", json!({"value": true}), bold);
    let red = ("format.color", json!({"color": "FF0000"}), red);
    let centred = ("para.alignCenter", json!({}), centred);
    let spaced = ("para.spacing", json!({"before": 12}), spaced);
    let heading = ("para.style", json!({"style": "Heading 1"}), heading);
    let shaded = ("table.shading", json!({"color": "FFFF00"}), shaded);
    let lower = ("table.cellAlign", json!({"value": "bottomLeft"}), lower);
    vec![
        (bold.clone(), red.clone()),
        (red, bold),
        (centred.clone(), spaced.clone()),
        (spaced.clone(), centred.clone()),
        (centred, heading.clone()),
        (heading, spaced),
        (shaded.clone(), lower.clone()),
        (lower, shaded),
    ]
}

/// The commands themselves: one Undo takes Bo's back whole, and a saved file still knows.
#[test]
fn a_direct_change_over_a_suggestion_can_be_undone_and_saved() {
    for ((suggest, how, hers), (direct, with, his)) in pairs() {
        let what = format!("{suggest}, then {direct}");
        let mut s = tracked("One line.\nTwo lines.");
        s.doc.body.insert(1, Arc::new(table()));
        if suggest.starts_with("table") {
            s.sel = Selection::caret(Pos { story: StoryRef::Body, path: Path(vec![1, 0, 0, 0]), off: 0 });
        } else {
            run(&mut s, "select.range", json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 9}}));
        }
        run(&mut s, suggest, how);
        // The alignment of a cell is up or down in the cell, and left or right in its paragraphs: two.
        let open = if suggest == "table.cellAlign" { 2 } else { 1 };
        assert_eq!(total(&s), open, "{what}: Ana's change");
        s.author = "Bo".into();
        run(&mut s, "review.trackChanges", json!({"value": false}));
        let before = s.doc.clone();
        run(&mut s, direct, with);
        assert!(his(&s), "{what}: Bo's shows");
        assert_eq!(total(&s), open, "{what}: Ana's is still open");
        let bytes = save_bytes("a.docx", &s.doc).unwrap();
        for accept in [true, false] {
            let mut again = Session::new(open_bytes("a.docx", &bytes).unwrap());
            again.view.proofing = false;
            for (how, mut s) in [("as it is", Session::new(s.doc.clone())), ("saved and opened", again)] {
                run(&mut s, if accept { "review.acceptAll" } else { "review.rejectAll" }, json!({}));
                assert_eq!((hers(&s), his(&s)), (accept, true), "{what}, accept {accept}, {how}");
            }
        }
        run(&mut s, "edit.undo", json!({}));
        assert!(s.doc.same_content(&before), "{what}: one Undo takes Bo's back whole");
        run(&mut s, "review.rejectAll", json!({}));
        assert!(!hers(&s) && !his(&s), "{what}: and then nothing is left");
    }
}

/// Ana suggests a number where automatic spacing or an indent in characters was; Bo then sets
/// another number directly. Automatic spacing would win over his number if it came back.
#[test]
fn a_direct_number_stays_where_automatic_spacing_was() {
    let shown: [(&str, fn(&ResolvedPara) -> f32); 5] = [
        ("spaceBefore", |r| r.space_before),
        ("spaceAfter", |r| r.space_after),
        ("indentLeft", |r| r.indent_left),
        ("indentRight", |r| r.indent_right),
        ("indentFirst", |r| r.indent_first),
    ];
    for (key, read) in shown {
        for accept in [true, false] {
            let what = format!("{key}, accept {accept}");
            let mut s = tracked("One line.\nTwo lines.");
            para_mut(&mut s, 0).props = ParaProps {
                space_before_auto: Some(true),
                space_after_auto: Some(true),
                indent_left_chars: Some(2.0),
                indent_right_chars: Some(2.0),
                indent_first_chars: Some(2.0),
                ..Default::default()
            };
            para_mut(&mut s, 0).touch();
            run(&mut s, "caret.docStart", json!({}));
            run(&mut s, "para.set", json!({"props": {key: 12, "keepNext": true}}));
            assert_eq!(total(&s), 1, "{what}: Ana's change");
            s.author = "Bo".into();
            run(&mut s, "review.trackChanges", json!({"value": false}));
            run(&mut s, "para.set", json!({"props": {key: 6}}));
            assert_eq!(total(&s), 1, "{what}: Ana's other setting is still open");
            settle_one(&mut s, accept);
            assert_eq!(total(&s), 0, "{what}");
            assert_eq!(read(&selected_on_page(&s)[0]), 6.0, "{what}: Bo's number shows");
            assert_eq!(para(&s, 0).props.keep_next, accept.then_some(true), "{what}");
        }
    }
    // The same in a file from Word.
    let was = r#"<w:pPr><w:spacing w:before="100" w:beforeAutospacing="1"/></w:pPr>"#;
    let change = format!("<w:pPrChange {}>{was}</w:pPrChange>", by("Ana", 1));
    let now = format!(r#"<w:pPr><w:spacing w:before="240" w:beforeAutospacing="0"/>{change}</w:pPr>"#);
    let mut s = word_file(&format!("<w:p>{now}<w:r><w:t>One</w:t></w:r></w:p>"));
    run(&mut s, "caret.docStart", json!({}));
    run(&mut s, "para.spacing", json!({"before": 6}));
    run(&mut s, "review.rejectAll", json!({}));
    assert_eq!(selected_on_page(&s)[0].space_before, 6.0, "Word's automatic spacing doesn't win over it");
}

/// Format the letters `from..to` of the first paragraph, as a command does.
fn format_letters(s: &mut Session, (from, to): (usize, usize), f: &dyn Fn(&mut CharProps)) {
    let before = s.doc.clone();
    para_mut(s, 0).format(from, to, f).unwrap();
    para_mut(s, 0).touch();
    fmt_revisions::record(s, "x", &before);
}

/// Ana suggested two words in bold; Bo directly formats the start, the middle or the end of them,
/// or goes on past them.
#[test]
fn a_direct_change_over_part_of_the_suggested_words() {
    let bold = |on: bool| move |c: &mut CharProps| c.bold = on.then_some(true);
    let italic = |c: &mut CharProps| c.italic = Some(true);
    for at in [(0, 5), (3, 8), (6, 11), (6, 16)] {
        for same in [false, true] {
            for accept in [true, false] {
                let what = format!("{at:?}, the same setting {same}, accept {accept}");
                let mut s = tracked("First words here.");
                format_letters(&mut s, (0, 11), &bold(true));
                s.author = "Bo".into();
                s.doc.settings.track_changes = false;
                if same {
                    format_letters(&mut s, at, &bold(false));
                } else {
                    format_letters(&mut s, at, &italic);
                }
                // Without the middle, what is left of hers is in two places.
                let places = if same && at == (3, 8) { 2 } else { 1 };
                assert_eq!(total(&s), places, "{what}: Ana's is open");
                for _ in 0..places {
                    settle_one(&mut s, accept);
                }
                assert_eq!(total(&s), 0, "{what}");
                let mut want = tracked("First words here.");
                let p = para_mut(&mut want, 0);
                p.format(0, 11, &bold(accept)).unwrap();
                if same {
                    p.format(at.0, at.1, &bold(false)).unwrap();
                } else {
                    p.format(at.0, at.1, &italic).unwrap();
                }
                assert_eq!(para(&s, 0).runs, para(&want, 0).runs, "{what}");
            }
        }
    }
}

/// The suggestion came in a file from Word: another setting, and the same one, on all or on part
/// of the words.
#[test]
fn a_direct_change_over_a_suggestion_from_word() {
    let letters = format!("<w:rPr><w:b/><w:rPrChange {}><w:rPr/></w:rPrChange></w:rPr>", by("Ana", 1));
    let whole = format!(r#"<w:pPr><w:jc w:val="center"/><w:pPrChange {}><w:pPr/></w:pPrChange></w:pPr>"#, by("Ana", 2));
    let body = format!("<w:p>{whole}<w:r>{letters}<w:t>One line.</w:t></w:r></w:p>");
    for to in [9, 3] {
        for accept in [true, false] {
            let what = format!("up to {to}, accept {accept}");
            let mut s = word_file(&body);
            s.author = "Bo".into();
            assert_eq!(total(&s), 2, "{what}: the letters and the paragraph");
            select(&mut s, (0, 0), (0, to));
            run(&mut s, "format.italic", json!({"value": true}));
            run(&mut s, "para.spacing", json!({"before": 6}));
            assert_eq!(total(&s), 2, "{what}: both are still open");
            run(&mut s, if accept { "review.acceptAll" } else { "review.rejectAll" }, json!({}));
            let p = para(&s, 0);
            let (first, last) = (&p.runs[0].props, &p.runs[p.runs.len() - 1].props);
            assert_eq!((p.props.align, p.props.space_before), (accept.then_some(Align::Center), Some(6.0)), "{what}");
            assert_eq!((first.bold == Some(true), last.bold == Some(true)), (accept, accept), "{what}");
            assert_eq!((first.italic, last.italic == Some(true)), (Some(true), to == 9), "{what}");
        }
        // The same settings: Bo's count, whatever becomes of the rest.
        let mut s = word_file(&body);
        select(&mut s, (0, 0), (0, to));
        run(&mut s, "format.bold", json!({"value": false}));
        run(&mut s, "para.alignRight", json!({}));
        assert_eq!(total(&s), usize::from(to < 9), "up to {to}: what he didn't touch is open");
        run(&mut s, "review.acceptAll", json!({}));
        let p = para(&s, 0);
        assert_eq!(p.props.align, Some(Align::Right));
        let (first, last) = (&p.runs[0].props, &p.runs[p.runs.len() - 1].props);
        assert_eq!((first.bold == Some(true), last.bold == Some(true)), (false, to < 9), "up to {to}");
    }
}

/// A command that changes the text and the paragraph's formatting at once.
#[test]
fn a_direct_change_of_text_and_formatting_stays_too() {
    let mut s = tracked(" One line.\nTwo lines.");
    run(&mut s, "caret.docStart", json!({}));
    run(&mut s, "para.alignCenter", json!({}));
    run(&mut s, "review.trackChanges", json!({"value": false}));
    run(&mut s, "para.spacesToIndent", json!({}));
    assert_eq!((para(&s, 0).text.as_str(), para(&s, 0).props.indent_first), ("One line.", Some(72.0)));
    run(&mut s, "review.rejectAll", json!({}));
    assert_eq!((para(&s, 0).props.align, para(&s, 0).props.indent_first), (None, Some(72.0)));
}

/// Page setup is never a suggestion, also while Suggesting: a suggestion in the file keeps it.
#[test]
fn page_setup_over_a_suggested_section_change_stays() {
    for tracking in [true, false] {
        let mut s = tracked("One line.");
        let section = revision(&mut s.doc, RevisionKind::Format, "Ana", None);
        s.doc.last_section.title_page = true;
        s.doc.last_section.fmt_change = PropChange::boxed(section, SectionProps::default());
        run(&mut s, "review.trackChanges", json!({"value": tracking}));
        run(&mut s, "layout.margins", json!({"top": 100, "bottom": 100, "left": 100, "right": 100}));
        assert_eq!(total(&s), 1);
        run(&mut s, "review.rejectAll", json!({}));
        assert_eq!((s.doc.last_section.title_page, s.doc.last_section.margin_top), (false, 100.0), "tracking {tracking}");
    }
}

/// Each side of a border is a setting of its own.
#[test]
fn a_direct_border_beside_a_suggested_one_stays_alone() {
    let mut s = plain();
    let line = Border::default();
    let borders = |top: Option<Border>, bottom: Option<Border>| Some(Borders { top, bottom, ..Default::default() });
    let before = s.doc.clone();
    para_mut(&mut s, 0).props.borders = borders(Some(line), None);
    para_mut(&mut s, 0).touch();
    fmt_revisions::record(&mut s, "x", &before);
    s.doc.settings.track_changes = false;
    let before = s.doc.clone();
    para_mut(&mut s, 0).props.borders = borders(Some(line), Some(line));
    para_mut(&mut s, 0).touch();
    fmt_revisions::record(&mut s, "x", &before);
    assert_eq!(total(&s), 1);
    run(&mut s, "review.rejectAll", json!({}));
    assert_eq!(para(&s, 0).props.borders, borders(None, Some(line)));
}

/// Rows that trade places aren't formatted: each keeps its own suggestion.
#[test]
fn moving_rows_directly_leaves_their_suggestions() {
    let mut s = plain();
    let shaded = revision(&mut s.doc, RevisionKind::Format, "Ana", None);
    let rows = |s: &mut Session, f: &dyn Fn(&mut Vec<wordcraft_doc::Row>)| f(&mut s.doc.table_mut(StoryRef::Body, &Path::top(1)).unwrap().rows);
    rows(&mut s, &|rows| {
        rows[0].cells[0].props.no_wrap = true;
        rows[0].cells[0].props.fmt_change = PropChange::boxed(shaded, CellProps { span: 1, ..Default::default() });
        rows[1].cells[0].props.hide_mark = true;
        rows[1].cells[0].props.fmt_change = PropChange::boxed(shaded, CellProps { span: 1, ..Default::default() });
    });
    s.doc.settings.track_changes = false;
    let before = s.doc.clone();
    rows(&mut s, &|rows| rows.swap(0, 1));
    let moved = s.doc.clone();
    fmt_revisions::record(&mut s, "x", &before);
    assert!(s.doc.same_content(&moved));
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

/// Word's times have whole minutes: what one person changed in touching paragraphs within the same
/// minute looks like one command. Without a card, that is counted and settled as one.
#[test]
fn known_limit_numbers_changed_in_the_same_minute_are_one_change() {
    let mut s = tracked("One\nTwo");
    for block in [0, 1] {
        let rev = revision(&mut s.doc, RevisionKind::Format, "Ana", None);
        para_mut(&mut s, block).props.num_change = Some(Box::new(NumChange { rev, original: "1.".into() }));
        para_mut(&mut s, block).touch();
    }
    assert_eq!(total(&s), 1);
    go_to(&mut s);
    settle(&mut s, false);
    assert!(total(&s) == 0 && [0, 1].into_iter().all(|b| para(&s, b).props.num_change.is_none()));
}
