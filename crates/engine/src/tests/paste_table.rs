//! StarDocs card 366 (S1b): what a paste of another program's HTML table brings in. The samples in
//! `paste_fixtures/` are small hand-made copies in each program's shape (Excel's carries its
//! clipboard header with real offsets; the Sheets and Docs ones are modelled on what the browsers
//! put on the clipboard), not real copies.

use serde_json::{Value, json};
use wordcraft_doc::{Block, Pos, StoryRef, Table};

use crate::Session;

const EXCEL: &str = include_str!("paste_fixtures/excel.html");
const GSHEETS: &str = include_str!("paste_fixtures/gsheets.html");
const WORD: &str = include_str!("paste_fixtures/word.html");
const LIBREOFFICE: &str = include_str!("paste_fixtures/libreoffice.html");
const WEB: &str = include_str!("paste_fixtures/webpage-hostile.html");
const GDOCS: &str = include_str!("paste_fixtures/gdocs.html");
const STARBASE_SHEETS: &str = include_str!("paste_fixtures/starbase-sheets.html");

fn s() -> Session {
    Session::new(wordcraft_doc::Document::new())
}

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// Paste `html` as another program's copy (no text, as the shell's Ctrl+V gives when the page
/// could not match one).
fn paste(s: &mut Session, html: &str) -> Value {
    run(s, "edit.paste", json!({"html": html}))
}

fn tables(s: &Session) -> Vec<Table> {
    s.doc.body.iter().filter_map(|b| if let Block::Table(t) = &**b { Some(t.clone()) } else { None }).collect()
}

fn para_texts(s: &Session) -> Vec<String> {
    s.doc.body.iter().filter_map(|b| if let Block::Para(p) = &**b { Some(p.text.to_string()) } else { None }).collect()
}

fn cell_text(t: &Table, r: usize, c: usize) -> String {
    t.rows[r].cells[c]
        .blocks
        .iter()
        .filter_map(|b| if let Block::Para(p) = &**b { Some(p.text.to_string()) } else { None })
        .collect::<Vec<_>>()
        .join("\n")
}

fn first_cell_para(t: &Table, r: usize, c: usize) -> wordcraft_doc::Paragraph {
    match &*t.rows[r].cells[c].blocks[0] {
        Block::Para(p) => p.clone(),
        Block::Table(_) => panic!("a table in the cell"),
    }
}

fn whole_text(s: &Session) -> String {
    serde_json::to_string(&s.doc.body).unwrap()
}

fn grid_table(rows: usize, cols: usize) -> String {
    let mut h = String::from("<table>");
    for r in 0..rows {
        h.push_str("<tr>");
        for c in 0..cols {
            h.push_str(&format!("<td>r{r}c{c}</td>"));
        }
        h.push_str("</tr>");
    }
    h.push_str("</table>");
    h
}

#[test]
fn excel_copy_is_a_table_with_its_widths_and_no_stray_text() {
    let mut s = s();
    paste(&mut s, EXCEL);
    let t = tables(&s);
    assert_eq!(t.len(), 1);
    let t = &t[0];
    assert_eq!((t.rows.len(), t.rows[0].cells.len()), (2, 3));
    assert_eq!(cell_text(t, 0, 0), "Item");
    assert_eq!(cell_text(t, 1, 2), "1.50", "shown as copied");
    assert_eq!(first_cell_para(t, 0, 0).props_of_char(0).bold, Some(true), "Item is bold");
    assert_eq!(t.grid, vec![48.0, 48.0, 48.0], "64 px columns, as in Excel");
    assert!(!whole_text(&s).contains("office:excel"), "the clipboard header is not text: {}", whole_text(&s));
}

#[test]
fn sheets_copy_keeps_merge_link_and_column_widths() {
    let mut s = s();
    paste(&mut s, GSHEETS);
    let t = &tables(&s)[0];
    assert_eq!((t.rows.len(), t.rows[1].cells.len()), (2, 2));
    assert_eq!(t.rows[0].cells[0].props.span, 2, "the title cell spans both columns");
    assert_eq!(cell_text(t, 0, 0), "Report");
    assert_eq!(first_cell_para(t, 0, 0).props_of_char(0).bold, Some(true));
    assert!(whole_text(&s).contains("https://example.com/x"), "the link stays");
    assert_eq!(t.grid, vec![75.0, 75.0], "100 px columns");
}

#[test]
fn word_copy_keeps_merged_cells_bold_and_link() {
    let mut s = s();
    paste(&mut s, WORD);
    let t = &tables(&s)[0];
    assert_eq!(t.rows.len(), 2);
    assert_eq!(t.rows[0].cells[0].props.vmerge, wordcraft_doc::props::VMerge::Restart, "rowspan 2 is a vertical merge");
    assert!(para_texts(&s).iter().any(|p| p.contains("Bold and a link")));
    assert!(whole_text(&s).contains("https://example.com"));
    assert!(para_texts(&s).iter().any(|p| p.contains("First item")), "the bullet's text arrives");
}

#[test]
fn libreoffice_copy_is_a_table_with_the_colgroup_width() {
    let mut s = s();
    paste(&mut s, LIBREOFFICE);
    let t = &tables(&s)[0];
    assert_eq!((t.rows.len(), t.rows[0].cells.len()), (1, 2));
    assert_eq!(first_cell_para(t, 0, 0).props_of_char(0).bold, Some(true), "Name is bold");
    assert_eq!(t.grid, vec![63.75, 63.75], "colgroup width 85 px over 2 columns");
}

#[test]
fn web_page_copy_drops_scripts_remote_pictures_and_bad_links() {
    let mut s = s();
    paste(&mut s, WEB);
    let all = whole_text(&s);
    assert!(all.contains("https://example.com/a"), "a good link stays");
    assert!(!all.contains("javascript"), "no javascript: link: {all}");
    assert!(!all.contains("//evil.example"), "no protocol-relative link");
    assert!(!all.contains("alert(1)"), "script text is not pasted");
    assert!(!all.contains("tracker.example") && !all.contains("evil.example/"), "no remote address is kept: {all}");
    let t = &tables(&s)[0];
    assert_eq!((t.rows.len(), t.rows[0].cells.len()), (2, 1));
    let words = para_texts(&s).join("|");
    assert!(words.contains("one") && words.contains("two") && words.contains("nested"), "{words}");
}

#[test]
fn google_docs_wrapper_does_not_make_everything_bold() {
    let mut s = s();
    paste(&mut s, GDOCS);
    let p = s.doc.para_at(&Pos::body(0, 0)).unwrap().clone();
    assert_eq!(p.plain_text(), "Plain words bold words");
    assert_ne!(p.props_of_char(0).bold, Some(true), "the wrapper says font-weight:normal");
    assert_eq!(p.props_of_char(13).bold, Some(true), "the bold span is bold");
}

#[test]
fn starbase_sheets_copy_is_a_table_with_bold_and_links() {
    let mut s = s();
    paste(&mut s, STARBASE_SHEETS);
    let t = &tables(&s)[0];
    assert_eq!((t.rows.len(), t.rows[0].cells.len()), (2, 2));
    assert_eq!(first_cell_para(t, 0, 0).props_of_char(0).bold, Some(true));
    assert_eq!(cell_text(t, 1, 1), "3");
    assert!(whole_text(&s).contains("https://example.com/a"));
}

#[test]
fn column_widths_come_from_col_elements_and_cells_win() {
    let mut s = s();
    paste(&mut s, "<table><col width=64><col width=128><tr><td>a</td><td>b</td></tr></table>");
    assert_eq!(tables(&s)[0].grid, vec![48.0, 96.0], "unequal widths are kept");
    let mut s2 = self::s();
    paste(&mut s2, "<table><colgroup><col style=\"width:60pt\"><col span=2 width=40></colgroup><tr><td>a</td><td>b</td><td>c</td></tr></table>");
    assert_eq!(tables(&s2)[0].grid, vec![60.0, 30.0, 30.0], "pt and span");
    let mut s3 = self::s();
    paste(&mut s3, "<table><col width=64><col width=64><tr><td width=200>a</td><td>b</td></tr></table>");
    assert_eq!(tables(&s3)[0].grid, vec![150.0, 48.0], "a cell's own width wins over its col");
    let mut s4 = self::s();
    paste(&mut s4, "<table><col width=64><tr><td>a</td><td>b</td></tr></table>");
    let g = &tables(&s4)[0].grid;
    assert_eq!(g[0], g[1], "a column with no width: all columns share the page equally, as before");
}

#[test]
fn hidden_text_is_not_pasted() {
    let html = "<style>.h{display:none}</style><p>keep1</p><div style=\"display:none\">gone1<div>gone2</div>gone3</div>\
        <p hidden>gone4</p><p>keep2 <span style=\"visibility:hidden\">gone5</span><span class=h>gone6</span>tail</p>\
        <table><tr><td>keep3</td><td style=\"display: none !important\">gone7</td></tr><tr style=\"display:none\"><td>gone8</td></tr></table>\
        <p hidden>gone9<p>keep4";
    let mut s = s();
    paste(&mut s, html);
    let all = whole_text(&s);
    for gone in ["gone1", "gone2", "gone3", "gone4", "gone5", "gone6", "gone7", "gone8", "gone9"] {
        assert!(!all.contains(gone), "{gone} was hidden: {all}");
    }
    for keep in ["keep1", "keep2", "keep3", "keep4", "tail"] {
        assert!(all.contains(keep), "{keep} is visible: {all}");
    }
    assert_eq!(tables(&s)[0].rows.len(), 1, "the hidden row is not a row");
}

#[test]
fn a_table_pasted_in_a_heading_keeps_the_heading_on_both_halves() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "Title"}));
    run(&mut s, "para.heading1", json!({}));
    run(&mut s, "caret.set", json!({"pos": {"story": "body", "path": [0], "off": 3}}));
    paste(&mut s, "<table><tr><td>x</td></tr></table>");
    let b: Vec<_> = s.doc.body.iter().map(|b| (**b).clone()).collect();
    let styles: Vec<_> = b
        .iter()
        .map(|b| match b {
            Block::Para(p) => format!("{}:{}", p.props.style.as_deref().unwrap_or("-"), p.text),
            Block::Table(_) => "table".to_string(),
        })
        .collect();
    assert_eq!(styles, ["Heading1:Tit", "table", "Heading1:le"], "{styles:?}");
    // At the end of the line there is no second half: the paragraph after the table stays plain.
    let mut s = self::s();
    run(&mut s, "text.insert", json!({"text": "Title"}));
    run(&mut s, "para.heading1", json!({}));
    paste(&mut s, "<table><tr><td>x</td></tr></table>");
    let last = s.doc.body.last().map(|b| (**b).clone());
    let Some(Block::Para(p)) = last else { panic!("a paragraph after the table") };
    assert_eq!((p.props.style.as_deref(), p.text.to_string()), (None, String::new()));
}

#[test]
fn a_paste_wider_than_63_columns_keeps_63_and_says_so() {
    let mut s = s();
    let r = paste(&mut s, &grid_table(2, 64));
    assert_eq!(tables(&s)[0].grid.len(), 63);
    assert_eq!(tables(&s)[0].rows[0].cells.len(), 63);
    assert_eq!(r["cutCols"], json!([63, 64]));
    let r = paste(&mut s, &grid_table(100, 100));
    assert_eq!(r["cutCols"], json!([63, 100]), "{r}");
    assert_eq!(tables(&s)[1].rows.len(), 100);
    // A table that fits says nothing, and neither does text, nor a paste after a wide one.
    assert!(paste(&mut s, &grid_table(2, 63)).get("cutCols").is_none());
    paste(&mut s, &grid_table(2, 64));
    assert!(paste(&mut s, &grid_table(2, 3)).get("cutCols").is_none(), "an old answer is not repeated");
    assert!(run(&mut s, "edit.paste", json!({"text": "plain"})).get("cutCols").is_none());
    // An import that no paste took the answer of (a document opened) is not a paste's cut either.
    let _ = wordcraft_formats::html::import(&grid_table(2, 70));
    assert!(run(&mut s, "edit.paste", json!({"text": "plain"})).get("cutCols").is_none(), "a stale answer");
}

#[test]
fn a_formatted_copy_over_the_size_limit_pastes_its_text() {
    let mut s = s();
    let huge = format!("<table><tr><td>{}</td></tr></table>", "x".repeat(16 * 1024 * 1024));
    run(&mut s, "edit.paste", json!({"text": "plain words", "html": huge}));
    assert!(tables(&s).is_empty());
    assert_eq!(para_texts(&s), ["plain words"]);
}

#[test]
fn tables_nested_deep_do_not_panic_and_keep_their_text() {
    let mut s = s();
    let html = format!("{}deep text{}", "<table><tr><td>".repeat(50), "</td></tr></table>".repeat(50));
    paste(&mut s, &html);
    assert!(whole_text(&s).contains("deep text"));
}

#[test]
fn a_table_pasted_into_a_cell_is_a_nested_table() {
    let mut s = s();
    paste(&mut s, "<table><tr><td>a</td></tr></table>");
    let at = json!({"story": "body", "path": [1, 0, 0, 0], "off": 1});
    run(&mut s, "select.range", json!({"anchor": at, "focus": at}));
    assert!(s.sel.focus.path.cell().is_some(), "the caret is in the cell: {:?}", s.sel.focus);
    paste(&mut s, "<table><tr><td>inner</td></tr></table>");
    assert!(whole_text(&s).contains("inner"));
    assert_eq!(tables(&s).len(), 1, "inside the first table, not beside it");
}

#[test]
fn one_undo_removes_the_whole_pasted_table() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "before"}));
    paste(&mut s, &grid_table(5, 5));
    assert_eq!(tables(&s).len(), 1);
    run(&mut s, "edit.undo", json!({}));
    assert!(tables(&s).is_empty());
    assert_eq!(para_texts(&s), ["before"]);
}

#[test]
fn a_document_limited_to_its_styles_takes_the_text_only() {
    let mut s = s();
    run(&mut s, "review.restrict", json!({"mode": "none", "formatting": true}));
    // A formatted copy with no text beside it has nothing a limited document may take.
    assert!(s.run("edit.paste", &json!({"html": "<table><tr><td>x</td></tr></table>"})).is_err());
    assert!(tables(&s).is_empty(), "no table: {}", whole_text(&s));
    let r = run(&mut s, "edit.paste", json!({"text": "bold\ttwo", "html": "<table><tr><td><b>bold</b></td><td>two</td></tr></table>"}));
    assert!(r.get("anchor").is_some());
    assert!(tables(&s).is_empty());
    let p = s.doc.para_at(&Pos::body(0, 0)).unwrap().clone();
    assert_eq!(p.plain_text(), "bold\ttwo");
    assert_eq!(p.props_of_char(0).bold, None, "no direct formatting came with it");
    // The same paste in an ordinary document is a table.
    let mut s2 = self::s();
    run(&mut s2, "edit.paste", json!({"text": "bold\ttwo", "html": "<table><tr><td><b>bold</b></td><td>two</td></tr></table>"}));
    assert_eq!(tables(&s2).len(), 1);
}

#[test]
fn a_read_only_or_viewed_document_refuses_the_paste_unchanged() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "keep"}));
    run(&mut s, "review.restrict", json!({"mode": "readOnly"}));
    assert!(s.run("edit.paste", &json!({"html": grid_table(2, 2)})).is_err());
    assert!(tables(&s).is_empty());
    let mut v = self::s();
    run(&mut v, "text.insert", json!({"text": "keep"}));
    run(&mut v, "view.viewing", json!({"value": true}));
    assert!(v.run("edit.paste", &json!({"html": grid_table(2, 2)})).is_err());
    assert!(tables(&v).is_empty());
    assert_eq!(para_texts(&v), ["keep"]);
}

#[test]
fn a_tracked_paste_is_a_tracked_insert_that_reject_takes_back() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "keep"}));
    run(&mut s, "review.trackChanges", json!({"value": true}));
    paste(&mut s, &grid_table(2, 2));
    assert_eq!(tables(&s).len(), 1);
    assert_eq!(cell_text(&tables(&s)[0], 1, 1), "r1c1");
    run(&mut s, "review.rejectAll", json!({}));
    // Typing is tracked the same way: the text goes back out. (Known gap, as for Insert Table: the
    // table's rows are not tracked, so an empty table is left; Word marks the rows.)
    assert!(!whole_text(&s).contains("r1c1"), "{}", whole_text(&s));
    assert!(whole_text(&s).contains("keep"));
}

#[test]
fn the_paste_event_command_by_modifiers() {
    use crate::cmd::paste::event_command as c;
    // (alt, shift, command, v_pressed)
    assert_eq!(c(false, false, true, true), "edit.paste", "Ctrl+V");
    assert_eq!(c(false, true, true, true), "edit.pasteText", "Ctrl+Shift+V is plain");
    assert_eq!(c(false, true, false, false), "edit.paste", "Shift+Insert keeps the formatting");
    assert_eq!(c(false, true, true, false), "edit.paste", "Shift held with no V key press is not Ctrl+Shift+V");
    assert_eq!(c(false, true, false, true), "edit.paste", "V with Shift but no Ctrl is not it either");
    assert_eq!(c(true, false, true, true), "edit.pasteSpecial");
    assert_eq!(c(true, true, true, true), "edit.pasteText");
}

#[test]
fn a_story_is_still_the_body() {
    // The helpers above read the body only; make sure the paste lands there.
    let mut s = s();
    paste(&mut s, &grid_table(1, 1));
    assert_eq!(s.sel.focus.story, StoryRef::Body);
}

/// A paste into a content control that is locked against editing is refused, and the document is
/// as it was (card 366: `prepare_edit` is the check `insert` makes first).
#[test]
fn pasting_into_a_locked_control_leaves_it_unchanged() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "abcd"}));
    run(&mut s, "select.all", json!({}));
    run(&mut s, "developer.richText", json!({"tag": "locked"}));
    run(&mut s, "developer.properties", json!({"control": "locked", "lockEdit": true}));
    // A caret strictly inside the control (at its edge, typing goes beside it instead).
    let inside = (0..24)
        .map(|off| Pos::new(StoryRef::Body, wordcraft_doc::Path::top(0), off))
        .find(|p| s.doc.control_at(p).is_some_and(|r| *p != r.start && *p != r.end && *p != r.content_start()))
        .expect("a position inside the control");
    s.sel = crate::Selection::caret(inside);
    let before = s.doc.clone();
    let error = s.run("edit.paste", &json!({"html": "<p>XYZ</p>"})).unwrap_err();
    assert!(error.to_string().contains("can't be edited"), "{error}");
    assert_eq!(s.doc, before, "the paste changed the locked control");
}
