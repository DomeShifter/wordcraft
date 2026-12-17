//! StarDocs card 366 (S1c): the edge cases of hidden text in a paste that the S1b review found.
//! `visibility` is inherited and a child may turn it back on; `display:none` is not overridable;
//! a hidden element whose end tag is left out ends where HTML ends it, never at the document's end.

use serde_json::{Value, json};
use wordcraft_doc::{Block, Table};

use crate::Session;

fn s() -> Session {
    Session::new(wordcraft_doc::Document::new())
}

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn paste(s: &mut Session, html: &str) -> Value {
    run(s, "edit.paste", json!({"html": html}))
}

fn tables(s: &Session) -> Vec<Table> {
    s.doc.body.iter().filter_map(|b| if let Block::Table(t) = &**b { Some(t.clone()) } else { None }).collect()
}

fn whole_text(s: &Session) -> String {
    serde_json::to_string(&s.doc.body).unwrap()
}

/// Paste `html` into a fresh document and check each word of `gone` is not in it and each of `keep` is.
fn check(html: &str, gone: &[&str], keep: &[&str]) -> Session {
    let mut s = s();
    paste(&mut s, html);
    let all = whole_text(&s);
    for g in gone {
        assert!(!all.contains(g), "{g} is hidden and was pasted: {all}\nfrom {html}");
    }
    for k in keep {
        assert!(all.contains(k), "{k} is visible and was lost: {all}\nfrom {html}");
    }
    s
}

#[test]
fn a_child_can_turn_visibility_back_on_inside_a_hidden_parent() {
    check(
        "<p>keep1</p><div style=\"visibility:hidden\">gone1<span style=\"visibility:visible\">shown1</span>gone2\
         <p style=\"visibility: visible\">shown2</p>gone3</div><p>keep2</p>",
        &["gone1", "gone2", "gone3"],
        &["keep1", "shown1", "shown2", "keep2"],
    );
    // The same tag name inside itself: the inner div's end does not end the hidden one.
    check(
        "<div style=\"visibility:hidden\">gone4<div style=\"visibility:visible\">shown3</div>gone5\
         <div>gone6</div>gone7</div>keep3",
        &["gone4", "gone5", "gone6", "gone7"],
        &["shown3", "keep3"],
    );
    // What a visible child holds is visible, and a hidden one inside it is hidden again.
    check(
        "<div style=\"visibility:hidden\"><div style=\"visibility:visible\">shown4<b>shown5</b>\
         <i style=\"visibility:hidden\">gone8</i>shown6</div>gone9</div>keep4",
        &["gone8", "gone9"],
        &["shown4", "shown5", "shown6", "keep4"],
    );
    // A hidden parent's own name inside the visible child belongs to the child.
    check(
        "<div style=\"visibility:hidden\"><span style=\"visibility:visible\">shown7<div>shown8</div>shown9</span>gone10</div>keep5",
        &["gone10"],
        &["shown7", "shown8", "shown9", "keep5"],
    );
}

#[test]
fn display_none_is_not_overridden_by_a_child() {
    check(
        "<div style=\"display:none\">gone1<span style=\"visibility:visible\">gone2</span>\
         <p style=\"display:block\">gone3</p>gone4</div>keep1",
        &["gone1", "gone2", "gone3", "gone4"],
        &["keep1"],
    );
    check("<p hidden>gone5<b style=\"visibility:visible\">gone6</b></p><p>keep2", &["gone5", "gone6"], &["keep2"]);
    // A visible child of a display:none child of a visibility:hidden parent: the display:none wins.
    check(
        "<div style=\"visibility:hidden\"><div style=\"display:none\"><span style=\"visibility:visible\">gone7</span></div></div>keep3",
        &["gone7"],
        &["keep3"],
    );
}

#[test]
fn an_unclosed_display_none_child_of_a_hidden_parent_does_not_swallow_the_rest() {
    // A paragraph whose end tag is left out ends at the next paragraph, and at its parent's end.
    check(
        "<div style=\"visibility:hidden\"><p style=\"display:none\">gone1<p>gone2</div><p>Rest1",
        &["gone1", "gone2"],
        &["Rest1"],
    );
    check("<div style=\"visibility:hidden\"><p style=\"display:none\">gone3</div><p>Rest2", &["gone3"], &["Rest2"]);
    // A span never closed ends with its parent.
    check("<div style=\"visibility:hidden\"><span style=\"display:none\">gone4</div><p>Rest3", &["gone4"], &["Rest3"]);
    check("<div style=\"visibility:hidden\"><div><span hidden>gone5</div>gone6</div><p>Rest4", &["gone5", "gone6"], &["Rest4"]);
    // An item whose end tag is left out ends at the next item and at its list's end.
    check(
        "<ul style=\"visibility:hidden\"><li style=\"display:none\">gone7<li>gone8</ul><p>Rest5",
        &["gone7", "gone8"],
        &["Rest5"],
    );
    check("<ul style=\"visibility:hidden\"><li hidden>gone9</ul><p>Rest6", &["gone9"], &["Rest6"]);
    // A closed child inside still works, same-name nesting too.
    check(
        "<div style=\"visibility:hidden\"><div style=\"display:none\">gone10<div>gone11</div>gone12</div>gone13</div>Rest7",
        &["gone10", "gone11", "gone12", "gone13"],
        &["Rest7"],
    );
    // A list inside the hidden item belongs to it.
    check(
        "<ul style=\"visibility:hidden\"><li style=\"display:none\">gone14<ul><li>gone15</ul>gone16<li>gone17</ul><p>Rest8",
        &["gone14", "gone15", "gone16", "gone17"],
        &["Rest8"],
    );
}

#[test]
fn a_visible_cell_in_a_hidden_table_keeps_its_text_only() {
    // Known gap, pinned: a hidden table's rows and cells are not rebuilt around a visible part, so
    // the text of a visible cell comes in as plain text and the hidden cells stay out.
    let s = check(
        "<table style=\"visibility:hidden\"><tr><td>gone1<td style=\"visibility:visible\">shown1</table>keep1",
        &["gone1"],
        &["shown1", "keep1"],
    );
    assert!(tables(&s).is_empty(), "no table is built from a hidden one");
}

#[test]
fn an_end_tag_of_the_other_cell_kind_ends_a_hidden_cell_as_it_ends_a_visible_one() {
    // The page reader closes a cell with `</td>` or `</th>` alike; the hidden cell does the same.
    check("<table><tr><td>keep1<td hidden>gone1</th><td>keep2</table>after1", &["gone1"], &["keep1", "keep2", "after1"]);
    check("<table><tr><th>keep3<th hidden>gone2</td><th>keep4</table>after2", &["gone2"], &["keep3", "keep4", "after2"]);
}

#[test]
fn an_unclosed_hidden_cell_ends_at_the_next_cell_row_or_table() {
    let s = check(
        "<table><tr><td>keep1<td style=\"display:none\">gone1<td>keep2<tr><td>keep3<td hidden>gone2</table><p>after1",
        &["gone1", "gone2"],
        &["keep1", "keep2", "keep3", "after1"],
    );
    let t = &tables(&s)[0];
    assert_eq!(t.rows.len(), 2);
    assert_eq!(t.rows[0].cells.len(), 2, "the hidden cell is not a cell");
    // Ends at the row's end tag, and at the table's.
    check("<table><tr><td>keep1<td hidden>gone1</tr><tr><td>keep2</tr></table>after2", &["gone1"], &["keep1", "keep2", "after2"]);
    check("<table><tr><td>keep1<td hidden>gone1</table>after3", &["gone1"], &["keep1", "after3"]);
    // A table inside the hidden cell is part of it.
    check(
        "<table><tr><td hidden>gone1<table><tr><td>gone2<td>gone3</table>gone4<td>keep1</table>after4",
        &["gone1", "gone2", "gone3", "gone4"],
        &["keep1", "after4"],
    );
}

#[test]
fn an_unclosed_hidden_row_ends_at_the_next_row_or_section() {
    check(
        "<table><tr style=\"display:none\"><td>gone1<tr><td>keep1<tr hidden><td>gone2<tbody><tr><td>keep2</table><p>after1",
        &["gone1", "gone2"],
        &["keep1", "keep2", "after1"],
    );
    check("<table><tr hidden><td>gone3</table><p>after2", &["gone3"], &["after2"]);
}

#[test]
fn an_unclosed_hidden_list_item_ends_at_the_next_item_or_list() {
    check("<ul><li>keep1<li hidden>gone1<li>keep2</ul><p>after1", &["gone1"], &["keep1", "keep2", "after1"]);
    check("<ul><li hidden>gone2</ul><p>after2", &["gone2"], &["after2"]);
    check("<ol><li>keep3<li style=\"display:none\">gone3</ol>after3", &["gone3"], &["keep3", "after3"]);
    // A list inside the hidden item is part of it.
    check(
        "<ul><li hidden>gone4<ul><li>gone5<li>gone6</ul>gone7<li>keep4</ul><p>after4",
        &["gone4", "gone5", "gone6", "gone7"],
        &["keep4", "after4"],
    );
}

#[test]
fn an_unclosed_hidden_definition_ends_at_the_next_term_or_list() {
    check("<dl><dt>keep1<dd hidden>gone1<dt>keep2<dd>keep3</dl><p>after1", &["gone1"], &["keep1", "keep2", "keep3", "after1"]);
    check("<dl><dt hidden>gone2<dd>keep4</dl>after2", &["gone2"], &["keep4", "after2"]);
    check("<dl><dd hidden>gone3</dl>after3", &["gone3"], &["after3"]);
}

#[test]
fn an_unclosed_hidden_option_ends_at_the_next_option_or_the_select() {
    // What a pasted select shows is the page's choice; what must hold is that nothing after the
    // hidden option is swallowed.
    check("<select><option hidden>gone1<option>x</select><p>after1", &["gone1"], &["after1"]);
    check("<select><option>x<option style=\"display:none\">gone2</select><p>after2", &["gone2"], &["after2"]);
}

#[test]
fn a_hidden_paragraph_still_ends_at_the_next_paragraph() {
    check("<p hidden>gone1<p>keep1<p hidden>gone2<p>keep2", &["gone1", "gone2"], &["keep1", "keep2"]);
}

#[test]
fn one_undo_after_a_cut_table_paste_gives_the_exact_document_back() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "before"}));
    let before = s.doc.clone();
    let mut h = String::from("<table>");
    for r in 0..3 {
        h.push_str("<tr>");
        for c in 0..65 {
            h.push_str(&format!("<td>r{r}c{c}</td>"));
        }
        h.push_str("</tr>");
    }
    h.push_str("</table>");
    let r = paste(&mut s, &h);
    assert_eq!(r["cutCols"], json!([63, 65]), "{r}");
    assert_eq!(tables(&s)[0].grid.len(), 63);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.doc, before, "one Undo returns the document to what it was");
    // And redo then undo again does the same.
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(tables(&s).len(), 1);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.doc, before);
}

#[test]
fn tags_opened_inside_a_display_none_child_do_not_end_its_parent() {
    // The inner `</div>` ends the inner div, not the hidden parent.
    check(
        "<div style=\"visibility:hidden\"><section style=\"display:none\"><div>s1</div>s2</section>s3</div><p>keep1",
        &["s1", "s2", "s3"],
        &["keep1"],
    );
    // A hidden item holding a display:none div that holds a list: the list's items and end are
    // the inner list's, not the hidden item's.
    check(
        "<ul style=\"visibility:hidden\"><li>gone1<div style=\"display:none\"><ul><li>gone2<li>gone3</ul>gone4</div>gone5\
         <li>gone6</ul><p>keep2",
        &["gone1", "gone2", "gone3", "gone4", "gone5", "gone6"],
        &["keep2"],
    );
    check(
        "<ul><li hidden>gone7<div style=\"display:none\"><ul><li>gone8</ul>gone9</div>gone10<li>keep3</ul><p>keep4",
        &["gone7", "gone8", "gone9", "gone10"],
        &["keep3", "keep4"],
    );
}

#[test]
fn hiding_three_levels_deep_follows_each_level() {
    // Visible inside hidden inside visible inside hidden, with same-name tags at every level.
    check(
        "<div style=\"visibility:hidden\">g1<div style=\"visibility:visible\">v1<div style=\"visibility:hidden\">g2\
         <div style=\"visibility:visible\">v2<div>v3</div>v4</div>g3<div>g4</div>g5</div>v5<div>v6</div>v7</div>g6</div><p>keep1",
        &["g1", "g2", "g3", "g4", "g5", "g6"],
        &["v1", "v2", "v3", "v4", "v5", "v6", "v7", "keep1"],
    );
    // The same with display:none at the deepest hidden level: nothing under it comes back.
    check(
        "<div style=\"visibility:hidden\">g1<span style=\"visibility:visible\">v1<span style=\"display:none\">g2\
         <span style=\"visibility:visible\">g3</span>g4</span>v2</span>g5</div><p>keep2",
        &["g1", "g2", "g3", "g4", "g5"],
        &["v1", "v2", "keep2"],
    );
}

#[test]
fn unclosed_tags_inside_every_kind_of_hidden_end_with_it() {
    for hide in ["style=\"display:none\"", "style=\"visibility:hidden\"", "hidden"] {
        check(&format!("<div {hide}><p>gone1<span>gone2</div><p>keep1"), &["gone1", "gone2"], &["keep1"]);
        check(&format!("<div {hide}><ul><li>gone3<li>gone4</div><p>keep2"), &["gone3", "gone4"], &["keep2"]);
        check(&format!("<section {hide}><div><p>gone5<span>gone6</section><p>keep3"), &["gone5", "gone6"], &["keep3"]);
        // Inside a display:none child of a visibility:hidden parent.
        check(
            &format!("<div style=\"visibility:hidden\"><section {hide}><p>gone7<span>gone8<li>gone9</section>gone10</div><p>keep4"),
            &["gone7", "gone8", "gone9", "gone10"],
            &["keep4"],
        );
        // An unclosed hidden span, p or item inside a shown list or paragraph ends with it.
        check(&format!("<ul><li>keep5<span {hide}>gone11</ul><p>keep6"), &["gone11"], &["keep5", "keep6"]);
        check(&format!("<ul><li {hide}><p>gone12<span>gone13</ul><p>keep7"), &["gone12", "gone13"], &["keep7"]);
    }
}

#[test]
fn a_visible_child_left_open_ends_with_its_hidden_parent() {
    let s = check(
        "<div style=\"visibility:hidden\">gone1<b style=\"visibility:visible\">shown1</div><p>after1</p>",
        &["gone1"],
        &["shown1", "after1"],
    );
    let p = s
        .doc
        .body
        .iter()
        .find_map(|b| if let Block::Para(p) = &**b { p.text.contains("after1").then_some(p) } else { None })
        .expect("after1 is pasted");
    let at = p.text.find("after1").unwrap();
    assert_ne!(p.props_of_char(at).bold, Some(true), "the bold child ended with its hidden parent");
    // A hidden block ends the shown paragraph it starts in, with what is open in it.
    let s = check("<p><b>keep1<div hidden>gone1</div>after2", &["gone1"], &["keep1", "after2"]);
    let p = s
        .doc
        .body
        .iter()
        .find_map(|b| if let Block::Para(p) = &**b { p.text.contains("after2").then_some(p) } else { None })
        .expect("after2 is pasted");
    assert!(!p.text.contains("keep1"), "the hidden div ended the paragraph: {}", p.text);
    let at = p.text.find("after2").unwrap();
    assert_ne!(p.props_of_char(at).bold, Some(true), "the bold ended with the paragraph");
}

#[test]
fn hidden_empty_elements_headings_ruby_and_option_groups_end_where_html_ends_them() {
    check("<p>keep1<img hidden alt=\"gone1\">keep2<br hidden>keep3</p>", &["gone1"], &["keep1", "keep2", "keep3"]);
    check("<h1 hidden>gone2<h2>keep4</h2>", &["gone2"], &["keep4"]);
    check("<p>keep5<ruby style=\"display:none\">gone3<rt>gone4</rt></ruby>keep6</p>", &["gone3", "gone4"], &["keep5", "keep6"]);
    check(
        "<select><optgroup hidden><option>gone5<optgroup><option>keep7</select><p>after1",
        &["gone5"],
        &["keep7", "after1"],
    );
    check("<select><option hidden>gone6<option>keep8</select><p>after2", &["gone6"], &["keep8", "after2"]);
    // A section start ends a hidden row even with no row after it.
    check("<table><tr hidden><td>gone7<tbody><td>keep9</table><p>after3", &["gone7"], &["keep9", "after3"]);
    // `</tr>` ends the hidden cell left open in it; `</th>` ends a hidden `td` too.
    check("<table><tr><td>keep10<td hidden>gone8</tr>keep11</table>", &["gone8"], &["keep10", "keep11"]);
    check("<table><tr><td>keep12<td hidden>gone9</th>keep13</tr></table>", &["gone9"], &["keep12", "keep13"]);
}
