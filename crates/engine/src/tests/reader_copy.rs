//! StarDocs card 497: who may only read or comment copies the text as it was before the open
//! suggestions, as their PDF has it. Who may change the document copies what they always did.

use serde_json::{Value, json};

use super::row_marks::{caret, cell, open, para, row, rows, run, select, whole, with_table, words};
use crate::Session;

/// "Water the ferns on Monday", "ferns" struck and "mosses" added by Ana; then a paragraph of hers.
fn garden() -> Session {
    let line = words("", "Water the ") + &words("-Ana", "ferns") + &words("+Ana", "mosses") + &words("", " on Monday");
    open(&(para("", &line) + &para("+Ana", &words("+Ana", "Twice.")) + &para("", &words("", "Done."))))
}

fn reading(s: &mut Session) {
    run(s, "view.viewing", json!({"value": true}));
    run(s, "review.markup", json!({"value": "all"}));
}

fn commenting(s: &mut Session) {
    run(s, "view.commenting", json!({"value": true}));
}

/// What a copy puts on the clipboard: the words, and whether any form of it holds `word`.
fn copied(s: &mut Session) -> Value {
    s.run("edit.copy", &json!({})).unwrap()
}

fn says(v: &Value, word: &str) -> [bool; 3] {
    ["text", "html", "rtf"].map(|k| v[k].as_str().unwrap_or("").contains(word))
}

#[test]
fn a_reader_copies_the_text_from_before_the_suggestions() {
    for who in [reading, commenting] {
        let mut s = garden();
        who(&mut s);
        let before = (s.doc.clone(), s.sel.clone());
        run(&mut s, "select.all", json!({}));
        let all = s.sel.clone();
        let v = copied(&mut s);
        assert_eq!(v["text"].as_str().unwrap().trim_end(), "Water the ferns on Monday\nDone.");
        assert_eq!(says(&v, "ferns"), [true; 3]);
        assert_eq!((says(&v, "mosses"), says(&v, "Twice")), ([false; 3], [false; 3]));
        assert!(!v["rtf"].as_str().unwrap().contains("Ana"), "no mark and no name comes along");
        assert!(s.doc == before.0 && s.sel == all, "the document and the selection stay");
    }
}

#[test]
fn a_reader_copies_part_of_a_line() {
    // "Water the fernsmosses on Monday": from inside the struck word, and from inside the added one.
    for (from, to, want) in [(12, 24, "rns on"), (17, 24, " on"), (6, 12, "the fe"), (21, 31, " on Monday")] {
        let mut s = garden();
        reading(&mut s);
        select(&mut s, (&[0], from), (&[0], to));
        assert_eq!(copied(&mut s)["text"], want, "{from}..{to}");
    }
}

/// Words that are only suggested aren't in the document yet: that is said, and what was copied stays.
#[test]
fn a_copy_of_only_suggested_words_says_so() {
    for who in [reading, commenting] {
        let mut s = garden();
        who(&mut s);
        select(&mut s, (&[0], 0), (&[0], 5));
        copied(&mut s);
        select(&mut s, (&[0], 15), (&[0], 21));
        let e = s.run("edit.copy", &json!({})).unwrap_err();
        assert_eq!(e.to_string(), "Nothing was copied: these words are only a suggestion so far.");
        assert_eq!(s.clipboard_text, "Water");
        // A caret alone is no selection: quiet, as ever.
        caret(&mut s, &[0]);
        assert_eq!(copied(&mut s)["text"], "");
    }
}

#[test]
fn a_reader_copies_cells_without_the_suggested_rows() {
    let body = [whole("", "Plant", "Count"), whole("+Ana", "Moss", "7"), whole("-Ana", "Fern", "3"), whole("", "Ivy", "9")];
    for (at, id, want) in [
        ([1, 0, 0, 0], "table.selectTable", vec![":Plant Count", ":Fern 3", ":Ivy 9"]),
        ([1, 0, 1, 0], "table.selectColumn", vec![":Count", ":3", ":9"]),
        // After the added row: the rows above it go, the ones selected stay the same.
        ([1, 3, 0, 0], "table.selectRow", vec![":Ivy 9"]),
        ([1, 2, 0, 0], "table.selectRow", vec![":Fern 3"]),
    ] {
        let mut s = with_table(&body);
        reading(&mut s);
        caret(&mut s, &at);
        run(&mut s, id, json!({}));
        copied(&mut s);
        assert_eq!(rows(&s.clipboard.as_ref().unwrap().to_document()), want, "{id} at {at:?}");
    }
    let mut s = with_table(&body);
    reading(&mut s);
    caret(&mut s, &[1, 1, 0, 0]);
    run(&mut s, "table.selectRow", json!({}));
    assert!(s.run("edit.copy", &json!({})).is_err(), "a row that is only suggested");
}

/// "Plant | Count"; an old row whose number is only suggested; an old row; and, below, what Ana adds.
fn counts() -> Session {
    let moss = row("", &(cell(&para("", &words("", "Moss"))) + &cell(&para("", &words("+Ana", "7")))));
    with_table(&[whole("", "Plant", "Count"), moss, whole("", "Ivy", "9"), whole("+Ana", "Reed", "4")])
}

/// Which rows were there is a matter of the whole table: a cell with only a suggested number is an
/// empty cell of an old row, and the values under it stay on their own lines.
#[test]
fn a_reader_copies_a_column_with_all_its_old_rows() {
    for (at, want) in [([1, 0, 1, 0], [":Count", ":", ":9"]), ([1, 2, 0, 0], [":Plant", ":Moss", ":Ivy"])] {
        let mut s = counts();
        reading(&mut s);
        caret(&mut s, &at);
        run(&mut s, "table.selectColumn", json!({}));
        copied(&mut s);
        assert_eq!(rows(&s.clipboard.as_ref().unwrap().to_document()), want);
    }
}

/// The one cell with the suggested number: nothing of it is in the document yet, so that is said.
#[test]
fn a_cell_with_only_suggested_words_says_so() {
    for (at, said) in [([1, 1, 1, 0], true), ([1, 1, 0, 0], false)] {
        let mut s = counts();
        reading(&mut s);
        caret(&mut s, &at);
        run(&mut s, "table.selectCell", json!({}));
        assert_eq!(s.run("edit.copy", &json!({})).is_err(), said, "{at:?}");
    }
}

/// A block of the text (Alt+drag) over four lines: struck and added words, a line with only a
/// suggested word, a line that is a suggestion itself, and the longest one.
fn block() -> Session {
    let first = words("", "Ivy ") + &words("-Ana", "old") + &words("+Ana", "new");
    let last = words("", "A longer line of plain words");
    open(&(para("", &first) + &para("", &words("+Ana", "Soon")) + &para("+Ana", &words("+Ana", "Twice.")) + &para("", &last)))
}

fn select_block(s: &mut Session, a: (u32, usize), b: (u32, usize)) {
    let at = |p: (u32, usize)| json!({"story": "body", "path": [p.0], "off": p.1});
    run(s, "select.column", json!({"anchor": at(a), "focus": at(b)}));
}

#[test]
fn a_reader_copies_a_block_without_the_suggestions() {
    let mut s = block();
    select_block(&mut s, (0, 0), (3, 28));
    assert_eq!(copied(&mut s)["text"], "Ivy oldnew\nSoon\nTwice.\nA longer line of plain words", "who may edit copies as before");
    for who in [reading, commenting] {
        let mut s = block();
        who(&mut s);
        let before = s.doc.clone();
        select_block(&mut s, (0, 0), (3, 28));
        let v = copied(&mut s);
        assert_eq!(v["text"], "Ivy old\n\nA longer line of plain words");
        for word in ["new", "Soon", "Twice"] {
            assert_eq!(says(&v, word), [false; 3], "{word}");
        }
        assert_eq!((says(&v, "old"), s.doc == before), ([true; 3], true));
        select_block(&mut s, (1, 0), (2, 4));
        let e = s.run("edit.copy", &json!({})).unwrap_err();
        assert_eq!(e.to_string(), "Nothing was copied: these words are only a suggestion so far.");
        assert_eq!(s.clipboard_text, "Ivy old\n\nA longer line of plain words", "what was copied stays");
    }
}

/// Control: nothing changes for who may edit, nor in a document without suggestions.
#[test]
fn who_may_edit_copies_as_before() {
    let mut s = garden();
    select(&mut s, (&[0], 0), (&[0], 21));
    assert_eq!(copied(&mut s)["text"], "Water the fernsmosses");
    // Their own Viewing, which shows no marks, too.
    run(&mut s, "view.viewing", json!({"value": true}));
    run(&mut s, "review.markup", json!({"value": "noMarkup"}));
    assert_eq!(copied(&mut s)["text"], "Water the fernsmosses");
    let mut s = open(&para("", &words("", "Plain words")));
    let want = {
        run(&mut s, "select.all", json!({}));
        copied(&mut s)
    };
    reading(&mut s);
    run(&mut s, "select.all", json!({}));
    assert_eq!(copied(&mut s), want);
}
