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

/// Every linked piece of the first paragraph: its text and where it goes.
fn links(s: &Session) -> Vec<(String, String)> {
    let p = s.doc.body[0].as_para().unwrap();
    p.run_ranges().filter_map(|(r, c)| c.link.clone().map(|to| (p.text[r].to_string(), to))).collect()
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
        for _ in 0..5 {
            run(&mut s, "caret.docStart", json!({}));
            // Nothing left to go to is an answer too.
            if s.run("review.nextChange", &json!({})).is_err() || s.run("review.reject", &json!({})).is_err() {
                break;
            }
        }
        assert_eq!(text(&s), old, "{typed:?}: refused one by one");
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
