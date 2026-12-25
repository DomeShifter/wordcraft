//! Grammar findings from a checker outside this crate (StarDocs 0019).
//!
//! The host application owns the checker, which may be slow, large, or run in another thread or
//! worker. Layout never waits for it: a paragraph whose text has no answer yet is laid out without
//! outside findings and its text is queued ([`take_external_grammar_requests`]); the host checks
//! it in its own time and hands the answer back ([`put_external_grammar`]). That moves the
//! generation ([`external_grammar_generation`]) and the text's own stamp, so only the paragraphs
//! with that text are laid out again. Off by default: nothing is queued or looked up.
//!
//! Answers are kept by the paragraph's proofing text ([`super::proof_text`]), so offsets are byte
//! offsets into that text and an unchanged paragraph is never asked about twice.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// How many answers are kept before the store starts again (a very long editing session).
const MAX_KNOWN: usize = 50_000;
/// How many texts may wait for the host at once; more are asked for again on a later layout.
const MAX_PENDING: usize = 10_000;

/// One finding of the outside checker: a byte range of the paragraph's proofing text, a message
/// for the context menu, and replacements for that range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalIssue {
    pub start: usize,
    pub end: usize,
    pub message: String,
    pub suggestions: Vec<String>,
}

#[derive(Default)]
struct Store {
    on: bool,
    generation: u64,
    /// Proofing-text hash -> (the generation the answer arrived in, its findings).
    known: HashMap<u64, (u64, Vec<ExternalIssue>)>,
    asked: HashSet<u64>,
    pending: Vec<String>,
    /// (flagged text, message) pairs the user chose to ignore this session (right-click > Ignore).
    ignored: HashSet<(String, String)>,
    /// How many answers have come in.
    answers: u64,
}

fn store() -> MutexGuard<'static, Store> {
    static S: OnceLock<Mutex<Store>> = OnceLock::new();
    S.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner())
}

fn key(text: &str) -> u64 {
    crate::cache::hash_of(&text)
}

/// Switches outside grammar findings on or off. Off forgets what is waiting; answers are kept.
pub fn set_external_grammar(on: bool) {
    let mut s = store();
    if s.on == on {
        return;
    }
    s.on = on;
    s.generation = s.generation.wrapping_add(1);
    if !on {
        s.pending.clear();
        s.asked.clear();
    }
}

/// Whether outside grammar findings are on.
pub fn external_grammar_enabled() -> bool {
    store().on
}

/// Changes whenever a paragraph's outside findings may have: switched on or off, an answer
/// arrived, or everything was forgotten. A layout made at another generation is out of date.
pub fn external_grammar_generation() -> u64 {
    store().generation
}

/// Up to `max` paragraph texts that layout met and has no answer for, oldest first. Each text is
/// handed out once; answer with [`put_external_grammar`] (an empty list when nothing is wrong).
pub fn take_external_grammar_requests(max: usize) -> Vec<String> {
    let mut s = store();
    let n = max.min(s.pending.len());
    s.pending.drain(..n).collect()
}

/// The outside checker's findings for `text` (exactly as it was handed out).
pub fn put_external_grammar(text: &str, issues: Vec<ExternalIssue>) {
    let mut s = store();
    if s.known.len() >= MAX_KNOWN {
        s.known.clear();
        s.asked.clear();
        s.generation = s.generation.wrapping_add(1);
    }
    let k = key(text);
    s.asked.remove(&k);
    s.answers = s.answers.wrapping_add(1);
    // An answer without findings (for a text that had none) changes nothing on screen: stamp 0,
    // as for an unknown text, and the generation stays, so nothing is laid out again for it.
    let changes = !issues.is_empty() || s.known.get(&k).is_some_and(|(_, old)| !old.is_empty());
    if changes {
        s.generation = s.generation.wrapping_add(1);
    }
    let stamp = if issues.is_empty() { 0 } else { s.generation };
    s.known.insert(k, (stamp, issues));
}

/// Hides every grammar finding (the host's or a built-in rule's) that flags exactly `flagged`
/// with `message`, for the rest of this session, as Word's "Ignore". Paragraphs with findings are
/// laid out again (their stamps move to the new generation).
pub fn ignore_external_grammar(flagged: &str, message: &str) {
    let mut s = store();
    if flagged.is_empty() || !s.ignored.insert((flagged.to_string(), message.to_string())) {
        return;
    }
    super::ignore_once::ignored_something();
    s.generation = s.generation.wrapping_add(1);
    let g = s.generation;
    for (stamp, issues) in s.known.values_mut() {
        if !issues.is_empty() {
            *stamp = g;
        }
    }
}

/// Whether a grammar finding on `text[start..end]` with `message` was ignored this session.
fn is_ignored(s: &Store, text: &str, start: usize, end: usize, message: &str) -> bool {
    !s.ignored.is_empty() && text.get(start..end).is_some_and(|f| s.ignored.contains(&(f.to_string(), message.to_string())))
}

/// Ignore for the grammar findings on exactly the bytes `r` of `text` (StarDocs 0072): each of
/// `own` (the paragraph's issues) and of the outside checker's, also one that isn't shown because
/// another is. What they say about these words is hidden for the rest of this session wherever it
/// is said; a finding that says something else about them is not.
pub(super) fn ignore_all_on(text: &str, r: &std::ops::Range<usize>, own: &[wordcraft_proof::Issue], outside: bool) {
    let Some(words) = text.get(r.clone()) else { return };
    let mut said: Vec<String> = own
        .iter()
        .filter(|i| i.kind == wordcraft_proof::IssueKind::Grammar && (i.start, i.end) == (r.start, r.end))
        .map(|i| i.message.clone())
        .collect();
    if outside {
        said.extend(lookup(text).into_iter().filter(|f| (f.start, f.end) == (r.start, r.end)).map(|f| f.message));
    }
    for message in said {
        ignore_external_grammar(words, &message);
    }
}

/// Takes the ignored grammar findings out (StarDocs 0072). Of several left on exactly the same
/// words only the first stays: they are one for the reader, and Ignore settles them together
/// ([`ignore_all_on`]). Findings on more or fewer words, and spelling, are not touched.
pub(super) fn settle(text: &str, issues: &mut Vec<wordcraft_proof::Issue>) {
    let s = store();
    let mut seen = HashSet::new();
    issues.retain(|i| {
        i.kind != wordcraft_proof::IssueKind::Grammar || (!is_ignored(&s, text, i.start, i.end, &i.message) && seen.insert((i.start, i.end)))
    });
}

/// What the store knows about a text (StarDocs 0072), by [`external_grammar_key`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternalAnswer {
    /// Answered; the number changes when its findings do (0: nothing found).
    Known(u64),
    /// Handed to the host, or waiting to be.
    Asked,
    /// Never met, or forgotten: looking at the paragraph's issues asks for it.
    Unknown,
}

/// The key a proofing text is kept under.
pub fn external_grammar_key(proof_text: &str) -> u64 {
    key(proof_text)
}

/// What is known about the text kept under `key`.
pub fn external_grammar_answer(key: u64) -> ExternalAnswer {
    let s = store();
    match s.known.get(&key) {
        Some((stamp, _)) => ExternalAnswer::Known(*stamp),
        None if s.asked.contains(&key) => ExternalAnswer::Asked,
        None => ExternalAnswer::Unknown,
    }
}

/// The host will not answer for `text` (it is no longer in the document). Met again, it is
/// asked for again.
pub fn forget_external_grammar_request(text: &str) {
    let mut s = store();
    s.asked.remove(&key(text));
    s.pending.retain(|t| t != text);
}

/// Rises with every answer, also one without findings (which leaves the generation alone).
pub fn external_grammar_answers() -> u64 {
    store().answers
}

/// Forgets every answer and everything waiting (the checker's rules or dialect changed).
pub fn clear_external_grammar() {
    let mut s = store();
    s.known.clear();
    s.asked.clear();
    s.pending.clear();
    s.generation = s.generation.wrapping_add(1);
}

/// For the paragraph cache key: 0 while off or unknown, else the generation the findings for
/// this text arrived in.
pub(crate) fn stamp(p: &wordcraft_doc::Paragraph) -> u64 {
    let s = store();
    if !s.on || s.known.is_empty() || p.text.trim().is_empty() {
        return 0;
    }
    s.known.get(&key(&super::proof_text(p))).map_or(0, |(stamp, _)| *stamp)
}

/// The findings known for `text`, ignored ones too ([`settle`]); a text met for the first time is queued for the host.
pub(super) fn lookup(text: &str) -> Vec<ExternalIssue> {
    let mut s = store();
    if !s.on {
        return Vec::new();
    }
    let k = key(text);
    if let Some((_, issues)) = s.known.get(&k) {
        return issues.clone();
    }
    if s.pending.len() < MAX_PENDING && s.asked.insert(k) {
        s.pending.push(text.to_string());
    }
    Vec::new()
}

/// `own` (the built-in checks' issues, in order) plus the outside findings for `text` that are
/// valid ranges on character boundaries and overlap none of `own`, in order. An ignored one of
/// `own` stands in nobody's way.
pub(super) fn merge(
    text: &str,
    mut own: Vec<wordcraft_proof::Issue>,
    lang: impl Fn(usize) -> wordcraft_proof::ProofLang,
) -> Vec<wordcraft_proof::Issue> {
    let found = lookup(text);
    if found.is_empty() {
        return own;
    }
    let taken: Vec<(usize, usize)> = {
        let s = store();
        let ignored = |i: &wordcraft_proof::Issue| i.kind == wordcraft_proof::IssueKind::Grammar && is_ignored(&s, text, i.start, i.end, &i.message);
        own.iter().filter(|i| !ignored(i)).map(|i| (i.start, i.end)).collect()
    };
    for f in found {
        let valid = f.start < f.end && f.end <= text.len() && text.is_char_boundary(f.start) && text.is_char_boundary(f.end);
        if !valid || taken.iter().any(|&(a, b)| a < f.end && f.start < b) {
            continue;
        }
        own.push(wordcraft_proof::Issue {
            start: f.start,
            end: f.end,
            kind: wordcraft_proof::IssueKind::Grammar,
            message: f.message,
            suggestions: f.suggestions,
            lang: lang(f.start),
        });
    }
    own.sort_by_key(|i| (i.start, i.end));
    own
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The store is process-wide: these tests take turns.
    fn turn() -> MutexGuard<'static, ()> {
        static T: Mutex<()> = Mutex::new(());
        let g = T.lock().unwrap_or_else(|e| e.into_inner());
        set_external_grammar(false);
        clear_external_grammar();
        g
    }

    fn issue(start: usize, end: usize) -> ExternalIssue {
        ExternalIssue { start, end, message: "Use were".into(), suggestions: vec!["were".into()] }
    }

    #[test]
    fn off_asks_nothing_and_finds_nothing() {
        let _t = turn();
        put_external_grammar("We was here.", vec![issue(3, 6)]);
        assert!(lookup("We was here.").is_empty());
        assert!(take_external_grammar_requests(10).is_empty());
    }

    #[test]
    fn a_text_is_asked_once_and_answered() {
        let _t = turn();
        set_external_grammar(true);
        assert!(lookup("We was here.").is_empty());
        assert!(lookup("We was here.").is_empty());
        assert_eq!(take_external_grammar_requests(10), vec!["We was here.".to_string()]);
        assert!(take_external_grammar_requests(10).is_empty());
        let before = external_grammar_generation();
        put_external_grammar("We was here.", vec![issue(3, 6)]);
        assert_ne!(external_grammar_generation(), before);
        assert_eq!(lookup("We was here."), vec![issue(3, 6)]);
        assert!(take_external_grammar_requests(10).is_empty(), "a known text is not asked again");
        set_external_grammar(false);
    }

    #[test]
    fn the_host_can_see_what_is_still_to_be_answered() {
        let _t = turn();
        set_external_grammar(true);
        let text = "He are late.";
        let k = external_grammar_key(text);
        assert_eq!(external_grammar_answer(k), ExternalAnswer::Unknown);
        lookup(text);
        assert_eq!(external_grammar_answer(k), ExternalAnswer::Asked);
        take_external_grammar_requests(10);
        assert_eq!(external_grammar_answer(k), ExternalAnswer::Asked, "handed out is not answered");
        // Dropped by the host, the text is asked for again when it is met again.
        forget_external_grammar_request(text);
        assert_eq!(external_grammar_answer(k), ExternalAnswer::Unknown);
        lookup(text);
        assert_eq!(take_external_grammar_requests(10), vec![text.to_string()]);
        let (answers, generation) = (external_grammar_answers(), external_grammar_generation());
        put_external_grammar(text, Vec::new());
        assert_eq!(external_grammar_answer(k), ExternalAnswer::Known(0));
        assert_eq!(external_grammar_generation(), generation);
        assert_ne!(external_grammar_answers(), answers, "an answer without findings counts as an answer");
        set_external_grammar(false);
    }

    #[test]
    fn an_ignored_finding_is_hidden_for_the_session() {
        let _t = turn();
        set_external_grammar(true);
        let text = "They was late.";
        put_external_grammar(text, vec![issue(5, 8)]);
        let left = || {
            let mut issues = merge(text, Vec::new(), |_| Default::default());
            settle(text, &mut issues);
            issues.len()
        };
        assert_eq!(left(), 1);
        let before = external_grammar_generation();
        ignore_external_grammar("was", "Use were");
        assert_ne!(external_grammar_generation(), before, "paragraphs are laid out again");
        assert_eq!(left(), 0);
        set_external_grammar(false);
    }

    #[test]
    fn merge_keeps_order_and_drops_overlaps_and_bad_ranges() {
        let _t = turn();
        set_external_grammar(true);
        let text = "We was here é.";
        // 3..6 is fine; 0..2 overlaps a built-in issue; 12..13 is inside "é"; 9..99 is past the end.
        put_external_grammar(text, vec![issue(3, 6), issue(0, 2), issue(12, 13), issue(9, 99)]);
        let own = vec![wordcraft_proof::Issue {
            start: 0,
            end: 2,
            kind: wordcraft_proof::IssueKind::Spelling,
            message: String::new(),
            suggestions: Vec::new(),
            lang: Default::default(),
        }];
        let got = merge(text, own, |_| Default::default());
        assert_eq!(
            got.iter().map(|i| (i.start, i.end, i.kind == wordcraft_proof::IssueKind::Grammar)).collect::<Vec<_>>(),
            vec![(0, 2, false), (3, 6, true)]
        );
        assert_eq!(got[1].suggestions, vec!["were".to_string()]);
        set_external_grammar(false);
    }
}
