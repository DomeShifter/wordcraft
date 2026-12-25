//! The mistakes of a story as one list (StarDocs 0072), for a host's proofing panel: how many
//! there are, which one the cursor is on, the next and the previous one.
//!
//! The list is kept per paragraph and worked out in slices: a paragraph is looked at again only
//! when it changed or when a checker has something new about it, and [`Findings::check`] stops
//! when its caller says so. It never moves the cursor and never changes the document.

use std::sync::Arc;

use wordcraft_doc::{Path, Pos, StoryRef};
use wordcraft_layout::para::{self, ExternalAnswer};
use wordcraft_proof::{IssueKind, ProofLang};

use super::proofing::{issue_at, issue_text, para_issues, suggestions_for};
use crate::Session;

/// Characters of the sentence shown on each side of the marked words, at most.
const AROUND: usize = 90;

/// Marked words of one paragraph: bytes from, to.
type Range = std::ops::Range<usize>;

/// What was found out about one paragraph, and what it was found out from.
#[derive(Clone, Debug)]
struct Seen {
    /// The two spelling generations ([`para::host_spell`], [`para::ignore_once`]).
    spelling: u64,
    ignored: u64,
    /// What the outside grammar said about this text (None: it isn't asked).
    asked: Option<(u64, ExternalAnswer)>,
    found: Vec<Range>,
    langs: Vec<ProofLang>,
    too_long: bool,
    text: bool,
}

#[derive(Clone, Debug)]
struct Entry {
    path: Path,
    rev: u64,
    seen: Option<Seen>,
    /// Checked since it, or what the checkers know, changed.
    fresh: bool,
}

/// What a change of makes every paragraph count as changed.
#[derive(Clone)]
struct Basis {
    document: u64,
    story: StoryRef,
    grammar: bool,
    outside: bool,
    spelling: wordcraft_proof::Options,
    styles: Arc<wordcraft_doc::styles::StyleSheet>,
}

/// The generations everything was last compared with.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Clock {
    rev: u64,
    spelling: u64,
    ignored: u64,
    outside: u64,
    answers: u64,
}

impl Clock {
    fn now(s: &Session) -> Clock {
        Clock {
            rev: s.rev(),
            spelling: para::host_spell::proof_generation(),
            ignored: para::ignore_once::ignored_once_generation(),
            outside: para::external_grammar_generation(),
            answers: para::external_grammar_answers(),
        }
    }
}

/// Where looking for the next mistake ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Its first and last position.
    Found(Pos, Pos),
    /// There is none left in this story.
    Nothing,
    /// Not known yet: ask again.
    NotYet,
}

/// How far the check is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    /// Every paragraph was looked at.
    pub complete: bool,
    /// Paragraphs the outside grammar checker still has to answer for.
    pub grammar_waiting: usize,
    /// The languages of the text.
    pub langs: Vec<ProofLang>,
    /// A paragraph is longer than what is checked.
    pub too_long: bool,
    /// There is text to check.
    pub has_text: bool,
}

#[derive(Default)]
pub struct Findings {
    basis: Option<Basis>,
    clock: Clock,
    entries: Vec<Entry>,
    /// The last number there was, while a changed paragraph is not looked at yet.
    last: Option<usize>,
}

impl Findings {
    /// Bring the list up to date with the document and the checkers, without checking anything.
    fn sync(&mut self, s: &Session) {
        let story = s.sel.focus.story;
        let same = self.basis.as_ref().is_some_and(|b| {
            b.document == s.document_id()
                && b.story == story
                && b.grammar == s.prefs.mark_grammar
                && b.outside == para::external_grammar_enabled()
                && b.spelling == s.prefs.spelling()
                && Arc::ptr_eq(&b.styles, &s.doc.styles)
        });
        let clock = Clock::now(s);
        if same && clock == self.clock {
            return;
        }
        if !same {
            self.entries.clear();
            self.last = None;
            self.basis = Some(Basis {
                document: s.document_id(),
                story,
                grammar: s.prefs.mark_grammar,
                outside: para::external_grammar_enabled(),
                spelling: s.prefs.spelling(),
                styles: s.doc.styles.clone(),
            });
        }
        if !same || clock.rev != self.clock.rev {
            // A paragraph that moved keeps what is known about it. Copies share a rev, and with
            // it their text and so what is wrong with them.
            let mut known: std::collections::HashMap<u64, (Option<Seen>, bool)> =
                self.entries.drain(..).map(|e| (e.rev, (e.seen, e.fresh))).collect();
            self.entries = s
                .doc
                .para_paths(story)
                .into_iter()
                .filter_map(|path| {
                    let rev = s.doc.para(story, &path)?.rev;
                    let (seen, fresh) = known.get(&rev).cloned().unwrap_or_default();
                    Some(Entry { path, rev, seen, fresh })
                })
                .collect();
            known.clear();
        }
        for e in &mut self.entries {
            e.fresh = e.seen.as_mut().is_some_and(|seen| seen.holds(&clock));
        }
        self.clock = clock;
    }

    /// The paragraph the cursor (the start of the selection) is in.
    fn at(&self, path: &Path) -> usize {
        // The list is in document order, which is the order of paths.
        self.entries.partition_point(|e| e.path < *path).min(self.entries.len().saturating_sub(1))
    }

    fn look(&mut self, s: &Session, k: usize) {
        let Some(e) = self.entries.get_mut(k) else { return };
        let story = s.sel.focus.story;
        let Some(p) = s.doc.para(story, &e.path) else { return };
        let mut found: Vec<Range> = para_issues(s, story, &e.path).into_iter().map(|(a, b, _)| a.off..b.off).collect();
        // Two things wrong with the same words are one stop: the first is shown, and once that
        // one is dealt with the other.
        found.sort_by_key(|r| (r.start, r.end));
        found.dedup();
        let runs = para::proof_runs(&s.doc, p, None);
        let mut langs: Vec<ProofLang> = Vec::new();
        for r in runs.iter().filter(|r| !r.skip) {
            if !langs_has(&langs, r.lang) && p.text.get(r.range.clone()).is_some_and(|t| t.chars().any(char::is_alphabetic)) {
                langs.push(r.lang);
            }
        }
        let too_long = p.text.len() > para::MAX_CHECKED;
        let asks = para::external_grammar_enabled() && s.prefs.mark_grammar && !too_long && !p.text.trim().is_empty() && para::asks_outside(&runs);
        let asked = asks.then(|| {
            let key = para::external_grammar_key(&para::proof_text(p));
            (key, para::external_grammar_answer(key))
        });
        // Ignoring a word that stands alone gives a copied paragraph its own rev, without a change
        // of the document: kept under the old one it would answer for the paragraph it was copied from.
        e.rev = p.rev;
        e.seen = Some(Seen {
            spelling: self.clock.spelling,
            ignored: self.clock.ignored,
            asked,
            found,
            langs,
            too_long,
            text: p.text.chars().any(|c| !c.is_whitespace() && c != wordcraft_doc::para::OBJ),
        });
        e.fresh = true;
    }

    /// Look at the paragraphs not looked at yet, those after the cursor first, for as long as
    /// `go_on` says so. True once everything is up to date.
    pub fn check(&mut self, s: &Session, go_on: &mut dyn FnMut() -> bool) -> bool {
        self.sync(s);
        let n = self.entries.len();
        let from = self.at(&s.sel.ordered().0.path);
        for k in (0..n).map(|i| (from + i) % n) {
            if self.entries.get(k).is_some_and(|e| !e.fresh) {
                if !go_on() {
                    return false;
                }
                self.look(s, k);
            }
        }
        self.last = self.sum();
        true
    }

    /// How many mistakes there are: known once every paragraph was looked at. While some are
    /// looked at again the last number stands.
    pub fn count(&self) -> Option<usize> {
        self.basis.as_ref()?;
        self.sum().or(self.last)
    }

    /// The number, when something is known about every paragraph.
    fn sum(&self) -> Option<usize> {
        self.entries.iter().map(|e| e.seen.as_ref().map(|s| s.found.len())).sum()
    }

    /// Which of them (from 1) the selected or clicked words are, when all are known.
    pub fn place(&self, s: &Session) -> Option<usize> {
        self.sum()?;
        let (a, b, _) = issue_at(s, &s.sel.focus)?;
        let mut before = 0;
        for e in &self.entries {
            let found = &e.seen.as_ref()?.found;
            if e.path == a.path {
                return found.iter().position(|r| r.start == a.off && r.end == b.off).map(|i| before + i + 1);
            }
            before += found.len();
        }
        None
    }

    /// The next (or previous) mistake from the cursor, past the end on from the start. The
    /// paragraphs on the way are checked as [`Findings::check`] does.
    pub fn step(&mut self, s: &Session, forward: bool, go_on: &mut dyn FnMut() -> bool) -> Step {
        self.sync(s);
        let n = self.entries.len();
        let (a, b) = s.sel.ordered();
        let from = self.at(&a.path);
        for i in 0..=n {
            if n == 0 {
                break;
            }
            let k = if forward { (from + i) % n } else { (from + n - i % n) % n };
            if self.entries.get(k).is_some_and(|e| !e.fresh) {
                if !go_on() {
                    return Step::NotYet;
                }
                self.look(s, k);
            }
            let Some(e) = self.entries.get(k) else { continue };
            let Some(found) = e.seen.as_ref().map(|s| &s.found) else { continue };
            let here = e.path == a.path;
            // Exactly the words selected: the one after (before) it in the list. Otherwise the
            // first that ends after the cursor, or the last that starts before it.
            let on = (here && a.path == b.path).then(|| found.iter().position(|r| r.start == a.off && r.end == b.off)).flatten();
            let split = match on {
                Some(j) if forward => j + 1,
                Some(j) => j,
                None if !here => {
                    if forward {
                        0
                    } else {
                        found.len()
                    }
                }
                None if forward => found.iter().position(|r| r.start >= a.off || (a == b && r.end > a.off)).unwrap_or(found.len()),
                None => found.partition_point(|r| r.start < a.off),
            };
            let pick = match (forward, i) {
                (true, 0) => found.get(split..).and_then(<[Range]>::first),
                (false, 0) => found.get(..split).and_then(<[Range]>::last),
                // Back in the paragraph it began in: the other part of it.
                (true, _) if i == n => found.get(..split).and_then(<[Range]>::first),
                (false, _) if i == n => found.get(split..).and_then(<[Range]>::last),
                (true, _) => found.first(),
                (false, _) => found.last(),
            };
            if let Some(r) = pick {
                let to = |off| Pos { story: a.story, path: e.path.clone(), off };
                return Step::Found(to(r.start), to(r.end));
            }
        }
        Step::Nothing
    }

    pub fn checked(&self) -> Checked {
        let mut out = Checked { complete: self.basis.is_some(), ..Default::default() };
        for e in &self.entries {
            out.complete &= e.fresh;
            let Some(seen) = &e.seen else { continue };
            out.has_text |= seen.text;
            for l in &seen.langs {
                if !langs_has(&out.langs, *l) {
                    out.langs.push(*l);
                }
            }
            out.too_long |= seen.too_long;
            out.grammar_waiting += usize::from(seen.asked.is_some_and(|(_, a)| !matches!(a, ExternalAnswer::Known(_))));
        }
        out
    }
}

fn langs_has(langs: &[ProofLang], l: ProofLang) -> bool {
    langs.contains(&l)
}

impl Seen {
    /// Whether this still says what the checkers would say.
    fn holds(&mut self, now: &Clock) -> bool {
        if self.spelling != now.spelling || (self.ignored != now.ignored && !self.found.is_empty()) {
            return false;
        }
        // Its own answer counts, not the other paragraphs'.
        let Some((key, was)) = &mut self.asked else { return true };
        let answer = para::external_grammar_answer(*key);
        if *was == ExternalAnswer::Asked && answer == ExternalAnswer::Known(0) {
            // Nothing found: the marks stay as they are.
            *was = answer;
        }
        *was == answer && answer != ExternalAnswer::Unknown
    }
}

/// The marked words under the cursor, as a panel shows them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub start: Pos,
    pub end: Pos,
    pub spelling: bool,
    /// What the checker says about it (a catalog key for the built-in rules).
    pub message: String,
    /// The marked words.
    pub text: String,
    /// The sentence around them as the checker read it: nothing struck out, no pictures; "…"
    /// where it was cut.
    pub sentence: String,
    /// The marked words' bytes in `sentence`.
    pub marked: Range,
    /// The language the words are checked in.
    pub lang: ProofLang,
    own: Vec<String>,
}

impl Finding {
    /// Up to `max` replacements, best first. Worked out on each call, which takes a while for
    /// spelling.
    pub fn suggestions(&self, max: usize) -> Vec<String> {
        suggestions_for(&self.text, self.spelling, self.lang, &self.own, max)
    }
}

/// The marked words the selection or the cursor is on, read afresh. The same as what a
/// right-click there offers and what `review.applySuggestion` replaces.
pub fn finding_at(s: &Session) -> Option<Finding> {
    let (start, end, issue) = issue_at(s, &s.sel.focus)?;
    let text = issue_text(s, &start, &end);
    let (sentence, marked) = sentence(&para::proof_text(s.doc.para_at(&start)?), &(start.off..end.off));
    Some(Finding {
        start,
        end,
        spelling: issue.kind == IssueKind::Spelling,
        message: issue.message,
        text,
        sentence,
        marked,
        lang: issue.lang,
        own: issue.suggestions,
    })
}

/// The sentence of `text` around `at`, and where `at` is in it.
fn sentence(text: &str, at: &Range) -> (String, Range) {
    let (left, rest) = text.split_at_checked(at.start).unwrap_or((text, ""));
    let (word, right) = rest.split_at_checked(at.end.saturating_sub(at.start)).unwrap_or((rest, ""));
    // Struck-out words and pictures go, with one of the two spaces they stood between.
    let clean = |part: &str, first: bool| {
        let mut out = String::with_capacity(part.len());
        let mut gap = false;
        for c in part.chars() {
            if c == '\u{1}' {
                gap = true;
                continue;
            }
            let c = if c.is_whitespace() || c.is_control() { ' ' } else { c };
            if !(gap && c == ' ' && ((first && out.is_empty()) || out.ends_with(' '))) {
                out.push(c);
            }
            gap = false;
        }
        out
    };
    let ends = |c: char| matches!(c, '.' | '!' | '?' | '…' | '。' | '！' | '？' | '؟' | '۔' | '।');
    let (left, right) = (clean(left, true), clean(right, false));
    // From after the last ". " before it, to the first after it.
    let mut from = 0;
    let mut stop = false;
    for (i, c) in left.char_indices() {
        if stop && c == ' ' {
            from = i + 1;
        }
        stop = ends(c) || (stop && matches!(c, '"' | '\'' | '”' | '’' | ')'));
    }
    let mut to = right.len();
    let mut stop = false;
    for (i, c) in right.char_indices() {
        if stop && c == ' ' {
            to = i;
            break;
        }
        stop = ends(c) || (stop && matches!(c, '"' | '\'' | '”' | '’' | ')'));
    }
    let mut left = left.get(from..).unwrap_or("").trim_start().to_string();
    let mut right = right.get(..to).unwrap_or("").trim_end().to_string();
    // Too long: whole words nearest to the marked ones.
    if left.chars().count() > AROUND {
        let cut = left.char_indices().rev().nth(AROUND - 1).map_or(0, |(i, _)| i);
        let kept = left.get(cut..).unwrap_or("");
        let kept = kept.find(' ').and_then(|i| kept.get(i + 1..)).unwrap_or(kept);
        left = format!("…{kept}");
    }
    if right.chars().count() > AROUND {
        let cut = right.char_indices().nth(AROUND).map_or(right.len(), |(i, _)| i);
        let kept = right.get(..cut).unwrap_or("");
        let kept = kept.rfind(' ').and_then(|i| kept.get(..i)).unwrap_or(kept);
        right = format!("{kept}…");
    }
    let marked = left.len()..left.len() + word.len();
    (format!("{left}{word}{right}"), marked)
}

#[cfg(test)]
mod tests;
