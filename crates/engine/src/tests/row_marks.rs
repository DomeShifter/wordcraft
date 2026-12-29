//! StarDocs card 648: table rows another program marked as added or deleted. The files are written
//! by hand with the markup Word writes: the row's mark in `w:trPr`, and marks of their own on the
//! text and the end of each cell.
//!
//! In these tests `"+Ana"` is an addition by Ana, `"-Bo"` a deletion by Bo, `"+Ana -Bo"` both.

use std::io::{Read, Write};

use serde_json::{Value, json};
use wordcraft_doc::{Document, Path, StoryRef};

use crate::Session;

const DATE: &str = r#"w:date="2026-03-01T10:00:00Z""#;

/// The empty elements for the marks `m`, as they stand in `w:trPr` and in an end mark's `w:rPr`.
fn marks(m: &str) -> String {
    m.split_whitespace()
        .map(|x| format!(r#"<w:{} w:id="9" w:author="{}" {DATE}/>"#, if x.starts_with('+') { "ins" } else { "del" }, &x[1..]))
        .collect()
}

fn words(m: &str, text: &str) -> String {
    let t = if m.contains('-') { "delText" } else { "t" };
    let mut out = format!(r#"<w:r><w:{t} xml:space="preserve">{text}</w:{t}></w:r>"#);
    for x in m.split_whitespace().rev() {
        let el = if x.starts_with('+') { "ins" } else { "del" };
        out = format!(r#"<w:{el} w:id="9" w:author="{}" {DATE}>{out}</w:{el}>"#, &x[1..]);
    }
    out
}

fn para(end: &str, words: &str) -> String {
    format!("<w:p><w:pPr><w:rPr>{}</w:rPr></w:pPr>{words}</w:p>", marks(end))
}

fn cell(blocks: &str) -> String {
    format!("<w:tc><w:tcPr/>{blocks}</w:tc>")
}

fn row(m: &str, cells: &str) -> String {
    format!("<w:tr><w:trPr>{}</w:trPr>{cells}</w:tr>", marks(m))
}

/// A row of two cells as Word marks it: the row, the text and the end of each cell.
fn whole(m: &str, a: &str, b: &str) -> String {
    let one = |t: &str| cell(&para(m, &if t.is_empty() { String::new() } else { words(m, t) }));
    row(m, &(one(a) + &one(b)))
}

fn table(rows: &[String]) -> String {
    format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol/><w:gridCol/></w:tblGrid>{}</w:tbl>", rows.concat())
}

fn file(body: &str) -> Vec<u8> {
    const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="main" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let xml = format!(r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, value) in [("word/document.xml", xml.as_str()), ("_rels/.rels", RELS)] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(value.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// The document of `body`, opened by Ana.
fn open(body: &str) -> Session {
    let mut s = Session::new(wordcraft_docx::read(&file(body)).unwrap());
    s.view.proofing = false;
    s.author = "Ana".into();
    s
}

/// `Before.`, a table of `rows`, `After.`
fn with_table(rows: &[String]) -> Session {
    open(&format!("{}{}{}", para("", &words("", "Before.")), table(rows), para("", &words("", "After."))))
}

fn run(s: &mut Session, id: &str, v: Value) {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id} {v}: {e}"));
}

/// What the saved file has of every table row, the outer one before the rows in it: its marks, a
/// colon and its words up to the next row.
fn rows(doc: &Document) -> Vec<String> {
    let bytes = wordcraft_docx::write(doc).unwrap();
    let mut xml = String::new();
    zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap().by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    let text = |x: &str| -> String {
        let words = |t: &str| {
            ["t>", "t ", "delText>", "delText "].iter().any(|n| t.starts_with(n)).then(|| t.split(['>', '<']).nth(1).unwrap_or("").to_string())
        };
        x.split("<w:").filter_map(words).collect::<Vec<_>>().join(" ")
    };
    let mark = |x: &str| -> String {
        let pr = x.split("<w:tc>").next().unwrap_or("").split("<w:trPr>").nth(1).unwrap_or("").split("<w:trPrChange").next().unwrap_or("");
        let one = |el: &str, sign: &str| {
            pr.split(el).nth(1).and_then(|a| a.split("w:author=\"").nth(1)).and_then(|a| a.split('"').next()).map(|a| format!("{sign}{a}"))
        };
        [one("<w:ins ", "+"), one("<w:del ", "-")].into_iter().flatten().collect::<Vec<_>>().join(" ")
    };
    xml.split("<w:tr>").skip(1).map(|r| r.split("</w:tbl>").next().unwrap_or("")).map(|r| format!("{}:{}", mark(r), text(r))).collect()
}

/// Accept or reject the suggestions of `author`, one card after the other.
fn settle(s: &mut Session, author: &str, accept: bool) {
    let mut any = false;
    while let Some(g) = crate::cmd::review::suggestion_groups(s, StoryRef::Body).into_iter().find(|g| g.author == author) {
        run(s, if accept { "review.accept" } else { "review.reject" }, json!({"pos": serde_json::to_value(&g.start).unwrap()}));
        any = true;
    }
    assert!(any, "{author} has a suggestion");
}

/// A file with every kind of row.
fn every_kind() -> Session {
    with_table(&[
        whole("", "Plant", "Count"),
        whole("+Ana", "Fern", "3"),
        whole("-Ana", "Moss", "7"),
        whole("+Ana -Bo", "Reed", "4"),
        whole("+Ana", "", ""),
        whole("-Ana", "", ""),
        whole("", "Ivy", "9"),
    ])
}

#[test]
fn rows_added_and_deleted_in_word_keep_their_marks() {
    let s = every_kind();
    assert_eq!(rows(&s.doc), [":Plant Count", "+Ana:Fern 3", "-Ana:Moss 7", "+Ana -Bo:Reed 4", "+Ana:", "-Ana:", ":Ivy 9"]);
}

#[test]
fn accept_all_and_reject_all_settle_the_rows() {
    for (all, left) in
        [("review.acceptAll", vec![":Plant Count", ":Fern 3", ":", ":Ivy 9"]), ("review.rejectAll", vec![":Plant Count", ":Moss 7", ":", ":Ivy 9"])]
    {
        let mut s = every_kind();
        let before = serde_json::to_value(&s.doc).unwrap();
        run(&mut s, all, json!({}));
        assert_eq!(rows(&s.doc), left, "{all}");
        assert!(s.doc.revisions.is_empty(), "{all}");
        run(&mut s, "edit.undo", json!({}));
        assert!(serde_json::to_value(&s.doc).unwrap() == before, "{all}: one Undo brings every row and mark back");
    }
}

#[test]
fn one_by_one_ends_as_all_at_once() {
    for (accept, all) in [(true, "review.acceptAll"), (false, "review.rejectAll")] {
        for order in [["Ana", "Bo"], ["Bo", "Ana"]] {
            let (mut one, mut whole) = (every_kind(), every_kind());
            // The row both of them marked is the other one's after the first is done.
            for author in [order[0], order[1], order[0]] {
                if crate::cmd::review::suggestion_groups(&one, StoryRef::Body).iter().any(|g| g.author == author) {
                    settle(&mut one, author, accept);
                }
            }
            run(&mut whole, all, json!({}));
            assert_eq!(rows(&one.doc), rows(&whole.doc), "{all}, {order:?} first");
        }
    }
}

/// Ana added the row, Bo deleted it.
#[test]
fn refusing_the_deletion_of_an_added_row_leaves_it_added() {
    let one = || with_table(&[whole("", "Plant", "Count"), whole("+Ana -Bo", "Reed", "4")]);
    let mut s = one();
    settle(&mut s, "Bo", false);
    assert_eq!(rows(&s.doc), [":Plant Count", "+Ana:Reed 4"]);
    settle(&mut s, "Ana", false);
    assert_eq!(rows(&s.doc), [":Plant Count"]);
    let mut s = one();
    settle(&mut s, "Bo", true);
    assert_eq!(rows(&s.doc), [":Plant Count"]);
}

/// A row with somebody else's open words stays until those are settled too.
#[test]
fn a_row_that_should_go_waits_for_somebody_elses_words() {
    let with_bos = |m: &str| {
        let bos = cell(&para(m, &(words(m, "Moss") + &words("+Bo", "green"))));
        with_table(&[whole("", "Plant", "Count"), row(m, &(bos + &cell(&para(m, &words(m, "7")))))])
    };
    for (m, accept) in [("-Ana", true), ("+Ana", false)] {
        let mut s = with_bos(m);
        settle(&mut s, "Ana", accept);
        assert_eq!(rows(&s.doc), [":Plant Count".to_string(), format!("{m}:green")], "{m}: Bo's word is still open");
        settle(&mut s, "Bo", false);
        assert_eq!(rows(&s.doc), [":Plant Count"], "{m}: nothing is left in it");
        let mut s = with_bos(m);
        settle(&mut s, "Ana", accept);
        settle(&mut s, "Bo", true);
        assert_eq!(rows(&s.doc), [":Plant Count", ":green"], "{m}: Bo's word is part of the text now");
    }
}

/// Bo deleted all of Ana's new row but one word. With both settled no mark is left behind that no
/// card shows.
#[test]
fn a_row_two_people_marked_is_settled_in_either_order() {
    for order in [["Ana", "Bo"], ["Bo", "Ana"]] {
        let first = cell(&para("+Ana -Bo", &(words("+Ana", "Fern") + &words("+Ana -Bo", "tree"))));
        let mut s = with_table(&[whole("", "Plant", "Count"), row("+Ana -Bo", &(first + &cell(&para("+Ana -Bo", &words("+Ana -Bo", "3")))))]);
        for author in order {
            settle(&mut s, author, true);
        }
        assert_eq!(rows(&s.doc), [":Plant Count", ":Fern"], "{order:?}");
    }
}

/// Settling Bo's word says nothing about a row Ana marked, also when her row has no words.
#[test]
fn settling_words_in_a_row_does_not_settle_the_row() {
    for accept in [true, false] {
        let bos = cell(&para("+Ana", &words("+Bo", "green")));
        let mut s = with_table(&[whole("", "Plant", "Count"), row("+Ana", &(bos + &cell(&para("+Ana", ""))))]);
        settle(&mut s, "Bo", accept);
        assert_eq!(rows(&s.doc)[1], if accept { "+Ana:green" } else { "+Ana:" });
        // Only the row is marked, and Bo's word stands beside one nobody suggested.
        let bos = cell(&para("", &(words("", "Moss ") + &words("+Bo", "green"))));
        let mut s = with_table(&[whole("", "Plant", "Count"), row("-Ana", &(bos + &cell(&para("", ""))))]);
        settle(&mut s, "Bo", accept);
        assert!(rows(&s.doc)[1].starts_with("-Ana:Moss"), "{:?}", rows(&s.doc));
    }
}

#[test]
fn words_nobody_suggested_keep_their_row() {
    let one = |m: &str| with_table(&[whole("", "Plant", "Count"), row(m, &(cell(&para(m, &words("", "Moss"))) + &cell(&para(m, &words(m, "7")))))]);
    for (m, accept, all) in [("-Ana", true, "review.acceptAll"), ("+Ana", false, "review.rejectAll")] {
        let mut s = one(m);
        run(&mut s, all, json!({}));
        assert_eq!(rows(&s.doc), [":Plant Count", ":Moss"], "{all}");
        let mut s = one(m);
        settle(&mut s, "Ana", accept);
        assert_eq!(rows(&s.doc), [":Plant Count", ":Moss"], "{m} one by one");
    }
}

/// The caret in a word, and a selection over the row, settle it as the card does.
#[test]
fn the_selection_settles_the_row_it_covers() {
    let one = || with_table(&[whole("", "Plant", "Count"), whole("+Ana", "Fern", "3"), whole("", "Ivy", "9")]);
    let over = json!({"anchor": {"story": "body", "path": [1, 1, 0, 0], "off": 0}, "focus": {"story": "body", "path": [1, 2, 0, 0], "off": 0}});
    for (cmd, left) in [("review.reject", vec![":Plant Count", ":Ivy 9"]), ("review.accept", vec![":Plant Count", ":Fern 3", ":Ivy 9"])] {
        let mut s = one();
        run(&mut s, "select.range", over.clone());
        run(&mut s, cmd, json!({}));
        assert_eq!(rows(&s.doc), left, "{cmd}");
        assert!(s.doc.para_at(&s.sel.focus).is_some(), "{cmd}: the caret is in the text");
    }
}

#[test]
fn a_table_goes_with_its_last_row() {
    let rows_of = |m: &str| [whole(m, "Fern", "3"), whole(m, "", "")];
    for (m, accept, all) in [("+Ana", false, "review.rejectAll"), ("-Ana", true, "review.acceptAll")] {
        for by_card in [false, true] {
            let mut s = with_table(&rows_of(m));
            if by_card {
                settle(&mut s, "Ana", accept)
            } else {
                run(&mut s, all, json!({}))
            }
            assert_eq!(s.doc.plain_text(StoryRef::Body), "Before.\nAfter.", "{m}, by card: {by_card}");
            assert!(s.doc.table(StoryRef::Body, &Path(vec![1])).is_none());
        }
    }
    // A document of nothing else keeps a paragraph to write in.
    let mut s = open(&(table(&rows_of("+Ana")) + &para("+Ana", "")));
    run(&mut s, "review.rejectAll", json!({}));
    assert_eq!((s.doc.body.len(), s.doc.plain_text(StoryRef::Body).as_str()), (1, ""));
}

/// The first row of a merged cell goes: the cell starts in the next row.
#[test]
fn a_merged_cell_outlives_its_first_row() {
    let merged = |m: &str, how: &str, b: &str| {
        let first = format!(r#"<w:tc><w:tcPr><w:vMerge w:val="{how}"/></w:tcPr>{}</w:tc>"#, para(m, ""));
        row(m, &(first + &cell(&para(m, &words(m, b)))))
    };
    let mut s = with_table(&[merged("-Ana", "restart", "7"), merged("", "continue", "8"), merged("", "continue", "9")]);
    run(&mut s, "review.acceptAll", json!({}));
    assert_eq!(rows(&s.doc), [":8", ":9"]);
    use wordcraft_doc::props::VMerge;
    let merges: Vec<VMerge> = s.doc.table(StoryRef::Body, &Path(vec![1])).unwrap().rows.iter().map(|r| r.cells[0].props.vmerge).collect();
    assert_eq!(merges, [VMerge::Restart, VMerge::Continue]);
}

#[test]
fn a_table_in_a_cell_settles_like_any_other() {
    let nested = |outer: &str, inner: &[String]| {
        with_table(&[whole("", "Plant", "Count"), row(outer, &(cell(&(table(inner) + &para(outer, ""))) + &cell(&para(outer, ""))))])
    };
    let mut s = nested("", &[whole("+Ana", "Fern", "3"), whole("", "Ivy", "9")]);
    run(&mut s, "review.rejectAll", json!({}));
    assert_eq!(rows(&s.doc), [":Plant Count", ":", ":Ivy 9"]);
    // All of it added: nothing stays. Bo's word in the inner table keeps both rows.
    let mut s = nested("+Ana", &[whole("+Ana", "Fern", "3")]);
    settle(&mut s, "Ana", false);
    assert_eq!(rows(&s.doc), [":Plant Count"]);
    let bos = row("+Ana", &(cell(&para("+Ana", &words("+Bo", "green"))) + &cell(&para("+Ana", ""))));
    let mut s = nested("+Ana", &[bos]);
    settle(&mut s, "Ana", false);
    assert_eq!(rows(&s.doc), [":Plant Count", "+Ana:", "+Ana:green"]);
    settle(&mut s, "Bo", false);
    assert_eq!(rows(&s.doc), [":Plant Count"]);
}

/// The PDF is made from the text before the suggestions: the marks say which rows were there.
#[test]
fn a_pdf_has_the_rows_of_reject_all() {
    let was_there = |bos: &str| row("-Ana", &(cell(&para("", &words("+Bo", bos))) + &cell(&para("", ""))));
    for (what, body) in [
        ("every kind of row", None),
        ("a deleted row with only suggested words", Some(vec![whole("+Ana", "Fern", "3"), was_there("green")])),
        ("a table with an empty deleted row", Some(vec![whole("+Ana", "Fern", "3"), whole("-Ana", "", "")])),
        ("an added table", Some(vec![whole("+Ana", "Fern", "3"), whole("+Ana", "", "")])),
    ] {
        let s = body.map_or_else(every_kind, |b| with_table(&b));
        let copy = s.for_output(false).unwrap();
        let mut all = Session::new(s.doc.clone());
        run(&mut all, "review.rejectAll", json!({}));
        assert_eq!(rows(&copy.doc), rows(&all.doc), "{what}");
        assert_eq!(copy.doc.plain_text(StoryRef::Body), all.doc.plain_text(StoryRef::Body), "{what}");
    }
    let s = with_table(&[whole("+Ana", "Fern", "3"), was_there("green")]);
    assert_eq!(rows(&s.for_output(false).unwrap().doc), [":"], "the row was there, empty");
}

fn caret(s: &mut Session, path: &[u32]) {
    run(s, "select.range", json!({"anchor": {"story": "body", "path": path, "off": 0}, "focus": {"story": "body", "path": path, "off": 0}}));
}

/// Only the row that was suggested has the mark, not one made from it.
#[test]
fn a_row_made_from_a_marked_one_has_no_mark() {
    let one = || with_table(&[whole("", "Plant", "Count"), whole("+Ana", "Fern", "3"), whole("", "Ivy", "9")]);
    let marked = |s: &Session| rows(&s.doc).iter().filter(|r| r.starts_with('+')).count();
    for (id, v) in [("table.insertRowAbove", json!({})), ("table.insertRowBelow", json!({})), ("table.split", json!({"columns": 1, "rows": 2}))] {
        let mut s = one();
        caret(&mut s, &[1, 1, 0, 0]);
        run(&mut s, id, v);
        assert_eq!((rows(&s.doc).len(), marked(&s)), (4, 1), "{id}: {:?}", rows(&s.doc));
    }
    for select in ["table.selectRow", "table.selectTable"] {
        let mut s = one();
        caret(&mut s, &[1, 1, 0, 0]);
        run(&mut s, select, json!({}));
        run(&mut s, "edit.copy", json!({}));
        caret(&mut s, &[2]);
        run(&mut s, "edit.paste", json!({}));
        assert!(rows(&s.doc).len() > 3, "{select}: {:?}", rows(&s.doc));
        assert_eq!(marked(&s), 1, "{select}: {:?}", rows(&s.doc));
    }
}

/// Sorting and splitting the table move rows, and the mark with them.
#[test]
fn a_row_that_moves_keeps_its_mark() {
    let mut s = with_table(&[whole("", "Reed", "4"), whole("+Ana", "Fern", "3"), whole("", "Ivy", "9")]);
    caret(&mut s, &[1, 0, 0, 0]);
    run(&mut s, "table.sort", json!({"column": 0, "header": false}));
    assert_eq!(rows(&s.doc), ["+Ana:Fern 3", ":Ivy 9", ":Reed 4"]);
    caret(&mut s, &[1, 1, 0, 0]);
    run(&mut s, "table.splitTable", json!({}));
    assert_eq!(rows(&s.doc), ["+Ana:Fern 3", ":Ivy 9", ":Reed 4"]);
}

/// Text from a file brings its rows' marks, each still its own author's.
#[test]
fn rows_from_another_file_keep_their_author() {
    let mut s = open(&para("", &(words("", "Before.") + &words("+Cy", "new"))));
    let dir = std::env::temp_dir().join(format!("wc-rows-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("rows.docx");
    std::fs::write(&path, file(&(table(&[whole("+Bo", "Fern", "3"), whole("-Di", "Moss", "7")]) + &para("", "")))).unwrap();
    run(&mut s, "insert.textFromFile", json!({"path": path.to_string_lossy()}));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(rows(&s.doc), ["+Bo:Fern 3", "-Di:Moss 7"]);
}

/// A formatting change of the row is another suggestion: settling it leaves the row's mark.
#[test]
fn settling_a_rows_format_keeps_its_mark() {
    let change = format!(r#"<w:trPr><w:cantSplit/>{}<w:trPrChange w:id="9" w:author="Bo" {DATE}><w:trPr/></w:trPrChange></w:trPr>"#, marks("-Ana"));
    let changed = format!("<w:tr>{change}{}</w:tr>", cell(&para("", &words("", "Moss"))) + &cell(&para("", "")));
    for (cmd, cant_split) in [("review.accept", true), ("review.reject", false)] {
        let mut s = with_table(&[whole("", "Plant", "Count"), changed.clone()]);
        caret(&mut s, &[1, 1, 0, 0]);
        run(&mut s, cmd, json!({}));
        assert_eq!(rows(&s.doc), [":Plant Count", "-Ana:Moss"], "{cmd}");
        let row = &s.doc.table(StoryRef::Body, &Path(vec![1])).unwrap().rows[1];
        assert_eq!((row.props.cant_split, row.props.fmt_change.is_some()), (cant_split, false), "{cmd}");
    }
}

/// The inspector counts a row nobody wrote in as a change.
#[test]
fn the_inspector_sees_an_empty_marked_row() {
    let mut s = with_table(&[whole("", "Plant", "Count"), whole("+Ana", "", "")]);
    let found = s.run("file.inspect", &json!({})).unwrap();
    assert_eq!(found["found"]["revisions"], 1, "{found}");
}

/// Whatever is left in the list of suggestions, printing never asks for the settled copy twice: a
/// table deeper than the text goes, and a list no text belongs to.
#[test]
fn printing_ends_whatever_is_left_in_the_list() {
    let mut inner = whole("+Ana", "Fern", "3");
    for _ in 0..24 {
        inner = row("+Ana", &(cell(&(table(&[inner]) + &para("+Ana", ""))) + &cell(&para("+Ana", ""))));
    }
    let deep = with_table(&[whole("", "Plant", "Count"), inner]);
    let mut left = with_table(&[whole("", "Plant", "Count")]);
    left.doc.revisions = deep.doc.revisions.clone();
    for s in [&deep, &left] {
        assert!(!s.doc.revisions.is_empty());
        // `print_settled` is the end of the way: it prints with the list as it is.
        for (pdf, _) in [s.print_pdf(&json!({})).unwrap(), s.print_settled(&json!({}), true).unwrap()] {
            assert!(pdf.starts_with(b"%PDF"));
        }
    }
}
