use super::{CmdError, CmdResult, Pos, Selection, Session, StoryRef, Value, json, p, pos_json};

pub(super) fn word_count(s: &mut Session, v: &Value) -> CmdResult {
    if let Some(b) = p::bool(v, "includeTextBoxes") {
        s.prefs.count_notes = b;
    }
    let stories = s.counted_stories();
    // A selected picture, shape or text box isn't a text selection: count the document.
    let text = if s.sel.is_collapsed() || crate::cmd::objects::object_selection(s).is_some() { s.counted_text() } else { s.selected_text() };
    let words = if s.sel.is_collapsed() || crate::cmd::objects::object_selection(s).is_some() {
        stories.iter().map(|st| s.doc.story_word_count(*st)).sum()
    } else {
        wordcraft_doc::count_words(&text)
    };
    let chars = wordcraft_doc::count_chars(&text);
    let chars_no_spaces = wordcraft_doc::count_chars_no_spaces(&text);
    let paragraphs = text.split('\n').filter(|l| !l.trim().is_empty()).count();
    let lines: usize = {
        let l = s.layout();
        l.pages
            .iter()
            .flat_map(|p| p.items.iter())
            .map(|it| {
                if let wordcraft_layout::Placed::Lines { l0, l1, story, .. } = it
                    && stories.contains(story)
                {
                    l1 - l0
                } else {
                    0
                }
            })
            .sum()
    };
    let pages = s.layout().pages.len();
    Ok(json!({
        "pages": pages, "words": words, "characters": chars_no_spaces, "charactersWithSpaces": chars, "paragraphs": paragraphs, "lines": lines,
        "includeTextBoxes": s.prefs.count_notes,
    }))
}

/// Issues (spelling + grammar) in one paragraph as positions, each in its run's language and
/// skipping text left unchecked — the same issues the layout underlines.
pub(super) fn para_issues(s: &Session, story: StoryRef, path: &wordcraft_doc::Path) -> Vec<(Pos, Pos, wordcraft_proof::Issue)> {
    let Some(p) = s.doc.para(story, path) else { return Vec::new() };
    let runs = wordcraft_layout::para::proof_runs(&s.doc, p, None);
    wordcraft_layout::para::paragraph_issues(p, &runs, &s.prefs.spelling(), s.prefs.mark_grammar, wordcraft_layout::para::is_list_item(&s.doc, p))
        .into_iter()
        .map(|i| (Pos { story, path: path.clone(), off: i.start }, Pos { story, path: path.clone(), off: i.end }, i))
        .collect()
}

/// The issue under a position.
pub(super) fn issue_at(s: &Session, at: &Pos) -> Option<(Pos, Pos, wordcraft_proof::Issue)> {
    let issues = para_issues(s, at.story, &at.path);
    let selected = s.sel.ordered();
    // F7 can select a spelling issue inside a larger grammar issue. Keep that
    // exact target for either selection direction before falling back to a point.
    if at == &s.sel.focus
        && let Some(issue) = issues.iter().find(|(a, b, _)| a == &selected.0 && b == &selected.1)
    {
        return Some(issue.clone());
    }
    issues.into_iter().find(|(a, b, _)| a.off <= at.off && at.off <= b.off)
}

/// The words an issue marks.
pub(super) fn issue_text(s: &Session, a: &Pos, b: &Pos) -> String {
    s.doc.para_at(a).and_then(|p| p.text.get(a.off..b.off)).unwrap_or("").to_string()
}

/// Up to `max` replacements for marked words: the speller's, or the grammar rule's `own`.
pub(super) fn suggestions_for(word: &str, spelling: bool, lang: wordcraft_proof::ProofLang, own: &[String], max: usize) -> Vec<String> {
    if spelling { wordcraft_layout::para::host_spell::suggest_in(word, max, lang) } else { own.iter().take(max).cloned().collect() }
}

fn issue_json(s: &Session, a: &Pos, b: &Pos, i: &wordcraft_proof::Issue) -> Value {
    let word = issue_text(s, a, b);
    let spelling = i.kind == wordcraft_proof::IssueKind::Spelling;
    let sugg = suggestions_for(&word, spelling, i.lang, &i.suggestions, if spelling { 6 } else { usize::MAX });
    json!({
        "start": pos_json(a), "end": pos_json(b), "text": word,
        "kind": if i.kind == wordcraft_proof::IssueKind::Spelling { "spelling" } else { "grammar" },
        "message": i.message, "suggestions": sugg, "lang": i.lang.tag(),
    })
}

/// How many times something was ignored in each document (by its id), for "You ignored 2.".
static IGNORED: std::sync::Mutex<std::collections::BTreeMap<u64, usize>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// How often Ignore and Ignore All were used in the open document since it was opened.
pub fn ignored_count(s: &Session) -> usize {
    IGNORED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&s.document_id()).copied().unwrap_or(0)
}

/// Something was ignored: the page is drawn again without the mark.
pub(super) fn ignored(s: &mut Session) {
    *IGNORED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).entry(s.document_id()).or_default() += 1;
    s.relayout();
}

/// `review.ignoreGrammar`: the grammar finding under the caret, with any other on exactly the same
/// words there ([`wordcraft_layout::para::ignore_grammar_at`]), hidden for this session only.
pub(super) fn ignore_grammar(s: &mut Session, _: &Value) -> CmdResult {
    use wordcraft_layout::para;
    let Some((a, b, i)) = issue_at(s, &s.sel.focus) else { return Ok(Value::Null) };
    if i.kind != wordcraft_proof::IssueKind::Grammar {
        return Ok(Value::Null);
    }
    let flagged = issue_text(s, &a, &b);
    if let Some(p) = s.doc.para_at(&a) {
        para::ignore_grammar_at(p, &para::proof_runs(&s.doc, p, None), para::is_list_item(&s.doc, p), a.off..b.off);
    }
    ignored(s);
    Ok(json!({"ignored": flagged, "message": i.message}))
}

/// `review.ignoreOnce`: what is marked under the caret stays as it is for this session: a misspelt
/// word in this place only ([`wordcraft_layout::para::ignore_once`]), grammar as [`ignore_grammar`].
pub(super) fn ignore_once(s: &mut Session, v: &Value) -> CmdResult {
    use wordcraft_layout::para::ignore_once;
    let Some((a, b, i)) = issue_at(s, &s.sel.focus) else { return Ok(Value::Null) };
    if i.kind == wordcraft_proof::IssueKind::Grammar {
        return ignore_grammar(s, v);
    }
    let word = issue_text(s, &a, &b);
    let r = a.off..b.off;
    let Some(p) = s.doc.para_at(&a) else { return Ok(Value::Null) };
    // A word alone in its paragraph is told from others by the paragraph. A copied cell can
    // share that with the one it was copied from: then this one gets its own first.
    let (alone, rev) = (ignore_once::stands_alone(p, &r), p.rev);
    if alone && s.doc.para_paths(a.story).iter().filter(|q| s.doc.para(a.story, q).is_some_and(|p| p.rev == rev)).count() > 1 {
        s.doc.para_mut(a.story, &a.path)?.touch();
    }
    if let Some(p) = s.doc.para_at(&a) {
        ignore_once::ignore_once(p, r);
    }
    ignored(s);
    Ok(json!({"ignored": word}))
}

/// `review.addToDictionary`: the word given, or the one marked under the caret, with the language
/// it is checked in (or `lang`, a language tag).
pub(super) fn add_to_dictionary(s: &mut Session, v: &Value) -> CmdResult {
    let marked = issue_at(s, &s.sel.focus);
    let (word, lang) = match (p::str(v, "word"), marked) {
        (Some(w), at) => (w.to_string(), at.filter(|(a, b, _)| issue_text(s, a, b) == w).map(|(.., i)| i.lang)),
        (None, Some((a, b, i))) => (issue_text(s, &a, &b), Some(i.lang)),
        (None, None) => return Err(CmdError::Params("no word".into())),
    };
    let lang = match p::str(v, "lang") {
        Some(tag) => tag.to_string(),
        None => lang.map(wordcraft_layout::para::host_spell::language_tag).unwrap_or_default(),
    };
    own_word(s, &word, &lang)?;
    Ok(json!({"added": word, "lang": lang}))
}

/// Every word that becomes the user's own comes through here, with the tag of the language it was
/// written in (empty when unknown). The list holds words only today, which count in every
/// language; one that keeps languages apart has the tag here.
fn own_word(s: &mut Session, word: &str, _lang: &str) -> Result<(), CmdError> {
    if word.is_empty() {
        return Err(CmdError::Params("no word".into()));
    }
    // The same rule as loading the dictionary file, so a word added is never dropped later.
    if wordcraft_proof::custom_word(word).is_none() {
        let max = wordcraft_proof::MAX_CUSTOM_WORD_CHARS;
        return Err(CmdError::Params(format!("{word:?} isn't a single word of at most {max} characters")));
    }
    wordcraft_proof::add_word(word.trim());
    s.persist_user_dictionary(&[]);
    s.relayout();
    Ok(())
}

/// Holds a comment's place while its words are typed over ([`apply_suggestion`]): a word joiner,
/// which nobody sees and no checker takes for a letter.
const STAND_IN: &str = "\u{2060}";

/// `review.applySuggestion`: the marked words under the caret become `text`. Words ignored in the
/// same paragraph stay ignored, a comment on exactly the marked words stays on the new ones, and in
/// a field's result the new ones are part of it too.
pub(super) fn apply_suggestion(s: &mut Session, v: &Value) -> CmdResult {
    use wordcraft_layout::para::ignore_once;
    let text = p::req_str(v, "text")?.to_string();
    let Some((a, b, _)) = issue_at(s, &s.sel.focus) else {
        crate::cmd::type_text(s, &text)?;
        return super::sel_result(s);
    };
    let ignored = s.doc.para_at(&a).and_then(|p| {
        let runs = wordcraft_layout::para::proof_runs(&s.doc, p, None);
        ignore_once::ignored_here(p, &runs, &s.prefs.spelling())
    });
    // Typing over the words would take a comment on just them away with them (card 359): a letter
    // stands in for them meanwhile. The new words land behind it, where the old ones were.
    let keeps = !text.is_empty() && !s.doc.settings.track_changes && super::comments::is_all_of_a_comment(s, &a, &b);
    let held = if keeps { STAND_IN.len() } else { 0 };
    if keeps {
        let props = s.doc.para_at(&a).map(|p| p.props_of_char(a.off).clone()).unwrap_or_default();
        s.doc.insert_text(&a, STAND_IN, &props)?;
    }
    s.sel = Selection { anchor: Pos { off: a.off + held, ..a.clone() }, focus: Pos { off: b.off + held, ..b } };
    crate::cmd::type_text(s, &text)?;
    if keeps && s.doc.para_at(&a).and_then(|p| p.text.get(a.off..)).is_some_and(|t| t.starts_with(STAND_IN)) {
        s.doc.delete_range(&a, &Pos { off: a.off + held, ..a.clone() })?;
        let at = s.sel.focus.clone();
        if at.path == a.path {
            s.sel = Selection::caret(Pos { off: at.off.saturating_sub(held), ..at });
        }
    }
    if let (Some(was), Some(now)) = (ignored, s.doc.para_at(&a)) {
        ignore_once::carry(&was, now);
    }
    super::sel_result(s)
}

/// F7: select the next issue after the caret and return it with suggestions.
pub(super) fn next_issue(s: &mut Session, v: &Value) -> CmdResult {
    let caret = s.sel.ordered().1;
    let story = caret.story;
    let paths = s.doc.para_paths(story);
    let start = paths.iter().position(|p| *p == caret.path).unwrap_or(0);
    let wrap = p::bool(v, "wrap").unwrap_or(true);
    // Scan forward first, including the rest of the caret's paragraph. A second pass
    // optionally visits the earlier part; never select the first typo repeatedly in
    // a single-paragraph story. Dialogs disable wrapping so Ignore Once can finish.
    for (path, before) in paths
        .iter()
        .skip(start)
        .map(|path| (path, false))
        .chain(paths.iter().take(if wrap { start.saturating_add(1) } else { 0 }).map(|path| (path, true)))
    {
        for (a, b, i) in para_issues(s, story, path) {
            if *path == caret.path && (a.off < caret.off) != before {
                continue;
            }
            let r = issue_json(s, &a, &b, &i);
            s.sel = Selection { anchor: a, focus: b };
            return Ok(r);
        }
    }
    s.status = "The spelling and grammar check is complete.".into();
    Ok(json!({"done": true}))
}

pub(super) fn all_issues(s: &mut Session, _: &Value) -> CmdResult {
    let mut out = Vec::new();
    for path in s.doc.para_paths(StoryRef::Body) {
        for (a, b, i) in para_issues(s, StoryRef::Body, &path) {
            out.push(issue_json(s, &a, &b, &i));
            if out.len() >= 500 {
                return Ok(Value::Array(out));
            }
        }
    }
    Ok(Value::Array(out))
}

pub(super) fn suggestions(s: &mut Session, v: &Value) -> CmdResult {
    // Explicit positions are point lookups, even when they equal the selection focus.
    // Only an implicit or unparseable position keeps the exact selected issue.
    let issue = match v.get("pos").and_then(crate::cmd::parse_pos) {
        Some(at) => para_issues(s, at.story, &at.path).into_iter().find(|(a, b, _)| a.off <= at.off && at.off <= b.off),
        None => issue_at(s, &s.sel.focus),
    };
    match issue {
        Some((a, b, i)) => Ok(issue_json(s, &a, &b, &i)),
        None => Ok(Value::Null),
    }
}

/// A tiny built-in thesaurus of common words (our own list).
pub(super) fn thesaurus(s: &mut Session, v: &Value) -> CmdResult {
    const T: &[(&str, &[&str])] = &[
        ("good", &["fine", "excellent", "decent", "solid", "worthy"]),
        ("bad", &["poor", "inferior", "faulty", "unpleasant"]),
        ("big", &["large", "huge", "sizable", "vast", "major"]),
        ("small", &["little", "tiny", "compact", "minor", "modest"]),
        ("fast", &["quick", "rapid", "swift", "speedy"]),
        ("slow", &["unhurried", "gradual", "leisurely", "sluggish"]),
        ("happy", &["glad", "cheerful", "content", "joyful", "pleased"]),
        ("sad", &["unhappy", "sorrowful", "downcast", "gloomy"]),
        ("important", &["significant", "key", "vital", "essential", "major"]),
        ("show", &["display", "reveal", "present", "demonstrate"]),
        ("make", &["create", "build", "produce", "craft", "form"]),
        ("use", &["employ", "apply", "utilize", "operate"]),
        ("help", &["assist", "aid", "support", "serve"]),
        ("start", &["begin", "launch", "open", "initiate"]),
        ("end", &["finish", "close", "conclude", "stop"]),
        ("say", &["state", "tell", "remark", "mention"]),
        ("think", &["believe", "consider", "reckon", "suppose"]),
        ("new", &["fresh", "novel", "recent", "modern"]),
        ("old", &["aged", "former", "ancient", "vintage"]),
        ("beautiful", &["lovely", "attractive", "gorgeous", "stunning"]),
        ("easy", &["simple", "effortless", "straightforward"]),
        ("hard", &["difficult", "tough", "demanding", "firm"]),
        ("work", &["labor", "effort", "job", "task", "operate"]),
        ("idea", &["concept", "notion", "thought", "plan"]),
        ("change", &["alter", "modify", "adjust", "shift"]),
        ("great", &["excellent", "superb", "terrific", "considerable"]),
        ("very", &["extremely", "highly", "truly", "really"]),
        ("shared", &["common", "joint", "communal", "mutual"]),
        ("community", &["group", "society", "collective", "circle"]),
    ];
    let word = match p::str(v, "word") {
        Some(w) => w.to_lowercase(),
        None => {
            let f = s.sel.focus.clone();
            let p = s.doc.para_at(&f).ok_or_else(|| CmdError::Failed("no word".into()))?;
            let (a, b) = p.word_at(f.off);
            p.text.get(a..b).unwrap_or("").trim().to_lowercase()
        }
    };
    let syn = T.iter().find(|(w, _)| *w == word).map(|(_, l)| l.to_vec()).unwrap_or_default();
    Ok(json!({"word": word, "synonyms": syn}))
}
