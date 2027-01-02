//! What can't be a suggestion (StarDocs card 497). A document can hold a mark for words that came
//! or went, for rows and for looks, but not for an image that was resized, cropped or moved, for
//! columns, or for the page. Made while suggesting, such a change would be there at once, for
//! everybody, and Reject couldn't take it back. So it is refused, in one place for the mouse, the
//! keys, the menus, the windows and the control channel: [`Session::run`].
//!
//! Tables have their own list (`table/refused.rs`).

use std::sync::Arc;

use serde_json::Value;
use wordcraft_doc::{Block, Blocks, Document, InlineObject, Paragraph, SectionProps};

use crate::{Session, cmd::objects, cmd::table, p};

/// Why an image change is refused, in the words the person reads.
pub const IMAGE: &str = "This image change can't be a suggestion. Switch to Editing to make it.";
/// Why Columns and Page setup are refused.
pub const PAGE: &str = "Columns and page setup can't be a suggestion. Switch to Editing to change them.";
/// Why a change of anything else without a mark is refused: a drawing, a chart, a section break.
pub const OBJECT: &str = "This change can't be a suggestion. Switch to Editing to make it.";
/// What Paste says when it left a section break out (see `cmd/paste.rs`).
pub const SECTION_BREAK_LEFT_OUT: &str = "The section break was left out: it can't be a suggestion.";

/// Whether `said` is one of the refusals, for a front end that offers Editing beside them.
pub fn is_refusal(said: &str) -> bool {
    [table::NOT_A_SUGGESTION, IMAGE, PAGE, OBJECT].contains(&said)
}

/// Why the command `id` with `v` would be refused now because changes are tracked. For front ends,
/// which would otherwise open a window or start a drag for it. Who can't run it for another reason
/// (nothing selected, a document open for viewing) isn't told this one.
pub fn why_not_a_suggestion(s: &mut Session, id: &str, v: &Value) -> Option<&'static str> {
    let set = &s.doc.settings;
    if !(set.track_changes || set.protection.as_deref() == Some("trackedChanges")) {
        return None;
    }
    let changes = s.registry.get(id).is_some_and(|spec| spec.mutates);
    if changes && s.why_disabled(id).is_none() { reason(s, id, v) } else { None }
}

/// Why `id`, a command that changes the document, can't be a suggestion. Whole families are
/// refused, and what is allowed is named, so that a new command of theirs is refused until somebody
/// decides otherwise.
pub(crate) fn reason(s: &mut Session, id: &str, v: &Value) -> Option<&'static str> {
    if id.starts_with("table.") {
        return table::not_a_suggestion(s, id, v).then_some(table::NOT_A_SUGGESTION);
    }
    match id {
        // A section break has no mark. The other breaks are characters, which have one.
        "layout.break" => {
            let section = matches!(p::str(v, "kind"), Some("nextPage" | "continuous" | "evenPage" | "oddPage"));
            return section.then_some(OBJECT);
        }
        "layout.textDirection" if s.sel.focus.path.cell().is_some() => return Some(table::NOT_A_SUGGESTION),
        "design.pageColor" | "design.pageBorders" | "design.watermark" => return Some(PAGE),
        // The host's own command: page borders in its window (stardocs/app/src/borders.rs).
        "design.pageBoxApply" => return Some(PAGE),
        // They delete at once, without a mark.
        "insert.removeHeader" | "insert.removeFooter" => return Some(OBJECT),
        // Ctrl+drag: the copy is a pasted one, so it comes with a mark.
        "arrange.copyTo" => return None,
        _ => {}
    }
    match id.split_once('.')?.0 {
        "layout" => Some(PAGE),
        "picture" | "arrange" | "object" => Some(of_selected(s)),
        "shape" | "chart" | "smartArt" | "wordArt" | "canvas" | "draw" => Some(OBJECT),
        _ => None,
    }
}

/// The sentence for a change of the selected object.
fn of_selected(s: &Session) -> &'static str {
    match objects::selected(s) {
        Some((_, InlineObject::Image { .. })) | None => IMAGE,
        Some(_) => OBJECT,
    }
}

/// Commands that settle, take back or replace: what they change is not a suggestion and need not
/// be one.
fn exempt(id: &str) -> bool {
    id.starts_with("review.")
        || id.starts_with("file.")
        || matches!(id, "edit.undo" | "edit.undoTo" | "edit.redo" | "edit.repeat" | "document.setText" | "tools.macros")
}

/// The net behind [`reason`]: why what a command did while suggesting, from `before` to `after`,
/// can't stay. It looks at the page (not at the content of headers and footers) and at every image
/// and drawing of the document, in order. Those `author` suggested are left out of the comparison:
/// deleting or pasting over one takes it away, as it does with one's own suggested words. A change
/// of such an image is for [`reason`] to refuse.
///
/// Blocks that are shared before and after are the same and are skipped, so typing costs little.
pub(crate) fn slipped_past(id: &str, before: &Document, after: &Document, author: &str) -> Option<&'static str> {
    if exempt(id) || !before.settings.track_changes || !after.settings.track_changes {
        return None;
    }
    if page_settings_differ(before, after) {
        return Some(PAGE);
    }
    let (was, now) = changed(&before.body, &after.body);
    let sections = |blocks: &[Arc<Block>], last: &SectionProps| {
        let inner = blocks.iter().filter_map(|b| b.as_para()).filter_map(|p| p.section.as_deref());
        inner.chain([last]).map(page_of).collect::<Vec<_>>()
    };
    if sections(was, &before.last_section) != sections(now, &after.last_section) {
        return Some(PAGE);
    }
    let parts = before.parts.iter().filter_map(|(id, was)| after.parts.get(id).map(|now| changed(&was.blocks, &now.blocks)));
    std::iter::once((was, now)).chain(parts).find_map(|(was, now)| {
        let (was, now) = (drawings(before, was, author), drawings(after, now, author));
        if was == now {
            return None;
        }
        // The one that changed, came or went says which sentence.
        let first = was.iter().zip(&now).find(|(a, b)| a != b).map(|(a, _)| *a);
        let odd = first.or_else(|| was.get(now.len()).copied()).or_else(|| now.get(was.len()).copied());
        Some(if matches!(odd, Some(InlineObject::Image { .. })) { IMAGE } else { OBJECT })
    })
}

fn page_settings_differ(a: &Document, b: &Document) -> bool {
    let (a, b) = (&a.settings, &b.settings);
    a.page_color != b.page_color
        || a.page_picture != b.page_picture
        || a.watermark != b.watermark
        || a.even_odd_headers != b.even_odd_headers
        || a.mirror_margins != b.mirror_margins
        || a.auto_hyphenation != b.auto_hyphenation
        || a.hyphenation_zone != b.hyphenation_zone
        || a.hyphenate_caps != b.hyphenate_caps
        || a.consecutive_hyphen_limit != b.consecutive_hyphen_limit
}

/// The section without its headers and footers: words in those are suggestions of their own.
fn page_of(s: &SectionProps) -> SectionProps {
    SectionProps { headers: Default::default(), footers: Default::default(), ..s.clone() }
}

/// The blocks between the shared ones at the start and the shared ones at the end.
fn changed<'a>(a: &'a Blocks, b: &'a Blocks) -> (&'a [Arc<Block>], &'a [Arc<Block>]) {
    let (mut a, mut b): (&[Arc<Block>], &[Arc<Block>]) = (a, b);
    while let ([x, rest_a @ ..], [y, rest_b @ ..]) = (a, b)
        && Arc::ptr_eq(x, y)
    {
        (a, b) = (rest_a, rest_b);
    }
    while let ([rest_a @ .., x], [rest_b @ .., y]) = (a, b)
        && Arc::ptr_eq(x, y)
    {
        (a, b) = (rest_a, rest_b);
    }
    (a, b)
}

/// The images and drawings in `blocks`, tables included, that `author` didn't suggest.
fn drawings<'a>(doc: &'a Document, blocks: &'a [Arc<Block>], author: &str) -> Vec<&'a InlineObject> {
    let mut out = Vec::new();
    let mut of_para = |p: &'a Paragraph| {
        out.extend(p.objects_with_offsets().filter(|(_, o)| o.is_drawing()).filter_map(|(off, o)| {
            let by = p.props_of_char(off).ins.and_then(|r| doc.revisions.get(r as usize));
            by.is_none_or(|r| r.author != author).then_some(o)
        }));
    };
    // Last first on the stack, so that they come off in order; nested tables need no recursion.
    let mut todo: Vec<&'a Arc<Block>> = blocks.iter().rev().collect();
    while let Some(b) = todo.pop() {
        match &**b {
            Block::Para(p) => of_para(p),
            Block::Table(t) => todo.extend(t.rows.iter().rev().flat_map(|r| r.cells.iter().rev()).flat_map(|c| c.blocks.iter().rev())),
        }
    }
    out
}
