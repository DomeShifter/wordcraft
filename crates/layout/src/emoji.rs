//! Where a text, and a whole document, holds emoji (card 625).
use wordcraft_doc::{Document, StoryRef};
use wordcraft_fonts::emoji::{is_emoji_cluster, may_be_emoji, note_emoji};

/// Where the emoji of `text` are. Empty for almost all text, at the price of one look at each character.
pub(crate) fn emoji_clusters(text: &str) -> Vec<std::ops::Range<usize>> {
    if text.is_ascii() || !text.chars().any(may_be_emoji) {
        return Vec::new();
    }
    let starts = wordcraft_doc::cluster::cluster_starts(text);
    let ends = starts.iter().skip(1).copied().chain(std::iter::once(text.len()));
    starts.iter().copied().zip(ends).map(|(a, b)| a..b).filter(|r| text.get(r.clone()).is_some_and(is_emoji_cluster)).collect()
}

/// Whether a PDF of `doc` draws an emoji as text: in the stories a reader sees, in a list's label and,
/// with `markup`, in tracked deletions and comments. The text is read, not laid out, so it is quick; when
/// there is one the colour font is asked for, as by laying it out.
pub fn document_has_emoji(doc: &Document, markup: bool) -> bool {
    let has = |t: &str| !emoji_clusters(t).is_empty();
    let story = |s: StoryRef| has(&if markup { doc.plain_text(s) } else { doc.final_text(s) });
    let found = doc.shown_stories().into_iter().any(story)
        || markup && doc.comments.values().any(|c| story(StoryRef::Part(c.part)))
        || doc.numbering.abstracts.iter().flat_map(|a| &a.levels).any(|l| has(&l.text));
    if found {
        note_emoji();
    }
    found
}
