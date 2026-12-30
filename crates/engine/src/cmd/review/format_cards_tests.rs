//! StarDocs card 497 (0088): formatting of the text has cards of its own. Each is settled alone,
//! and all of them together come to what Accept all and Reject all make, written down here by hand.

use serde_json::{Value, json};
use wordcraft_doc::props::{Align, CharProps, PropChange};
use wordcraft_doc::{Document, Path, Pos, RevisionKind, StoryRef};

use super::one_change_tests::{all_at_once, command, content, format_card, on_card, para, para_mut, settle, total};
use super::open_changes_tests::{fixture, revision, run, select, tracked};
use super::{Card, CardId, CardKind, open_changes};
use crate::io::{open_bytes, save_bytes};
use crate::{CmdError, Selection, Session};

type Place = (usize, usize);

fn place(p: &Pos) -> Place {
    (p.path.0[0] as usize, p.off)
}

/// Each card: what it is about, whose, and from where to where.
fn cards(s: &Session) -> Vec<(CardKind, String, Place, Place)> {
    open_changes(s).in_order().into_iter().map(|c| (c.kind(), c.author().to_string(), place(c.start()), place(c.end()))).collect()
}

fn ids(s: &Session) -> Vec<CardId> {
    open_changes(s).in_order().into_iter().map(Card::id).collect()
}

fn card_of(s: &Session, kind: CardKind) -> CardId {
    ids(s).into_iter().find(|id| id.kind == kind).unwrap()
}

/// Select `a..b` and run `id`, as `who`.
fn on(s: &mut Session, who: &str, (a, b): (Place, Place), id: &str, v: Value) {
    s.author = who.into();
    select(s, a, b);
    run(s, id, v);
}

fn bold(s: &mut Session, who: &str, at: (Place, Place)) {
    on(s, who, at, "format.bold", json!({"value": true}));
}

/// Each paragraph: its text, alignment and style, and its bold letters.
fn looks(doc: &Document) -> Vec<(String, Option<Align>, Option<String>, String)> {
    let paras = doc.body.iter().filter_map(|b| b.as_para());
    let bold = |p: &wordcraft_doc::Paragraph| p.run_ranges().filter(|(_, c)| c.bold == Some(true)).map(|(r, _)| &p.text[r]).collect();
    paras.map(|p| (p.text.clone(), p.props.align, p.props.style.clone(), bold(p))).collect()
}

/// `s` as it is, with nothing to undo.
fn copy(s: &Session) -> Session {
    let mut copy = Session::new(s.doc.clone());
    copy.view.proofing = false;
    copy
}

#[test]
fn bold_on_somebody_elses_new_words_is_a_card_of_its_own() {
    let mut start = tracked("One line.\nTwo lines.");
    on(&mut start, "Bo", ((0, 4), (0, 4)), "text.insert", json!({"text": "long "}));
    bold(&mut start, "Ana", ((0, 4), (0, 9)));
    let both = [(CardKind::Words, "Bo".to_string(), (0, 4), (0, 9)), (CardKind::Letters, "Ana".to_string(), (0, 4), (0, 9))];
    assert_eq!(cards(&start), both);
    for words_first in [true, false] {
        for (words, format) in [(true, true), (true, false), (false, true), (false, false)] {
            let what = format!("words first {words_first}, words {words}, format {format}");
            let mut s = copy(&start);
            let mut order = [(CardKind::Words, words), (CardKind::Letters, format)];
            if !words_first {
                order.reverse();
            }
            for (i, (kind, accept)) in order.into_iter().enumerate() {
                // The formatting went with the refused words.
                if i == 1 && words_first && !words {
                    assert_eq!(total(&s), 0, "{what}");
                    continue;
                }
                assert_eq!(total(&s), 2 - i, "{what}: each settles only its own");
                let id = card_of(&s, kind);
                on_card(&mut s, &id, accept);
            }
            assert_eq!(total(&s), 0, "{what}");
            let (text, letters) = match (words, format) {
                (true, true) => ("One long line.", "long "),
                (true, false) => ("One long line.", ""),
                _ => ("One line.", ""),
            };
            let got = &looks(&s.doc)[0];
            assert_eq!((got.0.as_str(), got.3.as_str()), (text, letters), "{what}");
        }
    }
}

/// Bold and then not bold is no way back to the start: the letters say "not bold" themselves now, which
/// differs from saying nothing where a style is bold. The card stays, and refusing it cleans up.
#[test]
fn known_limit_bold_and_then_not_bold_leaves_a_card() {
    let mut s = tracked("One line.\nTwo lines.");
    let clean = content(&s);
    bold(&mut s, "Ana", ((0, 0), (0, 3)));
    assert_eq!(cards(&s).len(), 1);
    on(&mut s, "Ana", ((0, 0), (0, 3)), "format.bold", json!({"value": false}));
    assert_eq!(cards(&s), [(CardKind::Letters, "Ana".to_string(), (0, 0), (0, 3))]);
    assert_eq!(looks(&s.doc)[0].3, "");
    let id = format_card(&s).unwrap();
    on_card(&mut s, &id, false);
    assert_eq!(cards(&s), []);
    assert!(content(&s).same_content(&clean));
}

/// One Bold is one card, whatever is in the middle of the words. The known limits are below:
/// `known_limits_of_one_command_one_card`.
#[test]
fn one_command_is_one_card() {
    type Prepare = fn(&mut Session);
    let nothing: Prepare = |_| {};
    let comment: Prepare = |s| on(s, "Bo", ((0, 4), (0, 6)), "review.newComment", json!({"text": "a remark"}));
    let struck: Prepare = |s| on(s, "Bo", ((0, 4), (0, 6)), "text.delete", json!({}));
    let own: Prepare = |s| on(s, "Ana", ((0, 4), (0, 4)), "text.insert", json!({"text": "new "}));
    let others: Prepare = |s| on(s, "Bo", ((0, 4), (0, 4)), "text.insert", json!({"text": "new "}));
    for (what, prepare, words) in [
        ("plain", nothing, 0),
        ("over a comment", comment, 0),
        ("over struck words", struck, 1),
        ("over her own new words", own, 1),
        ("over his new words", others, 1),
    ] {
        for (from, to) in [((0, 0), 1), ((0, 2), 1), ((0, 0), 2), ((0, 2), 2)] {
            let what = format!("{what}, from {from:?} into paragraph {to}");
            let mut s = tracked("One line here.\nTwo lines here.\nThree lines.");
            prepare(&mut s);
            let before = content(&s);
            let end = (to, para(&s, to).len().min(12));
            bold(&mut s, "Ana", (from, end));
            let formats: Vec<_> = cards(&s).into_iter().filter(|c| c.0 != CardKind::Words).collect();
            assert_eq!(formats, [(CardKind::Letters, "Ana".to_string(), from, end)], "{what}");
            assert_eq!(total(&s), 1 + words, "{what}");
            let bolded = s.doc.clone();
            let id = format_card(&s).unwrap();
            on_card(&mut s, &id, false);
            assert_eq!(total(&s), words, "{what}: the words stay open");
            // Her own new words took the formatting along: refusing the words refuses that too.
            if !what.contains("her own") {
                assert!(content(&s).same_content(&before), "{what}: as before the command");
            }
            run(&mut s, "edit.undo", json!({}));
            assert!(s.doc.same_content(&bolded), "{what}: one Undo brings all of it back");
        }
    }
}

/// Letters that were bold already are no change of anybody's, and don't cut the card in two.
#[test]
fn bold_over_partly_bold_words_is_one_card() {
    for (from, to) in [((0, 0), (0, 14)), ((0, 2), (0, 12)), ((0, 2), (1, 5))] {
        let mut s = tracked("One line here.\nTwo lines here.");
        run(&mut s, "review.trackChanges", json!({"value": false}));
        bold(&mut s, "Bo", ((0, 4), (0, 8)));
        run(&mut s, "review.trackChanges", json!({"value": true}));
        let before = content(&s);
        bold(&mut s, "Ana", (from, to));
        assert_eq!(cards(&s), [(CardKind::Letters, "Ana".to_string(), from, to)]);
        for accept in [true, false] {
            let mut s = copy(&s);
            let id = format_card(&s).unwrap();
            on_card(&mut s, &id, accept);
            assert_eq!(total(&s), 0, "accept {accept}");
            assert_eq!(content(&s).same_content(&before), !accept, "accept {accept}");
        }
    }
    // Bold letters beside the card are no part of it, and plain ones still part two cards.
    let mut s = tracked("One line here.");
    run(&mut s, "review.trackChanges", json!({"value": false}));
    bold(&mut s, "Bo", ((0, 4), (0, 8)));
    run(&mut s, "review.trackChanges", json!({"value": true}));
    bold(&mut s, "Ana", ((0, 0), (0, 4)));
    bold(&mut s, "Ana", ((0, 9), (0, 13)));
    let places: Vec<_> = cards(&s).into_iter().map(|c| (c.2, c.3)).collect();
    assert_eq!(places, [((0, 0), (0, 4)), ((0, 9), (0, 13))]);
}

/// One command can still be more than one card: what it changed isn't the same everywhere.
#[test]
fn known_limits_of_one_command_one_card() {
    let whole = vec![((0, 0), (0, 13))];
    let each = vec![((0, 0), (0, 3)), ((0, 9), (0, 13))];
    // Taking bold away says "not bold" on every letter; clearing changes only those that had something.
    for (command, how, want) in [("format.bold", json!({"value": false}), whole), ("format.clear", json!({}), each)] {
        let mut s = tracked("One line here.");
        run(&mut s, "review.trackChanges", json!({"value": false}));
        bold(&mut s, "Bo", ((0, 0), (0, 3)));
        bold(&mut s, "Bo", ((0, 9), (0, 13)));
        run(&mut s, "review.trackChanges", json!({"value": true}));
        on(&mut s, "Ana", ((0, 0), (0, 13)), command, how);
        let places: Vec<_> = cards(&s).into_iter().map(|c| (c.2, c.3)).collect();
        assert_eq!(places, want, "{command} over two bold words with a plain one between them");
    }
}

/// Ana's bold and Bo's italic lie partly over each other: refusing every card, in either order, brings
/// everything back, and accepting them keeps both.
#[test]
fn two_people_partly_over_each_other_are_settled_card_by_card() {
    let mut start = tracked("One line here.");
    let before = content(&start);
    bold(&mut start, "Ana", ((0, 0), (0, 8)));
    on(&mut start, "Bo", ((0, 4), (0, 13)), "format.italic", json!({"value": true}));
    assert!(cards(&start).len() > 1, "{:?}", cards(&start));
    for accept in [true, false] {
        let all = all_at_once(&start, accept);
        for last_first in [true, false] {
            let mut s = copy(&start);
            while total(&s) > 0 {
                let (left, open) = (total(&s), ids(&s));
                let id = if last_first { open.last() } else { open.first() }.unwrap();
                on_card(&mut s, id, accept);
                assert_eq!(total(&s), left - 1, "accept {accept}: only the card clicked is settled");
            }
            assert!(content(&s).same_content(&all), "accept {accept}, the last first {last_first}: as all at once");
            assert_eq!(content(&s).same_content(&before), !accept, "accept {accept}, the last first {last_first}");
        }
    }
}

/// A switch that was on is off now; one that was off already, and is gone, has its default again.
#[test]
fn what_was_taken_away_says_off_only_when_it_was_on() {
    let said = |old: Option<bool>, new: Option<bool>| {
        let looks = |bold| CharProps { bold, ..Default::default() };
        crate::cmd::fmt_revisions::diff(&looks(old), &looks(new))
    };
    assert_eq!(said(Some(true), None), [json!({"prop": "bold", "value": false})]);
    assert_eq!(said(Some(true), Some(false)), [json!({"prop": "bold", "value": false})]);
    assert_eq!(said(Some(false), None), [json!({"prop": "bold", "value": null})]);
    let mut s = tracked("One line.\nTwo lines.");
    run(&mut s, "review.trackChanges", json!({"value": false}));
    on(&mut s, "Bo", ((0, 0), (0, 3)), "para.bullets", json!({}));
    run(&mut s, "review.trackChanges", json!({"value": true}));
    on(&mut s, "Ana", ((0, 0), (0, 3)), "para.bullets", json!({"off": true}));
    let says = &ids(&s)[0].says;
    let list = says.iter().find(|x| x["prop"] == "numbering").unwrap_or_else(|| panic!("the list: {says:?}"));
    assert!(list["value"].is_null() || list["value"]["num"] == 0, "{list}");
}

/// Bold on `at` of the first paragraph by `who`, `minute`s past the hour.
fn bold_at(s: &mut Session, at: Place, who: &str, minute: u32) {
    let rev = revision(&mut s.doc, RevisionKind::Format, who, None);
    s.doc.revisions[rev as usize].date = format!("2026-03-01T10:{minute:02}:00Z");
    let f = |c: &mut CharProps| {
        c.bold = Some(true);
        c.fmt_change = PropChange::boxed(rev, Default::default());
    };
    para_mut(s, 0).format(at.0, at.1, &f).unwrap();
    para_mut(s, 0).touch();
}

#[test]
fn touching_letters_of_one_person_formatted_the_same_are_one_card() {
    let mut s = tracked("One line here.");
    bold_at(&mut s, (4, 8), "Ana", 9);
    bold_at(&mut s, (0, 4), "Ana", 1);
    let open = open_changes(&s);
    let [f] = &open.formats[..] else { panic!("one card: {open:?}") };
    assert_eq!((place(&f.start), place(&f.end), f.date.as_str()), ((0, 0), (0, 8), "2026-03-01T10:09:00Z"));
    let id = format_card(&s).unwrap();
    on_card(&mut s, &id, true);
    assert_eq!((total(&s), looks(&s.doc)[0].3.as_str()), (0, "One line"), "both commands are settled");
}

#[test]
fn letters_of_two_people_apart_or_formatted_otherwise_are_two_cards() {
    let two = |s: &Session, what: &str| assert_eq!(cards(s).len(), 2, "{what}: {:?}", cards(s));
    let mut s = tracked("One line here.");
    bold_at(&mut s, (0, 4), "Ana", 1);
    bold_at(&mut s, (4, 8), "Bo", 1);
    two(&s, "two people");
    let mut s = tracked("One line here.");
    bold_at(&mut s, (0, 3), "Ana", 1);
    bold_at(&mut s, (4, 8), "Ana", 1);
    two(&s, "a plain space between them");
    let mut s = tracked("One line here.");
    bold(&mut s, "Ana", ((0, 0), (0, 4)));
    on(&mut s, "Ana", ((0, 4), (0, 8)), "format.italic", json!({"value": true}));
    two(&s, "bold and then italic");
    let ids = ids(&s);
    on_card(&mut s, &ids[1], true);
    let left: Vec<_> = cards(&s).into_iter().map(|c| (c.2, c.3)).collect();
    assert_eq!(left, [((0, 0), (0, 4))], "the second card settled the italic letters only");
    assert_eq!(para(&s, 0).runs.iter().filter(|r| r.props.italic == Some(true)).count(), 1);
}

#[test]
fn a_heading_and_an_alignment_are_cards_of_the_paragraph() {
    for (id, v, prop, value) in [
        ("para.style", json!({"style": "Heading 2"}), "style", json!("Heading2")),
        ("para.alignCenter", json!({}), "align", json!("center")),
    ] {
        for accept in [true, false] {
            let mut s = tracked("One line.\nTwo lines.\nThree lines.");
            let before = content(&s);
            on(&mut s, "Ana", ((0, 2), (1, 3)), id, v.clone());
            assert_eq!(cards(&s), [(CardKind::Paragraph, "Ana".to_string(), (0, 0), (1, 10))], "{id}: both paragraphs, one card");
            let says = &ids(&s)[0].says;
            assert!(says.contains(&json!({"prop": prop, "value": value})), "{id}: {says:?}");
            let all = all_at_once(&s, accept);
            let card = format_card(&s).unwrap();
            on_card(&mut s, &card, accept);
            assert_eq!(total(&s), 0, "{id}, accept {accept}");
            assert!(content(&s).same_content(&all), "{id}, accept {accept}: as all at once");
            assert_eq!(content(&s).same_content(&before), !accept, "{id}, accept {accept}");
        }
    }
}

/// Centred by Ana, bold by Bo, and in the bold letters a word by Cy.
fn three_in_one_place() -> Session {
    let mut s = tracked("One line.\nTwo lines.");
    on(&mut s, "Ana", ((0, 0), (0, 0)), "para.alignCenter", json!({}));
    on(&mut s, "Cy", ((0, 4), (0, 4)), "text.insert", json!({"text": "long "}));
    bold(&mut s, "Bo", ((0, 4), (0, 9)));
    s
}

#[test]
fn a_click_finds_the_words_then_their_formatting_then_the_paragraphs() {
    let mut s = three_in_one_place();
    let at = |s: &Session, off: usize, before: bool, kind: Option<CardKind>| {
        open_changes(s).card_at(&s.doc, &Pos::body(0, off), before, kind).map(|c| c.kind())
    };
    for kind in [CardKind::Words, CardKind::Letters, CardKind::Paragraph] {
        assert_eq!(at(&s, 5, false, None), Some(kind), "the first that is open there");
        assert_eq!(at(&s, 5, false, Some(CardKind::Paragraph)), Some(CardKind::Paragraph), "the one asked for");
        assert_eq!(at(&s, 1, false, None), Some(CardKind::Paragraph), "a plain letter of the centred paragraph");
        // At the borders the letter that was clicked decides.
        let (inside, outside) = (at(&s, 4, false, None), at(&s, 4, true, None));
        assert_eq!((inside, outside), (Some(kind), Some(CardKind::Paragraph)), "the left border");
        assert_eq!((at(&s, 9, true, None), at(&s, 9, false, None)), (Some(kind), Some(CardKind::Paragraph)), "the right border");
        let id = card_of(&s, kind);
        on_card(&mut s, &id, true);
        assert_eq!(at(&s, 5, false, Some(kind)), None, "a settled card isn't found again");
    }
    assert_eq!(at(&s, 5, false, None), None);
    assert_eq!(open_changes(&s).card_at(&s.doc, &Pos::body(1, 2), false, None), None, "nothing in the other paragraph");
}

/// The mark belongs to the card when it was formatted, and a click past the last letter is on it.
#[test]
fn a_click_past_the_end_of_the_line_finds_the_formatted_mark() {
    for (to, found) in [(9, true), (8, false)] {
        let mut s = tracked("One line.\nTwo lines.");
        bold(&mut s, "Ana", ((0, 0), (0, to)));
        let open = open_changes(&s);
        assert_eq!(open.card_at(&s.doc, &Pos::body(0, 9), false, None).is_some(), found, "bold up to {to}");
    }
}

/// `card` is no longer what is open: nothing is settled, and nothing else in its place.
fn refused(s: &mut Session, id: &CardId, what: &str) {
    let before = s.doc.clone();
    for accept in [true, false] {
        match s.run(command(accept), &json!({"card": id})) {
            Err(CmdError::Params(_)) => {}
            other => panic!("{what}, accept {accept}: {other:?}"),
        }
        assert!(s.doc.same_content(&before), "{what}, accept {accept}: the document stays");
    }
}

#[test]
fn a_card_that_is_out_of_date_settles_nothing() {
    let start = || {
        let mut s = tracked("One line.\nTwo lines.");
        bold(&mut s, "Ana", ((0, 4), (0, 8)));
        let id = format_card(&s).unwrap();
        (s, id)
    };
    let (mut s, id) = start();
    on_card(&mut s, &id, true);
    refused(&mut s, &id, "settled already");

    let (mut s, id) = start();
    run(&mut s, "edit.undo", json!({}));
    refused(&mut s, &id, "undone");
    // The new change gets the place and the number of the revision that was undone.
    on(&mut s, "Ana", ((0, 4), (0, 8)), "format.italic", json!({"value": true}));
    assert_eq!(cards(&s).len(), 1);
    refused(&mut s, &id, "another setting in the same place");

    let (mut s, id) = start();
    on(&mut s, "Ana", ((0, 4), (0, 8)), "format.italic", json!({"value": true}));
    refused(&mut s, &id, "a setting more than the card says");

    let (mut s, id) = start();
    bold(&mut s, "Ana", ((0, 4), (0, 9)));
    refused(&mut s, &id, "more letters than the card had");

    let (mut s, id) = start();
    on(&mut s, "Ana", ((0, 0), (0, 0)), "text.insert", json!({"text": "Now "}));
    refused(&mut s, &id, "the letters moved on");

    let (mut s, id) = start();
    run(&mut s, "document.setText", json!({"text": "Something else."}));
    refused(&mut s, &id, "another text");

    // Words are named the same way.
    let mut s = tracked("One line.");
    on(&mut s, "Ana", ((0, 4), (0, 4)), "text.insert", json!({"text": "long "}));
    let id = card_of(&s, CardKind::Words);
    on(&mut s, "Ana", ((0, 9), (0, 9)), "text.insert", json!({"text": "er "}));
    refused(&mut s, &id, "more words than the card had");
}

#[test]
fn a_card_that_is_none_is_refused_and_nothing_at_the_selection_settled() {
    let mut s = tracked("One line.");
    bold(&mut s, "Ana", ((0, 0), (0, 3)));
    let before = s.doc.clone();
    for card in [json!(null), json!({}), json!({"kind": "words"}), json!("letters")] {
        assert!(matches!(s.run("review.accept", &json!({"card": card})), Err(CmdError::Params(_))), "{card}");
        assert!(s.doc.same_content(&before), "{card}");
    }
}

/// The cards are the same after a save, and settle the same.
#[test]
fn saved_and_opened_the_cards_are_the_same() {
    let mut s = three_in_one_place();
    on(&mut s, "Ana", ((1, 0), (1, 3)), "para.style", json!({"style": "Heading 2"}));
    let bytes = save_bytes("a.docx", &s.doc).unwrap();
    let mut again = Session::new(open_bytes("a.docx", &bytes).unwrap());
    again.view.proofing = false;
    assert_eq!(cards(&again), cards(&s));
    let says = |s: &Session| ids(s).into_iter().map(|id| id.says).collect::<Vec<_>>();
    assert_eq!(says(&again), says(&s));
    for accept in [true, false] {
        let (mut x, mut y) = (copy(&s), copy(&again));
        for s in [&mut x, &mut y] {
            while let Some(id) = format_card(s) {
                on_card(s, &id, accept);
            }
        }
        assert_eq!(looks(&x.doc), looks(&y.doc), "accept {accept}");
    }
}

#[test]
fn letters_in_a_table_have_a_card_too() {
    let (mut s, _) = fixture();
    run(&mut s, "review.trackChanges", json!({"value": true}));
    let table = s.doc.body.iter().position(|b| b.as_para().is_none()).unwrap();
    let cell = |off| Pos { story: StoryRef::Body, path: Path(vec![table as u32, 0, 1, 0]), off };
    let before = content(&s);
    s.sel = Selection { anchor: cell(0), focus: cell(4) };
    run(&mut s, "format.bold", json!({"value": true}));
    let id = format_card(&s).unwrap();
    assert_eq!((total(&s), &id.start, &id.end), (1, &cell(0), &cell(4)));
    on_card(&mut s, &id, false);
    assert!(total(&s) == 0 && content(&s).same_content(&before));
}

/// Five changes by four people, on top of each other: words added and removed, bold, centred, a
/// heading.
fn five_changes() -> Session {
    let mut s = tracked("One line here.\nTwo lines.\nThree.");
    on(&mut s, "Ana", ((0, 0), (0, 3)), "para.alignCenter", json!({}));
    on(&mut s, "Bo", ((0, 4), (0, 4)), "text.insert", json!({"text": "long "}));
    bold(&mut s, "Cy", ((0, 0), (0, 9)));
    on(&mut s, "Ana", ((1, 0), (1, 3)), "para.style", json!({"style": "Heading 2"}));
    on(&mut s, "Di", ((1, 4), (1, 9)), "text.delete", json!({}));
    assert_eq!(total(&s), 5, "{:?}", cards(&s));
    s
}

/// In any order, on the cards or by the menu, everything comes to what Accept all or Reject all
/// makes, which is written down here.
#[test]
fn in_any_order_the_cards_come_to_the_same_as_all_at_once() {
    let line = |text: &str, align, style: Option<&str>, bold: &str| (text.to_string(), align, style.map(str::to_string), bold.to_string());
    let accepted = [
        line("One long line here.", Some(Align::Center), None, "One long "),
        line("Two .", None, Some("Heading2"), ""),
        line("Three.", None, None, ""),
    ];
    let refused = [line("One line here.", None, None, ""), line("Two lines.", None, None, ""), line("Three.", None, None, "")];
    let start = five_changes();
    for (accept, want) in [(true, accepted), (false, refused)] {
        let all = all_at_once(&start, accept);
        assert_eq!(looks(&all), want, "all at once, accept {accept}");
        for seed in 0..60_usize {
            let mut s = copy(&start);
            let (mut n, mut steps) = (seed, Vec::new());
            while total(&s) > 0 {
                let (left, open) = (total(&s), ids(&s));
                let id = &open[n % open.len()];
                n = n / open.len() + 7 * seed + 1;
                let menu = (n + seed) % 3 == 0;
                steps.push((id.kind, id.start.off, menu));
                if menu {
                    s.sel = Selection { anchor: id.start.clone(), focus: id.end.clone() };
                    settle(&mut s, accept);
                } else {
                    on_card(&mut s, id, accept);
                }
                // Refused words take the formatting on them along.
                let settled = left - total(&s);
                assert!(settled == 1 || (!accept && settled > 0), "accept {accept}: {steps:?} settled {settled}");
            }
            assert_eq!(looks(&s.doc), want, "accept {accept}: {steps:?}");
            assert!(content(&s).same_content(&all), "accept {accept}: {steps:?}");
        }
    }
}
