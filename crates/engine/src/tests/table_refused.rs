//! StarDocs card 497: a table change that can't be a suggestion is refused while suggesting, and
//! leaves no trace. Everything that can be one, or has no suggestion form in Word either (looks,
//! row heights), still works.

use std::sync::Arc;

use serde_json::{Value, json};
use wordcraft_doc::{Block, Document, Path, Pos, StoryRef, Table};
use wordcraft_geom::Rect;
use wordcraft_layout::Placed;

use super::row_marks::{cell, para, row, run, settle, whole, with_table, words};
use crate::{CmdError, Selection, Session};

const REFUSED: &str = "This table change can't be a suggestion. Switch to Editing to make it.";

/// Every command that can change a table and is refused (some only for some settings).
const REFUSES: &[&str] = &[
    "table.autofit",
    "table.columnWidth",
    "table.deleteCells",
    "table.deleteColumn",
    "table.distributeColumns",
    "table.draw",
    "table.eraser",
    "table.fitColumn",
    "table.fromText",
    "table.insertAt",
    "table.insertColumnLeft",
    "table.insertColumnRight",
    "table.merge",
    "table.properties",
    "table.resizeDrag",
    "table.sort",
    "table.split",
    "table.splitTable",
    "table.toText",
];

/// Every other command of the kind: a suggestion of its own (rows, the whole table, words), or a
/// look or place that changes at once.
const ALLOWS: &[&str] = &[
    "table.altText",
    "table.borderPainter",
    "table.borders",
    "table.cellAlign",
    "table.cellMargins",
    "table.deleteRow",
    "table.deleteStyle",
    "table.deleteTable",
    "table.distributeRows",
    "table.formula",
    "table.insertRowAbove",
    "table.insertRowBelow",
    "table.look",
    "table.modifyStyle",
    "table.moveDrag",
    "table.newStyle",
    "table.quick",
    "table.repeatHeader",
    "table.rowHeight",
    "table.rtl",
    "table.shading",
    "table.style",
    "table.textDirection",
];

/// Every table of `blocks`, nested ones too: its columns, and its rows that aren't a suggestion
/// yet with each cell's merges and width.
fn shapes(blocks: &[Arc<Block>], out: &mut Vec<String>) {
    for t in blocks.iter().filter_map(|b| b.as_table()) {
        let rows: Vec<_> = t.rows.iter().filter(|r| r.props.ins.is_none()).collect();
        if rows.is_empty() {
            continue;
        }
        let cells = rows.iter().map(|r| r.cells.iter().map(|c| (c.span(), c.props.vmerge, c.props.width)).collect::<Vec<_>>());
        out.push(format!("{:?} {:?}", t.grid, cells.collect::<Vec<_>>()));
        rows.iter().flat_map(|r| &r.cells).for_each(|c| shapes(&c.blocks, out));
    }
}

/// Called after every command of every test of this crate: while suggesting, each table still has
/// the columns, merges and widths it had. New tables may have come. Settling, undoing and opening
/// another text may change them.
pub(crate) fn nothing_slipped_past(id: &str, before: &Document, after: &Document) {
    let settles =
        id.starts_with("review.") || id.starts_with("file.") || matches!(id, "edit.undo" | "edit.undoTo" | "edit.redo" | "document.setText");
    if settles || !before.settings.track_changes || !after.settings.track_changes {
        return;
    }
    let (mut was, mut now) = (Vec::new(), Vec::new());
    shapes(&before.body, &mut was);
    shapes(&after.body, &mut now);
    let mut rest = now.iter();
    assert!(was.iter().all(|t| rest.any(|n| n == t)), "{id} changed a table while suggesting:\n{was:#?}\n{now:#?}");
}

fn the_table(s: &Session) -> (Path, Table) {
    let at = s.doc.body.iter().position(|b| b.as_table().is_some()).unwrap();
    (Path(vec![at as u32]), s.doc.body[at].as_table().unwrap().clone())
}

/// Columns, each row's cells with their merges and widths.
fn shape(s: &Session) -> Value {
    let (_, t) = the_table(s);
    json!([
        t.grid,
        t.rows
            .iter()
            .map(|r| r.cells.iter().map(|c| json!([c.span(), format!("{:?}", c.props.vmerge), c.props.width])).collect::<Vec<_>>())
            .collect::<Vec<_>>()
    ])
}

fn caret(s: &mut Session, r: u32, c: u32) {
    let (tp, _) = the_table(s);
    let path = Path(tp.0.iter().copied().chain([r, c, 0]).collect());
    s.column = None;
    s.sel = Selection::caret(Pos { story: StoryRef::Body, path, off: 0 });
}

fn cells(s: &mut Session, rows: (usize, usize), cols: (usize, usize)) {
    let (tp, _) = the_table(s);
    crate::cmd::table::select_range(s, StoryRef::Body, &tp, rows, cols).unwrap();
}

/// A table of 3 by 3 with a narrow first column; `filled`: words in every cell.
fn made(filled: bool) -> Session {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.view.proofing = false;
    s.author = "Ana".into();
    run(&mut s, "insert.table", json!({"rows": 3, "cols": 3}));
    if filled {
        for (r, c) in (0..3).flat_map(|r| (0..3).map(move |c| (r, c))) {
            caret(&mut s, r, c);
            run(&mut s, "text.insert", json!({"text": format!("r{r}c{c}")}));
        }
    }
    caret(&mut s, 0, 0);
    run(&mut s, "table.columnWidth", json!({"width": 90}));
    s
}

fn suggesting(mut s: Session) -> Session {
    run(&mut s, "review.trackChanges", json!({"value": true}));
    assert!(s.doc.settings.track_changes);
    s
}

fn rect(s: &mut Session, r: usize, c: usize) -> Rect {
    let l = s.layout();
    let found = l.pages[0].items.iter().find_map(|it| match it {
        Placed::Cell { rect, row, cell, .. } if (*row, *cell) == (r, c) => Some(*rect),
        _ => None,
    });
    found.unwrap()
}

/// Each change that is refused, with the middle and last row's first two cells selected.
fn refused(s: &mut Session) -> Vec<(&'static str, Value)> {
    let (a, b, last) = (rect(s, 0, 0), rect(s, 1, 1), rect(s, 2, 2));
    let mid = b.y + b.h / 2.0;
    let drag = |x: f32, y: f32| json!({"page": 0, "x": x, "y": y, "toX": x + 20.0, "toY": y});
    vec![
        ("table.insertColumnLeft", json!({})),
        ("table.insertColumnRight", json!({})),
        ("table.insertAt", json!({"page": 0, "x": b.x, "y": a.y - 8.0})),
        ("table.deleteColumn", json!({})),
        ("table.deleteCells", json!({})),
        ("table.merge", json!({})),
        ("table.split", json!({})),
        ("table.split", json!({"columns": 3, "rows": 1, "mergeFirst": false})),
        ("table.splitTable", json!({})),
        ("table.sort", json!({"column": 0, "descending": true})),
        ("table.toText", json!({})),
        ("table.columnWidth", json!({"width": 60})),
        ("table.distributeColumns", json!({})),
        ("table.autofit", json!({})),
        ("table.autofit", json!({"mode": "contents"})),
        ("table.properties", json!({"columnWidth": 60})),
        ("table.properties", json!({"cellWidth": 60, "align": "center"})),
        ("table.fitColumn", json!({"page": 0, "x": b.x, "y": mid})),
        ("table.resizeDrag", drag(b.x, mid)),
        ("table.resizeDrag", drag(b.x, a.y + a.h / 2.0)),
        ("table.resizeDrag", drag(a.x, mid)),
        ("table.resizeDrag", drag(last.right() + 4.0, last.bottom() + 4.0)),
        ("table.draw", json!({"page": 0, "x0": b.x + b.w / 2.0, "y0": b.y + 1.0, "x1": b.x + b.w / 2.0, "y1": b.bottom() - 1.0})),
        ("table.draw", json!({"page": 0, "x0": b.x + 1.0, "y0": mid, "x1": b.right() - 1.0, "y1": mid})),
        ("table.eraser", json!({"page": 0, "x": b.right(), "y": mid})),
    ]
}

/// The error is the sentence alone, and the document, the selection, Undo, Redo, Repeat and a
/// macro being recorded are as they were.
fn leaves_no_trace(s: &mut Session, id: &str, v: &Value) {
    // Something to redo.
    let sel = (s.sel.clone(), s.column.clone());
    run(s, "text.insert", json!({"text": "x"}));
    run(s, "edit.undo", json!({}));
    (s.sel, s.column) = sel;
    assert!(s.can_redo());
    s.recording = Some(("steps".into(), Vec::new()));
    let (doc, sel, column, undo, last, dirty) = (s.doc.clone(), s.sel.clone(), s.column.clone(), s.undo_depth(), s.last_command.clone(), s.dirty);
    let e = s.run(id, v).expect_err(&format!("{id} {v} was not refused"));
    assert_eq!(e.to_string(), REFUSED, "{id} {v}");
    assert!(s.doc.same_content(&doc), "{id} {v} changed the document");
    assert_eq!((&s.sel, &s.column), (&sel, &column), "{id} {v} moved the selection");
    assert_eq!((s.undo_depth(), s.can_redo(), s.dirty), (undo, true, dirty), "{id} {v}");
    assert_eq!(s.last_command, last, "{id} {v} would be repeated");
    assert_eq!(s.recording.take().map(|r| r.1.len()), Some(0), "{id} {v} was recorded");
}

#[test]
fn a_table_change_that_cant_be_a_suggestion_is_refused_and_leaves_no_trace() {
    for filled in [true, false] {
        let n = refused(&mut made(filled)).len();
        for i in 0..n {
            let mut s = suggesting(made(filled));
            let (id, v) = refused(&mut s).swap_remove(i);
            cells(&mut s, (1, 2), (0, 1));
            leaves_no_trace(&mut s, id, &v);
        }
    }
}

#[test]
fn the_same_changes_work_while_editing() {
    let n = refused(&mut made(true)).len();
    for i in 0..n {
        let mut s = made(true);
        let (id, v) = refused(&mut s).swap_remove(i);
        cells(&mut s, (1, 2), (0, 1));
        let before = s.doc.clone();
        run(&mut s, id, v.clone());
        assert!(!s.doc.same_content(&before), "{id} {v} did nothing");
    }
}

#[test]
fn words_dont_become_a_table_while_suggesting() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    run(&mut s, "text.insert", json!({"text": "one, two"}));
    let mut s = suggesting(s);
    run(&mut s, "select.all", json!({}));
    leaves_no_trace(&mut s, "table.fromText", &json!({"separator": "comma"}));
}

/// A document that only allows suggestions refuses them too, whatever its Track Changes says.
#[test]
fn a_document_that_only_allows_suggestions_refuses_them() {
    let mut s = made(true);
    s.doc.settings.protection = Some("trackedChanges".into());
    let was = shape(&s);
    assert_eq!(s.run("table.insertColumnRight", &json!({})), Err(CmdError::Failed(REFUSED.into())));
    assert_eq!(shape(&s), was);
    run(&mut s, "table.insertRowBelow", json!({}));
}

#[test]
fn rows_words_and_looks_still_change_while_suggesting() {
    let mut first = made(true);
    let b = rect(&mut first, 1, 1);
    let drag = json!({"page": 0, "x": b.x + 20.0, "y": b.bottom(), "toX": b.x + 20.0, "toY": b.bottom() + 15.0});
    let insert = json!({"page": 0, "x": rect(&mut first, 0, 0).x - 10.0, "y": b.bottom()});
    let cases = [
        ("table.insertRowAbove", json!({})),
        ("table.insertRowBelow", json!({})),
        ("table.insertAt", insert),
        ("table.deleteRow", json!({})),
        ("table.deleteTable", json!({})),
        ("table.formula", json!({"formula": "=1+1"})),
        ("table.rowHeight", json!({"height": 40})),
        ("table.resizeDrag", drag),
        ("table.distributeRows", json!({})),
        ("table.autofit", json!({"mode": "fixed"})),
        ("table.repeatHeader", json!({})),
        ("table.borders", json!({"kind": "none"})),
        ("table.shading", json!({"color": "FFEE00"})),
        ("table.cellAlign", json!({"value": "center"})),
        ("table.textDirection", json!({"value": "down"})),
        ("table.look", json!({"bandedRows": true})),
        ("table.rtl", json!({"value": true})),
        ("table.altText", json!({"text": "plants"})),
        ("table.properties", json!({"align": "center", "rowHeight": 30})),
        ("table.properties", json!({})),
        ("text.insert", json!({"text": "more"})),
        ("edit.cut", json!({})),
        ("text.delete", json!({})),
        ("text.backspace", json!({})),
    ];
    for (id, v) in cases {
        let mut s = suggesting(made(true));
        caret(&mut s, 1, 1);
        if id.starts_with("edit.") || id.starts_with("text.d") || id.starts_with("text.b") {
            cells(&mut s, (0, 2), (1, 1));
        }
        let was = the_table(&s).1;
        run(&mut s, id, v.clone());
        let now = the_table(&s).1;
        assert_eq!(now.grid, was.grid, "{id} {v}");
        assert!(now.rows.iter().all(|r| r.cells.len() == 3), "{id} {v}");
    }
}

/// Their own errors stay: nothing to merge, nothing above to split off, no border there.
#[test]
fn a_change_that_cant_be_made_at_all_says_its_own_reason() {
    let mut s = suggesting(made(true));
    caret(&mut s, 0, 0);
    for (id, v) in [
        ("table.merge", json!({})),
        ("table.splitTable", json!({})),
        ("table.insertAt", json!({"page": 0, "x": 1, "y": 1})),
        ("table.fitColumn", json!({"page": 0, "x": 1, "y": 1})),
        ("table.resizeDrag", json!({"page": 7, "x": 1, "y": 1, "toX": 5, "toY": 5})),
        ("table.draw", json!({})),
        ("table.eraser", json!({"page": 0, "x": 1, "y": 1})),
    ] {
        let e = s.run(id, &v).unwrap_err().to_string();
        assert_ne!(e, REFUSED, "{id} {v}");
    }
    let outside = s.doc.body.len() as u32 - 1;
    s.sel = Selection::caret(Pos { story: StoryRef::Body, path: Path(vec![outside]), off: 0 });
    let e = s.run("table.insertColumnRight", &json!({})).unwrap_err();
    assert!(matches!(e, CmdError::Disabled(_)), "{e}");
}

/// Deleting every column is deleting the table, which can be a suggestion.
#[test]
fn deleting_all_columns_suggests_deleting_the_table() {
    let mut s = suggesting(made(true));
    cells(&mut s, (0, 2), (0, 2));
    run(&mut s, "table.deleteColumn", json!({}));
    assert!(the_table(&s).1.rows.iter().all(|r| r.props.del.is_some()));

    let mut s = Session::new(wordcraft_doc::Document::new());
    run(&mut s, "insert.table", json!({"rows": 2, "cols": 1}));
    let mut s = suggesting(s);
    caret(&mut s, 0, 0);
    run(&mut s, "table.deleteColumn", json!({}));
    assert!(the_table(&s).1.rows.iter().all(|r| r.props.del.is_some()));
}

/// Backspace on a whole column strikes its words; the column stays, also when it is empty.
#[test]
fn backspace_on_a_column_keeps_the_column() {
    for filled in [true, false] {
        let mut s = suggesting(made(filled));
        let before = s.doc.clone();
        cells(&mut s, (0, 2), (1, 1));
        let was = shape(&s);
        run(&mut s, "text.backspace", json!({}));
        assert_eq!(shape(&s), was, "filled: {filled}");
        let struck = |s: &Session, c: usize| {
            let t = the_table(s).1;
            t.rows.iter().all(|r| {
                let p = r.cells[c].blocks[0].as_para().unwrap();
                !p.is_empty() && p.run_ranges().all(|(_, x)| x.del.is_some())
            })
        };
        assert_eq!([struck(&s, 0), struck(&s, 1), struck(&s, 2)], [false, filled, false]);
        if filled {
            run(&mut s, "review.rejectAll", json!({}));
            assert!(s.doc.revisions.is_empty());
        }
        assert_eq!(s.doc.body, before.body, "filled: {filled}");
    }
}

/// Undo, Redo and Repeat: a column added while editing goes and comes back while suggesting, but
/// isn't added a second time.
#[test]
fn undo_and_redo_pass_and_repeat_is_refused() {
    let mut s = made(true);
    caret(&mut s, 1, 1);
    run(&mut s, "table.insertColumnRight", json!({}));
    s.doc.settings.track_changes = true;
    let four = shape(&s);
    assert_eq!(s.run("edit.repeat", &json!({})).unwrap_err().to_string(), REFUSED);
    assert_eq!(shape(&s), four);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(the_table(&s).1.grid.len(), 3);
    s.doc.settings.track_changes = true;
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(shape(&s), four);
}

/// A new table command has to say on which side it stands.
#[test]
fn every_table_command_is_on_one_side() {
    let s = made(true);
    let mut all: Vec<&str> = s.registry.all().iter().filter(|c| c.mutates && c.id.starts_with("table.")).map(|c| c.id).collect();
    all.sort_unstable();
    let mut known: Vec<&str> = REFUSES.iter().chain(ALLOWS).copied().collect();
    known.sort_unstable();
    assert_eq!(all, known);
    let mut tried: Vec<&str> = refused(&mut made(true)).into_iter().map(|c| c.0).chain(["table.fromText"]).collect();
    tried.sort_unstable();
    tried.dedup();
    assert_eq!(tried, REFUSES, "each refused one is tried above");
}

/// A file of an earlier version, in which Delete column had struck the words of a column.
#[test]
fn a_column_struck_by_an_earlier_version_can_still_be_settled() {
    let struck = |a: &str, b: &str| row("", &(cell(&para("", &words("-Ana", a))) + &cell(&para("", &words("", b)))));
    for accept in [true, false] {
        let mut s = with_table(&[struck("Plant", "Count"), struck("Fern", "3")]);
        let was = shape(&s);
        settle(&mut s, "Ana", accept);
        assert!(crate::cmd::review::suggestion_groups(&s, StoryRef::Body).is_empty());
        assert_eq!(shape(&s), was);
        let kept = with_table(&[whole("", "Plant", "Count"), whole("", "Fern", "3")]);
        let text = s.doc.plain_text(StoryRef::Body);
        if accept {
            assert!(!text.contains("Plant") && text.contains("Count"), "{text}");
        } else {
            assert_eq!(text, kept.doc.plain_text(StoryRef::Body));
        }
    }
}
