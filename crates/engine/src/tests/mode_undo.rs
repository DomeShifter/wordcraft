//! StarDocs card 497: Editing or Suggesting is not an edit. Turning it on or off is no Undo step,
//! and Undo and Redo leave it as it is, so words typed after them are what the person expects.

use serde_json::{Value, json};
use wordcraft_doc::{Document, Path, StoryRef};

use crate::Session;

fn run(s: &mut Session, id: &str, v: Value) {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"));
}

/// Types `text` as a step of its own.
fn typed(s: &mut Session, text: &str) {
    s.close_typing();
    run(s, "text.insert", json!({"text": text}));
}

fn suggesting(s: &mut Session, on: bool) {
    run(s, "review.trackChanges", json!({"value": on}));
    assert_eq!(s.doc.settings.track_changes, on);
}

fn text(s: &Session) -> String {
    s.doc.para(StoryRef::Body, &Path::top(0)).unwrap().text.clone()
}

/// Of the first paragraph: the words that are suggested insertions.
fn suggested(s: &Session) -> String {
    let p = s.doc.para(StoryRef::Body, &Path::top(0)).unwrap();
    let mut at = 0;
    let mut out = String::new();
    for r in &p.runs {
        if r.props.ins.is_some() {
            out.push_str(&p.text[at..at + r.len]);
        }
        at += r.len;
    }
    out
}

fn blank() -> Session {
    Session::new(Document::from_text(""))
}

#[test]
fn undoing_more_than_there_is_never_turns_suggesting_off() {
    for undo in [("edit.undo", json!({})), ("edit.undoTo", json!({"count": 1}))] {
        let mut s = blank();
        typed(&mut s, "a");
        suggesting(&mut s, true);
        typed(&mut s, "b");
        for _ in 0..6 {
            // `edit.undoTo` refuses when there is nothing left; Undo does nothing.
            let _ = s.run(undo.0, &undo.1);
            assert!(s.doc.settings.track_changes, "{}", undo.0);
        }
        assert_eq!(text(&s), "", "{}: both words are gone", undo.0);
        typed(&mut s, "c");
        assert_eq!((text(&s).as_str(), suggested(&s).as_str()), ("c", "c"), "{}", undo.0);
    }
}

#[test]
fn undo_and_redo_never_turn_suggesting_on_either() {
    let mut s = blank();
    suggesting(&mut s, true);
    typed(&mut s, "a");
    suggesting(&mut s, false);
    typed(&mut s, "b");
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert!(!s.doc.settings.track_changes);
    run(&mut s, "edit.redo", json!({}));
    run(&mut s, "edit.redo", json!({}));
    assert!(!s.doc.settings.track_changes);
    assert_eq!((text(&s).as_str(), suggested(&s).as_str()), ("ab", "a"), "the words come back as they were");
    typed(&mut s, "c");
    assert_eq!(suggested(&s), "a");
}

#[test]
fn the_switch_is_no_step_and_keeps_redo() {
    let mut s = blank();
    typed(&mut s, "a");
    typed(&mut s, "b");
    run(&mut s, "edit.undo", json!({}));
    let depth = s.undo_depth();
    s.dirty = false;
    suggesting(&mut s, true);
    assert_eq!(s.undo_depth(), depth);
    assert!(s.dirty, "the file holds the switch, so it is saved");
    assert!(s.can_redo(), "what was undone can still come back");
    run(&mut s, "edit.redo", json!({}));
    assert_eq!((text(&s).as_str(), suggested(&s).as_str()), ("ab", ""));
    assert!(s.doc.settings.track_changes);
}

/// Words typed just before and just after the switch are two steps, though nothing stands between them.
#[test]
fn typing_before_and_after_the_switch_are_two_steps() {
    let mut s = blank();
    run(&mut s, "text.insert", json!({"text": "a"}));
    suggesting(&mut s, true);
    run(&mut s, "text.insert", json!({"text": "b"}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s), "a");
}

/// Many switches push no older step out of the list.
#[test]
fn switching_often_loses_no_step() {
    let mut s = blank();
    typed(&mut s, "a");
    for i in 0..600 {
        suggesting(&mut s, i % 2 == 0);
    }
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s), "");
}

/// A document that only allows suggestions: Redo of the protection brings its Suggesting along.
#[test]
fn redo_of_a_protection_that_only_allows_suggestions_is_suggesting() {
    let mut s = blank();
    typed(&mut s, "a");
    s.doc.settings.protection = Some("trackedChanges".into());
    s.doc.settings.track_changes = true;
    typed(&mut s, "b");
    run(&mut s, "edit.undo", json!({}));
    s.doc.settings.track_changes = false;
    run(&mut s, "edit.redo", json!({}));
    assert!(s.doc.settings.track_changes);
    assert_eq!(suggested(&s), "b");
}

/// Accept All and Stop Tracking is one step with the switch in it: Undo and Redo take both along,
/// and the steps around it leave the switch alone.
#[test]
fn a_step_that_stops_tracking_takes_the_switch_along() {
    let mut s = blank();
    suggesting(&mut s, true);
    typed(&mut s, "a");
    run(&mut s, "review.acceptAll", json!({"stopTracking": true}));
    typed(&mut s, "b");
    let mut seen = vec![s.doc.settings.track_changes];
    for id in ["edit.undo", "edit.undo", "edit.redo", "edit.redo"] {
        run(&mut s, id, json!({}));
        seen.push(s.doc.settings.track_changes);
    }
    assert_eq!(seen, [false, false, true, false, false]);
    assert_eq!((text(&s).as_str(), suggested(&s).as_str()), ("ab", ""));
}
