//! A host's own English dictionary (StarDocs 0019). A host that doesn't build the English
//! dictionaries in (a web build that downloads them on first use) says so with
//! [`set_host_english`]: while its dictionary loads no English word is marked, and once it is
//! there the host's checker finds the misspelt English words and their suggestions. Grammar and
//! every other language stay with `wordcraft_proof`. Unset ([`HostEnglish::BuiltIn`], the
//! default), nothing changes.

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use wordcraft_proof::{Issue, IssueKind, Options, ProofLang};

use super::proof::ProofRun;

/// The misspelt words of a text in an English, as byte ranges, in order.
pub type HostCheck = dyn Fn(&str, ProofLang, &Options) -> Vec<Range<usize>> + Send + Sync;
/// Up to `max` suggestions for a word misspelt in an English, best first.
pub type HostSuggest = dyn Fn(&str, ProofLang, usize) -> Vec<String> + Send + Sync;

/// A host's English checker.
pub struct HostSpeller {
    pub check: Box<HostCheck>,
    pub suggest: Box<HostSuggest>,
}

/// Who checks English spelling.
#[derive(Clone, Default)]
pub enum HostEnglish {
    /// `wordcraft_proof`'s own dictionaries (the desktop app).
    #[default]
    BuiltIn,
    /// The host's dictionary isn't there yet: no English spelling marks.
    Loading,
    /// The host's checker.
    Ready(Arc<HostSpeller>),
}

static STATE: RwLock<HostEnglish> = RwLock::new(HostEnglish::BuiltIn);
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// Words of "Ignore All" (lower case), which `wordcraft_proof` keeps to itself.
static IGNORED: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// Hand English spelling to the host (or back). Paragraphs are checked again.
pub fn set_host_english(state: HostEnglish) {
    *STATE.write().unwrap_or_else(PoisonError::into_inner) = state;
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// Who checks English spelling now.
pub fn host_english() -> HostEnglish {
    STATE.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Changes whenever a paragraph's issues may: `wordcraft_proof`'s dictionaries or the host's.
pub fn proof_generation() -> u64 {
    // Both only rise, so their sum changes when either does.
    wordcraft_proof::dictionary_generation().wrapping_add(GENERATION.load(Ordering::Relaxed))
}

/// "Ignore All": `wordcraft_proof::ignore_word`, remembered for the host's checker too.
pub fn ignore_word(w: &str) {
    let key = w.trim().to_lowercase();
    {
        let mut ignored = IGNORED.write().unwrap_or_else(PoisonError::into_inner);
        if !key.is_empty() && !ignored.contains(&key) {
            ignored.push(key);
        }
    }
    wordcraft_proof::ignore_word(w);
}

/// The language tag of a proofing language (`en-GB`, `pl`, `nl`), for a host to name it by; empty
/// for text in no language.
pub fn language_tag(lang: ProofLang) -> String {
    match lang {
        ProofLang::En => "en-US".to_string(),
        ProofLang::EnGb => "en-GB".to_string(),
        ProofLang::EnAu => "en-AU".to_string(),
        ProofLang::EnCa => "en-CA".to_string(),
        other => other.tag().into_owned(),
    }
}

/// Spelling suggestions for a word misspelt in `lang`: the host's for an English it checks.
pub fn suggest_in(word: &str, max: usize, lang: ProofLang) -> Vec<String> {
    match host_english() {
        HostEnglish::Ready(h) if lang.is_english() => (h.suggest)(word, lang, max),
        HostEnglish::Loading if lang.is_english() => Vec::new(),
        _ => wordcraft_proof::suggest_in(word, max, lang),
    }
}

/// `issues` (of `wordcraft_proof::check_text_with` on `text`) with the English spelling ones
/// replaced by the host's, when the host checks English.
pub(super) fn english_from_host(text: &str, runs: &[ProofRun], opts: &Options, mut issues: Vec<Issue>) -> Vec<Issue> {
    let host = match host_english() {
        HostEnglish::BuiltIn => return issues,
        HostEnglish::Loading => None,
        HostEnglish::Ready(h) => Some(h),
    };
    issues.retain(|i| !(i.kind == IssueKind::Spelling && i.lang.is_english()));
    // A paragraph typed in Vietnamese under the default English isn't English (as `wordcraft_proof` takes it).
    let Some(host) = host.filter(|_| !wordcraft_proof::vi::looks_vietnamese(text)) else { return issues };
    let mut langs: Vec<ProofLang> = runs.iter().map(|r| r.lang).chain([ProofLang::default()]).filter(|l| l.is_english()).collect();
    langs.sort();
    langs.dedup();
    let ignored = IGNORED.read().unwrap_or_else(PoisonError::into_inner);
    for lang in langs {
        for r in (host.check)(text, lang, opts) {
            let Some(word) = text.get(r.clone()) else { continue };
            if super::proof::lang_at(runs, r.start) != lang || ignored.contains(&word.to_lowercase()) {
                continue;
            }
            issues.push(Issue {
                start: r.start,
                end: r.end,
                kind: IssueKind::Spelling,
                message: "Possible spelling mistake".to_string(),
                suggestions: Vec::new(),
                lang,
            });
        }
    }
    // A word marked for both ("teh" opening a sentence is misspelt and uncapitalised) offers its
    // spelling first, as the built-in checker does: the right-click menu takes the first issue.
    issues.sort_by_key(|i| (i.start, i.end, i.kind != IssueKind::Spelling));
    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(range: Range<usize>, lang: ProofLang) -> ProofRun {
        ProofRun { range, lang, skip: false }
    }

    /// One test (the state is process-wide): loading marks no English word, ready marks the
    /// host's, Ignore All and other languages' issues are respected, built-in changes nothing.
    #[test]
    fn host_english_replaces_english_spelling_only() {
        let text = "teh colour wrld";
        let runs = [run(0..text.len(), ProofLang::EnGb)];
        let opts = Options::default();
        let craft = |lang| Issue { start: 0, end: 3, kind: IssueKind::Spelling, message: String::new(), suggestions: Vec::new(), lang };
        let grammar = Issue { start: 4, end: 10, kind: IssueKind::Grammar, message: String::new(), suggestions: Vec::new(), lang: ProofLang::EnGb };
        let given = vec![craft(ProofLang::EnGb), grammar.clone(), craft(ProofLang::Pl)];

        assert_eq!(english_from_host(text, &runs, &opts, given.clone()), given, "built in: untouched");

        let before = proof_generation();
        set_host_english(HostEnglish::Loading);
        assert_ne!(proof_generation(), before, "paragraphs are checked again");
        assert_eq!(
            english_from_host(text, &runs, &opts, given.clone()),
            vec![grammar.clone(), craft(ProofLang::Pl)],
            "loading: no English spelling marks"
        );
        assert!(suggest_in("teh", 3, ProofLang::EnGb).is_empty());

        set_host_english(HostEnglish::Ready(Arc::new(HostSpeller {
            check: Box::new(|t, lang, _| if lang == ProofLang::EnGb { vec![0..3, 11..t.len()] } else { vec![0..t.len()] }),
            suggest: Box::new(|_, _, _| vec!["the".to_string()]),
        })));
        let found = english_from_host(text, &runs, &opts, given.clone());
        let marks: Vec<(usize, usize, IssueKind, ProofLang)> = found.iter().map(|i| (i.start, i.end, i.kind, i.lang)).collect();
        // The Polish mark and the grammar one stay; the English ones are the host's.
        let (spelling, en) = (IssueKind::Spelling, ProofLang::EnGb);
        assert_eq!(marks, vec![(0, 3, spelling, ProofLang::Pl), (0, 3, spelling, en), (4, 10, IssueKind::Grammar, en), (11, 15, spelling, en)]);
        assert_eq!(found.len(), 4, "{found:?}");
        assert_eq!(suggest_in("teh", 3, ProofLang::EnGb), vec!["the".to_string()]);
        // "teh" opening a sentence is also a capitalisation issue: its spelling one comes first.
        let capital = Issue { start: 0, end: 3, kind: IssueKind::Grammar, ..grammar.clone() };
        let found = english_from_host(text, &runs, &opts, vec![capital]);
        let kinds: Vec<(usize, IssueKind)> = found.iter().map(|i| (i.start, i.kind)).collect();
        assert_eq!(kinds, vec![(0, spelling), (0, IssueKind::Grammar), (11, spelling)], "spelling first on the same word");

        ignore_word("Wrld");
        let found = english_from_host(text, &runs, &opts, Vec::new());
        assert_eq!(found.iter().map(|i| (i.start, i.end)).collect::<Vec<_>>(), vec![(0, 3)], "Ignore All");

        set_host_english(HostEnglish::BuiltIn);
        assert_eq!(english_from_host(text, &runs, &opts, given.clone()), given);
    }
}
