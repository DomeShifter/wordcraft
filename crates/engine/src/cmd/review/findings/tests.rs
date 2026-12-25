use std::sync::MutexGuard;

use serde_json::{Value, json};
use wordcraft_doc::{Document, Pos, StoryRef};
use wordcraft_layout::para;

use super::{Findings, Step, finding_at, sentence};
use crate::cmd::review::ignored_count;
use crate::{Selection, Session};

/// The checkers and what they ignore are the whole process's: these tests take turns, also with the
/// language packs' tests, which look at when a document is laid out again.
fn turn() -> MutexGuard<'static, ()> {
    crate::cmd::packs::test_lock()
}

fn session(text: &str) -> Session {
    Session::new(Document::from_text(text))
}

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn all(f: &mut Findings, s: &Session) -> usize {
    assert!(f.check(s, &mut || true));
    f.count().expect("everything was looked at")
}

/// Goes to the next (previous) mistake and gives its words.
fn go(f: &mut Findings, s: &mut Session, forward: bool) -> Option<String> {
    match f.step(s, forward, &mut || true) {
        Step::Found(a, b) => {
            s.sel = Selection { anchor: a, focus: b };
            Some(s.selected_text())
        }
        Step::Nothing => None,
        Step::NotYet => panic!("nothing was left to check"),
    }
}

/// Selects the `n`th (from 0) `word` of the body.
fn select(s: &mut Session, word: &str, n: usize) {
    let mut k = 0;
    for path in s.doc.para_paths(StoryRef::Body) {
        let hits: Vec<usize> = s.doc.para(StoryRef::Body, &path).unwrap().text.match_indices(word).map(|(i, _)| i).collect();
        for off in hits {
            if k == n {
                let at = |off| Pos { story: StoryRef::Body, path: path.clone(), off };
                s.sel = Selection { anchor: at(off), focus: at(off + word.len()) };
                return;
            }
            k += 1;
        }
    }
    panic!("{word} is not there {n} times");
}

fn text(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}

#[test]
fn proofing_list_from_the_middle_finds_the_mistake_above() {
    let _t = turn();
    let mut s = session("The brwn fox.\nAll is well.\nThe lazzy dog.\nAll is well here.");
    let mut f = Findings::default();
    assert_eq!(f.count(), None, "nothing was looked at");
    assert_eq!(all(&mut f, &s), 2);
    s.sel = Selection::caret(Pos::body(3, 4));
    assert_eq!(go(&mut f, &mut s, true).as_deref(), Some("brwn"), "past the end it goes on from the start");
    assert_eq!(f.place(&s), Some(1));
    assert_eq!(go(&mut f, &mut s, true).as_deref(), Some("lazzy"));
    assert_eq!(f.place(&s), Some(2));
    assert_eq!(go(&mut f, &mut s, true).as_deref(), Some("brwn"));
    assert_eq!(go(&mut f, &mut s, false).as_deref(), Some("lazzy"), "and back past the start");
    assert_eq!(go(&mut f, &mut s, false).as_deref(), Some("brwn"));
}

#[test]
fn proofing_list_steps_through_one_paragraph_and_stays_on_the_only_one() {
    let _t = turn();
    let mut s = session("The brwn fox and lazzy dog and brwn cat.");
    let mut f = Findings::default();
    let words: Vec<_> = (0..4).map(|_| go(&mut f, &mut s, true).unwrap()).collect();
    assert_eq!(words, ["brwn", "lazzy", "brwn", "brwn"]);
    assert_eq!((s.sel.ordered().0.off, f.place(&s)), (4, Some(1)), "round to the first");
    let words: Vec<_> = (0..3).map(|_| go(&mut f, &mut s, false).unwrap()).collect();
    assert_eq!(words, ["brwn", "lazzy", "brwn"]);
    // The cursor inside a marked word: that word first.
    s.sel = Selection::caret(Pos::body(0, 19));
    assert_eq!(go(&mut f, &mut s, true).as_deref(), Some("lazzy"));
    // After a word (where closing the panel leaves the cursor): the one after it.
    s.sel = Selection::caret(Pos::body(0, 22));
    assert_eq!(go(&mut f, &mut s, true).as_deref(), Some("brwn"));

    let mut s = session("The brwn fox.");
    let mut f = Findings::default();
    assert_eq!(go(&mut f, &mut s, true).as_deref(), Some("brwn"));
    assert_eq!(go(&mut f, &mut s, true).as_deref(), Some("brwn"));
    assert_eq!(go(&mut f, &mut s, false).as_deref(), Some("brwn"));
    let mut s = session("The brown fox.");
    assert_eq!(go(&mut Findings::default(), &mut s, true), None);
}

/// Two rules on overlapping words: both are reached and none is a trap.
#[test]
fn proofing_list_reaches_overlapping_mistakes_and_moves_on() {
    let _t = turn();
    let mut s = session("A sentense sentense. The brwn fox.");
    let mut f = Findings::default();
    let n = all(&mut f, &s);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..n {
        go(&mut f, &mut s, true).unwrap();
        assert!(f.place(&s).is_some());
        seen.insert((s.sel.ordered().0.off, s.sel.ordered().1.off));
    }
    assert_eq!(seen.len(), n, "{seen:?}");
    assert!(n >= 4, "the two words, their doubling and brwn: {n}");
}

#[test]
fn proofing_list_is_worked_out_in_slices_and_only_again_where_something_changed() {
    let _t = turn();
    let mut s = session("The brwn fox.\nWell.\nThe lazzy dog.\nWell.");
    let mut f = Findings::default();
    let mut left = 2;
    let two = &mut || {
        left -= 1;
        left >= 0
    };
    assert!(!f.check(&s, two));
    assert_eq!(f.count(), None, "no number while some are not looked at");
    assert!(!f.checked().complete);
    // Looking for the next one stops when its time is up, and says so.
    s.sel = Selection::caret(Pos::body(1, 0));
    assert_eq!(f.step(&s, true, &mut || false), Step::NotYet);
    assert_eq!(all(&mut f, &s), 2);
    assert!(f.checked().complete && f.checked().has_text);
    // One paragraph typed in: only that one is looked at again, and the number stands meanwhile.
    run(&mut s, "text.insert", json!({"text": "brwn "}));
    assert!(!f.check(&s, &mut || false));
    assert_eq!(f.count(), Some(2));
    assert_eq!(f.place(&s), None, "a place is given with a number that is up to date");
    let mut looked = 0;
    assert!(f.check(&s, &mut || {
        looked += 1;
        true
    }));
    assert_eq!((looked, f.count()), (1, Some(3)));
    // A new paragraph before them moves the others without looking at them.
    s.sel = Selection::caret(Pos::body(0, 0));
    run(&mut s, "text.newParagraph", json!({}));
    let mut looked = 0;
    f.check(&s, &mut || {
        looked += 1;
        true
    });
    assert!(looked <= 2, "{looked}");
    assert_eq!(f.count(), Some(3));
}

#[test]
fn proofing_list_follows_the_grammar_switch_and_not_the_marks_switch() {
    let _t = turn();
    let mut s = session("The the fox is brwn.");
    let mut f = Findings::default();
    assert_eq!(all(&mut f, &s), 2);
    s.view.proofing = false;
    assert_eq!(all(&mut f, &s), 2, "also with the marks on the page off");
    s.prefs.mark_grammar = false;
    assert_eq!(all(&mut f, &s), 1);
    select(&mut s, "The the", 0);
    assert!(finding_at(&s).is_none_or(|x| x.spelling), "nor is it offered");
}

#[test]
fn proofing_ignore_leaves_one_place_and_survives_a_correction_beside_it() {
    let _t = turn();
    let mut s = session("Dear Zorblatt brwn fox. A Zorblatt ran.");
    let mut f = Findings::default();
    assert_eq!(all(&mut f, &s), 3);
    select(&mut s, "Zorblatt", 0);
    assert_eq!(run(&mut s, "review.ignoreOnce", json!({})), json!({"ignored": "Zorblatt"}));
    assert_eq!((all(&mut f, &s), ignored_count(&s)), (2, 1));
    assert_eq!(finding_at(&s), None, "its mark is gone from the page too");
    assert_eq!(s.undo_labels().len(), 0, "the document did not change");
    select(&mut s, "brwn", 0);
    run(&mut s, "review.applySuggestion", json!({"text": "brown"}));
    assert_eq!(text(&s), "Dear Zorblatt brown fox. A Zorblatt ran.");
    assert_eq!(all(&mut f, &s), 1, "the ignored name stays ignored, the other one stays marked");
    assert_eq!(go(&mut f, &mut s, true).as_deref(), Some("Zorblatt"));
    assert_eq!(s.sel.ordered().0.off, 27);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(all(&mut f, &s), 2, "undone: brwn and the other name");
    run(&mut s, "review.ignoreOnce", json!({}));
}

#[test]
fn proofing_ignore_in_one_cell_leaves_the_same_word_in_another() {
    let _t = turn();
    let mut s = session("");
    run(&mut s, "insert.table", json!({"rows": 1, "cols": 2}));
    let cells = s.doc.para_paths(StoryRef::Body);
    for path in cells.iter().filter(|p| p.0.len() > 1) {
        s.sel = Selection::caret(Pos { story: StoryRef::Body, path: path.clone(), off: 0 });
        run(&mut s, "text.insert", json!({"text": "Quabbix"}));
    }
    // As copied cells are: the same revision.
    let (a, b) = (cells.iter().find(|p| p.0.len() > 1).unwrap(), cells.iter().rfind(|p| p.0.len() > 1).unwrap());
    let rev = s.doc.para(StoryRef::Body, a).unwrap().rev;
    s.doc.para_mut(StoryRef::Body, b).unwrap().rev = rev;
    s.relayout();
    let mut f = Findings::default();
    assert_eq!(all(&mut f, &s), 2);
    select(&mut s, "Quabbix", 0);
    run(&mut s, "review.ignoreOnce", json!({}));
    let mut f = Findings::default();
    assert_eq!(all(&mut f, &s), 1);
    assert_eq!(go(&mut f, &mut s, true).as_deref(), Some("Quabbix"));
    assert_eq!(s.sel.focus.path, *b);
}

/// The same with a list that is kept, as the panel keeps it: ignoring in the copy, then a change
/// elsewhere, doesn't take the mark from the cell it was copied from.
#[test]
fn proofing_ignore_in_a_copied_cell_leaves_the_first_one_counted() {
    let _t = turn();
    let mut s = session("");
    run(&mut s, "insert.table", json!({"rows": 1, "cols": 2}));
    let cells: Vec<_> = s.doc.para_paths(StoryRef::Body).into_iter().filter(|p| p.0.len() > 1).collect();
    for path in &cells {
        s.sel = Selection::caret(Pos { story: StoryRef::Body, path: path.clone(), off: 0 });
        run(&mut s, "text.insert", json!({"text": "Quobbax"}));
    }
    let rev = s.doc.para(StoryRef::Body, &cells[0]).unwrap().rev;
    s.doc.para_mut(StoryRef::Body, &cells[1]).unwrap().rev = rev;
    s.relayout();
    let mut f = Findings::default();
    assert_eq!(all(&mut f, &s), 2);
    s.sel = Selection::caret(Pos { story: StoryRef::Body, path: cells[1].clone(), off: 3 });
    run(&mut s, "review.ignoreOnce", json!({}));
    assert_eq!(all(&mut f, &s), 1);
    let last = s.doc.para_paths(StoryRef::Body).into_iter().rfind(|p| p.0.len() == 1).unwrap();
    s.sel = Selection::caret(Pos { story: StoryRef::Body, path: last, off: 0 });
    run(&mut s, "text.insert", json!({"text": "Fine."}));
    assert_eq!(all(&mut f, &s), 1, "the first cell is still marked");
}

#[test]
fn proofing_ignore_takes_grammar_with_the_same_words_and_advice() {
    let _t = turn();
    let mut s = session("Glorp the the end.");
    let mut f = Findings::default();
    let before = all(&mut f, &s);
    select(&mut s, "the the", 0);
    assert!(!finding_at(&s).unwrap().spelling);
    run(&mut s, "review.ignoreOnce", json!({}));
    assert_eq!((all(&mut f, &s), ignored_count(&s)), (before - 1, 1));
}

#[test]
fn proofing_correction_changes_only_the_marked_words_in_one_undo_step() {
    let _t = turn();
    let mut s = session("The brwn fox and the brwn dog.");
    select(&mut s, "brwn", 1);
    // Just the cursor in the word is enough, as after a click.
    s.sel = Selection::caret(Pos::body(0, s.sel.ordered().0.off + 2));
    run(&mut s, "review.applySuggestion", json!({"text": "brown"}));
    assert_eq!(text(&s), "The brwn fox and the brown dog.");
    assert_eq!(s.undo_labels().len(), 1);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s), "The brwn fox and the brwn dog.");
    // Taking a word out.
    let mut s = session("Over the the fence.");
    select(&mut s, "the the", 0);
    run(&mut s, "review.applySuggestion", json!({"text": ""}));
    assert_eq!((text(&s).as_str(), s.undo_labels().len()), ("Over  fence.", 1));
    // Viewers and commenters change nothing.
    for commenting in [false, true] {
        let mut s = session("The brwn fox.");
        (s.view.viewing, s.view.commenting) = (!commenting, commenting);
        select(&mut s, "brwn", 0);
        assert!(s.run("review.applySuggestion", &json!({"text": "brown"})).is_err());
        assert_eq!(text(&s), "The brwn fox.");
    }
}

#[test]
fn proofing_correction_while_suggesting_is_a_suggestion_and_the_sentence_leaves_out_struck_words() {
    let _t = turn();
    let mut s = session("The brwn fox saw a lazzy dog.");
    run(&mut s, "review.trackChanges", json!({"value": true}));
    select(&mut s, "brwn", 0);
    run(&mut s, "review.applySuggestion", json!({"text": "brown"}));
    assert_eq!(s.undo_labels().first().map(String::as_str), Some("Change"));
    let p = s.doc.para(StoryRef::Body, &wordcraft_doc::Path::top(0)).unwrap();
    assert!(p.text.contains("brwn") && p.text.contains("brown"), "both are there until it is accepted: {}", p.text);
    let mut f = Findings::default();
    assert_eq!(go(&mut f, &mut s, true).as_deref(), Some("lazzy"), "the struck-out word is no mistake");
    let found = finding_at(&s).unwrap();
    assert_eq!(found.sentence, "The brown fox saw a lazzy dog.");
    assert_eq!(&found.sentence[found.marked.clone()], "lazzy");
    run(&mut s, "review.rejectAll", json!({}));
    assert_eq!(text(&s), "The brwn fox saw a lazzy dog.");
}

/// Card 359 takes a comment away with the last of its text; a correction leaves text there.
#[test]
fn proofing_correction_keeps_a_comment_on_exactly_that_word() {
    let _t = turn();
    let mut s = session("The brwn fox.");
    select(&mut s, "brwn", 0);
    let id = run(&mut s, "review.newComment", json!({"text": "Really?"}))["id"].as_u64().unwrap();
    select(&mut s, "brwn", 0);
    run(&mut s, "review.applySuggestion", json!({"text": "brown"}));
    assert_eq!(text(&s), "The brown fox.");
    let list = run(&mut s, "review.comments", json!({}));
    assert_eq!(list.as_array().map(Vec::len), Some(1), "{list}");
    assert_eq!(list[0]["id"], id);
    let p = s.doc.para(StoryRef::Body, &wordcraft_doc::Path::top(0)).unwrap();
    let ends = p.object_offsets();
    assert_eq!(ends.len(), 2, "its beginning and its end");
    let inside = p.text[ends[0]..ends[1]].trim_start_matches(wordcraft_doc::para::OBJ);
    assert_eq!(inside, "brown", "it is on the new word");
    // The cursor is after the new word.
    run(&mut s, "text.insert", json!({"text": "!"}));
    assert_eq!(text(&s), "The brown! fox.");
    for _ in 0..2 {
        run(&mut s, "edit.undo", json!({}));
    }
    assert_eq!(text(&s), "The brwn fox.");
}

#[test]
fn proofing_sentence_is_whole_words_around_the_marked_ones() {
    let of = |text: &str, word: &str| {
        let a = text.find(word).unwrap();
        let (s, r) = sentence(text, &(a..a + word.len()));
        assert_eq!(&s[r], word);
        s
    };
    assert_eq!(of("One. Two \"teh.\" Three", "teh"), "Two \"teh.\"");
    assert_eq!(of("Is it? Teh end! Yes.", "Teh"), "Teh end!");
    assert_eq!(of("See 3.5 teh and e.g.this. No", "teh"), "See 3.5 teh and e.g.this.");
    assert_eq!(of("a \u{1}\u{1}\u{1} teh \u{1}\u{1}\u{1} b", "teh"), "a teh b", "one space where struck words were");
    assert_eq!(of("a teh\u{1}\u{1}\u{1} b", "teh"), "a teh b");
    assert_eq!(of("too  many", "  "), "too  many");
    let long = "word ".repeat(60);
    let s = of(&format!("{long}teh {long}"), "teh");
    assert!(s.starts_with("…word word") && s.ends_with("word word…"), "{s}");
    assert!(s.chars().count() < 200);
    // No spaces to cut at, letters of more than one byte, right to left.
    let wall = "字".repeat(200);
    assert!(of(&format!("{wall}teh{wall}"), "teh").chars().count() < 200);
    assert_eq!(of("אחת. שתיים teh שלוש. ארבע", "teh"), "שתיים teh שלוש.");
}

/// Grammar answers coming in late change the number, not the cursor, and one still missing is told.
#[test]
fn proofing_list_waits_for_grammar_and_takes_its_answers() {
    let _t = turn();
    para::set_external_grammar(true);
    let (one, two) = ("We wasse here, zogged.", "They wasse there, zogged.");
    let s = session(&format!("{one}\n{two}"));
    let mut f = Findings::default();
    let before = all(&mut f, &s);
    assert_eq!(f.checked().grammar_waiting, 2);
    para::take_external_grammar_requests(100);
    all(&mut f, &s);
    assert_eq!(f.checked().grammar_waiting, 2, "handed out is not answered");
    para::put_external_grammar(two, Vec::new());
    let mut looked = 0;
    f.check(&s, &mut || {
        looked += 1;
        true
    });
    assert_eq!((f.checked().grammar_waiting, looked), (1, 0), "nothing found: nothing to look at again");
    let sel = s.sel.clone();
    para::put_external_grammar(one, vec![para::ExternalIssue { start: 9, end: 13, message: "Hm".into(), suggestions: vec!["there".into()] }]);
    assert_eq!(all(&mut f, &s), before + 1);
    assert_eq!((f.checked().grammar_waiting, &s.sel), (0, &sel));
    para::set_external_grammar(false);
    all(&mut f, &s);
    assert_eq!(f.checked().grammar_waiting, 0, "no checker, nothing to wait for");
}

fn outside(text: &str, words: &str, message: &str) -> para::ExternalIssue {
    let start = text.find(words).expect("the words are there");
    para::ExternalIssue { start, end: start + words.len(), message: message.into(), suggestions: vec!["the".into()] }
}

/// The document `text` with the outside checker's `answer` on it, and how many mistakes it has.
/// (Ignored grammar stays ignored in the whole process: each test has words of its own.)
fn answered(text: &str, answer: Vec<para::ExternalIssue>) -> (Session, Findings, usize) {
    para::put_external_grammar(text, answer);
    let (s, mut f) = (session(text), Findings::default());
    let n = all(&mut f, &s);
    assert_eq!(f.checked().grammar_waiting, 0, "the answer is in");
    (s, f, n)
}

/// A built-in rule and the outside checker say the same words are wrong: one mistake for the
/// person, so one decision settles both.
#[test]
fn proofing_two_grammar_findings_on_the_same_words_are_one() {
    let _t = turn();
    para::set_external_grammar(true);
    let text = "Salt and and pepper here.";
    let (mut s, mut f, n) = answered(text, vec![outside(text, "and and", "Said twice (outside, one)")]);
    assert_eq!((n, go(&mut f, &mut s, true).as_deref()), (1, Some("and and")));
    assert!(!finding_at(&s).unwrap().message.contains("outside"), "the built-in one is shown");
    // A suggestion taken: neither is left on the new words.
    let mut t = session(text);
    select(&mut t, "and and", 0);
    para::put_external_grammar("Salt and pepper here.", Vec::new());
    run(&mut t, "review.applySuggestion", json!({"text": "and"}));
    let changed = all(&mut Findings::default(), &t);
    run(&mut s, "review.ignoreOnce", json!({}));
    let ignored = (all(&mut f, &s), go(&mut f, &mut s, true), ignored_count(&s));
    // The same words elsewhere, where both checkers find them again.
    let other = "Up and and down again.";
    let elsewhere = answered(other, vec![outside(other, "and and", "Said twice (outside, one)")]).2;
    para::set_external_grammar(false);
    assert_eq!(changed, 0);
    assert_eq!(ignored, (0, None, 1), "the outside one does not come up in its place");
    assert_eq!(elsewhere, 0);
}

/// The outside checker with two pieces of advice on the same words.
#[test]
fn proofing_two_outside_findings_on_the_same_words_are_one() {
    let _t = turn();
    para::set_external_grammar(true);
    let text = "We saw a blue house today.";
    let (mut s, mut f, n) = answered(text, vec![outside(text, "a blue", "Hm (two, first)"), outside(text, "a blue", "Hm (two, second)")]);
    let marks = s.execute("review.issues", json!({})).unwrap().as_array().map(Vec::len);
    select(&mut s, "a blue", 0);
    run(&mut s, "review.ignoreOnce", json!({}));
    let after = all(&mut f, &s);
    para::set_external_grammar(false);
    assert_eq!((n, marks, after), (1, Some(1), 0));
}

/// Advice on more words than the ignored ones is another mistake, and so is a misspelt word.
#[test]
fn proofing_ignore_leaves_a_finding_on_other_words_and_of_the_other_kind() {
    let _t = turn();
    para::set_external_grammar(true);
    let text = "They went to to town yesterday.";
    let (mut s, mut f, n) = answered(text, vec![outside(text, "went to to", "More words (outside)")]);
    select(&mut s, "to to", 0);
    run(&mut s, "review.ignoreOnce", json!({}));
    let more = (n, all(&mut f, &s), go(&mut f, &mut s, true));
    // Misspelt and without its capital: the spelling is offered first.
    let text = "wqzzle sat down there.";
    let (mut s, mut f, both) = answered(text, vec![outside(text, "wqzzle", "Same word (outside)")]);
    let mut left = vec![both];
    let mut kinds = Vec::new();
    for _ in 0..2 {
        select(&mut s, "wqzzle", 0);
        kinds.push(finding_at(&s).map(|f| f.spelling));
        run(&mut s, "review.ignoreOnce", json!({}));
        left.push(all(&mut f, &s));
    }
    para::set_external_grammar(false);
    assert_eq!(more, (1, 1, Some("went to to".to_string())));
    // Both on one word are one stop: ignored as a spelling, it is still there for its grammar.
    assert_eq!((left, kinds), (vec![1, 1, 0], vec![Some(true), Some(false)]));
}

/// A second language, made up (`qaa` is kept free for private use) and read from a pack: nothing
/// in the list, the sentence, Ignore or Add to Dictionary is about English.
#[test]
fn proofing_list_works_in_a_made_up_second_language() {
    let _t = turn();
    let dir = std::env::temp_dir().join(format!("wordcraft-qaa-fixture-{}", std::process::id()));
    let qaa = dir.join("qaa");
    std::fs::create_dir_all(&qaa).unwrap();
    std::fs::write(qaa.join("pack.toml"), "locale = \"qaa\"\nname = \"Qañ\"\nlicence = \"MIT\"\nclass = \"Embeddable\"\n").unwrap();
    std::fs::write(qaa.join("spelling.aff"), "SET UTF-8\nTRY ñæšю\n").unwrap();
    std::fs::write(qaa.join("spelling.dic"), "3\nñæšю\nšuñ\nюñæ\n").unwrap();
    wordcraft_proof::packs::set_packs_dir(Some(dir.clone()));
    let words = "ñæšю šuñæ юñæ šuñæ ñæšю";
    let mut s = session(words);
    s.doc.format_range(&Pos::body(0, 0), &Pos::body(0, words.len()), &|c| c.lang = Some("qaa".into())).unwrap();
    let mut f = Findings::default();
    let n = all(&mut f, &s);
    let first = go(&mut f, &mut s, true);
    let found = finding_at(&s);
    let langs = f.checked().langs;
    run(&mut s, "review.ignoreOnce", json!({}));
    let after_ignore = all(&mut f, &s);
    go(&mut f, &mut s, true);
    let added = run(&mut s, "review.addToDictionary", json!({}));
    let after_add = all(&mut f, &s);
    wordcraft_proof::remove_word("šuñæ");
    wordcraft_proof::packs::set_packs_dir(None);
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!((n, first.as_deref()), (2, Some("šuñæ")));
    let found = found.expect("the cursor is on it");
    assert_eq!((found.sentence.as_str(), found.text.as_str()), (words, "šuñæ"));
    assert_eq!(para::host_spell::language_tag(found.lang), "qaa");
    assert_eq!(langs.iter().map(|l| para::host_spell::language_tag(*l)).collect::<Vec<_>>(), ["qaa"]);
    assert_eq!((after_ignore, after_add), (1, 0));
    assert_eq!(added, json!({"added": "šuñæ", "lang": "qaa"}), "the word goes with its language");
}

/// Puts `spec` in the first paragraph of `story`: `{` and `}` begin and end a field, `<` and `>`
/// the comment `id`.
fn write(s: &mut Session, story: StoryRef, spec: &str, id: u32) {
    use wordcraft_doc::{CharProps, InlineObject, Path};
    let p = s.doc.para_mut(story, &Path::top(0)).unwrap();
    p.delete(0, p.len()).unwrap();
    for c in spec.chars() {
        let at = p.len();
        let plain = CharProps::default();
        match c {
            '{' => p.insert_object(at, InlineObject::FieldStart { instr: "REF x".into(), locked: false, dirty: false }, &plain).unwrap(),
            '}' => p.insert_object(at, InlineObject::FieldEnd, &plain).unwrap(),
            '<' => p.insert_object(at, InlineObject::CommentStart { id }, &plain).unwrap(),
            '>' => p.insert_object(at, InlineObject::CommentEnd { id }, &plain).unwrap(),
            c => drop(p.insert_text(at, c.encode_utf8(&mut [0; 4]), &plain).unwrap()),
        }
    }
    s.relayout();
}

/// The first paragraph of `story` as [`write`] takes it, struck-out words between `~`.
fn read(s: &Session, story: StoryRef) -> String {
    use wordcraft_doc::InlineObject;
    let p = s.doc.para(story, &wordcraft_doc::Path::top(0)).unwrap();
    let mut objects = p.objects_with_offsets();
    let (mut out, mut struck) = (String::new(), false);
    for (i, c) in p.text.char_indices() {
        if p.props_of_char(i).del.is_some() != struck {
            struck = !struck;
            out.push('~');
        }
        out.push(match c {
            wordcraft_doc::para::OBJ => match objects.next().unwrap().1 {
                InlineObject::FieldStart { .. } => '{',
                InlineObject::FieldEnd => '}',
                InlineObject::CommentStart { .. } => '<',
                InlineObject::CommentEnd { .. } => '>',
                _ => '?',
            },
            c => c,
        });
    }
    if struck {
        out.push('~');
    }
    out
}

/// Corrects `brwn` in `spec` and says what became of it. Undo gives back exactly the document
/// there was.
fn corrected(story: impl Fn(&mut Session) -> StoryRef, spec: &str, elsewhere: bool, suggesting: bool) -> String {
    let mut s = session("Here it is.\nThe note.");
    let story = story(&mut s);
    let mut comment = |word: &str| {
        select(&mut s, word, 0);
        run(&mut s, "review.newComment", json!({"text": "Really?"}))["id"].as_u64().unwrap() as u32
    };
    // The marks of this one go where `spec` has them.
    let id = if spec.contains('<') { comment("Here") } else { 0 };
    if elsewhere {
        comment("note");
    }
    if id > 0 && story != StoryRef::Body {
        write(&mut s, StoryRef::Body, "Here it is.", id);
    }
    write(&mut s, story, spec, id);
    if suggesting {
        run(&mut s, "review.trackChanges", json!({"value": true}));
    }
    let p = s.doc.para(story, &wordcraft_doc::Path::top(0)).unwrap();
    let off = p.text.find("brwn").unwrap() + 2;
    s.sel = Selection::caret(Pos { story, path: wordcraft_doc::Path::top(0), off });
    assert_eq!(finding_at(&s).expect("it is marked").text, "brwn", "{spec}");
    let (before, comments, steps) = (s.doc.clone(), s.doc.comments.len(), s.undo_labels().len());
    run(&mut s, "review.applySuggestion", json!({"text": "brown"}));
    assert_eq!(s.doc.comments.len(), comments, "{spec}: every comment is still there");
    assert!(!s.doc.has_unbalanced_field_ranges(), "{spec}");
    let caret = &s.sel.focus;
    let left = s.doc.para_at(caret).and_then(|p| p.text.get(..caret.off)).unwrap();
    assert!(s.sel.is_collapsed() && left.ends_with("brown"), "{spec}: the cursor is behind the new word, not after {left:?}");
    let now = read(&s, story);
    assert_eq!(s.undo_labels().len(), steps + 1);
    run(&mut s, "edit.undo", json!({}));
    assert!(s.doc.same_content(&before), "{spec}: undone it is the same document, not {}", read(&s, story));
    assert_eq!(read(&s, story), spec);
    now
}

/// Every [`corrected`] of `specs` that isn't just the new word in the old one's place (while
/// suggesting: beside the old one, struck out), with a comment elsewhere and without.
fn misplaced(story: impl Fn(&mut Session) -> StoryRef + Copy, specs: &[&str]) -> Vec<String> {
    let mut wrong = Vec::new();
    for spec in specs {
        for (elsewhere, suggesting) in [(false, false), (true, false), (false, true), (true, true)] {
            let want = spec.replace("brwn", if suggesting { "brown~brwn~" } else { "brown" });
            let got = corrected(story, spec, elsewhere, suggesting);
            if got != want {
                wrong.push(format!("{spec} (comment elsewhere: {elsewhere}, suggesting: {suggesting}) became {got}"));
            }
        }
    }
    wrong
}

/// A field's result (a reference, a citation) is written again when the field is updated: a word
/// corrected in it has to stay in it, or it would be there twice.
#[test]
fn proofing_correction_in_a_field_stays_in_the_field() {
    let _t = turn();
    let fields = [
        "See {brwn} now.",
        "See {brwn or not} now.",
        "See {a brwn fox} now.",
        "See {the brwn} now.",
        "{brwn}",
        "See {brwn}{one} now.",
        "See {one}{brwn} now.",
        "See {one}{the brwn}{two} now.",
        "See {one {brwn}} now.",
    ];
    assert_eq!(misplaced(|_| StoryRef::Body, &fields), Vec::<String>::new());
}

/// The same with a comment that begins or ends at the word, in the field and around it.
#[test]
fn proofing_correction_keeps_a_comment_and_a_field_around_the_word() {
    let _t = turn();
    let both = [
        // On exactly the word.
        "See <brwn> now.",
        "<brwn>",
        "See <{brwn}> now.",
        "See {<brwn>} now.",
        "{<brwn>}",
        "See {the <brwn>} now.",
        "See {<brwn> fox} now.",
        "See {<brwn>}{one} now.",
        "See {one}{<brwn>} now.",
        "See {one}<{brwn}> now.",
        // Beginning or ending there.
        "See {<brwn or> not} now.",
        "See {the <or brwn>} now.",
        "See <{brwn} now>.",
        "<See {brwn}> now.",
        "<See {the> brwn} now.",
        // Beside it.
        "<See >{brwn} now.",
        "See {brwn}< now>.",
        "See {<the >brwn} now.",
        "See {brwn< or>} now.",
    ];
    assert_eq!(misplaced(|_| StoryRef::Body, &both), Vec::<String>::new());
}

/// The new word looks like the old one's first letter, as when it is typed over it.
#[test]
fn proofing_correction_looks_the_same_with_a_comment_on_the_word() {
    let _t = turn();
    let bold = |spec: &str| {
        let mut s = session("Here it is.");
        select(&mut s, "Here", 0);
        let id = run(&mut s, "review.newComment", json!({"text": "Really?"}))["id"].as_u64().unwrap() as u32;
        write(&mut s, StoryRef::Body, spec, id);
        let at = text_at(&s, "brwn");
        s.doc.format_range(&Pos::body(0, at), &Pos::body(0, at + 2), &|c| c.bold = Some(true)).unwrap();
        s.sel = Selection::caret(Pos::body(0, at + 1));
        run(&mut s, "review.applySuggestion", json!({"text": "brown"}));
        let (at, p) = (text_at(&s, "brown"), s.doc.para(StoryRef::Body, &wordcraft_doc::Path::top(0)).unwrap());
        (0..5).map(|i| p.props_of_char(at + i).bold == Some(true)).collect::<Vec<_>>()
    };
    assert_eq!(bold("See <{the brwn}> now."), [true; 5]);
    assert_eq!(bold("See {the <brwn>} now."), [true; 5]);
}

/// Where `word` begins in the first paragraph.
fn text_at(s: &Session, word: &str) -> usize {
    s.doc.para(StoryRef::Body, &wordcraft_doc::Path::top(0)).unwrap().text.find(word).unwrap()
}

/// The header, a footnote and a text box: the list is of the part the cursor is in, and a
/// correction there is like one in the text.
#[test]
fn proofing_corrections_in_a_header_a_footnote_and_a_text_box() {
    let _t = turn();
    fn header(s: &mut Session) -> StoryRef {
        let made = run(s, "insert.editHeader", json!({}));
        StoryRef::Part(made["story"].as_u64().unwrap() as u32)
    }
    fn footnote(s: &mut Session) -> StoryRef {
        s.sel = Selection::caret(Pos::body(1, 8));
        StoryRef::Part(run(s, "references.footnote", json!({"text": "x"}))["id"].as_u64().unwrap() as u32)
    }
    fn text_box(s: &mut Session) -> StoryRef {
        s.sel = Selection::caret(Pos::body(1, 8));
        StoryRef::Part(run(s, "insert.textBox", json!({"text": "x"}))["story"].as_u64().unwrap() as u32)
    }
    let specs = ["See brwn now.", "brwn", "See {brwn} now.", "See {the brwn}{one} now.", "See <brwn> now.", "See {the <brwn>} now."];
    for (name, story) in [("header", header as fn(&mut Session) -> StoryRef), ("footnote", footnote), ("text box", text_box)] {
        assert_eq!(misplaced(story, &specs), Vec::<String>::new(), "{name}");
        // Through the list, with a mistake in the text that is not this part's.
        let mut s = session("A wrod here.\nThe note.");
        let story = story(&mut s);
        write(&mut s, story, "The brwn fox, a lazzy dog.", 0);
        let body = text(&s);
        s.sel = Selection::caret(Pos { story, path: wordcraft_doc::Path::top(0), off: 0 });
        let mut f = Findings::default();
        assert_eq!(all(&mut f, &s), 2, "{name}");
        assert_eq!(go(&mut f, &mut s, true).as_deref(), Some("brwn"));
        run(&mut s, "review.applySuggestion", json!({"text": "brown"}));
        assert_eq!(go(&mut f, &mut s, true).as_deref(), Some("lazzy"));
        assert_eq!((s.sel.focus.story, f.place(&s)), (story, Some(1)), "{name}");
        run(&mut s, "review.applySuggestion", json!({"text": "lazy"}));
        assert_eq!((all(&mut f, &s), go(&mut f, &mut s, true)), (0, None), "{name}");
        assert_eq!((read(&s, story).as_str(), text(&s)), ("The brown fox, a lazy dog.", body), "{name}");
    }
}

/// Ignore settles the findings on those words there: what each of them says is not said about the
/// same words again in the document, and anything else about them still is.
#[test]
fn proofing_ignore_of_grammar_hides_what_was_settled_there_and_nothing_else() {
    let _t = turn();
    para::set_external_grammar(true);
    // The first has two outside findings, the last two one of them and one of their own.
    let lines = ["We saw a green house today.", "Now a green house stood.", "Then a green door fell.", "Yes, but but no.", "All but but one."];
    let on = |line: usize, words: &str, says: &[&str]| {
        para::put_external_grammar(lines[line], says.iter().map(|m| outside(lines[line], words, m)).collect());
    };
    on(0, "a green", &["Hm (settled, one)", "Hm (settled, two)"]);
    on(1, "a green", &["Hm (settled, two)"]);
    on(2, "a green", &["Hm (settled, one)", "Hm (another)"]);
    on(3, "but but", &["Said twice (settled)"]);
    on(4, "but but", &["Said twice (settled)", "Said twice (another)"]);
    let mut s = session(&lines.join("\n"));
    let mut f = Findings::default();
    let mut counts = vec![all(&mut f, &s)];
    let mut says = Vec::new();
    for words in ["a green", "but but"] {
        select(&mut s, words, 0);
        run(&mut s, "review.ignoreOnce", json!({}));
        counts.push(all(&mut f, &s));
        go(&mut f, &mut s, true);
        says.push((s.selected_text(), s.sel.focus.path.last(), finding_at(&s).map(|f| f.message)));
    }
    para::set_external_grammar(false);
    // Each line one; then the second line's goes with the first's, and the third shows its other one.
    assert_eq!(counts, [5, 3, 2]);
    let still = |words: &str, line: usize, m: &str| (words.to_string(), line, Some(m.to_string()));
    assert_eq!(says[0], still("a green", 2, "Hm (another)"));
    assert_eq!(says[1], still("but but", 4, "Said twice (another)"));
}
