//! StarDocs 0083: what is corrected while typing. One Undo right after a correction gives back exactly what was
//! typed, Enter included; while Suggesting no correction takes away text that was there already; the built-in words
//! and the person's own list are two choices.

use serde_json::{Value, json};
use wordcraft_doc::{Document, Pos, StoryRef};

use crate::Session;

fn run(s: &mut Session, id: &str, v: Value) {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"));
}

/// `\n` is Enter, `\u{8}` is Backspace, everything else is typed.
fn typ(s: &mut Session, keys: &str) {
    for c in keys.chars() {
        match c {
            '\n' => run(s, "text.newParagraph", json!({})),
            '\u{8}' => run(s, "text.backspace", json!({})),
            c => run(s, "text.insert", json!({"text": c.to_string()})),
        }
        seconds_pass(s);
    }
}

/// Nobody types a whole address in one second. A suggestion made in another second is a revision of its own,
/// so while changes are tracked every key here gets one, as with a slow typist (and never by chance).
fn seconds_pass(s: &mut Session) {
    if s.doc.settings.track_changes {
        for (i, r) in s.doc.revisions.iter_mut().enumerate() {
            r.date = format!("2020-01-01T{:02}:{:02}:{:02}Z", i / 3600 % 24, i / 60 % 60, i % 60);
        }
    }
}

fn text(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}

/// Text, formatting and paragraph settings of the whole page, and how many blocks it has.
fn page(s: &Session) -> (usize, Vec<String>) {
    let paras = s.doc.body.iter().filter_map(|b| b.as_para());
    let one = |p: &wordcraft_doc::Paragraph| {
        let runs: Vec<_> = p.run_ranges().map(|(r, c)| (r, c.clone())).collect();
        format!("{:?} {runs:?} {:?} {:?}", p.text, p.props, p.mark)
    };
    (s.doc.body.len(), paras.map(one).collect())
}

const OFF_AT_FIRST: [&str; 2] = ["boldItalic", "doubleSpacePeriod"];

/// A session with every correction this file tries switched on.
fn all_on(text: &str) -> Session {
    let mut s = Session::new(Document::from_text(text));
    for k in OFF_AT_FIRST {
        run(&mut s, "tools.autocorrect", json!({k: true}));
    }
    run(&mut s, "tools.autocorrect", json!({"add": {"from": "brb", "to": "be right back"}}));
    run(&mut s, "caret.docEnd", json!({}));
    s
}

/// What stands before the caret, and the keys that each end it with a correction.
const CASES: &[(&str, &str)] = &[
    ("A teh", " .\n"),
    ("A brb", " .\n"),
    ("A (c)", " .\n"),
    ("A 1/2", " .\n"),
    ("A wait...", " \n"),
    ("A ok:)", " .\n"),
    ("A WOrd", " .\n"),
    ("A wORD", " .\n"),
    ("A monday", " .\n"),
    ("A 1st", " .\n"),
    ("A end. next", " .\n"),
    ("next", " .\n"),
    ("A www.example.org", " \n"),
    ("A *bold*", " .\n"),
    ("A _teh_", " .\n"),
    ("A -- b", " "),
    ("A - b", " "),
    ("A a--b", " "),
    ("A b ", " "),
    ("*", " "),
    ("1.", " "),
    ("---", "\n"),
    ("+--+--+", "\n"),
];

#[test]
fn one_undo_gives_back_what_was_typed_and_redo_the_correction() {
    for (before, keys) in CASES {
        for key in keys.chars() {
            let key = key.to_string();
            let mut plain = all_on(before);
            run(&mut plain, "tools.autocorrect", json!({"enabled": false}));
            typ(&mut plain, &key);
            let mut s = all_on(before);
            typ(&mut s, &key);
            let what = format!("{before:?} and {key:?}");
            assert_ne!(page(&s), page(&plain), "{what}: control, it is corrected");
            let corrected = (page(&s), s.sel.clone());
            run(&mut s, "edit.undo", json!({}));
            assert_eq!((page(&s), &s.sel), (page(&plain), &plain.sel), "{what}: Undo");
            run(&mut s, "edit.redo", json!({}));
            assert_eq!((page(&s), s.sel.clone()), corrected, "{what}: Redo");
            run(&mut s, "edit.undo", json!({}));
            run(&mut s, "edit.undo", json!({}));
            assert_eq!(text(&s), *before, "{what}: the second Undo takes the key itself");
        }
    }
}

#[test]
fn undo_right_after_a_quote_gives_the_straight_one() {
    for (before, key, curly) in [
        ("", '"', '\u{201C}'),
        ("", '\'', '\u{2018}'),
        ("Say ", '"', '\u{201C}'),
        ("Say \u{201C}hi", '"', '\u{201D}'),
        ("don", '\'', '\u{2019}'),
        ("\u{00E9}", '\'', '\u{2019}'),
    ] {
        let mut s = all_on(before);
        typ(&mut s, &key.to_string());
        assert_eq!(text(&s), format!("{before}{curly}"));
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(text(&s), format!("{before}{key}"));
        assert_eq!(s.sel.focus, Pos::body(0, before.len() + 1), "the caret stays behind it");
        run(&mut s, "edit.redo", json!({}));
        assert_eq!(text(&s), format!("{before}{curly}"));
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(text(&s), before);
        // What is typed after the straight quote joins it.
        let mut s = all_on(before);
        typ(&mut s, &key.to_string());
        run(&mut s, "edit.undo", json!({}));
        typ(&mut s, "x");
        assert_eq!(text(&s), format!("{before}{key}x"));
    }
}

#[test]
fn a_quote_over_a_selection_comes_back_in_two_steps() {
    let mut s = all_on("Say it now");
    run(&mut s, "select.range", json!({"anchor": {"block": 0, "off": 4}, "focus": {"block": 0, "off": 6}}));
    typ(&mut s, "\"");
    assert_eq!(text(&s), "Say \u{201C} now");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s), "Say \" now");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s), "Say it now");
}

/// An address is typed with full stops and colons in it: it becomes a link once, whole.
#[test]
fn an_address_becomes_a_link_in_one_step() {
    for address in ["www.example.org", "https://example.org:8080/a.b,c?d"] {
        let mut s = all_on("See ");
        typ(&mut s, address);
        let plain = page(&s);
        assert!(s.doc.body[0].as_para().unwrap().run_ranges().all(|(_, c)| c.link.is_none()), "{address}: not before it is whole");
        typ(&mut s, ". ");
        let links: Vec<_> = s.doc.body[0].as_para().unwrap().run_ranges().filter(|(_, c)| c.link.is_some()).map(|(r, _)| r).collect();
        assert_eq!(links, [4..4 + address.len()], "{address}: without the full stop after it");
        run(&mut s, "edit.undo", json!({}));
        assert!(s.doc.body[0].as_para().unwrap().run_ranges().all(|(_, c)| c.link.is_none()), "{address}: one Undo");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(page(&s).1.len(), plain.1.len());
    }
}

/// Quotes stay part of the piece of typing they stand in: only Undo as the very next thing is about the quote.
#[test]
fn quotes_make_no_undo_steps() {
    let mut s = all_on("");
    typ(&mut s, "x \"don't\" y");
    assert_eq!(text(&s), "X \u{201C}don\u{2019}t\u{201D} y");
    let steps = s.undo_depth();
    typ(&mut s, "\"a\" 'b' \"c\"");
    assert_eq!(s.undo_depth(), steps, "no step for a quote");
    let mut s = all_on("");
    typ(&mut s, "Don't");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s), "", "letters came after the quote");
    // The caret went away and came back: the quote is no longer the last thing done.
    let mut s = all_on("");
    typ(&mut s, "Don'");
    run(&mut s, "caret.left", json!({}));
    run(&mut s, "caret.right", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s), "");
    // A step picked in the list of Undo is the whole step.
    let mut s = all_on("");
    typ(&mut s, "Don'");
    run(&mut s, "edit.undoTo", json!({"count": 1}));
    assert_eq!(text(&s), "");
    // One typed as it is, without a correction, has none to take back.
    let mut s = all_on("");
    typ(&mut s, "a");
    run(&mut s, "text.insert", json!({"text": "\u{2019}"}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s), "");
}

/// Undo takes the straight quote's own place, also when 500 steps are kept already: the oldest one stays.
#[test]
fn a_quote_pushes_no_step_out() {
    let mut s = all_on("");
    for _ in 0..crate::doc_state::MAX_UNDO + 20 {
        typ(&mut s, "a\n");
    }
    typ(&mut s, "\"");
    let steps = s.undo_depth();
    run(&mut s, "edit.undo", json!({}));
    assert!(text(&s).ends_with('"'));
    assert_eq!(s.undo_depth(), steps);
}

fn suggesting(text: &str) -> Session {
    let mut s = all_on(text);
    s.author = "Bob".into();
    run(&mut s, "review.trackChanges", json!({"value": true}));
    s
}

/// The page as it is when every suggestion is refused.
fn refused(mut s: Session) -> Vec<(String, bool)> {
    run(&mut s, "review.rejectAll", json!({}));
    s.doc.body.iter().filter_map(|b| b.as_para()).map(|p| (p.text.clone(), p.props.numbering.is_some() || p.props.borders.is_some())).collect()
}

/// Bob, who suggests, ends a word that was there already.
#[test]
fn while_suggesting_a_correction_leaves_the_text_that_was_there() {
    for (before, keys) in CASES {
        for key in keys.chars() {
            let mut s = suggesting(before);
            typ(&mut s, &key.to_string());
            let what = format!("{before:?} and {key:?}");
            if key != '\n' {
                assert_eq!(text(&s), format!("{before}{key}"), "{what}");
            }
            let left = refused(s);
            assert_eq!(left[0], (before.to_string(), false), "{what}: every suggestion refused");
        }
    }
    // Half of the word is his own: it is not his to correct.
    let mut s = suggesting("A te");
    typ(&mut s, "h ");
    assert_eq!(text(&s), "A teh ");
    assert_eq!(refused(s)[0].0, "A te");
}

#[test]
fn while_suggesting_ones_own_words_are_corrected_as_suggestions() {
    for (typed, want) in [
        ("teh ", "The ".to_string()),
        ("a (c) ", "A © ".into()),
        ("a WOrd ", "A Word ".into()),
        ("a monday.", "A Monday.".into()),
        ("a -- b ", "A – b ".into()),
        ("a b  ", "A b. ".into()),
        ("a \"b\"", "A “b”".into()),
        ("* x", "x".into()),
        ("1. x", "x".into()),
    ] {
        let mut s = suggesting("");
        typ(&mut s, typed);
        assert_eq!(text(&s), want, "{typed:?}");
        assert_eq!(refused(s), [(String::new(), false)], "{typed:?}: every suggestion refused");
    }
}

/// "Words and signs" are the words from Docs only: the person's own list and the fractions have their own switches.
#[test]
fn the_built_in_words_have_a_switch_of_their_own() {
    let typed = "A brb teh (c) wait... ok:) 1/2 --> ";
    let with = |v: Value| {
        let mut s = all_on("");
        run(&mut s, "tools.autocorrect", v);
        typ(&mut s, typed);
        text(&s)
    };
    assert_eq!(with(json!({})), "A be right back the © wait… ok☺ ½ → ");
    assert_eq!(with(json!({"builtInWords": false})), "A be right back teh (c) wait... ok:) ½ --> ");
    assert_eq!(with(json!({"builtInWords": false, "fractions": false})), "A be right back teh (c) wait... ok:) 1/2 --> ");
    assert_eq!(with(json!({"replaceText": false})), typed);
    let old: crate::cmd::tools::AutoCorrectPrefs = serde_json::from_value(json!({"replaceText": true})).unwrap();
    assert_eq!(old, Default::default(), "preferences from before have the words on");
}

/// One switch for a line of --- and a table of +--+--+.
#[test]
fn the_switch_for_lines_is_for_tables_too() {
    for (line, blocks) in [("---", 1), ("+--+--+", 2)] {
        let mut s = all_on("");
        typ(&mut s, &format!("{line}\n"));
        assert!(!text(&s).contains(line), "{line}: control");
        assert!(s.doc.body.len() >= blocks);
        let mut s = all_on("");
        run(&mut s, "tools.autocorrect", json!({"borderLines": false}));
        typ(&mut s, &format!("{line}\n"));
        assert_eq!(text(&s), format!("{line}\n"));
        assert!(s.doc.body.iter().all(|b| b.as_para().is_some_and(|p| p.props.borders.is_none())), "{line}");
    }
}

#[test]
fn no_sentence_begins_after_the_abbreviations_of_a_paper() {
    for typed in ["Smith et al. found it", "See Brown, ed. for more", "Brown and Hill, eds. have it", "We asked prof. smith to come"] {
        let mut s = all_on("");
        typ(&mut s, typed);
        assert_eq!(text(&s), typed);
    }
}

/// Somebody takes the capital away with Backspace and types the word small: that is what they want, also when
/// nothing is learned from it.
#[test]
fn a_word_made_small_again_stays_small() {
    for learns in [true, false] {
        for (before, word) in [("", "hello"), ("There. ", "world"), ("Really! ", "yes"), ("One\n", "two")] {
            for end in [" ", ".", "\n"] {
                let mut s = all_on("");
                run(&mut s, "tools.autocorrect", json!({"autoAddFirstLetter": learns}));
                typ(&mut s, before);
                let mut capital = word.to_string();
                capital[..1].make_ascii_uppercase();
                typ(&mut s, &format!("{word}{end}"));
                let what = format!("{before:?} {word:?} {end:?}, learns {learns}");
                assert_eq!(text(&s), format!("{before}{capital}{end}"), "{what}: control");
                // Twice: it isn't corrected the second time either.
                for _ in 0..2 {
                    typ(&mut s, &"\u{8}".repeat(word.len() + 1));
                    typ(&mut s, &format!("{word}{end}"));
                    assert_eq!(text(&s), format!("{before}{word}{end}"), "{what}");
                }
                // Another key after it is no new word.
                typ(&mut s, "\u{8},");
                assert_eq!(text(&s), format!("{before}{word},"), "{what}: a comma instead");
            }
        }
    }
    // Another word in its place, and the next sentence, begin with a capital as ever.
    let mut s = all_on("");
    run(&mut s, "tools.autocorrect", json!({"autoAddFirstLetter": false}));
    typ(&mut s, "hello \u{8}\u{8}\u{8}\u{8}\u{8}\u{8}good day. now ");
    assert_eq!(text(&s), "Good day. Now ");
    // Only the end of the word was taken away: its capital was left there.
    let mut s = all_on("");
    typ(&mut s, "helo \u{8}\u{8}lo ");
    assert_eq!(text(&s), "Hello ");
}

#[test]
fn degrees_keep_their_two_capitals() {
    for degree in [
        "MSc", "BSc", "DSc", "MSci", "PhD", "DPhil", "MPhil", "MPhys", "MChem", "MMath", "MBiol", "MGeol", "MEng", "BEng", "DEng", "MEd", "BEd", "MRes",
        "MArch", "BArch", "MPharm", "BPharm", "DPharm", "MPsych", "DPsych", "MMus", "BMus", "DMus", "MLitt", "BLitt", "DLitt", "MStat", "MComp", "MTh",
        "BTh", "DTh", "MTheol", "MSt", "MCh", "BCh", "MAs", "BAs", "LLB", "LLM", "LLD", "MBA", "MBChB", "EdD", "DClinPsy", "MSW", "PGCE",
    ] {
        for end in [" ", ".", ",", "\n"] {
            let mut s = all_on("");
            typ(&mut s, &format!("A {degree}{end}"));
            assert_eq!(text(&s), format!("A {degree}{end}"));
        }
    }
    let mut s = all_on("");
    typ(&mut s, "THe WOrd ");
    assert_eq!(text(&s), "The Word ", "control");
}

/// Only the word just typed: two hyphens further back stay as they are, whoever left them there.
#[test]
fn two_hyphens_further_back_are_left_alone() {
    let mut s = all_on("The old foo--bar here");
    typ(&mut s, " and new ");
    assert_eq!(text(&s), "The old foo--bar here and new ");
    let mut s = all_on("");
    typ(&mut s, "a--b ");
    assert_eq!(text(&s), "A\u{2014}b ");
    run(&mut s, "edit.undo", json!({}));
    let back = text(&s);
    assert!(back.contains("--"), "{back}");
    typ(&mut s, "c ");
    assert_eq!(text(&s), format!("{back}c "), "after Undo it stays");
    let mut s = all_on("Red a--b");
    run(&mut s, "tools.autocorrect", json!({"doubleSpacePeriod": false}));
    typ(&mut s, " ");
    run(&mut s, "edit.undo", json!({}));
    typ(&mut s, " c ");
    assert_eq!(text(&s), "Red a--b  c ", "nor by a second space");
    // All of the word just typed, and hyphens with nothing after them yet.
    for (typed, want) in [("the dog--big--ran ", "The dog\u{2014}big\u{2014}ran "), ("wait-- what ", "Wait\u{2014} what "), ("git --all ", "Git --all ")] {
        let mut s = all_on("");
        typ(&mut s, typed);
        assert_eq!(text(&s), want);
    }
}

/// Alice suggested a word; Bob, who suggests too, types behind it. It is hers, so it isn't corrected.
#[test]
fn while_suggesting_somebody_elses_insertion_is_left_alone() {
    for (word, own) in [("teh", "the "), ("(c)", "© "), ("a--b", "a\u{2014}b "), ("1st", "1st "), ("x *bold*", "x bold ")] {
        let mut s = suggesting("Old ");
        s.author = "Alice".into();
        typ(&mut s, word);
        let hers = page(&s);
        s.author = "Bob".into();
        typ(&mut s, " ");
        assert_eq!(text(&s), format!("Old {word} "), "{word}");
        run(&mut s, "text.backspace", json!({}));
        assert_eq!(page(&s), hers, "{word}: nothing of hers changed");
        let mut s = suggesting("Old ");
        typ(&mut s, &format!("{word} "));
        assert_eq!(text(&s), format!("Old {own}"), "{word}: control, his own is corrected");
    }
}

/// While suggesting, "--" typed against words that were there: only the hyphens are his, and only they change.
#[test]
fn while_suggesting_hyphens_against_old_words_become_a_dash() {
    for (old, typed, want) in [("Old", "--new ", "Old\u{2014}new "), ("Old ", "-- new ", "Old \u{2013} new "), ("Old ", "- new ", "Old \u{2013} new ")] {
        let mut s = suggesting(old);
        typ(&mut s, typed);
        assert_eq!(text(&s), want);
        assert_eq!(refused(s)[0].0, old, "{typed:?} refused: the dash goes too");
    }
    // The hyphens were there; the word behind them is his.
    let mut s = suggesting("Old--");
    typ(&mut s, "new ");
    assert_eq!(text(&s), "Old--new ");
    assert_eq!(refused(s)[0].0, "Old--");
}

/// Every link of the first paragraph: its text and where it goes. Touching pieces with one target are one link,
/// as for the program (`own_links.rs`) and for whoever clicks it: a suggested address is a piece for each second.
fn links(s: &Session) -> Vec<(String, String)> {
    let p = s.doc.body[0].as_para().unwrap();
    let mut out: Vec<(usize, (String, String))> = Vec::new();
    for (r, c) in p.run_ranges() {
        let Some(to) = &c.link else { continue };
        match out.last_mut() {
            Some((end, (text, goes))) if *end == r.start && goes == to => {
                text.push_str(&p.text[r.clone()]);
                *end = r.end;
            }
            _ => out.push((r.end, (p.text[r].to_string(), to.clone()))),
        }
    }
    out.into_iter().map(|(_, l)| l).collect()
}

fn link(text: &str, to: &str) -> (String, String) {
    (text.to_string(), to.to_string())
}

/// A page with `text` on it, written by somebody else when `suggest`; whoever types now suggests, or doesn't.
fn page_with(text: &str, suggest: bool) -> Session {
    match suggest {
        true => suggesting(text),
        false => all_on(text),
    }
}

/// Typing on behind a finished address must not build its link again from other letters.
#[test]
fn a_finished_address_keeps_its_target_when_typed_on() {
    for suggest in [false, true] {
        let mut s = page_with("See ", suggest);
        typ(&mut s, "https://a.org/foo--bar ");
        let whole = [link("https://a.org/foo--bar", "https://a.org/foo--bar")];
        assert_eq!((text(&s).as_str(), links(&s)), ("See https://a.org/foo--bar ", whole.to_vec()), "suggesting: {suggest}");
        typ(&mut s, "\u{8}. ");
        assert_eq!((text(&s).as_str(), links(&s)), ("See https://a.org/foo--bar. ", whole.to_vec()), "suggesting: {suggest}");
    }
}

/// With links switched off the letters are the only copy of the address.
#[test]
fn an_address_without_a_link_stays_as_typed() {
    for suggest in [false, true] {
        for word in [
            "https://a.org/foo--bar",
            "HTTP://a.org/foo--bar",
            "Www.a.org/foo--bar",
            "(https://a.org/foo--bar)",
            "https://a.org/x:)",
            "https://a.org/wait...",
            "https://a.org/(_foo_",
            "jane--doe@example.org",
            "<jane--doe@example.org>,",
            "jane@example.org...",
        ] {
            for key in [" ", "\n"] {
                let mut s = page_with("See ", suggest);
                run(&mut s, "tools.autocorrect", json!({"links": false}));
                typ(&mut s, &format!("{word}{key}"));
                assert_eq!(text(&s).trim_end(), format!("See {word}"), "{key:?}, suggesting: {suggest}");
                assert_eq!(links(&s), []);
            }
        }
        // Words that only look a little like one are corrected as ever.
        for (word, want) in [("foo--@bar", "foo\u{2014}@bar"), ("me@home...", "me@home\u{2026}"), ("me@home..so--on", "me@home..so\u{2014}on"), ("wwwa--b", "wwwa\u{2014}b")] {
            let mut s = page_with("See ", suggest);
            typ(&mut s, &format!("{word} "));
            assert_eq!(text(&s), format!("See {want} "), "control, suggesting: {suggest}");
        }
    }
}

#[test]
fn an_address_links_to_what_was_typed() {
    for suggest in [false, true] {
        for key in [" ", "\n"] {
            let mut s = page_with("See ", suggest);
            typ(&mut s, &format!("https://a.org/wait...{key}"));
            assert_eq!(text(&s).trim_end(), "See https://a.org/wait...", "{key:?}, suggesting: {suggest}");
            assert_eq!(links(&s), [link("https://a.org/wait", "https://a.org/wait")], "{key:?}, suggesting: {suggest}");
        }
        // One's own abbreviation is for words, not for an address that is the same.
        let mut s = page_with("See ", suggest);
        run(&mut s, "tools.autocorrect", json!({"add": {"from": "www.a.org", "to": "our page"}}));
        typ(&mut s, "www.a.org ");
        assert_eq!((text(&s).as_str(), links(&s)), ("See www.a.org ", vec![link("www.a.org", "http://www.a.org")]), "suggesting: {suggest}");
    }
}

/// A link that is there already goes where its maker sent it, whatever its text says.
#[test]
fn a_word_that_holds_a_link_is_left_alone() {
    for shown in ["https://a.org/one", "www.a.org/one", "teh", "a--b", "wait...", "*bold*", "monday"] {
        for keys in [" ", ". ", "\n"] {
            for suggest in [false, true] {
                let mut s = all_on("See ");
                run(&mut s, "insert.link", json!({"url": "https://b.org/two", "text": shown}));
                if suggest {
                    s.author = "Bob".into();
                    run(&mut s, "review.trackChanges", json!({"value": true}));
                }
                run(&mut s, "caret.docEnd", json!({}));
                let there = links(&s);
                assert_eq!(there, [link(shown, "https://b.org/two")], "control");
                typ(&mut s, keys);
                assert_eq!(links(&s), there, "{shown:?} and {keys:?}, suggesting: {suggest}");
                assert_eq!(text(&s).trim_end(), format!("See {shown}{}", keys.trim_end()), "{keys:?}, suggesting: {suggest}");
            }
        }
        // His own link, made while he suggests.
        let mut s = suggesting("See ");
        run(&mut s, "insert.link", json!({"url": "https://b.org/two", "text": shown}));
        run(&mut s, "caret.docEnd", json!({}));
        typ(&mut s, " ");
        assert_eq!((text(&s), links(&s)), (format!("See {shown} "), vec![link(shown, "https://b.org/two")]), "his own suggestion");
    }
    // The dash of a linked "red - blue" belongs to the link too.
    for shown in ["red - blue", "red -- blue"] {
        let mut s = all_on("See ");
        run(&mut s, "insert.link", json!({"url": "https://b.org/two", "text": shown}));
        run(&mut s, "caret.docEnd", json!({}));
        typ(&mut s, " ");
        assert_eq!(links(&s), [link(shown, "https://b.org/two")]);
    }
}

/// After Undo a second space is no reason to make the dash again.
#[test]
fn an_undone_dash_stays_undone() {
    for (typed, want) in [("red - blue ", "Red \u{2013} blue "), ("red -- blue ", "Red \u{2013} blue ")] {
        for suggest in [false, true] {
            let mut s = page_with("", suggest);
            run(&mut s, "tools.autocorrect", json!({"doubleSpacePeriod": false}));
            typ(&mut s, typed);
            assert_eq!(text(&s), want, "control");
            run(&mut s, "edit.undo", json!({}));
            let back = text(&s);
            assert!(back.contains('-'), "{back}");
            typ(&mut s, " ");
            assert_eq!(text(&s), format!("{back} "), "suggesting: {suggest}");
        }
    }
}

/// A dash made while suggesting: accepted it stays, and it goes with the words when each suggestion is refused by itself.
#[test]
fn a_suggested_dash_is_accepted_or_refused_with_its_words() {
    for (old, typed, want) in [("Old", "--new ", "Old\u{2014}new "), ("Old ", "-- new ", "Old \u{2013} new "), ("Old ", "- new ", "Old \u{2013} new ")] {
        let mut s = suggesting(old);
        typ(&mut s, typed);
        run(&mut s, "review.acceptAll", json!({}));
        assert_eq!(refused(s)[0].0, want, "accepted, nothing is left to refuse");

        let mut s = suggesting(old);
        typ(&mut s, typed);
        // One command for each second of typing, however many there are.
        while s.run("review.trackedSuggestions", &json!({})).is_ok_and(|v| v.as_array().is_some_and(|all| !all.is_empty())) {
            let before = text(&s);
            run(&mut s, "caret.docStart", json!({}));
            run(&mut s, "review.nextChange", json!({}));
            run(&mut s, "review.reject", json!({}));
            assert_ne!(text(&s), before, "{typed:?}: each refusal takes something away");
        }
        assert_eq!(text(&s), old, "{typed:?}: refused one by one");
        assert_eq!(refused(s)[0].0, old);

        // The button Reject takes the whole suggestion, however long the typing took.
        let mut s = suggesting(old);
        typ(&mut s, typed);
        run(&mut s, "caret.docStart", json!({}));
        run(&mut s, "review.nextChange", json!({}));
        run(&mut s, "review.reject", json!({"group": true}));
        assert_eq!(text(&s), old, "{typed:?}: refused at once");
        assert_eq!(refused(s)[0].0, old);
    }
}

/// Bob's hyphens directly against Alice's suggestion: his become a dash, hers stays, and each goes by itself.
#[test]
fn a_suggested_dash_against_somebody_elses_suggestion() {
    let mut s = suggesting("Old ");
    s.author = "Alice".into();
    typ(&mut s, "hers");
    s.author = "Bob".into();
    typ(&mut s, "--his ");
    assert_eq!(text(&s), "Old hers\u{2014}his ");
    let p = s.doc.body[0].as_para().unwrap();
    let who = |t: &str| p.props_of_char(p.text.find(t).unwrap()).ins.map(|i| s.doc.revisions[i as usize].author.clone());
    assert_eq!((who("hers").as_deref(), who("\u{2014}").as_deref(), who("his").as_deref()), (Some("Alice"), Some("Bob"), Some("Bob")));
    // Her hyphens and his word: hers to change, not his.
    let mut s = suggesting("Old ");
    s.author = "Alice".into();
    typ(&mut s, "hers--");
    s.author = "Bob".into();
    typ(&mut s, "his ");
    assert_eq!(text(&s), "Old hers--his ");
}

/// Every link on the page goes where its words say, and there are `n` of them.
fn honest(s: &Session, n: usize, what: &str) {
    let all = links(s);
    assert_eq!(all.len(), n, "{what}: {all:?}");
    for (says, goes) in &all {
        let want = if says.starts_with("www.") { format!("http://{says}") } else { says.clone() };
        assert_eq!(goes, &want, "{what}");
    }
}

fn own(says: &str) -> (String, String) {
    link(says, says)
}

/// The caret goes `off` bytes into the first paragraph; with `to` that far is selected.
fn go(s: &mut Session, off: usize, to: usize) {
    run(s, "select.range", json!({"anchor": {"block": 0, "off": off}, "focus": {"block": 0, "off": to}}));
}

/// An address that is put right after it became a link: the link goes where it now says.
#[test]
fn a_link_follows_the_letters_of_its_address() {
    for suggest in [false, true] {
        for (keys, want, linked) in [
            ("https://a.org/morx \u{8}\u{8}e ", "https://a.org/more ", "https://a.org/more"),
            ("https://a.org/one/two \u{8}\u{8}\u{8}\u{8} ", "https://a.org/one/ ", "https://a.org/one/"),
            ("https://a.org \u{8}/more ", "https://a.org/more ", "https://a.org/more"),
            ("https://a.org/morx \u{8}\u{8}", "https://a.org/mor", "https://a.org/mor"),
            ("https://a.org/morx \u{8}\u{8}e, ", "https://a.org/more, ", "https://a.org/more"),
            ("https://a.org/morx \u{8}\u{8}e\n", "https://a.org/more\n", "https://a.org/more"),
        ] {
            let mut s = page_with("See ", suggest);
            typ(&mut s, keys);
            assert_eq!(text(&s), format!("See {want}"), "{keys:?}, suggesting: {suggest}");
            assert_eq!(links(&s), [own(linked)], "{keys:?}, suggesting: {suggest}");
        }
        let mut s = page_with("See ", suggest);
        typ(&mut s, "www.a.org/morx \u{8}\u{8}e ");
        assert_eq!(links(&s), [link("www.a.org/more", "http://www.a.org/more")]);
        // Nothing left that is an address: no link either.
        let mut s = page_with("See ", suggest);
        typ(&mut s, "https://a.org \u{8}\u{8}\u{8}\u{8}\u{8}\u{8}");
        assert_eq!((text(&s).as_str(), links(&s)), ("See https://", vec![]), "suggesting: {suggest}");
    }
}

/// Every way to change the middle of an address, from "See https://a.org/one/two now".
#[test]
fn a_link_follows_a_change_in_the_middle() {
    type Edit = (&'static str, usize, usize, &'static str, serde_json::Value, &'static str, usize);
    let edits: &[Edit] = &[
        ("Backspace", 20, 20, "text.backspace", json!({}), "See https://a.org/oe/two now", 1),
        ("Delete", 19, 19, "text.delete", json!({}), "See https://a.org/oe/two now", 1),
        ("a letter", 19, 19, "text.insert", json!({"text": "X"}), "See https://a.org/oXne/two now", 1),
        ("a letter over letters", 19, 21, "text.insert", json!({"text": "X"}), "See https://a.org/oX/two now", 1),
        ("Cut", 22, 25, "edit.cut", json!({}), "See https://a.org/one/ now", 1),
        ("a paste over letters", 18, 21, "edit.paste", json!({"text": "XY"}), "See https://a.org/XY/two now", 1),
        ("a paste", 19, 19, "edit.paste", json!({"text": "XY"}), "See https://a.org/oXYne/two now", 1),
        ("Replace", 0, 0, "edit.replaceAll", json!({"text": "one", "with": "three"}), "See https://a.org/three/two now", 1),
        ("a space", 19, 19, "text.insert", json!({"text": " "}), "See https://a.org/o ne/two now", 1),
        ("Enter", 19, 19, "text.newParagraph", json!({}), "See https://a.org/o\nne/two now", 1),
        ("the beginning gone", 4, 12, "text.delete", json!({}), "See a.org/one/two now", 0),
    ];
    for (what, from, to, id, v, want, n) in edits {
        for suggest in [false, true] {
            let mut s = page_with("", suggest);
            typ(&mut s, "See https://a.org/one/two now");
            assert_eq!(links(&s), [own("https://a.org/one/two")], "control");
            go(&mut s, *from, *to);
            run(&mut s, id, v.clone());
            assert_eq!(text(&s), *want, "{what}, suggesting: {suggest}");
            honest(&s, *n, what);
            // The whole address is the link, not a part of it.
            let address = want.split_whitespace().nth(1).filter(|_| *n > 0);
            assert_eq!(links(&s).first().map(|(says, _)| says.as_str()), address, "{what}, suggesting: {suggest}");
            let rest = s.doc.body.get(1).and_then(|b| b.as_para());
            assert!(rest.is_none_or(|p| p.run_ranges().all(|(_, c)| c.link.is_none())), "{what}: what went to a new line is no address");
            run(&mut s, "edit.undo", json!({}));
            assert_eq!((text(&s).as_str(), links(&s)), ("See https://a.org/one/two now", vec![own("https://a.org/one/two")]), "{what}: one Undo");
            run(&mut s, "edit.redo", json!({}));
            assert_eq!(text(&s), *want, "{what}: Redo");
            honest(&s, *n, what);
        }
    }
}

/// Undo step by step: at no moment does a link go elsewhere than it says.
#[test]
fn undo_of_a_repaired_address_is_true_at_every_step() {
    for suggest in [false, true] {
        let mut s = page_with("See ", suggest);
        typ(&mut s, "https://a.org/morx \u{8}\u{8}e ");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!((text(&s).as_str(), links(&s)), ("See https://a.org/more ", vec![own("https://a.org/mor")]), "the link only");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!((text(&s).as_str(), links(&s)), ("See https://a.org/mor", vec![own("https://a.org/mor")]), "then what was typed");
        while s.undo_depth() > 0 {
            run(&mut s, "edit.undo", json!({}));
            honest(&s, links(&s).len(), "Undo");
        }
        // (Switching Track Changes on is a step too, one that doesn't show on the page.)
        while s.redo() {
            honest(&s, links(&s).len(), "Redo");
        }
        assert_eq!((text(&s).as_str(), links(&s)), ("See https://a.org/more ", vec![own("https://a.org/more")]));
    }
}

/// A link that goes elsewhere than its words say was made so by somebody: no edit changes where it goes.
#[test]
fn a_link_to_another_page_never_gets_another_target() {
    for (says, goes) in [
        ("https://a.org/one", "https://b.org/two"),
        ("https://a.org/one", "https://a.org/one/two"),
        ("https://a.org/one/two", "https://a.org/one"),
        ("www.a.org/one", "https://www.a.org/one"),
        ("our page", "https://a.org/one"),
    ] {
        for suggest in [false, true] {
            let made = || {
                let mut s = page_with("See ", suggest);
                run(&mut s, "insert.link", json!({"url": goes, "text": says}));
                run(&mut s, "caret.docEnd", json!({}));
                s
            };
            let end = 4 + says.len();
            for (keys, off) in [("\u{8}", end), ("\u{8}e ", end), ("/more ", end), (" ", end), ("X", end - 2), ("\u{8}", end - 2)] {
                let mut s = made();
                go(&mut s, off, off);
                typ(&mut s, keys);
                assert!(links(&s).iter().all(|(_, to)| to == goes) && !links(&s).is_empty(), "{says} and {keys:?}, suggesting: {suggest}: {:?}", links(&s));
            }
        }
    }
    // A new text for a link in the Link window is a choice too, not a repair of the address.
    let mut s = all_on("See ");
    typ(&mut s, "https://a.org/one ");
    go(&mut s, 4, 21);
    run(&mut s, "insert.link", json!({"url": "https://a.org/one", "text": "our page"}));
    assert_eq!(links(&s), [link("our page", "https://a.org/one")]);
    // Also when the choice comes back with Undo and Redo.
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(links(&s), [own("https://a.org/one")]);
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(links(&s), [link("our page", "https://a.org/one")]);
    // One command that changes both kinds of link to the same page: it isn't clear which is which, so both stay.
    typ(&mut s, " https://a.org/one ");
    run(&mut s, "edit.replaceAll", json!({"text": "o", "with": "0"}));
    assert!(links(&s).iter().all(|(_, to)| to == "https://a.org/one"), "{:?}", links(&s));
}

/// Suggesting: the Link window gives an address a title. Accepted, the title keeps the link; refused, the address does.
#[test]
fn a_title_suggested_for_an_address_keeps_its_link() {
    for title in ["our page", "a.org/one", "one"] {
        for (decide, want) in [("review.acceptAll", title), ("review.rejectAll", "https://a.org/one")] {
            let mut s = all_on("");
            typ(&mut s, "See https://a.org/one now");
            run(&mut s, "review.trackChanges", json!({"value": true}));
            go(&mut s, 4, 21);
            run(&mut s, "insert.link", json!({"url": "https://a.org/one", "text": title}));
            run(&mut s, decide, json!({}));
            assert_eq!((text(&s), links(&s)), (format!("See {want} now"), vec![link(want, "https://a.org/one")]), "{decide}");
        }
    }
    // Letters suggested away are another matter: what is left is no address, and no link.
    let mut s = all_on("");
    typ(&mut s, "See https://a.org/one now");
    run(&mut s, "review.trackChanges", json!({"value": true}));
    s.author = "Bob".into();
    go(&mut s, 4, 12);
    run(&mut s, "text.delete", json!({}));
    run(&mut s, "review.acceptAll", json!({}));
    assert_eq!((text(&s).as_str(), links(&s)), ("See a.org/one now", vec![]));
}

/// A titled link pasted over the bare address of the same page keeps its link.
#[test]
fn a_titled_link_pasted_over_its_address_keeps_its_link() {
    for title in ["our page", "a.org/one", "https://a.org/one in full"] {
        for suggest in [false, true] {
            let mut s = page_with("", suggest);
            typ(&mut s, "See https://a.org/one now");
            go(&mut s, 4, 21);
            run(&mut s, "edit.paste", json!({"html": format!("<a href=\"https://a.org/one\">{title}</a>")}));
            assert_eq!((text(&s), links(&s)), (format!("See {title} now"), vec![link(title, "https://a.org/one")]), "suggesting: {suggest}");
        }
    }
}

/// A title that is an address itself, only shorter, or a part of one.
const SHORT: [&str; 3] = ["https://a.org", "www.a.org/one", "a.org/one"];
const LONG: &str = "https://a.org/one?id=5";

/// Somebody types [`LONG`], as a suggestion or not, and then a title for it is suggested in the Link window.
fn titled(title: &str, hers_is_a_suggestion: bool) -> Session {
    let mut s = page_with("", hers_is_a_suggestion);
    s.author = "Alice".into();
    typ(&mut s, &format!("See {LONG} now"));
    run(&mut s, "review.trackChanges", json!({"value": true}));
    s.author = "Bob".into();
    go(&mut s, 4, 4 + LONG.len());
    run(&mut s, "insert.link", json!({"url": LONG, "text": title}));
    s
}

/// Every link still leads to [`LONG`], and there is one.
fn leads_on(s: &Session, what: &str) {
    assert!(!links(s).is_empty() && links(s).iter().all(|(_, to)| to == LONG), "{what}: {:?}", links(s));
}

/// A shorter address suggested as the title of a longer one keeps the page that was chosen, however it is decided.
#[test]
fn a_shorter_address_as_a_title_keeps_the_chosen_page() {
    for title in SHORT {
        for hers in [false, true] {
            let what = format!("{title}, hers a suggestion: {hers}");
            let mut s = titled(title, hers);
            leads_on(&s, &what);
            run(&mut s, "review.acceptAll", json!({}));
            assert_eq!((text(&s), links(&s)), (format!("See {title} now"), vec![link(title, LONG)]), "accepted, {what}");
            if !hers {
                let mut s = titled(title, hers);
                run(&mut s, "review.rejectAll", json!({}));
                assert_eq!((text(&s), links(&s)), (format!("See {LONG} now"), vec![own(LONG)]), "refused, {what}");
            }
            // One by one, the first or the second suggestion first. (The title accepted and the striking out refused
            // leaves both glued together, "https://a.orghttps://a.org/one": a known limit, that link follows its letters.)
            for second_first in [false, true] {
                for (decide, want) in [("accept", title), ("reject", LONG)] {
                    if hers {
                        continue;
                    }
                    let mut s = titled(title, hers);
                    for skip in [second_first, false] {
                        run(&mut s, "caret.docStart", json!({}));
                        for _ in 0..=usize::from(skip) {
                            run(&mut s, "review.nextChange", json!({}));
                        }
                        run(&mut s, &format!("review.{decide}"), json!({}));
                        leads_on(&s, &format!("{decide}, second first: {second_first}, {what}"));
                    }
                    assert_eq!((text(&s), links(&s)), (format!("See {want} now"), vec![link(want, LONG)]), "{decide}, second first: {second_first}, {what}");
                }
            }
            // A letter typed in the title that isn't decided yet, with Suggesting off again.
            let mut s = titled(title, hers);
            run(&mut s, "review.trackChanges", json!({"value": false}));
            // The title stands in front of the address that is struck out.
            let para = s.doc.body[0].as_para().unwrap();
            let there = para.run_ranges().find(|(_, c)| c.link.is_some() && c.del.is_none()).map(|(r, _)| r).unwrap();
            assert_eq!(&para.text[there.clone()], title, "control");
            let at = there.end - 1;
            go(&mut s, at, at);
            typ(&mut s, "x");
            leads_on(&s, &format!("a letter in the title, {what}"));
        }
    }
}

/// A link with a shorter address as its title, pasted over the bare address, keeps the page that was chosen.
#[test]
fn a_shorter_address_pasted_as_a_title_keeps_the_chosen_page() {
    for title in SHORT {
        for suggest in [false, true] {
            let html = json!({"html": format!("<a href=\"{LONG}\">{title}</a>")});
            let mut s = page_with("", suggest);
            typ(&mut s, &format!("See {LONG} now"));
            go(&mut s, 4, 4 + LONG.len());
            run(&mut s, "edit.paste", html.clone());
            assert_eq!((text(&s), links(&s)), (format!("See {title} now"), vec![link(title, LONG)]), "suggesting: {suggest}");
        }
        // Over somebody else's address, while Suggesting.
        let mut s = all_on("");
        typ(&mut s, &format!("See {LONG} now"));
        s.author = "Bob".into();
        run(&mut s, "review.trackChanges", json!({"value": true}));
        go(&mut s, 4, 4 + LONG.len());
        run(&mut s, "edit.paste", json!({"html": format!("<a href=\"{LONG}\">{title}</a>")}));
        leads_on(&s, title);
        run(&mut s, "review.acceptAll", json!({}));
        assert_eq!((text(&s), links(&s)), (format!("See {title} now"), vec![link(title, LONG)]), "accepted");
    }
}

/// Capitals change how an address looks, not where it goes.
#[test]
fn capitals_leave_the_target_of_an_address() {
    let mut s = all_on("");
    typ(&mut s, "See https://a.org/one now");
    go(&mut s, 4, 21);
    run(&mut s, "format.changeCase", json!({"mode": "upper"}));
    assert_eq!(links(&s), [link("HTTPS://A.ORG/ONE", "https://a.org/one")]);
}

/// Behind a link, letters join it only when a space or Enter has ended the address.
#[test]
fn a_link_grows_only_when_the_address_is_finished() {
    let mut s = all_on("See ");
    typ(&mut s, "https://a.org/one \u{8}/x,");
    assert_eq!((text(&s).as_str(), links(&s)), ("See https://a.org/one/x,", vec![own("https://a.org/one")]));
    typ(&mut s, "y ");
    assert_eq!(links(&s), [own("https://a.org/one/x,y")]);
}

/// A note or a picture put into an address ends it, and an address in a footnote follows its letters too.
#[test]
fn a_footnote_in_an_address_and_an_address_in_a_footnote() {
    let mut s = all_on("");
    typ(&mut s, "See https://a.org/one now");
    go(&mut s, 19, 19);
    run(&mut s, "references.footnote", json!({}));
    assert_eq!(links(&s), [own("https://a.org/o")], "{:?}", text(&s));
    let mut with_field = all_on("");
    typ(&mut with_field, "See https://a.org/one now");
    go(&mut with_field, 19, 19);
    run(&mut with_field, "insert.field", json!({"instr": "AUTHOR", "result": "Alice"}));
    assert_eq!(links(&with_field), [own("https://a.org/o")], "a field: {:?}", text(&with_field));
    let StoryRef::Part(note) = s.sel.focus.story else { panic!("the caret is in the note") };
    typ(&mut s, "https://a.org/morx \u{8}\u{8}");
    let p = s.doc.parts[&note].blocks[0].as_para().unwrap();
    let found: Vec<_> = p.run_ranges().filter_map(|(r, c)| c.link.clone().map(|to| (p.text[r].to_string(), to))).collect();
    assert_eq!(found, [own("https://a.org/mor")]);
}

/// Something else typed over a whole address is no address, and no link.
#[test]
fn a_new_word_over_a_whole_address_is_no_link() {
    let mut s = all_on("");
    typ(&mut s, "See https://a.org/one now");
    go(&mut s, 4, 21);
    typ(&mut s, "https");
    let first = s.doc.body[0].as_para().unwrap().props_of_char(4).link.clone();
    assert_eq!((text(&s).as_str(), first), ("See https now", None));
    // Suggested over somebody else's address: hers stays as it was, and the new word is plain.
    let mut s = all_on("");
    typ(&mut s, "See https://a.org/one now");
    s.author = "Bob".into();
    run(&mut s, "review.trackChanges", json!({"value": true}));
    go(&mut s, 4, 21);
    typ(&mut s, "x");
    assert_eq!(links(&s), [own("https://a.org/one")], "{:?}", text(&s));
    // Over the end of an address: at each letter the link goes where its words say, and the space takes in the rest.
    let mut s = all_on("");
    typ(&mut s, "See https://a.org/one/two");
    typ(&mut s, " \u{8}");
    go(&mut s, 22, 25);
    typ(&mut s, "three");
    assert_eq!(links(&s), [own("https://a.org/one/")]);
    typ(&mut s, " ");
    assert_eq!(links(&s), [own("https://a.org/one/three")]);
}

/// Two suggestions in one address, decided one after the other: at the end it goes where it says.
#[test]
fn suggestions_in_one_address_are_decided_one_by_one() {
    for (decide, want) in [("review.accept", "https://a.org/oXne/"), ("review.reject", "https://a.org/oXne/two")] {
        let mut s = all_on("See ");
        s.author = "Alice".into();
        typ(&mut s, "https://a.org/one/two ");
        run(&mut s, "review.trackChanges", json!({"value": true}));
        s.author = "Bob".into();
        go(&mut s, 22, 25);
        run(&mut s, "text.delete", json!({}));
        go(&mut s, 19, 19);
        typ(&mut s, "X");
        for command in ["review.accept", decide] {
            run(&mut s, "caret.docStart", json!({}));
            run(&mut s, "review.nextChange", json!({}));
            run(&mut s, command, json!({}));
        }
        assert_eq!((text(&s), links(&s)), (format!("See {want} "), vec![own(want)]), "{decide}");
    }
}

/// Links switched off: a link that is there follows its letters, but no new letters become part of it.
#[test]
fn with_links_off_a_link_still_says_where_it_goes() {
    for suggest in [false, true] {
        let mut s = page_with("See ", suggest);
        typ(&mut s, "https://a.org/morx ");
        run(&mut s, "tools.autocorrect", json!({"links": false}));
        typ(&mut s, "\u{8}\u{8}e ");
        assert_eq!((text(&s).as_str(), links(&s)), ("See https://a.org/more ", vec![own("https://a.org/mor")]), "suggesting: {suggest}");
    }
}

/// Bob suggests in an address that isn't his: it goes where it went until his suggestion is decided on.
#[test]
fn a_suggestion_in_somebody_elses_address_moves_its_link_when_accepted() {
    let address = "https://a.org/one/two";
    for hers_is_a_suggestion in [false, true] {
        for (from, to, id, v, accepted) in [
            (22, 25, "text.delete", json!({}), "https://a.org/one/"),
            (19, 19, "text.insert", json!({"text": "X"}), "https://a.org/oXne/two"),
            (19, 21, "text.insert", json!({"text": "X"}), "https://a.org/oX/two"),
        ] {
            let made = || {
                let mut s = if hers_is_a_suggestion { suggesting("See ") } else { all_on("See ") };
                s.author = "Alice".into();
                typ(&mut s, &format!("{address} "));
                run(&mut s, "review.trackChanges", json!({"value": true}));
                s.author = "Bob".into();
                go(&mut s, from, to);
                run(&mut s, id, v.clone());
                assert!(links(&s).iter().all(|(_, goes)| goes == address), "not decided yet: {:?}", links(&s));
                s
            };
            let mut s = made();
            run(&mut s, "review.acceptAll", json!({}));
            assert_eq!((text(&s), links(&s)), (format!("See {accepted} "), vec![own(accepted)]), "accepted, hers a suggestion: {hers_is_a_suggestion}");
            if !hers_is_a_suggestion {
                let mut s = made();
                run(&mut s, "review.rejectAll", json!({}));
                assert_eq!((text(&s), links(&s)), (format!("See {address} "), vec![own(address)]), "refused");
            }
        }
        // Typed right behind it: plain text, and her link stays as it is.
        let mut s = if hers_is_a_suggestion { suggesting("See ") } else { all_on("See ") };
        s.author = "Alice".into();
        typ(&mut s, address);
        run(&mut s, "text.newParagraph", json!({}));
        run(&mut s, "review.trackChanges", json!({"value": true}));
        s.author = "Bob".into();
        go(&mut s, 25, 25);
        typ(&mut s, "/more ");
        assert_eq!(links(&s), [own(address)]);
    }
}

/// Opening a document or typing elsewhere in it changes no link, also not in the same paragraph.
#[test]
fn links_of_a_document_change_only_by_an_edit_of_their_own_letters() {
    let mut made = all_on("");
    for (says, goes) in [("https://a.org/one", "https://a.org/one"), ("https://a.org/x", "https://b.org/y"), ("https://a.org/one", "https://a.org/old"), ("our page", "https://a.org/one")] {
        run(&mut made, "insert.link", json!({"url": goes, "text": says}));
        typ(&mut made, " and ");
    }
    let mut s = Session::new(made.doc.clone());
    let there = links(&s);
    assert_eq!(there.len(), 4, "{there:?}");
    run(&mut s, "caret.docEnd", json!({}));
    typ(&mut s, "more teh a--b \u{8}\u{8}\n");
    go(&mut s, 0, 0);
    typ(&mut s, "First ");
    assert_eq!(links(&s), there);
    // One letter of the first address: that link alone.
    go(&mut s, 23, 23);
    typ(&mut s, "\u{8}");
    let mut want = there;
    want[0] = own("https://a.org/on");
    assert_eq!(links(&s), want);
}

/// The same address twice: only the one that is edited changes.
#[test]
fn of_two_equal_addresses_only_the_edited_one_changes() {
    let mut s = all_on("");
    typ(&mut s, "See https://a.org/one or https://a.org/one ");
    go(&mut s, 21, 21);
    typ(&mut s, "\u{8}");
    assert_eq!(links(&s), [own("https://a.org/on"), own("https://a.org/one")]);
}

/// An address in a table cell follows its letters too.
#[test]
fn a_link_in_a_table_follows_its_letters() {
    let mut s = all_on("");
    run(&mut s, "insert.table", json!({"rows": 1, "cols": 1}));
    typ(&mut s, "https://a.org/morx \u{8}\u{8}");
    let mut found = Vec::new();
    for path in s.doc.para_paths(StoryRef::Body) {
        let p = s.doc.para(StoryRef::Body, &path).unwrap();
        found.extend(p.run_ranges().filter_map(|(r, c)| c.link.clone().map(|to| (p.text[r].to_string(), to))));
    }
    assert_eq!(found, [own("https://a.org/mor")]);
}

/// "www." and "https:" end a word before the address is whole: at the start of a sentence they get no capital.
#[test]
fn an_address_at_the_start_of_a_sentence_gets_no_capital() {
    for address in ["www.a.org", "https://a.org", "http://a.org/x"] {
        for before in ["", "One. "] {
            let mut s = all_on(before);
            typ(&mut s, &format!("{address} "));
            assert_eq!(text(&s), format!("{before}{address} "));
            assert_eq!(links(&s).len(), 1);
        }
    }
    let mut s = all_on("");
    typ(&mut s, "so. www https ");
    assert_eq!(text(&s), "So. Www https ", "control: words without the rest of an address");
}

/// The apostrophe of an address stays straight, typed at once or later; the quotes around it are curly.
#[test]
fn an_apostrophe_in_an_address_stays_straight() {
    for suggest in [false, true] {
        for on in [true, false] {
            for word in ["https://a.org/it's", "o'brien@a.org", "https://a.org/it's/bob's"] {
                let mut s = page_with("See ", suggest);
                run(&mut s, "tools.autocorrect", json!({"links": on}));
                typ(&mut s, &format!("{word} "));
                assert_eq!(text(&s), format!("See {word} "), "links: {on}, suggesting: {suggest}");
                honest(&s, usize::from(on && !word.contains('@')), word);
            }
        }
        let mut s = page_with("See ", suggest);
        typ(&mut s, "'https://a.org/one' \"www.a.org\" it's ");
        assert_eq!(text(&s), "See \u{2018}https://a.org/one\u{2019} \u{201C}www.a.org\u{201D} it\u{2019}s ");
        // Typed into the link later.
        let mut s = page_with("See ", suggest);
        typ(&mut s, "https://a.org/its ");
        go(&mut s, 20, 20);
        typ(&mut s, "'");
        assert_eq!((text(&s).as_str(), links(&s)), ("See https://a.org/it's ", vec![own("https://a.org/it's")]));
    }
    // Curly quotes switched off: a curly one was typed on purpose.
    let mut s = all_on("See ");
    run(&mut s, "tools.autocorrect", json!({"smartQuotes": false}));
    run(&mut s, "text.insert", json!({"text": "https://a.org/it\u{2019}s"}));
    typ(&mut s, " ");
    assert_eq!(text(&s), "See https://a.org/it\u{2019}s ");
}
