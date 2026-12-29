//! StarDocs card 648: rows added and deleted in Docs itself while suggesting. Marks are written as
//! in [`super::row_marks`]: `"+Ana"` an addition by Ana, `"-Bo"` a deletion by Bo.

use serde_json::{Value, json};
use wordcraft_doc::{Document, Path, StoryRef};

use super::row_marks::{caret, cell, commented, open, para, row, rows, run, select, settle, table, whole, with_table, words};
use crate::Session;

/// What the table looks like, and what is done to it: a selection and a command.
type Case = (&'static str, fn() -> Session, (&'static [u32], &'static [u32]), &'static str);

const DOWN: (&[u32], &[u32]) = (&[1, 1, 0, 0], &[1, 2, 1, 0]);

fn plain() -> Session {
    with_table(&[whole("", "Plant", "Count"), whole("", "Fern", "3"), whole("", "", ""), whole("", "Ivy", "9")])
}

/// The first cells of rows 1 to 3 are one.
fn merged() -> Session {
    let mut s = with_table(&[whole("", "Plant", "Count"), whole("", "Fern", "3"), whole("", "", "4"), whole("", "", "5"), whole("", "Ivy", "9")]);
    super::select_table_cells(&mut s, (1, 3), (0, 0));
    run(&mut s, "table.merge", json!({}));
    s
}

/// A table with words, one without, and a row of two lines.
fn inner() -> Session {
    let two = para("", &words("", "Moss")) + &para("", &words("", "green"));
    let nest = |a: &str| cell(&(para("", &words("", "Kinds")) + &table(&[whole("", a, ""), whole("", "", "")]) + &para("", "")));
    with_table(&[
        whole("", "Plant", "Count"),
        row("", &(nest("Fern") + &cell(&two))),
        row("", &(nest("") + &cell(&para("", "")))),
        whole("", "Ivy", "9"),
    ])
}

fn only() -> Session {
    open(&(table(&[whole("", "", ""), whole("", "", "")]) + &para("", "")))
}

fn cases() -> Vec<Case> {
    let at = |p: &'static [u32]| (p, p);
    let mut all: Vec<Case> = vec![
        ("above the first", plain, at(&[1, 0, 0, 0]), "table.insertRowAbove"),
        ("below the last", plain, at(&[1, 3, 1, 0]), "table.insertRowBelow"),
        ("two at once", plain, DOWN, "table.insertRowAbove"),
        ("tab in the last cell", plain, at(&[1, 3, 1, 0]), "text.tab"),
        ("the first", plain, at(&[1, 0, 0, 0]), "table.deleteRow"),
        ("one", plain, at(&[1, 1, 0, 0]), "table.deleteRow"),
        ("an empty one", plain, at(&[1, 2, 0, 0]), "table.deleteRow"),
        ("two", plain, DOWN, "table.deleteRow"),
        ("two, by Backspace", plain, DOWN, "text.backspace"),
        ("the last", plain, at(&[1, 3, 0, 0]), "table.deleteRow"),
        ("the table", plain, at(&[1, 1, 0, 0]), "table.deleteTable"),
        ("an empty table", only, at(&[0, 0, 0, 0]), "table.deleteTable"),
        ("a row with a table in it", inner, at(&[1, 1, 1, 0]), "table.deleteRow"),
        ("a row with an empty table in it", inner, at(&[1, 2, 1, 0]), "table.deleteRow"),
        ("a table with tables in it", inner, at(&[1, 0, 1, 0]), "table.deleteTable"),
        ("the inner table", inner, at(&[1, 1, 0, 1, 0, 0, 0]), "table.deleteTable"),
        ("a row of the inner table", inner, at(&[1, 1, 0, 1, 0, 0, 0]), "table.deleteRow"),
        ("tab in the inner table", inner, at(&[1, 1, 0, 1, 1, 1, 0]), "text.tab"),
    ];
    for r in [&[1, 1, 1, 0], &[1, 2, 1, 0], &[1, 3, 1, 0]] as [&'static [u32]; 3] {
        for id in ["table.insertRowAbove", "table.insertRowBelow", "table.deleteRow"] {
            all.push(("in a cell merged down", merged, at(r), id));
        }
    }
    all
}

/// Run `id` with the caret in a cell, or with the whole rows from one cell's to the other's selected.
fn act(s: &mut Session, (from, to): (&[u32], &[u32]), id: &str) {
    if from == to {
        caret(s, from)
    } else {
        super::select_table_cells(s, (from[1] as usize, to[1] as usize), (0, 1))
    }
    run(s, id, json!({}));
}

/// `make`, with Track Changes on.
fn suggesting(make: fn() -> Session) -> Session {
    let mut s = make();
    s.doc.settings.track_changes = true;
    s
}

fn reopened(s: &Session) -> Session {
    let mut back = Session::new(wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap());
    back.view.proofing = false;
    back.author.clone_from(&s.author);
    back.doc.settings.track_changes = true;
    back
}

fn cards(s: &mut Session) -> Vec<Value> {
    s.run("review.trackedSuggestions", &json!({})).unwrap().as_array().unwrap().clone()
}

/// Refused, the document is the old one; accepted, it is what the command does without suggesting.
#[test]
fn a_suggested_row_is_exact_both_ways() {
    for (name, make, sel, id) in cases() {
        let name = format!("{name} {sel:?}, {id}");
        let old = suggesting(make).doc;
        let mut direct = make();
        act(&mut direct, sel, id);
        direct.doc.settings.track_changes = true;
        assert_ne!(direct.doc, old, "{name}: it does something");
        for how in ["cards", "all"] {
            for accept in [false, true] {
                let mut s = suggesting(make);
                act(&mut s, sel, id);
                assert_ne!(s.doc, old, "{name}");
                assert_eq!(cards(&mut s).len(), 1, "{name}: one card");
                assert!(!crate::cmd::review::has_format_changes(&s.doc), "{name}: no change of format");
                if how == "all" {
                    run(&mut s, if accept { "review.acceptAll" } else { "review.rejectAll" }, json!({}));
                } else {
                    settle(&mut s, "Ana", accept);
                }
                assert_eq!(rows(&s.doc), rows(if accept { &direct.doc } else { &old }), "{name}, accept {accept}, {how}");
                s.doc.revisions.clear();
                assert!(s.doc == if accept { direct.doc.clone() } else { old.clone() }, "{name}, accept {accept}, {how}: the whole document");
            }
        }
        // One Undo, and the same marks after saving and opening.
        let mut s = suggesting(make);
        act(&mut s, sel, id);
        assert_eq!(rows(&reopened(&s).doc), rows(&s.doc), "{name}: saved");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(rows(&s.doc), rows(&old), "{name}: one Undo");
    }
}

#[test]
fn a_card_says_how_many_rows() {
    let of = |s: &mut Session| -> Vec<Value> {
        let keep = |c: &Value| json!([c["kind"], c["old"], c["rowsDeleted"], c["new"], c["rowsAdded"]]);
        cards(s).iter().map(keep).collect()
    };
    for (name, make, sel, id, want) in [
        ("an empty row", plain as fn() -> Session, (&[1, 3, 1, 0][..], &[1, 3, 1, 0][..]), "text.tab", json!(["insert", "", 0, "", 1])),
        ("two empty rows", plain, DOWN, "table.insertRowBelow", json!(["insert", "", 0, "", 2])),
        ("words", plain, (&[1, 1, 0, 0], &[1, 1, 0, 0]), "table.deleteRow", json!(["delete", "Fern 3", 1, "", 0])),
        ("no words", plain, (&[1, 2, 0, 0], &[1, 2, 0, 0]), "table.deleteRow", json!(["delete", "", 1, "", 0])),
        ("a table", plain, (&[1, 2, 0, 0], &[1, 2, 0, 0]), "table.deleteTable", json!(["delete", "Plant Count Fern 3 Ivy 9", 4, "", 0])),
        ("rows in a row", inner, (&[1, 1, 1, 0], &[1, 1, 1, 0]), "table.deleteRow", json!(["delete", "Kinds Fern Moss¶green", 1, "", 0])),
    ] {
        let mut s = suggesting(make);
        act(&mut s, sel, id);
        assert_eq!(of(&mut s), [want], "{name}");
    }
    // A row deleted and another put in right below it.
    let mut s = suggesting(plain);
    act(&mut s, (&[1, 1, 0, 0], &[1, 1, 0, 0]), "table.insertRowBelow");
    run(&mut s, "text.insert", json!({"text": "Moss"}));
    act(&mut s, (&[1, 1, 0, 0], &[1, 1, 0, 0]), "table.deleteRow");
    assert_eq!(of(&mut s), [json!(["replace", "Fern 3", 1, "Moss", 1])]);
    // Only words of a row: the card is about those, whoever's row it is.
    let mut s = suggesting(|| with_table(&[whole("", "Plant", "Count"), whole("+Bo", "Fern", "3")]));
    select(&mut s, (&[1, 0, 0, 0], 0), (&[1, 0, 0, 0], 5));
    run(&mut s, "text.delete", json!({}));
    select(&mut s, (&[1, 1, 0, 0], 0), (&[1, 1, 0, 0], 4));
    run(&mut s, "text.delete", json!({}));
    let all = of(&mut s);
    assert_eq!(all[0], json!(["delete", "Plant", 0, "", 0]));
    assert_eq!(all[1], json!(["delete", "Fern", 0, "", 0]));
    assert_eq!(all[2], json!(["insert", "", 0, "3", 1]));
}

/// Text in the row beside a suggested one is a suggestion of its own: that row stays.
#[test]
fn words_beside_a_suggested_row_have_their_own_card() {
    let row = [":Plant Count", ":Fern 3", ":", ":Ivy 9"];
    for (id, sel, off, want, one) in [
        ("table.deleteRow", (&[1, 2, 0, 0][..], &[1, 2, 0, 0][..]), (&[1, 3, 0, 0][..], 0, 3), json!([["delete", 1], ["delete", 0]]), ":Ivy 9"),
        ("table.deleteRow", (&[1, 1, 0, 0], &[1, 1, 0, 0]), (&[1, 0, 1, 0], 0, 5), json!([["delete", 0], ["delete", 1]]), ":Plant Count"),
    ] {
        let mut s = suggesting(plain);
        act(&mut s, sel, id);
        select(&mut s, (off.0, off.1), (off.0, off.2));
        run(&mut s, "text.delete", json!({}));
        let kinds: Vec<Value> = cards(&mut s).iter().map(|c| json!([c["kind"], c["rowsDeleted"]])).collect();
        assert_eq!(json!(kinds), want, "{id} {sel:?}");
        // Refused, the words are back, and the row is still a suggestion.
        let words = cards(&mut s).into_iter().find(|c| c["rowsDeleted"] == 0).unwrap();
        run(&mut s, "review.reject", json!({"pos": words["start"]}));
        assert!(rows(&s.doc).contains(&one.to_string()), "{:?}", rows(&s.doc));
        assert_eq!(cards(&mut s).len(), 1);
        settle(&mut s, "Ana", false);
        assert_eq!(rows(&s.doc), row);
    }
    // The end of the cell before is suggested too, as after Delete column or in a file from Word.
    for (first, second, want) in [("-Ana", "", json!([1, 0])), ("", "-Ana", json!([0, 1])), ("+Ana", "", json!([1, 0])), ("", "+Ana", json!([0, 1]))]
    {
        let sign = if (first.to_string() + second).starts_with('-') { "-Ana" } else { "+Ana" };
        let marked = |m: &str, a: &str| super::row_marks::row(m, &(cell(&para(sign, &words(sign, a))) + &cell(&para(sign, &words(sign, "1")))));
        let mut s = with_table(&[whole("", "Plant", "Count"), marked(first, "Fern"), marked(second, "Ivy")]);
        let counts: Vec<u64> = cards(&mut s).iter().map(|c| c["rowsDeleted"].as_u64().unwrap() + c["rowsAdded"].as_u64().unwrap()).collect();
        assert_eq!(json!(counts), want, "{first:?} {second:?}");
    }
}

/// A table put in while suggesting has no marks on its rows yet, one added to it has.
#[test]
fn a_pdf_leaves_out_an_added_table_with_an_added_row() {
    let ana = |t: &str| cell(&para("", &if t.is_empty() { String::new() } else { words("+Ana", t) }));
    let added = |a: &str, b: &str| row("", &(ana(a) + &ana(b)));
    for (what, body, want) in [
        ("added", vec![added("Fern", "3"), added("", ""), whole("+Ana", "", "")], vec![]),
        ("added, words in the marked row too", vec![added("Fern", ""), whole("+Ana", "Ivy", "9"), added("", "")], vec![]),
        ("old words", vec![whole("", "Plant", ""), added("", ""), whole("+Ana", "Ivy", "9")], vec![":Plant", ":"]),
        ("an old empty table", vec![added("", ""), whole("+Ana", "Ivy", "9")], vec![":"]),
        ("a row that was there", vec![added("Fern", "3"), whole("+Ana", "", ""), whole("-Bo", "", "")], vec![":"]),
        (
            "words nobody suggested in an added row",
            vec![added("Fern", "3"), row("+Ana", &(cell(&para("", &words("", "Mint"))) + &ana("")))],
            vec![":Mint"],
        ),
    ] {
        let copy = with_table(&body).for_output(false).unwrap();
        assert_eq!(rows(&copy.doc), want, "{what}");
        assert!(copy.doc.plain_text(StoryRef::Body).starts_with("Before."), "{what}");
    }
}

/// The sign between the cells comes and goes with the row it was in.
#[test]
fn a_suggested_row_made_text_leaves_nothing_behind() {
    let text = |s: &Session| s.doc.plain_text(StoryRef::Body);
    for sep in ["tab", "comma"] {
        let put = |a: &str| a.replace('\t', if sep == "tab" { "\t" } else { "," });
        for (all, want) in [
            ("review.rejectAll", "Before.\nPlant\tCount\nFern\t3\nIvy\t9\nAfter."),
            ("review.acceptAll", "Before.\nPlant\tCount\nMoss\t7\nIvy\t9\nAfter."),
        ] {
            let mut s = with_table(&[whole("", "Plant", "Count"), whole("-Ana", "Fern", "3"), whole("+Ana", "Moss", "7"), whole("", "Ivy", "9")]);
            caret(&mut s, &[1, 0, 0, 0]);
            run(&mut s, "table.toText", json!({"separator": sep}));
            run(&mut s, all, json!({}));
            assert_eq!(text(&s).trim_end(), put(want), "{sep} {all}");
        }
    }
}

/// The document as it was before Ana added a row and typed in it.
fn with_own_row() -> (Session, Document) {
    let mut s = suggesting(plain);
    let old = s.doc.clone();
    act(&mut s, (&[1, 3, 1, 0], &[1, 3, 1, 0]), "text.tab");
    run(&mut s, "text.insert", json!({"text": "Milk"}));
    run(&mut s, "text.tab", json!({}));
    run(&mut s, "text.insert", json!({"text": "2"}));
    assert_eq!(rows(&s.doc)[4], "+Ana:Milk 2");
    (s, old)
}

#[test]
fn a_row_one_added_oneself_goes_at_once() {
    let (mut s, old) = with_own_row();
    run(&mut s, "text.newParagraph", json!({}));
    let s2 = reopened(&s);
    for mut s in [s, s2] {
        // Somebody's comment and somebody's deletion don't make it theirs.
        s.author = "Bo".into();
        select(&mut s, (&[1, 4, 0, 0], 0), (&[1, 4, 0, 0], 2));
        run(&mut s, "review.newComment", json!({"text": "Really?"}));
        select(&mut s, (&[1, 4, 1, 0], 0), (&[1, 4, 1, 0], 1));
        run(&mut s, "text.delete", json!({}));
        s.author = "Ana".into();
        act(&mut s, (&[1, 4, 0, 0], &[1, 4, 0, 0]), "table.deleteRow");
        assert_eq!(rows(&s.doc), rows(&old));
        assert!(s.doc.comments.is_empty() && commented(&s.doc).is_empty());
        assert!(cards(&mut s).is_empty());
    }
    // With another row the caret's own goes, the other is marked.
    let (mut s, _) = with_own_row();
    act(&mut s, (&[1, 3, 0, 0], &[1, 4, 1, 0]), "table.deleteRow");
    assert_eq!(rows(&s.doc), [":Plant Count", ":Fern 3", ":", "-Ana:Ivy 9"]);
    // A whole table of one's own rows, with a comment that begins before it.
    let mut s = with_table(&[whole("+Ana", "Fern", "3"), whole("+Ana", "", "")]);
    s.doc.settings.track_changes = true;
    select(&mut s, (&[0], 3), (&[1, 0, 0, 0], 2));
    run(&mut s, "review.newComment", json!({"text": "Really?"}));
    act(&mut s, (&[1, 0, 0, 0], &[1, 0, 0, 0]), "table.deleteTable");
    assert!(rows(&s.doc).is_empty());
    assert_eq!(commented(&s.doc), ["ore."]);
}

/// Somebody else's word in one's own row, or somebody else's row, is not one's own to take away.
#[test]
fn what_somebody_else_added_is_only_marked() {
    let (mut s, old) = with_own_row();
    s.author = "Bo".into();
    select(&mut s, (&[1, 4, 0, 0], 4), (&[1, 4, 0, 0], 4));
    run(&mut s, "text.insert", json!({"text": "!"}));
    s.author = "Ana".into();
    act(&mut s, (&[1, 4, 0, 0], &[1, 4, 0, 0]), "table.deleteRow");
    assert_eq!(rows(&s.doc)[4], "+Ana -Ana:!");
    for (accept, left) in [(true, None), (false, None)] {
        let mut s = reopened(&s);
        run(&mut s, if accept { "review.acceptAll" } else { "review.rejectAll" }, json!({}));
        assert_eq!(rows(&s.doc).get(4), left, "accept {accept}");
        assert_eq!(rows(&s.doc), rows(&old));
    }
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(rows(&s.doc)[4], "+Ana:Milk ! 2");

    let (mut s, old) = with_own_row();
    s.author = "Bo".into();
    act(&mut s, (&[1, 4, 0, 0], &[1, 4, 0, 0]), "table.deleteRow");
    assert_eq!(rows(&s.doc)[4], "+Ana -Bo:Milk 2");
    assert!(s.run("table.deleteRow", &json!({})).is_err(), "there is nothing left to mark");
    assert!(s.status.contains("already marked deleted"));
    let mut back = reopened(&s);
    settle(&mut back, "Bo", false);
    assert_eq!(rows(&back.doc)[4], "+Ana:Milk 2", "Ana's row is open again");
    settle(&mut back, "Ana", false);
    assert_eq!(rows(&back.doc), rows(&old));
    settle(&mut s, "Bo", true);
    assert_eq!(rows(&s.doc), rows(&old));
}

/// Ana adds a row with words, Bo deletes only the words. Whoever is settled first, no word goes that
/// both had not given up, and no row is left that nobody can settle.
#[test]
fn a_row_whose_words_somebody_deleted_can_be_settled_in_any_order() {
    let make = || {
        let (mut s, _) = with_own_row();
        s.author = "Bo".into();
        for (path, n) in [(&[1, 4, 0, 0], 4), (&[1, 4, 1, 0], 1)] {
            select(&mut s, (path, 0), (path, n));
            run(&mut s, "text.delete", json!({}));
        }
        assert_eq!(rows(&s.doc)[4], "+Ana:Milk 2");
        s
    };
    for (first, a, between, second, b, left) in [
        ("Ana", true, ":Milk 2", "Bo", true, Some(":")),
        ("Ana", true, ":Milk 2", "Bo", false, Some(":Milk 2")),
        ("Ana", false, "+Ana:Milk 2", "Bo", true, None),
        ("Ana", false, "+Ana:Milk 2", "Bo", false, Some("+Ana:Milk 2")),
        ("Bo", true, "+Ana:", "Ana", true, Some(":")),
        ("Bo", true, "+Ana:", "Ana", false, None),
        ("Bo", false, "+Ana:Milk 2", "Ana", true, Some(":Milk 2")),
        ("Bo", false, "+Ana:Milk 2", "Ana", false, None),
    ] {
        for save in [false, true] {
            let mut s = make();
            settle(&mut s, first, a);
            assert_eq!(rows(&s.doc)[4], between, "{first} {a}");
            if save {
                s = reopened(&s);
            }
            settle(&mut s, second, b);
            let now = rows(&s.doc);
            assert_eq!(now.get(4).map(String::as_str), left, "{first} {a}, {second} {b}, saved {save}");
            assert_eq!(now[..4], rows(&plain().doc), "the other rows");
            if left == Some("+Ana:Milk 2") {
                settle(&mut s, "Ana", false);
                assert_eq!(rows(&s.doc).len(), 4, "both refused, and Ana's words too");
            }
        }
    }
    // One at a time: the row waits for the last of Bo's deletions, and for words of anybody else.
    let mut s = make();
    settle(&mut s, "Ana", false);
    run(&mut s, "review.accept", json!({"pos": {"story": "body", "path": [1, 4, 0, 0], "off": 0}}));
    assert!(rows(&s.doc).get(4).is_none_or(|r| r == "+Ana:2"), "{:?}", rows(&s.doc));
    let mut s = make();
    s.author = "Cy".into();
    select(&mut s, (&[1, 4, 1, 0], 1), (&[1, 4, 1, 0], 1));
    run(&mut s, "text.insert", json!({"text": "kg"}));
    settle(&mut s, "Ana", false);
    settle(&mut s, "Bo", true);
    assert!(rows(&s.doc)[4].ends_with(":kg"), "{:?}", rows(&s.doc));
}

/// A table that takes no more rows: the last one there is not marked as a new one.
#[test]
fn a_full_table_gets_no_mark() {
    let mut s = suggesting(plain);
    let t = s.doc.table_mut(StoryRef::Body, &Path(vec![1])).unwrap();
    let one = t.rows[2].clone();
    t.rows.resize(wordcraft_doc::table::MAX_ROWS, one);
    act(&mut s, (&[1, 1, 0, 0], &[1, 1, 0, 0]), "table.insertRowBelow");
    assert!(!s.doc.table(StoryRef::Body, &Path(vec![1])).unwrap().rows.iter().any(|r| r.props.is_marked()));
    // One place left for two rows.
    s.doc.table_mut(StoryRef::Body, &Path(vec![1])).unwrap().rows.pop();
    act(&mut s, DOWN, "table.insertRowAbove");
    let marked = s.doc.table(StoryRef::Body, &Path(vec![1])).unwrap().rows.iter().filter(|r| r.props.is_marked()).count();
    assert_eq!(marked, 1);
}

/// Without suggesting: a table that goes leaves no half comment (one that began in it now begins at the
/// end of the text before), and one cut and pasted has its own.
#[test]
fn a_table_that_goes_leaves_no_half_comment() {
    for (from, to, left) in [
        ((&[1, 1, 0, 0][..], 0), (&[1, 1, 1, 0][..], 1), None),
        ((&[0], 3), (&[1, 1, 0, 0], 2), Some("ore.")),
        ((&[1, 1, 0, 0], 2), (&[2], 3), Some("/Aft")),
        ((&[0], 3), (&[2], 3), Some("ore./Aft")),
    ] {
        let mut s = plain();
        select(&mut s, from, to);
        run(&mut s, "review.newComment", json!({"text": "Really?"}));
        act(&mut s, (&[1, 1, 0, 0], &[1, 1, 0, 0]), "table.deleteTable");
        assert!(rows(&s.doc).is_empty());
        assert_eq!(commented(&s.doc), left.into_iter().collect::<Vec<_>>(), "from {from:?} to {to:?}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(commented(&s.doc).len(), 1);
    }
    let mut s = plain();
    select(&mut s, (&[1, 1, 0, 0], 0), (&[1, 1, 0, 0], 4));
    run(&mut s, "review.newComment", json!({"text": "Really?"}));
    run(&mut s, "table.selectTable", json!({}));
    run(&mut s, "edit.cut", json!({}));
    assert!(s.doc.comments.is_empty());
    run(&mut s, "edit.paste", json!({}));
    assert_eq!(rows(&s.doc), rows(&plain().doc));
    assert_eq!(commented(&s.doc), ["Fern"]);
}
