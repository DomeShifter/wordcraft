//! StarDocs card 495: one change to the document and to every undo and redo step.
use serde_json::json;
use wordcraft_doc::{Document, Pos, StoryRef};

use crate::{Selection, Session};

/// "one", then steps "one two", "one two three", "one two three four"; the last two undone.
fn session() -> Session {
    let mut s = Session::new(Document::from_text("one"));
    for word in [" two", " three", " four"] {
        s.sel = Selection::caret(s.doc.end_of(StoryRef::Body));
        s.close_typing();
        s.run("text.insert", &json!({"text": word})).unwrap();
    }
    assert!(s.undo() && s.undo());
    s
}

/// The texts from the oldest undo step to the last redo step, found by undoing and redoing.
fn texts(s: &mut Session) -> Vec<String> {
    let depth = s.undo_depth();
    while s.undo() {}
    let mut out = vec![s.doc.plain_text(StoryRef::Body)];
    while s.redo() {
        out.push(s.doc.plain_text(StoryRef::Body));
    }
    while s.undo_depth() > depth {
        assert!(s.undo());
    }
    out
}

/// "x" before the text of each, and each place one further.
fn marked(docs: &[&Document]) -> Vec<Document> {
    docs.iter()
        .map(|d| {
            let mut d = (*d).clone();
            d.insert_text(&Pos::body(0, 0), "x", &Default::default()).unwrap();
            d
        })
        .collect()
}

fn one_on(_: &Document, _: &Document, p: &Pos) -> Pos {
    Pos { off: p.off + 1, ..p.clone() }
}

#[test]
fn every_undo_and_redo_step_gets_the_change_and_none_is_added() {
    let mut s = session();
    let sel = s.sel.clone();
    let seen = std::cell::RefCell::new((Vec::new(), 0));
    let ok = s.rewrite_states(
        |docs, at| {
            *seen.borrow_mut() = (docs.iter().map(|d| d.plain_text(StoryRef::Body)).collect(), at);
            Ok::<_, ()>(marked(docs))
        },
        one_on,
    );
    assert_eq!(ok, Ok(true));
    let words = ["one", "one two", "one two three", "one two three four"].map(String::from);
    assert_eq!(seen.into_inner(), (words.to_vec(), 1), "in the order they were made, and which is shown");
    assert_eq!((s.sel.focus.off, s.undo_depth(), s.can_redo()), (sel.focus.off + 1, 1, true));
    assert_eq!(texts(&mut s), words.map(|t| format!("x{t}")));
    // The caret of a step moved with its text.
    assert!(s.undo());
    let end = s.doc.end_of(StoryRef::Body);
    assert_eq!(s.sel.focus, end);
}

#[test]
fn a_refused_change_or_a_document_too_few_changes_nothing() {
    let mut s = session();
    let (doc, sel, rev, dirty) = (s.doc.clone(), s.sel.clone(), s.rev(), s.dirty);
    let before = texts(&mut session());
    assert_eq!(s.rewrite_states(|_, _| Err("no"), one_on), Err("no"));
    for n in 0..4 {
        assert_eq!(s.rewrite_states(|docs, _| Ok::<_, ()>(marked(&docs[..n])), one_on), Ok(false), "{n} of 4");
    }
    assert_eq!((&s.doc, &s.sel, s.rev(), s.dirty), (&doc, &sel, rev, dirty));
    assert_eq!(texts(&mut s), before);
}

#[test]
fn typing_goes_on_in_the_same_undo_step() {
    let mut s = Session::new(Document::new());
    s.run("text.insert", &json!({"text": "ab"})).unwrap();
    let depth = s.undo_depth();
    assert!(s.typing_open());
    assert_eq!(s.rewrite_states(|d, _| Ok::<_, ()>(marked(d)), one_on), Ok(true));
    s.run("text.insert", &json!({"text": "cd"})).unwrap();
    assert_eq!((s.undo_depth(), s.doc.plain_text(StoryRef::Body).as_str()), (depth, "xabcd"));
}

#[test]
fn random_comment_numbers_are_small_enough_and_new() {
    let mut s = Session::new(Document::from_text("words"));
    s.random_comment_ids = true;
    let mut seen = std::collections::BTreeSet::new();
    for i in 0..1000 {
        let id = if i % 2 == 0 {
            s.run("review.newComment", &json!({"text": "a"})).unwrap()["id"].as_u64().unwrap()
        } else {
            let to = seen.last().copied().unwrap();
            s.run("review.reply", &json!({"id": to, "text": "b"})).unwrap()["id"].as_u64().unwrap()
        };
        assert!((1..=1_000_000_000).contains(&id), "{id}");
        assert!(seen.insert(id), "{id} twice");
    }
    // Spread over all of it, not counted on from somewhere.
    assert!(seen.iter().any(|id| *id < 300_000_000) && seen.iter().any(|id| *id > 700_000_000));
}

#[test]
fn a_number_undo_can_bring_back_counts_as_used() {
    let mut s = Session::new(Document::from_text("words here"));
    let id = s.run("review.newComment", &json!({"text": "a"})).unwrap()["id"].as_u64().unwrap() as u32;
    assert!(s.undo());
    assert!(s.doc.comments.is_empty() && s.comment_ids_in_use().contains(&id), "in a redo step");
    assert!(s.redo());
    s.run("review.deleteComment", &json!({"id": id})).unwrap();
    assert!(s.doc.comments.is_empty() && s.comment_ids_in_use().contains(&id), "in an undo step");
    let mut s = Session::new(Document::from_text("words here"));
    let id = s.run("review.newComment", &json!({"text": "a"})).unwrap()["id"].as_u64().unwrap() as u32;
    s.run("select.all", &json!({})).unwrap();
    s.run("edit.cut", &json!({})).unwrap();
    s.reset_history();
    assert_eq!(s.cut_comments(), [id]);
    assert!(s.comment_ids_in_use().contains(&id), "in the last cut");
}
