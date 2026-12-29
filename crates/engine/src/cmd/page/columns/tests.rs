use serde_json::{Value, json};
use wordcraft_doc::section::{Columns, SectionProps};
use wordcraft_doc::{Document, Path, Pos, StoryRef};

use crate::{Selection, Session};

/// One section a paragraph, the text 400 pt wide in the first and 300 pt in the rest.
fn sections(columns: &[Columns]) -> Session {
    let lines: Vec<String> = (0..columns.len()).map(|i| format!("words {i}")).collect();
    let mut s = Session::new(Document::from_text(&lines.join("\n")));
    let base = SectionProps { page_w: 500.0, page_h: 700.0, margin_left: 50.0, margin_right: 50.0, gutter: 0.0, ..s.doc.last_section.clone() };
    for (i, c) in columns.iter().enumerate() {
        let margin_right = if i == 0 { 50.0 } else { 150.0 };
        let x = SectionProps { columns: c.clone(), margin_right, ..base.clone() };
        if i + 1 < columns.len() {
            s.doc.para_mut(StoryRef::Body, &Path::top(i)).unwrap().section = Some(Box::new(x));
        } else {
            s.doc.last_section = x;
        }
    }
    s
}

fn cols(count: u32, space: f32, separator: bool) -> Columns {
    Columns { count, space, separator, widths: Vec::new() }
}

fn own(widths: &[(f32, f32)]) -> Columns {
    Columns { count: widths.len() as u32, space: widths[0].1, separator: true, widths: widths.to_vec() }
}

fn now(s: &Session) -> Vec<Columns> {
    s.doc.sections().iter().map(|(_, x)| x.columns.clone()).collect()
}

fn patch(s: &mut Session, apply: &str, patch: Value) -> Result<Value, String> {
    s.run("layout.columns", &json!({"apply": apply, "patch": patch})).map_err(|e| e.to_string())
}

fn at(block: usize, off: usize) -> Pos {
    Pos { story: StoryRef::Body, path: Path::top(block), off }
}

fn select(s: &mut Session, a: Pos, b: Pos) {
    s.sel = Selection { anchor: a, focus: b };
}

#[test]
fn columns_patch_writes_only_what_is_given() {
    let mut s = sections(&[cols(2, 20.0, true), cols(3, 30.0, false)]);
    patch(&mut s, "document", json!({"count": 4})).unwrap();
    assert_eq!(now(&s), [cols(4, 20.0, true), cols(4, 30.0, false)]);
    patch(&mut s, "document", json!({"space": 10.0})).unwrap();
    assert_eq!(now(&s), [cols(4, 10.0, true), cols(4, 10.0, false)]);
    patch(&mut s, "document", json!({"separator": true})).unwrap();
    assert_eq!(now(&s), [cols(4, 10.0, true), cols(4, 10.0, true)]);
}

#[test]
fn columns_patch_leaves_a_files_own_numbers() {
    // More columns than the command makes, and widths that don't fit the text.
    let wide = own(&[(300.0, 20.0), (200.0, 0.0)]);
    let mut s = sections(&[cols(20, 5.0, false), wide.clone()]);
    patch(&mut s, "document", json!({"separator": true})).unwrap();
    assert_eq!(now(&s), [cols(20, 5.0, true), wide.clone()]);
    // A gap between equal columns is none of theirs that have their own.
    patch(&mut s, "document", json!({"space": 2.0})).unwrap();
    assert_eq!(now(&s), [cols(20, 2.0, true), wide]);
}

#[test]
fn columns_patch_makes_own_widths_equal_again() {
    let mut s = sections(&[own(&[(100.0, 24.0), (276.0, 0.0)])]);
    patch(&mut s, "document", json!({"count": 2})).unwrap();
    assert_eq!(now(&s), [cols(2, 24.0, true)]);
    // Widths that are all the same are equal columns: the number says nothing new, a gap does.
    let even = own(&[(190.0, 20.0), (190.0, 0.0)]);
    let mut s = sections(&[even.clone()]);
    patch(&mut s, "document", json!({"count": 2})).unwrap();
    assert_eq!(now(&s), [even]);
    patch(&mut s, "document", json!({"space": 40.0})).unwrap();
    assert_eq!(now(&s), [cols(2, 40.0, true)]);
}

#[test]
fn columns_patch_must_fit_every_section() {
    let before = [cols(2, 20.0, true), cols(1, 36.0, false)];
    let mut s = sections(&before);
    // 400 pt fit the first section, not the second.
    for p in [json!({"widths": [[180.0, 20.0], [200.0, 0.0]]}), json!({"count": 12, "space": 12.0})] {
        let e = patch(&mut s, "document", p.clone()).unwrap_err();
        assert!(e.contains("don't fit"), "{p}: {e}");
        assert_eq!(now(&s), before, "{p}");
        assert!(s.undo_depth() == 0, "{p}");
    }
    patch(&mut s, "document", json!({"widths": [[80.0, 20.0], [200.0, 0.0]]})).unwrap();
    let c = own(&[(80.0, 20.0), (200.0, 0.0)]);
    assert_eq!(now(&s), [c.clone(), Columns { separator: false, ..c }]);
    // Refused before the selected text gets breaks.
    let mut s = sections(&before);
    select(&mut s, at(1, 1), at(1, 4));
    assert!(patch(&mut s, "selection", json!({"count": 12, "space": 30.0})).is_err());
    assert_eq!(now(&s), before);
}

#[test]
fn columns_patch_refuses_impossible_numbers() {
    let mut s = sections(&[cols(2, 20.0, true)]);
    for p in [
        json!({"count": 0}),
        json!({"count": 13}),
        json!({"space": -1.0}),
        json!({"space": 301.0}),
        json!({"widths": []}),
        json!({"widths": [[17.0, 0.0], [100.0, 0.0]]}),
        json!({"widths": [[50.0, -5.0], [100.0, 0.0]]}),
        json!({"width": 3}),
    ] {
        assert!(patch(&mut s, "document", p.clone()).is_err(), "{p}");
    }
    assert!(patch(&mut s, "forward", json!({"count": 2})).is_err());
    assert_eq!(now(&s), [cols(2, 20.0, true)]);
}

#[test]
fn columns_patch_refuses_an_old_revision() {
    let mut s = sections(&[cols(1, 36.0, false)]);
    let (document, revision) = (s.document_id(), s.rev());
    s.run("text.insert", &json!({"text": "x"})).unwrap();
    for (d, r) in [(document, revision), (document + 1, s.rev())] {
        let e = s.run("layout.columns", &json!({"apply": "document", "patch": {"count": 2}, "document": d, "revision": r})).unwrap_err();
        assert!(e.to_string().contains("has changed"), "{e}");
        assert_eq!(now(&s), [cols(1, 36.0, false)]);
    }
    let r = s.rev();
    s.run("layout.columns", &json!({"apply": "document", "patch": {"count": 2}, "document": document, "revision": r})).unwrap();
    assert_eq!(now(&s)[0].count, 2);
}

#[test]
fn columns_patch_for_selected_text_is_one_undo() {
    let mut s = sections(&[cols(1, 36.0, true)]);
    select(&mut s, at(0, 2), at(0, 4));
    patch(&mut s, "selection", json!({"count": 1})).unwrap();
    assert_eq!((now(&s).len(), s.undo_depth()), (1, 0), "it stands so: no breaks and nothing to undo");
    patch(&mut s, "selection", json!({"count": 2})).unwrap();
    assert_eq!(now(&s), [cols(1, 36.0, true), cols(2, 36.0, true), cols(1, 36.0, true)]);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!((now(&s), s.undo_depth()), (vec![cols(1, 36.0, true)], 0));
}

/// A selection up to the very start of a section has nothing of it.
#[test]
fn columns_patch_leaves_the_section_after_the_selection() {
    let mut s = sections(&[cols(1, 36.0, false), cols(1, 36.0, false)]);
    select(&mut s, at(1, 0), at(0, 0));
    patch(&mut s, "section", json!({"count": 2})).unwrap();
    assert_eq!(now(&s).iter().map(|c| c.count).collect::<Vec<_>>(), [2, 1]);
    select(&mut s, at(0, 0), at(1, 1));
    patch(&mut s, "section", json!({"count": 3})).unwrap();
    assert_eq!(now(&s).iter().map(|c| c.count).collect::<Vec<_>>(), [3, 3]);
}

#[test]
fn columns_are_never_a_suggestion() {
    for whole in [json!({"apply": "document", "patch": {"count": 2}}), json!({"apply": "document", "count": 2})] {
        let mut s = sections(&[cols(1, 36.0, false), cols(1, 36.0, false)]);
        s.run("review.trackChanges", &json!({"value": true})).unwrap();
        s.run("layout.columns", &whole).unwrap();
        s.run("review.rejectAll", &json!({})).unwrap();
        assert_eq!(now(&s).iter().map(|c| c.count).collect::<Vec<_>>(), [2, 2], "{whole}");
    }
}

/// Rejecting an older change of the page gives back what that one changed, and not our columns.
#[test]
fn columns_stay_when_an_older_page_change_is_rejected() {
    let mut s = sections(&[cols(1, 36.0, false), cols(1, 36.0, false)]);
    let old = SectionProps { margin_left: 90.0, ..s.doc.sections()[0].1.clone() };
    s.doc.revisions.push(wordcraft_doc::Revision::new(wordcraft_doc::RevisionKind::Format, "Ann", "2026-01-01T00:00:00Z"));
    s.doc.section_mut(0).fmt_change = wordcraft_doc::props::PropChange::boxed(0, old);
    patch(&mut s, "document", json!({"count": 2})).unwrap();
    s.run("review.rejectAll", &json!({})).unwrap();
    let x = s.doc.sections()[0].1.clone();
    assert_eq!((x.margin_left, x.columns.count), (90.0, 2));
}

#[test]
fn viewers_and_commenters_change_no_columns() {
    for mode in ["view.viewing", "view.commenting"] {
        let mut s = sections(&[cols(1, 36.0, false)]);
        s.run(mode, &json!({"value": true})).unwrap();
        assert!(patch(&mut s, "document", json!({"count": 2})).is_err(), "{mode}");
        assert_eq!(now(&s)[0].count, 1);
    }
}
