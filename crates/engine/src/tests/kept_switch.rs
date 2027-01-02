//! StarDocs card 497: in Docs, recording changes is the person's own choice. Once the host says so
//! (`Settings::keep_file_tracking`), a saved file says what it said when it was opened.

use serde_json::{Value, json};
use wordcraft_doc::Document;

use crate::Session;
use crate::io::{open_bytes, save_bytes};

const KINDS: [&str; 4] = ["a.docx", "a.odt", "a.xml", "a.fodt"];

fn run(s: &mut Session, id: &str, v: Value) {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"));
}

/// A file of this kind whose own switch is `on`, opened by a host that keeps the switch apart.
fn opened(name: &str, on: bool) -> Session {
    let mut doc = Document::from_text("One two");
    doc.settings.track_changes = on;
    let mut doc = open_bytes(name, &save_bytes(name, &doc).unwrap()).unwrap();
    assert_eq!(doc.settings.track_changes, on, "{name}: read back");
    doc.settings.keep_file_tracking();
    let mut s = Session::new(doc);
    s.dirty = false;
    s
}

/// What the saved file says.
fn saved(s: &Session, name: &str) -> bool {
    open_bytes(name, &save_bytes(name, &s.doc).unwrap()).unwrap().settings.track_changes
}

#[test]
fn a_saved_file_says_what_it_said_before() {
    for name in KINDS {
        for on in [false, true] {
            let mut s = opened(name, on);
            run(&mut s, "review.trackChanges", json!({"value": !on}));
            run(&mut s, "text.insert", json!({"text": "x"}));
            assert_eq!(s.doc.settings.track_changes, !on, "the person's choice holds");
            assert_eq!(saved(&s, name), on, "{name}, {on}");
            while s.can_undo() {
                run(&mut s, "edit.undo", json!({}));
            }
            assert_eq!(saved(&s, name), on, "{name}, {on}: after undo");
        }
    }
}

/// Choosing it changes nothing that is saved, so there is nothing to save.
#[test]
fn choosing_it_is_no_unsaved_change() {
    let mut s = opened("a.docx", false);
    run(&mut s, "review.trackChanges", json!({"value": true}));
    assert!(!s.dirty && s.doc.settings.track_changes);
    run(&mut s, "text.insert", json!({"text": "x"}));
    run(&mut s, "review.trackChanges", json!({"value": false}));
    assert!(s.dirty, "the typing still waits to be saved");
}

/// A program that doesn't keep the two apart saves the switch, as Word does.
#[test]
fn without_that_the_switch_is_saved() {
    let mut s = Session::new(Document::from_text("One two"));
    s.dirty = false;
    run(&mut s, "review.trackChanges", json!({"value": true}));
    assert!(s.dirty && saved(&s, "a.docx"));
}

/// Allowing only suggestions turns the switch on for everybody: that is a change to the document.
#[test]
fn a_document_made_to_allow_only_suggestions_is_saved_so() {
    let mut s = opened("a.docx", false);
    run(&mut s, "review.restrict", json!({"mode": "trackedChanges"}));
    assert!(s.dirty && saved(&s, "a.docx"));
    run(&mut s, "review.restrict", json!({"mode": "none"}));
    assert!(!saved(&s, "a.docx"), "and no longer once it is lifted");
}

/// A document that allowed only suggestions without having the switch on is left like that.
#[test]
fn a_restricted_file_without_the_switch_stays_so() {
    let mut doc = Document::from_text("One two");
    doc.settings.protection = Some("trackedChanges".into());
    doc.settings.keep_file_tracking();
    let mut s = Session::new(doc);
    run(&mut s, "text.insert", json!({"text": "x"}));
    assert!(s.doc.settings.track_changes, "typed as a suggestion");
    assert!(!saved(&s, "a.docx"));
}
