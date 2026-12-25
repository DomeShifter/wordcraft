//! "Ignore" for one misspelt place (StarDocs 0072), as Word's Ignore Once: the word stays marked
//! everywhere else. Kept for the session, never saved.
//!
//! A place is the word with the word before it and the word after it in the checker's text
//! ([`super::proof_text`]), so it holds while the rest of the paragraph changes and while the
//! paragraph moves. A word standing alone in its paragraph (a table cell, a heading) has no
//! neighbours to tell it apart: there the paragraph itself ([`Paragraph::rev`]) counts too.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock};

use wordcraft_doc::Paragraph;
use wordcraft_proof::{Issue, IssueKind};

use super::proof::{ProofRun, unfiltered_issues};

/// Where a word is: the word before, the word after, and the paragraph for a word alone in it.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Place {
    before: String,
    after: String,
    alone_in: Option<u64>,
}

/// Word -> the places where it was ignored.
static IGNORED: RwLock<Option<HashMap<String, Vec<Place>>>> = RwLock::new(None);
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Changes whenever a place or a grammar finding was ignored. Ignoring only ever takes marks away
/// (and may uncover another one that shares some of the words).
pub fn ignored_once_generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

pub(super) fn ignored_something() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// Part of a word in any script: letters, digits, apostrophes, and the vowel signs, accents and
/// joiners that are no letters of their own. Spaces and punctuation are not.
fn in_word(c: char) -> bool {
    match c {
        '\'' | '\u{2019}' | '\u{200c}' | '\u{200d}' => true,
        // General and CJK punctuation, ¡ to ¿ (but not the letters among them), Hebrew and Arabic stops.
        '\u{2000}'..='\u{206f}' | '\u{3000}'..='\u{303f}' | '\u{60c}' | '\u{61b}' | '\u{61f}' | '\u{6d4}' | '\u{5be}' | '\u{964}' | '\u{965}' => false,
        '\u{a0}'..='\u{bf}' => c.is_alphanumeric(),
        c if c.is_ascii() => c.is_ascii_alphanumeric(),
        c => !c.is_whitespace() && !c.is_control() && c != wordcraft_doc::para::OBJ,
    }
}

/// The place of `text[r]` in a paragraph's proofing text.
fn place(text: &str, r: &Range<usize>, rev: u64) -> Option<(String, Place)> {
    let word = text.get(r.clone())?;
    let left = text.get(..r.start)?.trim_end_matches(|c| !in_word(c));
    let from = left.char_indices().rev().take_while(|(_, c)| in_word(*c)).last().map_or(left.len(), |(i, _)| i);
    let before = left.get(from..)?.to_string();
    let after: String = text.get(r.end..)?.trim_start_matches(|c| !in_word(c)).chars().take_while(|c| in_word(*c)).collect();
    let alone_in = (before.is_empty() && after.is_empty()).then_some(rev);
    Some((word.to_string(), Place { before, after, alone_in }))
}

fn add(text: &str, r: &Range<usize>, rev: u64) -> bool {
    let Some((word, place)) = place(text, r, rev).filter(|(w, _)| !w.is_empty()) else { return false };
    let mut ignored = IGNORED.write().unwrap_or_else(PoisonError::into_inner);
    let places = ignored.get_or_insert_default().entry(word).or_default();
    if places.contains(&place) {
        return false;
    }
    places.push(place);
    ignored_something();
    true
}

/// Leave the word at bytes `r` of the paragraph as it is, in this place only. False when the
/// place was ignored already.
pub fn ignore_once(p: &Paragraph, r: Range<usize>) -> bool {
    add(&super::proof_text(p), &r, p.rev)
}

/// Whether the word at bytes `r` has no other word in its paragraph: its place is then the
/// paragraph itself.
pub fn stands_alone(p: &Paragraph, r: &Range<usize>) -> bool {
    place(&super::proof_text(p), r, p.rev).is_some_and(|(_, at)| at.alone_in.is_some())
}

/// Takes the spelling issues of ignored places out of `issues` (of the proofing text `text`).
pub(super) fn drop_ignored(text: &str, rev: u64, issues: &mut Vec<Issue>) {
    let ignored = IGNORED.read().unwrap_or_else(PoisonError::into_inner);
    let Some(ignored) = ignored.as_ref() else { return };
    issues.retain(|i| i.kind != IssueKind::Spelling || !is_ignored(ignored, text, &(i.start..i.end), rev));
}

fn is_ignored(ignored: &HashMap<String, Vec<Place>>, text: &str, r: &Range<usize>, rev: u64) -> bool {
    text.get(r.clone())
        .and_then(|w| ignored.get(w))
        .is_some_and(|places| place(text, r, rev).is_some_and(|(_, at)| places.contains(&at)))
}

/// The ignored places of a paragraph, to carry over a correction in it ([`carry`]).
#[derive(Clone, Debug)]
pub struct IgnoredHere {
    /// The paragraph's own text (its offsets are the proofing text's).
    text: String,
    at: Vec<Range<usize>>,
}

/// Where in this paragraph a misspelt word is being ignored; `None` when nowhere.
pub fn ignored_here(p: &Paragraph, runs: &[ProofRun], spelling: &wordcraft_proof::Options) -> Option<IgnoredHere> {
    if IGNORED.read().unwrap_or_else(PoisonError::into_inner).is_none() {
        return None;
    }
    let text = super::proof_text(p);
    let issues = unfiltered_issues(p, &text, runs, spelling, false, false);
    let ignored = IGNORED.read().unwrap_or_else(PoisonError::into_inner);
    let ignored = ignored.as_ref()?;
    let at: Vec<Range<usize>> =
        issues.iter().map(|i| i.start..i.end).filter(|r| is_ignored(ignored, &text, r, p.rev)).collect();
    (!at.is_empty()).then(|| IgnoredHere { text: p.text.clone(), at })
}

/// After one correction in the paragraph `was` was read from: the words ignored in it stay
/// ignored though a neighbour changed. A word the correction itself touched does not.
pub fn carry(was: &IgnoredHere, now: &Paragraph) {
    let (old, new) = (was.text.as_bytes(), now.text.as_bytes());
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let most = old.len().min(new.len()) - head;
    let tail = old.iter().rev().zip(new.iter().rev()).take(most).take_while(|(a, b)| a == b).count();
    let text = super::proof_text(now);
    for r in &was.at {
        if r.end <= head {
            add(&text, r, now.rev);
        } else if r.start >= old.len() - tail {
            let to = |x: usize| x + new.len() - old.len();
            add(&text, &(to(r.start)..to(r.end)), now.rev);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wordcraft_doc::CharProps;

    fn para(text: &str) -> Paragraph {
        Paragraph::with_text(text, CharProps::default())
    }

    fn marks(p: &Paragraph) -> Vec<String> {
        let doc = wordcraft_doc::Document::new();
        let runs = super::super::proof_runs(&doc, p, None);
        super::super::paragraph_issues(p, &runs, &Default::default(), false, false)
            .iter()
            .filter_map(|i| p.text.get(i.start..i.end).map(str::to_string))
            .collect()
    }

    fn at(p: &Paragraph, word: &str) -> Range<usize> {
        let a = p.text.find(word).expect("the word is there");
        a..a + word.len()
    }

    /// Each test uses its own made-up word: the store is the whole process's.
    #[test]
    fn one_place_is_ignored_and_the_others_stay_marked() {
        let p = para("The qvorn sat. A qvorn ran.");
        assert_eq!(marks(&p), ["qvorn", "qvorn"]);
        let before = ignored_once_generation();
        assert!(ignore_once(&p, at(&p, "qvorn")));
        assert_ne!(ignored_once_generation(), before);
        assert_eq!(marks(&p), ["qvorn"], "the second one has other neighbours");
        assert!(!ignore_once(&p, at(&p, "qvorn")), "once is enough");
        assert_eq!(marks(&para("Well, the end. The qvorn sat down.")), Vec::<String>::new(), "it holds while the rest changes");
        assert_eq!(marks(&para("The qvorn ran.")), ["qvorn"]);
    }

    /// The neighbours are whole words in any script.
    #[test]
    fn neighbours_are_whole_words_in_other_scripts() {
        let at = |text: &str, word: &str| {
            let a = text.find(word).expect("the word is there");
            let (_, p) = place(text, &(a..a + word.len()), 1).expect("a place");
            (p.before, p.after)
        };
        let own = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(at("«Łódź» qvx, l\u{2019}été", "qvx"), own("Łódź", "l\u{2019}été"));
        assert_eq!(at("שלום qvx עולם", "qvx"), own("שלום", "עולם"));
        assert_eq!(at("हिन्दी qvx। में", "qvx"), own("हिन्दी", "में"), "vowel signs belong to their word");
        assert_eq!(at("e\u{301}te\u{301} qvx", "qvx"), own("e\u{301}te\u{301}", ""), "so do loose accents");
    }

    #[test]
    fn a_word_alone_is_ignored_in_its_own_paragraph_only() {
        let (a, b) = (para("Qvilt"), para("Qvilt"));
        assert!(stands_alone(&a, &(0..5)));
        ignore_once(&a, 0..5);
        assert!(marks(&a).is_empty());
        assert_eq!(marks(&b), ["Qvilt"], "the same word in another cell stays marked");
    }

    #[test]
    fn a_correction_beside_an_ignored_word_keeps_it_ignored() {
        let p = para("Dear Qvamp teh end, Qvamp.");
        ignore_once(&p, at(&p, "Qvamp"));
        assert_eq!(marks(&p), ["teh", "Qvamp"]);
        let runs = super::super::proof_runs(&wordcraft_doc::Document::new(), &p, None);
        let was = ignored_here(&p, &runs, &Default::default()).expect("one is ignored");
        let now = para("Dear Qvamp the end, Qvamp.");
        assert_eq!(marks(&now), ["Qvamp", "Qvamp"], "without carrying it over the mark is back");
        carry(&was, &now);
        assert_eq!(marks(&now), ["Qvamp"]);
        // A word before the ignored one: the place moves by the difference in length.
        let q = para("Teh big Qvolp.");
        ignore_once(&q, at(&q, "Qvolp"));
        let runs = super::super::proof_runs(&wordcraft_doc::Document::new(), &q, None);
        let was = ignored_here(&q, &runs, &Default::default()).expect("one is ignored");
        let now = para("Teh enormous Qvolp.");
        carry(&was, &now);
        assert_eq!(marks(&now), ["Teh"]);
    }
}
