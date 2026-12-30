//! `para.set`, what the Paragraph window saves, and what that window shows.

use serde_json::json;
use wordcraft_doc::props::{LineSpacing, NumRef, ParaProps};
use wordcraft_doc::{Document, Path, StoryRef};
use wordcraft_layout::Placed;

use crate::Session;
use crate::cmd::para::selected_on_page;

fn with(props: ParaProps) -> Session {
    let mut doc = Document::from_text("One\nTwo");
    doc.para_mut(StoryRef::Body, &Path::top(0)).unwrap().props = props;
    Session::new(doc)
}

fn props(s: &Session) -> ParaProps {
    s.doc.para(StoryRef::Body, &Path::top(0)).unwrap().props.clone()
}

fn chars() -> ParaProps {
    ParaProps { indent_left_chars: Some(2.0), indent_right_chars: Some(1.0), indent_first_chars: Some(3.0), ..Default::default() }
}

#[test]
fn an_indent_that_is_set_wins_over_one_in_characters() {
    let mut s = with(chars());
    s.run("para.set", &json!({"props": {"spaceBefore": 6}})).unwrap();
    assert_eq!(props(&s), ParaProps { space_before: Some(6.0), ..chars() }, "another field leaves them");
    s.run("para.set", &json!({"props": {"indentFirst": 20}, "onPage": {"left": 30}})).unwrap();
    let rp = &selected_on_page(&s)[0];
    assert_eq!((rp.indent_left, rp.indent_first), (30.0, 20.0));
    assert_eq!(props(&s).indent_right_chars, Some(1.0), "the one that was not set stays");
    // On a paragraph from right to left the left edge is its end.
    let mut s = with(ParaProps { bidi: Some(true), ..chars() });
    s.run("para.set", &json!({"props": {}, "onPage": {"left": 30}})).unwrap();
    assert_eq!((props(&s).indent_right, props(&s).indent_right_chars, props(&s).indent_left_chars), (Some(30.0), Some(0.0), Some(2.0)));
    // Who gives both means both.
    s.run("para.set", &json!({"props": {"indentLeft": 10, "indentLeftChars": 4}})).unwrap();
    assert_eq!(props(&s).indent_left_chars, Some(4.0));
}

/// Room for a hanging first line: a paragraph that starts further in stays there.
#[test]
fn start_at_least_moves_only_what_starts_before_it() {
    let bidi = Some(true);
    for (old, start) in [
        (ParaProps::default(), Some(36.0)),
        (ParaProps { indent_left: Some(20.0), ..Default::default() }, Some(36.0)),
        (ParaProps { indent_left: Some(72.0), ..Default::default() }, Some(72.0)),
        (ParaProps { indent_left: Some(20.0), bidi, ..Default::default() }, Some(36.0)),
        (ParaProps { indent_right: Some(72.0), bidi, ..Default::default() }, Some(36.0)),
    ] {
        let mut s = with(old.clone());
        s.run("para.set", &json!({"props": {"indentFirst": -36}, "onPage": {"startAtLeast": 36}})).unwrap();
        let now = props(&s);
        assert_eq!((now.indent_left, now.indent_right, now.indent_first), (start, old.indent_right, Some(-36.0)));
    }
    // A first line that hangs as far already, or further, needs no more room than it had.
    for first in [-36.0, -50.0] {
        let mut s = with(ParaProps { indent_first: Some(first), ..Default::default() });
        s.run("para.set", &json!({"props": {"indentFirst": -36}, "onPage": {"startAtLeast": 36}})).unwrap();
        assert_eq!((props(&s).indent_left, props(&s).indent_first), (None, Some(-36.0)));
    }
    // An indent in characters gives way too.
    let mut s = with(chars());
    s.run("para.set", &json!({"props": {}, "onPage": {"startAtLeast": 200}})).unwrap();
    assert_eq!(selected_on_page(&s)[0].indent_left, 200.0);
}

#[test]
fn a_space_that_is_set_ends_automatic_spacing() {
    let auto = ParaProps { space_before_auto: Some(true), space_after_auto: Some(true), ..Default::default() };
    let mut s = with(auto);
    s.run("para.set", &json!({"props": {"spaceBefore": 3}})).unwrap();
    let rp = &selected_on_page(&s)[0];
    assert_eq!((rp.space_before, rp.before_auto, rp.after_auto), (3.0, false, true));
}

#[test]
fn para_set_refuses_an_old_revision_and_another_document() {
    let mut s = with(ParaProps::default());
    let (doc, rev) = (s.document_id(), s.rev());
    s.run("para.set", &json!({"props": {"keepNext": true}, "document": doc, "revision": rev})).unwrap();
    for old in [json!({"revision": rev}), json!({"document": doc + 1})] {
        let mut v = old;
        v["props"] = json!({"keepNext": false});
        assert!(s.run("para.set", &v).is_err(), "{v}");
    }
    assert_eq!(props(&s).keep_next, Some(true));
}

/// What is shown is what the page has: compared with the layout itself.
#[test]
fn the_formatting_shown_is_that_of_the_page() {
    let mut s = with(chars());
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("para.bullets", &json!({})).unwrap();
    s.run("insert.table", &json!({"rows": 2, "cols": 2})).unwrap();
    let mut doc = s.doc.clone();
    let base = &mut std::sync::Arc::make_mut(&mut doc.styles).default_para;
    base.space_after = Some(8.0);
    base.line_spacing = Some(LineSpacing::Multiple(1.5));
    let mut s = Session::new(doc);
    let paths = s.doc.para_paths(StoryRef::Body);
    assert!(paths.iter().any(|p| p.0.len() == 4) && paths.len() > 5, "{paths:?}");
    let layout = s.layout();
    let laid = |at: &Path| {
        layout.pages.iter().flat_map(|p| &p.items).find_map(|i| match i {
            Placed::Lines { path, para, .. } if path == at => Some(para.rp.clone()),
            _ => None,
        })
    };
    for path in &paths {
        assert_eq!(wordcraft_layout::para_on_page(&s.doc, StoryRef::Body, path), Some(laid(path).unwrap()), "{path:?}");
    }
    let list = s.doc.para(StoryRef::Body, &Path::top(1)).unwrap().props.numbering;
    assert!(matches!(list, Some(NumRef { num, .. }) if num != 0));
}
