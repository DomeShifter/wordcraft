mod host;

pub(crate) use host::{body as host_body, card as host_card, header as host_card_header, person_header as host_person_header, ICON_SIZE as HOST_ICON};

use super::{BTreeMap, StoryRef, Stroke, Tokens, Ui, Value, WordApp, json, regular, semibold};

/// Draws the Comments pane: New Comment and scrollable comment and reply cards with edit, go-to,
/// reply, resolve or reopen, and delete actions.
pub(super) fn comments(app: &mut WordApp, ui: &mut Ui) {
    if let Some(look) = app.host_look.comments.clone() {
        return host::comments(app, ui, &look);
    }
    if crate::widgets::icon_text_button(ui, "newComment", tl!("New Comment"), regular(12.5)).clicked() {
        let _ = app.run("review.newComment", json!({"text": ""}));
    }
    ui.separator();
    let list = app.session.run("review.comments", &json!({})).unwrap_or_default();
    let t = Tokens::get(ui.ctx());
    // Comment ids are the document's own; another window's document has the same ones.
    let document = app.session.document_id();
    egui::ScrollArea::vertical().show(ui, |ui| {
        for c in list.as_array().cloned().unwrap_or_default() {
            let id = c.get("id").and_then(Value::as_u64).unwrap_or(0);
            let reply = c.get("parent").is_some_and(|p| !p.is_null());
            let when = u32::try_from(id).ok().and_then(|i| app.session.doc.comments.get(&i)).map(crate::local_time::comment_time).unwrap_or_default();
            egui::Frame::NONE.fill(t.input).stroke(Stroke::new(1.0, t.border)).corner_radius(6).inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if reply {
                    ui.add_space(0.0);
                }
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(c.get("author").and_then(Value::as_str).unwrap_or("")).font(semibold(12.0)));
                    ui.label(egui::RichText::new(when).small().weak());
                    if c.get("resolved").and_then(Value::as_bool).unwrap_or(false) {
                        ui.label(egui::RichText::new(tl!("Resolved")).small().color(t.green));
                    }
                });
                // Editable comment text (one undo step per edit, like the balloons).
                comment_editor(app, ui, id as u32, None, false);
                let open_key = egui::Id::unique(("comment_reply_open", document, id));
                let mut replying = ui.data(|d| d.get_temp::<bool>(open_key)).unwrap_or(false);
                ui.horizontal(|ui| {
                    if ui.small_button(tl!("Go to")).clicked()
                        && let Some(a) = c.get("anchor").filter(|a| !a.is_null())
                    {
                        let _ = app.run("caret.set", json!({"pos": a}));
                    }
                    if ui.small_button(tl!("Reply")).clicked() {
                        replying = true;
                        ui.data_mut(|d| d.insert_temp(open_key, true));
                        ui.data_mut(|d| d.insert_temp(egui::Id::unique(("comment_reply_focus", document, id)), true));
                    }
                    let resolved = c.get("resolved").and_then(Value::as_bool).unwrap_or(false);
                    if ui.small_button(if resolved { tl!("Reopen") } else { tl!("Resolve") }).clicked() {
                        let _ = app.run("review.resolveComment", json!({"id": id}));
                    }
                    if ui.small_button(tl!("Delete")).clicked() {
                        let _ = app.run("review.deleteComment", json!({"id": id}));
                    }
                });
                if replying {
                    let focus = ui.data_mut(|d| d.remove_temp::<bool>(egui::Id::unique(("comment_reply_focus", document, id)))).unwrap_or(false);
                    if reply_editor(app, ui, id as u32, None, focus) {
                        ui.data_mut(|d| d.remove::<bool>(open_key));
                    }
                }
            });
            ui.add_space(6.0);
        }
    });
}

/// What has been typed in comment and reply fields but not yet written to the document (#1348).
/// Drafts belong to one document ([`Session::document_id`](wordcraft_engine::Session::document_id)):
/// when another document replaces it they are dropped, so a comment there with the same id never
/// shows them. A draft is removed only once its command succeeds; a refused edit keeps it.
#[derive(Default)]
pub(crate) struct CommentDrafts {
    document: u64,
    edits: BTreeMap<u32, String>,
    replies: BTreeMap<u32, String>,
    /// The comment field being typed in now: its text is written to the document as it is typed,
    /// and every edit of one sitting joins the first one's undo step.
    live: Option<LiveEdit>,
    /// A comment just made with New Comment: its field takes the keyboard, and the page doesn't
    /// take it back meanwhile. The count is the frames left to wait for the field to be drawn.
    focus: Option<(u32, u8)>,
}

/// A comment field's current sitting: which comment, its text when the sitting began (Escape
/// puts it back), and the document's revision after our last write, if that write is the newest
/// change (then the next edit joins its undo step).
struct LiveEdit {
    id: u32,
    original: String,
    rev: Option<u64>,
}

impl CommentDrafts {
    /// The drafts for `document`, dropping any left from another one.
    fn of(&mut self, document: u64) -> &mut Self {
        if self.document != document {
            self.edits.clear();
            self.replies.clear();
            self.live = None;
            self.focus = None;
            self.document = document;
        }
        self
    }

    /// Nothing typed and not yet written.
    pub(crate) fn is_empty(&self) -> bool {
        self.edits.is_empty() && self.replies.is_empty()
    }
}

/// The pending draft of comment `id`'s text in the open document, if any.
#[cfg(test)]
pub(crate) fn comment_draft(app: &WordApp, id: u32) -> Option<String> {
    let d = &app.comment_drafts;
    if d.document == app.session.document_id() { d.edits.get(&id).cloned() } else { None }
}

/// Put a draft in comment `id`'s field, as if typed and then refused by the document.
#[cfg(test)]
pub(crate) fn set_comment_draft(app: &mut WordApp, id: u32, text: &str) {
    drafts(app).edits.insert(id, text.to_string());
}

/// Whether the open document has a comment or reply draft not yet written to it (typed, or
/// kept after the document refused it): closing the page would lose it.
pub(crate) fn has_comment_drafts(app: &WordApp) -> bool {
    let d = &app.comment_drafts;
    d.document == app.session.document_id() && !(d.edits.is_empty() && d.replies.is_empty())
}

impl WordApp {
    /// The comments of the open document whose reply box has words that aren't posted yet. A host page
    /// that changes the document itself (Starbase's Docs, when somebody else saved comments) must not
    /// take these comments away: the box, and the words, would go with them.
    pub fn replies_typed(&self) -> Vec<u32> {
        let d = &self.comment_drafts;
        let typed = d.replies.iter().filter(|(_, text)| !text.trim().is_empty()).map(|(id, _)| *id);
        if d.document == self.session.document_id() { typed.collect() } else { Vec::new() }
    }
}

fn drafts(app: &mut WordApp) -> &mut CommentDrafts {
    let document = app.session.document_id();
    app.comment_drafts.of(document)
}

/// The comment whose field is about to take the keyboard (New Comment just made it), if any.
pub(crate) fn focused_comment(app: &mut WordApp) -> Option<u32> {
    drafts(app).focus.map(|(id, _)| id)
}

/// Give the keyboard to comment `id`'s field (its pane card or balloon): New Comment puts the
/// caret in the new comment, as Word and Google Docs do.
pub(crate) fn focus_comment(app: &mut WordApp, id: u32) {
    drafts(app).focus = Some((id, COMMENT_FOCUS_FRAMES));
}

/// Frames a new comment's field has to be drawn and take the keyboard before the page may take
/// it back (when neither the pane nor a balloon shows the comment).
const COMMENT_FOCUS_FRAMES: u8 = 10;

/// Whether a comment field is about to take the keyboard, so the page must not ask for it this
/// frame. Called once a frame by the page; each call uses up one frame of the wait.
pub(crate) fn take_comment_focus_frame(app: &mut WordApp) -> bool {
    let d = drafts(app);
    match d.focus.as_mut() {
        Some((_, 0)) => {
            d.focus = None;
            false
        }
        Some((_, left)) => {
            *left -= 1;
            true
        }
        None => false,
    }
}

/// A comment's text, editable in place (the Comments pane and the balloons). Every edit is
/// written to the document as it is typed (so a save, an autosave or closing the page never
/// misses it), and the edits of one sitting in the field are one `review.editComment` undo step.
/// Gives a card's text box the accessible name `label` (its hint text is not a name), so it can be
/// found and announced (StarDocs card 359).
fn name_field(ui: &Ui, field: &egui::Response, label: &str) {
    ui.ctx().accesskit_node_builder(field.id, |n| n.set_label(label));
}

/// Escape puts back the text the field had when the sitting began.
pub(crate) fn comment_editor(app: &mut WordApp, ui: &mut Ui, id: u32, font: Option<egui::FontId>, focus: bool) {
    let Some(part) = app.session.doc.comments.get(&id).map(|c| c.part) else { return };
    let draft = drafts(app).edits.get(&id).cloned();
    let mut text = draft.unwrap_or_else(|| app.session.doc.plain_text(StoryRef::Part(part)));
    // Read-only where comments can't change (a protected document), so nothing is typed in vain.
    let editable = crate::widgets::enabled(app, "review.editComment");
    let field = field_id(app, ui, "comment_edit", id);
    let mut edit = egui::TextEdit::multiline(&mut text)
        .id(field)
        .interactive(editable)
        .desired_rows(1)
        .desired_width(f32::INFINITY)
        .hint_text(tl!("Add a comment"));
    if let Some(f) = &font {
        edit = edit.font(f.clone());
    }
    // Under a host look a comment reads as text, not as a box to type in, until it is clicked
    // (StarDocs 0009); the same padding keeps the text where it is.
    if app.host_look.comments.is_some() && !ui.memory(|m| m.has_focus(field)) {
        edit = edit.frame(egui::Frame::NONE.inner_margin(ui.spacing().button_padding));
    }
    let r = capped_field(ui, field.with("scroll"), font.as_ref(), edit);
    // Only a box someone can type in is named for typing; a read-only comment is just its text.
    if editable {
        name_field(ui, &r, &tl!("Add a comment"));
    }
    let wanted = drafts(app).focus.is_some_and(|(f, _)| f == id);
    if wanted && r.has_focus() {
        drafts(app).focus = None;
    } else if focus || wanted {
        r.request_focus();
    }
    if r.changed() {
        let d = drafts(app);
        if d.live.as_ref().is_none_or(|l| l.id != id) {
            let original = app.session.doc.plain_text(StoryRef::Part(part));
            drafts(app).live = Some(LiveEdit { id, original, rev: None });
        }
        drafts(app).edits.insert(id, text);
        // A refusal is on the status line, and the draft stays in the field.
        let _ = write_live(app, id);
    }
    if r.lost_focus() {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            // Escape throws this sitting's typing away: the comment gets its text back.
            let original = drafts(app).live.take().filter(|l| l.id == id).map(|l| l.original);
            drafts(app).edits.remove(&id);
            if let Some(original) = original {
                drafts(app).edits.insert(id, original);
                let _ = commit_comment(app, id);
            }
        } else {
            let _ = commit_comment(app, id);
        }
        if drafts(app).live.as_ref().is_some_and(|l| l.id == id) {
            drafts(app).live = None;
        }
    }
}

/// Write comment `id`'s draft as part of the field's sitting: it joins the sitting's undo step
/// when our previous write is still the newest change.
fn write_live(app: &mut WordApp, id: u32) -> Result<(), String> {
    let rev = app.session.rev();
    let join = drafts(app).live.as_ref().is_some_and(|l| l.id == id && l.rev == Some(rev));
    let wrote = commit_comment_joined(app, id, join)?;
    let rev = app.session.rev();
    if wrote && let Some(l) = drafts(app).live.as_mut().filter(|l| l.id == id) {
        l.rev = Some(rev);
    }
    Ok(())
}

/// Lines of a comment's text that its card or balloon shows; longer text scrolls in its field and
/// is cut off in a balloon that isn't selected (#3382).
pub(crate) const COMMENT_ROWS: usize = 10;

/// The height a text field's frame and padding add to its text, in points.
const FIELD_FRAME: f32 = 4.0;

/// A comment or reply field at most [`COMMENT_ROWS`] lines tall. Longer text scrolls inside it,
/// and the field keeps its caret in view.
fn capped_field(ui: &mut Ui, scroll_id: egui::Id, font: Option<&egui::FontId>, edit: egui::TextEdit<'_>) -> egui::Response {
    let font = font.cloned().unwrap_or_else(|| egui::FontSelection::Default.resolve(ui.style()));
    let row = ui.fonts_mut(|f| f.row_height(&font));
    let max = row * COMMENT_ROWS as f32 + FIELD_FRAME;
    egui::ScrollArea::vertical().id_salt(scroll_id).max_height(max).auto_shrink([false, true]).show(ui, |ui| ui.add(edit)).inner
}

/// A comment field's widget id, per document: egui's own state for the field (its cursor, undo
/// history and scroll position) never carries over to another document's comment with the same id.
fn field_id(app: &WordApp, ui: &Ui, kind: &str, id: u32) -> egui::Id {
    ui.scope_id().with((kind, app.session.document_id(), id))
}

/// Write a comment's draft text back, when it has one that differs from the comment. The draft
/// is dropped once written (or when there is nothing to write); a refused edit keeps it.
pub(crate) fn commit_comment(app: &mut WordApp, id: u32) -> Result<(), String> {
    commit_comment_joined(app, id, false).map(|_| ())
}

/// [`commit_comment`], joining the previous undo step when `join`; returns whether it wrote.
fn commit_comment_joined(app: &mut WordApp, id: u32, join: bool) -> Result<bool, String> {
    let Some(text) = drafts(app).edits.get(&id).cloned() else { return Ok(false) };
    let mut wrote = false;
    if let Some(part) = app.session.doc.comments.get(&id).map(|c| c.part)
        && text != app.session.doc.plain_text(StoryRef::Part(part))
    {
        if join {
            app.session.join_next_undo();
        }
        app.run("review.editComment", json!({"id": id, "text": text}))?;
        wrote = true;
    }
    drafts(app).edits.remove(&id);
    Ok(wrote)
}

/// The comment a reply to `id` answers: replies to a reply join its thread.
fn thread_root(app: &WordApp, id: u32) -> u32 {
    match app.session.doc.comments.get(&id).and_then(|c| c.parent) {
        Some(p) if app.session.doc.comments.contains_key(&p) => p,
        _ => id,
    }
}

/// A field for replying to a comment. When it loses focus a non-empty reply is posted with
/// `review.reply`; returns true when the field is done (posted or left empty). A refused reply
/// keeps the field open with its text.
pub(crate) fn reply_editor(app: &mut WordApp, ui: &mut Ui, id: u32, font: Option<egui::FontId>, focus: bool) -> bool {
    reply_field(app, ui, id, font, focus, true)
}

/// [`reply_editor`]; without `post_on_blur` the reply is posted only by the caller (a host
/// look's Reply button), so clicking Cancel never posts it.
fn reply_field(app: &mut WordApp, ui: &mut Ui, id: u32, font: Option<egui::FontId>, focus: bool, post_on_blur: bool) -> bool {
    let mut text = drafts(app).replies.get(&id).cloned().unwrap_or_default();
    let editable = crate::widgets::enabled(app, "review.reply");
    // Someone who can't reply (a viewer, the public page) gets no reply box at all, not a dead one.
    if !editable {
        return false;
    }
    let field = field_id(app, ui, "comment_reply", id);
    let mut edit = egui::TextEdit::multiline(&mut text)
        .id(field)
        .interactive(editable)
        .desired_rows(1)
        .desired_width(f32::INFINITY)
        .hint_text(if post_on_blur { tl!("Write a reply") } else { tl!("Reply") });
    if let Some(f) = &font {
        edit = edit.font(f.clone());
    }
    // A host's reply box is a full-height field, as Docs' (StarDocs 0009).
    if app.host_look.comments.is_some() {
        edit = edit.margin(egui::vec2(10.0, 9.0));
    }
    let r = capped_field(ui, field.with("scroll"), font.as_ref(), edit);
    name_field(ui, &r, &tl!("Reply"));
    if focus {
        r.request_focus();
    }
    if r.changed() {
        drafts(app).replies.insert(id, text);
    }
    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        // Escape throws the reply away and closes the field.
        drafts(app).replies.remove(&id);
        return true;
    }
    post_on_blur && r.lost_focus() && commit_reply(app, id).is_ok()
}

/// Post a pending reply draft to comment `id` (nothing when there is none or it is blank). The
/// draft is dropped once posted; a refused reply keeps it.
pub(crate) fn commit_reply(app: &mut WordApp, id: u32) -> Result<(), String> {
    let Some(text) = drafts(app).replies.get(&id).cloned() else { return Ok(()) };
    if !text.trim().is_empty() && app.session.doc.comments.contains_key(&id) {
        let root = thread_root(app, id);
        app.run("review.reply", json!({"id": root, "text": text.trim_end()}))?;
    }
    drafts(app).replies.remove(&id);
    Ok(())
}

/// Write every pending comment and reply draft to the document, so a save has them and a close,
/// New or Open sees them as unsaved changes (#1348). Every draft is tried; the first refusal is
/// returned (and is on the status line), and refused drafts stay.
pub(crate) fn flush_comment_drafts(app: &mut WordApp) -> Result<(), String> {
    let (edits, replies): (Vec<u32>, Vec<u32>) = {
        let d = drafts(app);
        (d.edits.keys().copied().collect(), d.replies.keys().copied().collect())
    };
    let mut first = Ok(());
    for id in edits {
        let r = commit_comment(app, id);
        if first.is_ok() {
            first = r;
        }
    }
    for id in replies {
        let r = commit_reply(app, id);
        if first.is_ok() {
            first = r;
        }
    }
    first
}
