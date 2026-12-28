//! StarDocs card 360: a suggestion is every touching added/removed run by one person, accepted or
//! rejected whole.

use serde_json::{Value, json};
use wordcraft_doc::{Document, Pos};

use super::suggestion_groups;
use crate::Session;

fn tracked(text: &str, author: &str) -> Session {
    let mut s = Session::new(Document::new());
    s.view.proofing = false;
    s.run("document.setText", &json!({"text": text})).unwrap();
    s.author = author.into();
    s.run("review.trackChanges", &json!({"value": true})).unwrap();
    s
}

fn sel(s: &mut Session, (b0, o0): (usize, usize), (b1, o1): (usize, usize)) {
    s.run("select.range", &json!({"anchor": {"block": b0, "off": o0}, "focus": {"block": b1, "off": o1}})).unwrap();
}

/// Type `text` over the selection (a replace when it isn't empty).
fn type_over(s: &mut Session, from: (usize, usize), to: (usize, usize), text: &str) {
    sel(s, from, to);
    s.run("text.insert", &json!({"text": text})).unwrap();
}

fn delete(s: &mut Session, from: (usize, usize), to: (usize, usize)) {
    sel(s, from, to);
    s.run("text.delete", &json!({})).unwrap();
}

/// The suggestions as the list command gives them: (author, kind, old, new).
fn rows(s: &mut Session) -> Vec<(String, String, String, String)> {
    let v = s.run("review.trackedSuggestions", &json!({})).unwrap();
    let f = |r: &Value, k: &str| r[k].as_str().unwrap_or_default().to_string();
    v.as_array().unwrap().iter().map(|r| (f(r, "author"), f(r, "kind"), f(r, "old"), f(r, "new"))).collect()
}

fn row(author: &str, kind: &str, old: &str, new: &str) -> (String, String, String, String) {
    (author.into(), kind.into(), old.into(), new.into())
}

/// The paragraphs' text (removed text still in it while pending).
fn texts(s: &Session) -> Vec<String> {
    s.doc.body.iter().filter_map(|b| b.as_para()).map(|p| p.text.clone()).collect()
}

fn change_kinds(s: &mut Session) -> Vec<String> {
    let v = s.run("review.changes", &json!({})).unwrap();
    v.as_array().unwrap().iter().map(|c| c["kind"].as_str().unwrap().to_string()).collect()
}

fn click(s: &mut Session, cmd: &str, (block, off): (usize, usize), side: &str) -> Result<Value, crate::CmdError> {
    s.run(cmd, &json!({"pos": {"block": block, "off": off}, "side": side}))
}

#[test]
fn replace_groups_into_one() {
    let mut s = tracked("Keep old words", "Ana");
    type_over(&mut s, (0, 5), (0, 8), "new");
    assert_eq!(rows(&mut s), vec![row("Ana", "replace", "old", "new")]);
    // Clicking the removed part or the added part finds the same suggestion.
    let list = suggestion_groups(&s, wordcraft_doc::StoryRef::Body);
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].start.clone(), list[0].pieces.len()), (Pos::body(0, 5), 2));
}

#[test]
fn slow_typed_insert_groups() {
    let mut s = tracked("Base ", "Ana");
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "slow"})).unwrap();
    // Long ago: the next letters are a revision of their own.
    for r in &mut s.doc.revisions {
        r.date = "2020-01-01T00:00:00Z".into();
    }
    s.run("text.insert", &json!({"text": "ly"})).unwrap();
    assert!(s.doc.revisions.len() >= 2, "two revisions");
    assert_eq!(rows(&mut s), vec![row("Ana", "insert", "", "slowly")]);
    let v = s.run("review.trackedSuggestions", &json!({})).unwrap();
    assert!(v[0]["date"].as_str().unwrap() > "2020-01-01T00:00:00Z", "the newest time: {v}");
}

#[test]
fn two_authors_not_merged() {
    let mut s = tracked("Base ", "Ana");
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "aaa"})).unwrap();
    s.author = "Bo".into();
    s.run("text.insert", &json!({"text": "bbb"})).unwrap();
    assert_eq!(rows(&mut s), vec![row("Ana", "insert", "", "aaa"), row("Bo", "insert", "", "bbb")]);
}

#[test]
fn untouched_text_between_splits() {
    let mut s = tracked("one two three", "Ana");
    delete(&mut s, (0, 0), (0, 3));
    delete(&mut s, (0, 8), (0, 13));
    assert_eq!(rows(&mut s), vec![row("Ana", "delete", "one", ""), row("Ana", "delete", "three", "")]);
}

#[test]
fn enter_inside_suggestion_one_group() {
    let make = || {
        let mut s = tracked("Base", "Ana");
        s.run("caret.docEnd", &json!({})).unwrap();
        s.run("text.insert", &json!({"text": " abc"})).unwrap();
        s.run("text.newParagraph", &json!({})).unwrap();
        s.run("text.insert", &json!({"text": "def"})).unwrap();
        s
    };
    let (mut s, mut r) = (make(), make());
    assert_eq!(rows(&mut s), vec![row("Ana", "insert", "", " abc¶def")]);
    click(&mut s, "review.accept", (1, 1), "after").unwrap();
    assert_eq!(texts(&s), ["Base abc", "def"]);
    assert!(change_kinds(&mut s).is_empty(), "one click settles text and paragraph mark");
    click(&mut r, "review.reject", (0, 5), "after").unwrap();
    assert_eq!(texts(&r), ["Base"]);
    assert!(change_kinds(&mut r).is_empty());
}

#[test]
fn cross_paragraph_delete_one_group() {
    let make = || {
        let mut s = tracked("one two\nthree four", "Ana");
        delete(&mut s, (0, 4), (1, 5));
        s
    };
    let (mut s, mut r) = (make(), make());
    assert_eq!(rows(&mut s), vec![row("Ana", "delete", "two¶three", "")]);
    click(&mut s, "review.accept", (1, 2), "after").unwrap();
    assert_eq!(texts(&s), ["one  four"]);
    assert!(change_kinds(&mut s).is_empty());
    click(&mut r, "review.reject", (0, 5), "after").unwrap();
    assert_eq!(texts(&r), ["one two", "three four"]);
    assert!(change_kinds(&mut r).is_empty());
}

#[test]
fn move_never_joins() {
    let mut s = tracked("First one.\nSecond one.\nThird one.", "Ana");
    sel(&mut s, (1, 0), (2, 0));
    s.run("edit.cut", &json!({})).unwrap();
    s.run("caret.set", &json!({"pos": {"block": 0, "off": 0}})).unwrap();
    s.run("edit.paste", &json!({})).unwrap();
    assert!(change_kinds(&mut s).iter().any(|k| k == "moveTo"), "{:?}", change_kinds(&mut s));
    // Ana types right before the moved paragraph: a suggestion of its own, without the move.
    s.run("caret.set", &json!({"pos": {"block": 0, "off": 0}})).unwrap();
    s.run("text.insert", &json!({"text": "X"})).unwrap();
    assert_eq!(rows(&mut s), vec![row("Ana", "insert", "", "X")]);
    click(&mut s, "review.accept", (0, 0), "after").unwrap();
    let kinds = change_kinds(&mut s);
    assert!(kinds.contains(&"moveTo".to_string()) && kinds.contains(&"moveFrom".to_string()), "the move stays: {kinds:?}");
    // Clicking the moved text is not a suggestion.
    assert!(click(&mut s, "review.accept", (0, 3), "after").is_err());
}

/// Ana adds "hello world"; Bo removes "lo wo" of it.
fn added_then_removed() -> Session {
    let mut s = tracked("Base ", "Ana");
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "hello world"})).unwrap();
    s.author = "Bo".into();
    delete(&mut s, (0, 8), (0, 13));
    s
}

#[test]
fn a_insert_b_delete_accept() {
    let mut s = added_then_removed();
    assert_eq!(rows(&mut s), vec![row("Ana", "insert", "", "hel"), row("Bo", "delete", "lo wo", ""), row("Ana", "insert", "", "rld")]);
    click(&mut s, "review.accept", (0, 9), "after").unwrap();
    assert_eq!(texts(&s), ["Base helrld"]);
    assert_eq!(rows(&mut s), vec![row("Ana", "insert", "", "helrld")], "Ana's addition stays pending");
}

#[test]
fn a_insert_b_delete_reject_restores_a_as_pending() {
    let mut s = added_then_removed();
    click(&mut s, "review.reject", (0, 9), "after").unwrap();
    assert_eq!(texts(&s), ["Base hello world"]);
    assert_eq!(rows(&mut s), vec![row("Ana", "insert", "", "hello world")], "Ana's own pending addition");
    assert_eq!(change_kinds(&mut s), ["insert"]);
}

#[test]
fn other_person_format_stays_pending() {
    // Bo bolds part of Ana's pending addition: a formatting suggestion of Bo's.
    let mut s = tracked("Base ", "Ana");
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "hello"})).unwrap();
    s.author = "Bo".into();
    sel(&mut s, (0, 6), (0, 9));
    s.run("format.bold", &json!({})).unwrap();
    let bo_format = |s: &Session| super::format_changes(s).iter().filter(|(_, a, _)| a == "Bo").count();
    assert_eq!(bo_format(&s), 1, "Bo's formatting is pending");
    assert_eq!(rows(&mut s), vec![row("Ana", "insert", "", "hello")]);
    click(&mut s, "review.accept", (0, 5), "after").unwrap();
    assert_eq!(texts(&s), ["Base hello"]);
    assert!(rows(&mut s).is_empty());
    assert_eq!(bo_format(&s), 1, "accepting Ana's text leaves Bo's formatting pending");

    // Ana removes text Bo formatted; rejecting the removal leaves Bo's formatting pending.
    let mut s = tracked("plain words", "Bo");
    sel(&mut s, (0, 6), (0, 11));
    s.run("format.bold", &json!({})).unwrap();
    s.author = "Ana".into();
    delete(&mut s, (0, 5), (0, 11));
    assert_eq!(rows(&mut s), vec![row("Ana", "delete", " words", "")]);
    click(&mut s, "review.reject", (0, 7), "after").unwrap();
    assert_eq!(texts(&s), ["plain words"]);
    assert_eq!(bo_format(&s), 1, "rejecting Ana's removal leaves Bo's formatting pending");
}

#[test]
fn old_half_accepted_doc() {
    let mut s = tracked("Keep old words", "Ana");
    type_over(&mut s, (0, 5), (0, 8), "new");
    // Typing over a selection puts the new text before the removed: "Keep newold words".
    // Accepted one run at a time before: only the removal.
    sel(&mut s, (0, 8), (0, 11));
    s.run("review.accept", &json!({})).unwrap();
    assert_eq!(rows(&mut s), vec![row("Ana", "insert", "", "new")]);
    click(&mut s, "review.reject", (0, 6), "after").unwrap();
    assert_eq!(texts(&s), ["Keep  words"]);
}

#[test]
fn reject_restores_text_exactly() {
    let mut s = tracked("Alpha beta\ngamma delta", "Ana");
    let before = texts(&s);
    type_over(&mut s, (0, 6), (1, 5), "B\nG");
    assert_eq!(rows(&mut s).len(), 1, "{:?}", rows(&mut s));
    click(&mut s, "review.reject", (0, 6), "after").unwrap();
    assert_eq!(texts(&s), before);
    assert!(change_kinds(&mut s).is_empty());
}

#[test]
fn accept_keeps_new_drops_old() {
    let mut s = tracked("Keep old words", "Ana");
    type_over(&mut s, (0, 5), (0, 8), "new");
    // The added part clicked, letter before the end of it.
    click(&mut s, "review.accept", (0, 11), "before").unwrap();
    assert_eq!(texts(&s), ["Keep new words"]);
    assert!(change_kinds(&mut s).is_empty());
}

#[test]
fn undo_then_redo() {
    let mut s = tracked("Keep old words", "Ana");
    type_over(&mut s, (0, 5), (0, 8), "new");
    let pending = texts(&s);
    click(&mut s, "review.accept", (0, 5), "after").unwrap();
    assert_eq!(texts(&s), ["Keep new words"]);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(texts(&s), pending, "one Undo brings the whole suggestion back");
    assert_eq!(rows(&mut s), vec![row("Ana", "replace", "old", "new")]);
    s.run("edit.redo", &json!({})).unwrap();
    assert_eq!(texts(&s), ["Keep new words"]);
    assert!(rows(&mut s).is_empty());
}

#[test]
fn next_suggestion_selects_next_group() {
    let mut s = tracked("one two three", "Ana");
    type_over(&mut s, (0, 8), (0, 13), "THREE");
    type_over(&mut s, (0, 0), (0, 3), "ONE");
    assert_eq!(rows(&mut s).len(), 2);
    s.run("review.accept", &json!({"pos": {"block": 0, "off": 0}, "next": true})).unwrap();
    let g = suggestion_groups(&s, wordcraft_doc::StoryRef::Body);
    assert_eq!(g.len(), 1);
    assert_eq!(s.sel.ordered(), (g[0].start.clone(), g[0].end.clone()), "the whole next suggestion, removed and added part");
    assert_eq!(g[0].pieces.len(), 2);
    // The Tools menu's Accept on that selection takes it whole.
    s.run("review.accept", &json!({"group": true})).unwrap();
    assert_eq!(texts(&s), ["ONE two THREE"]);
    assert!(change_kinds(&mut s).is_empty());
}

#[test]
fn group_at_caret_takes_whole_suggestion_or_falls_back() {
    // Caret right after typed text (Tools menu, no selection): the whole replace.
    let mut s = tracked("Keep old words", "Ana");
    type_over(&mut s, (0, 5), (0, 8), "new");
    s.run("review.reject", &json!({"group": true})).unwrap();
    assert_eq!(texts(&s), ["Keep old words"]);
    // Formatting alone is no suggestion: Accept at the caret settles it as before.
    let mut s = tracked("plain words", "Bo");
    sel(&mut s, (0, 6), (0, 11));
    s.run("format.bold", &json!({})).unwrap();
    s.run("caret.set", &json!({"pos": {"block": 0, "off": 7}})).unwrap();
    s.run("review.accept", &json!({"group": true})).unwrap();
    assert!(super::format_changes(&s).is_empty());
}

#[test]
fn bad_pos_or_side_is_refused_and_changes_nothing() {
    let mut s = tracked("Keep old words", "Ana");
    type_over(&mut s, (0, 5), (0, 8), "new");
    let pending = texts(&s);
    assert!(click(&mut s, "review.accept", (0, 1), "after").is_err(), "no suggestion there");
    assert!(click(&mut s, "review.accept", (0, 6), "left").is_err(), "unknown side");
    assert!(s.run("review.accept", &json!({"pos": "x"})).is_err());
    assert_eq!(texts(&s), pending);
}

#[test]
fn boundary_click_picks_clicked_run() {
    let make = || {
        let mut s = tracked("Base ", "Ana");
        s.run("caret.docEnd", &json!({})).unwrap();
        s.run("text.insert", &json!({"text": "aaa"})).unwrap();
        s.author = "Bo".into();
        s.run("text.insert", &json!({"text": "bbb"})).unwrap();
        s
    };
    let (mut s, mut r) = (make(), make());
    // At the border (offset 8): the letter after it is Bo's, the one before it Ana's.
    click(&mut s, "review.reject", (0, 8), "after").unwrap();
    assert_eq!(texts(&s), ["Base aaa"]);
    click(&mut r, "review.reject", (0, 8), "before").unwrap();
    assert_eq!(texts(&r), ["Base bbb"]);
}

#[test]
fn review_changes_unchanged() {
    // The Reviewing Pane still lists the removed and the added part of a replace.
    let mut s = tracked("Keep old words", "Ana");
    type_over(&mut s, (0, 5), (0, 8), "new");
    assert_eq!(change_kinds(&mut s), ["insert", "delete"]);
    // Accept without `pos` or `group` still takes the change at the selection only.
    sel(&mut s, (0, 5), (0, 8));
    s.run("review.accept", &json!({})).unwrap();
    assert_eq!(change_kinds(&mut s), ["delete"]);
}

/// A .docx as Word writes a replace: a `w:del` and a `w:ins` of their own, with their own ids and
/// times.
fn word_replace_docx() -> Vec<u8> {
    use std::io::Write;
    let xml = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t xml:space="preserve">Keep </w:t></w:r><w:del w:id="7" w:author="Ana" w:date="2026-10-01T09:00:00Z"><w:r><w:delText>old</w:delText></w:r></w:del><w:ins w:id="9" w:author="Ana" w:date="2026-10-02T10:30:00Z"><w:r><w:t>new</w:t></w:r></w:ins><w:r><w:t xml:space="preserve"> end</w:t></w:r></w:p></w:body></w:document>"#;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, value) in [
        ("word/document.xml", xml),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="main" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        ),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(value.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn document_xml(bytes: &[u8]) -> String {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut out).unwrap();
    out
}

#[test]
fn docx_replace_one_click_and_export_unchanged() {
    let doc = wordcraft_docx::read(&word_replace_docx()).unwrap();
    let mut s = Session::new(doc);
    s.view.proofing = false;
    assert_eq!(rows(&mut s), vec![row("Ana", "replace", "old", "new")]);
    let v = s.run("review.trackedSuggestions", &json!({})).unwrap();
    assert_eq!(v[0]["date"], "2026-10-02T10:30:00Z", "the newest of the two times");
    // Pending, it saves as Word's separate removal and addition, each with its own time.
    let xml = document_xml(&wordcraft_docx::write(&s.doc).unwrap());
    let del = xml.find("<w:del ").expect("a w:del");
    let ins = xml.find("<w:ins ").expect("a w:ins");
    assert!(xml[del..].starts_with("<w:del ") && xml[del..ins].contains("2026-10-01T09:00:00Z"), "{xml}");
    assert!(xml[ins..].contains("2026-10-02T10:30:00Z"), "{xml}");
    // One click on either part settles both.
    click(&mut s, "review.accept", (0, 6), "after").unwrap();
    assert_eq!(texts(&s), ["Keep new end"]);
    assert!(change_kinds(&mut s).is_empty());
    let xml = document_xml(&wordcraft_docx::write(&s.doc).unwrap());
    assert!(!xml.contains("<w:del ") && !xml.contains("<w:ins "), "{xml}");
}

/// Reviewer #1133: comment anchors share a run with the unchanged text beside them; that text
/// still splits two additions by one person.
#[test]
fn comment_on_unchanged_text_between_two_adds_keeps_two_suggestions() {
    let mut s = tracked("abc", "Ana");
    s.run("review.trackChanges", &json!({"value": false})).unwrap();
    s.run("select.all", &json!({})).unwrap();
    s.run("review.newComment", &json!({"text": "note"})).unwrap();
    s.run("review.trackChanges", &json!({"value": true})).unwrap();
    s.run("caret.docStart", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "foo"})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "bar"})).unwrap();
    assert_eq!(rows(&mut s), vec![row("Ana", "insert", "", "foo"), row("Ana", "insert", "", "bar")]);
    // Accepting one leaves the other pending.
    click(&mut s, "review.accept", (0, 0), "after").unwrap();
    assert_eq!(rows(&mut s), vec![row("Ana", "insert", "", "bar")]);
    assert_eq!(s.doc.comments.len(), 1, "the comment stays");

    // Positive control: a comment anchor inside one addition doesn't split it.
    let mut s = tracked("", "Ana");
    s.run("text.insert", &json!({"text": "foo bar"})).unwrap();
    sel(&mut s, (0, 2), (0, 5));
    s.run("review.newComment", &json!({"text": "note"})).unwrap();
    assert_eq!(rows(&mut s), vec![row("Ana", "insert", "", "foo bar")]);
}

/// A pasted table is one suggestion, however many cells it has: one card, one in the count.
#[test]
fn a_pasted_table_is_one_suggestion() {
    let table = |cell: &str| format!("<table>{}</table>", format!("<tr>{}</tr>", format!("<td>{cell}</td>").repeat(10)).repeat(10));
    for (cell, shown) in [("", ""), ("ab", "ab ab ab")] {
        for verb in ["review.accept", "review.reject"] {
            let mut s = tracked("Before\n\nAfter", "Ana");
            sel(&mut s, (1, 0), (1, 0));
            s.run("edit.paste", &json!({"html": table(cell)})).unwrap();
            let list = suggestion_groups(&s, wordcraft_doc::StoryRef::Body);
            assert_eq!(list.len(), 1, "{:?}", rows(&mut s));
            assert!(rows(&mut s)[0].3.starts_with(shown), "{:?}", rows(&mut s));
            if cell.is_empty() {
                assert!(change_kinds(&mut s).len() < 4, "few stops for Next: {}", change_kinds(&mut s).len());
            }
            s.run(verb, &json!({"pos": list[0].start, "side": "after"})).unwrap();
            assert_eq!((rows(&mut s), change_kinds(&mut s)), (vec![], vec![]), "{verb} settles it whole");
        }
    }
}

/// Text typed into cells that were there before stays a suggestion for each cell.
#[test]
fn text_in_two_cells_is_two_suggestions() {
    let mut s = tracked("Before\n\nAfter", "Ana");
    s.run("review.trackChanges", &json!({"value": false})).unwrap();
    sel(&mut s, (1, 0), (1, 0));
    s.run("insert.table", &json!({"rows": 1, "cols": 2})).unwrap();
    s.run("review.trackChanges", &json!({"value": true})).unwrap();
    s.run("text.insert", &json!({"text": "one"})).unwrap();
    s.run("caret.right", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "two"})).unwrap();
    assert_eq!(rows(&mut s), vec![row("Ana", "insert", "", "one"), row("Ana", "insert", "", "two")]);
}
