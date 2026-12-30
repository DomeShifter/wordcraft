//! The Comments pane under a host look (StarDocs 0008), drawn like Google Docs' comments: a
//! header with add and close buttons, one card per thread (author, time, text, replies, a reply
//! box), Comment / Cancel on a new comment and Reply / Cancel on a reply being written, and a
//! message when there are no comments. The commands are the same as WordCraft's pane.

use egui::{Align, Color32, RichText, Ui, vec2};
use serde_json::{Value, json};

use super::{comment_editor, commit_comment, commit_reply, drafts, field_id, reply_field};
use crate::WordApp;
use crate::host_look::{CommentsLook, pill, round_icon, with_buttons};

/// Round icon buttons in the header and on cards.
const ICON: f32 = 32.0;
/// The author's initial in a circle at the start of a card.
const AVATAR: f32 = 32.0;

pub(super) fn comments(app: &mut WordApp, ui: &mut Ui, look: &CommentsLook) {
    let hover = look.icon_color.gamma_multiply(0.1);
    ui.horizontal(|ui| {
        ui.label(RichText::new(tl!("Comments")).font(look.header_font.clone()).color(look.header_color));
        ui.with_layout(crate::rtl::far_side(ui, Align::Center), |ui| {
            if round_icon(ui, "close", tl!("Close"), ICON, look.icon_color, hover).clicked() {
                let _ = app.run("view.commentsPane", json!({"value": false}));
            }
            let can_add = crate::widgets::enabled(app, "review.newComment");
            if ui.add_enabled_ui(can_add, |ui| round_icon(ui, "plus", tl!("Add a comment"), ICON, look.icon_color, hover)).inner.clicked() {
                let _ = app.run("review.newComment", json!({"text": ""}));
            }
        });
    });
    ui.add_space(8.0);
    if !body(app, ui, look) {
        empty_hint(ui, look);
    }
}

fn empty_hint(ui: &mut Ui, look: &CommentsLook) {
    ui.vertical_centered(|ui| {
        ui.add_space(32.0);
        ui.label(RichText::new(tl!("No comments yet")).font(look.author_font.clone()).color(look.author_color));
        ui.add_space(4.0);
        ui.label(RichText::new(tl!("Select some text, then click + to add a comment.")).font(look.meta_font.clone()).color(look.meta_color));
    });
}

/// The filter, the thread cards and what is open of the tracked changes, without the header; false
/// (nothing drawn) when there is none of them.
pub(crate) fn body(app: &mut WordApp, ui: &mut Ui, look: &CommentsLook) -> bool {
    let list: Vec<Value> = app.session.run("review.comments", &json!({})).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
    let is_root = |c: &Value| c.get("parent").is_none_or(Value::is_null);
    // Listed after the threads: the suggestions, one per group (StarDocs card 360 S3), and suggested
    // formatting (0088), as they come in the text; then one line for every other open change (0084).
    let open = app.open_changes();
    app.canvas.pane_suggestion_rows.clear();
    app.canvas.pane_settle_all = None;
    app.canvas.pane_other_changes = None;
    if !list.iter().any(is_root) && open.is_empty() {
        return false;
    }
    // Accept all / Reject all (card 360 S4): the same commands as Tools > Review, for someone who may
    // settle suggestions, and only while they have something to settle. Each is one Undo step.
    if !open.is_empty() && crate::canvas::suggestion_card::may_settle(app) {
        let mut chosen = None;
        let spots = ui
            .horizontal(|ui| {
                let accept = crate::host_look::pill(ui, &look.buttons, &tl!("Accept all"), false);
                let reject = crate::host_look::pill(ui, &look.buttons, &tl!("Reject all"), false);
                if accept.clicked() {
                    chosen = Some("review.acceptAll");
                } else if reject.clicked() {
                    chosen = Some("review.rejectAll");
                }
                (accept.rect, reject.rect)
            })
            .inner;
        app.canvas.pane_settle_all = Some(spots);
        if let Some(cmd) = chosen {
            let _ = app.run(cmd, json!({}));
            return true;
        }
    }
    // Show all / only open / only resolved threads (kept per document while it is open).
    let filter_key = egui::Id::unique(("host_comment_filter", app.session.document_id()));
    let mut filter: u8 = ui.data(|d| d.get_temp(filter_key)).unwrap_or(0);
    ui.horizontal(|ui| {
        for (n, label) in [(0u8, tl!("All")), (1, tl!("Open")), (2, tl!("Resolved"))] {
            if ui.selectable_label(filter == n, RichText::new(label).font(look.meta_font.clone())).clicked() {
                filter = n;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(filter_key, filter));
    ui.add_space(6.0);
    app.canvas.pane_card_rects.clear();
    let active = crate::canvas::shown_comment(app);
    let resolved_of = |c: &Value| c.get("resolved").and_then(Value::as_bool).unwrap_or(false);
    with_buttons(&ui.ctx().clone(), Some(&look.buttons), || {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for c in list.iter().filter(|c| is_root(c) && (filter == 0 || (filter == 2) == resolved_of(c))) {
                let id = c.get("id").and_then(Value::as_u64).unwrap_or(0);
                let replies: Vec<&Value> = list.iter().filter(|r| r.get("parent").and_then(Value::as_u64) == Some(id)).collect();
                // A click on the card (not on its buttons or fields, which are drawn above this) moves
                // the caret into its anchored text: the page scrolls there and the text is highlighted.
                let h_key = egui::Id::unique(("host_pane_card_h", app.session.document_id(), id));
                let last: f32 = ui.data(|d| d.get_temp(h_key)).unwrap_or(60.0);
                let area = egui::Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), last));
                let hit = ui.interact(area, h_key.with("click"), egui::Sense::click());
                let frame = match (&look.margin, active == u32::try_from(id).ok()) {
                    (Some(m), true) => m.active_card,
                    _ => look.card,
                };
                let top = ui.cursor().min.y;
                card(app, ui, look, frame, c, &replies);
                ui.data_mut(|d| d.insert_temp(h_key, (ui.cursor().min.y - top).max(20.0)));
                let drawn = egui::Rect::from_min_size(area.min, vec2(area.width(), (ui.cursor().min.y - top).max(20.0)));
                app.canvas.pane_card_rects.push((u32::try_from(id).unwrap_or(0), drawn));
                // Anywhere on the card counts, its text, fields and buttons too (StarDocs 0019): they
                // keep their own click, and the page shows this thread's text as well. A comment
                // the click just deleted has nothing to show.
                let anywhere = ui.rect_contains_pointer(drawn) && ui.input(|i| i.pointer.primary_clicked());
                if (hit.clicked() || anywhere)
                    && u32::try_from(id).is_ok_and(|i| app.session.doc.comments.contains_key(&i))
                    && let Some(a) = c.get("anchor").filter(|a| !a.is_null())
                {
                    // A card selected beside the page earlier would keep the highlight on its own text.
                    crate::canvas::deselect_balloon(app);
                    let _ = app.run("caret.set", json!({"pos": a}));
                    app.canvas.scroll_to_caret = true;
                }
                ui.add_space(look.card_gap);
            }
            // Suggestions are pending changes: under All and Open, never under Resolved.
            if filter != 2 {
                suggestion_rows(app, ui, look, &open);
                other_changes(app, ui, look, &open);
            }
        });
    });
    true
}

/// The pane's last line (StarDocs 0084): how many open changes have no row above, and a button that
/// goes to the next of them, in a header or a note too. Nothing when all have a row.
fn other_changes(app: &mut WordApp, ui: &mut Ui, look: &CommentsLook, open: &wordcraft_engine::cmd::review::OpenChanges) {
    let count = open.others.len();
    if count == 0 {
        return;
    }
    let line = if count == 1 { tl!("1 other change").to_string() } else { crate::i18n::fmt(tl!("{n} other changes"), &[("n", &count.to_string())]) };
    let button = ui
        .horizontal(|ui| {
            ui.add(egui::Label::new(RichText::new(line).font(look.meta_font.clone()).color(look.meta_color)).selectable(false));
            open.has_place().then(|| pill(ui, &look.buttons, tl!("Go to"), false))
        })
        .inner;
    app.canvas.pane_other_changes = Some((count, button.as_ref().map(|b| b.rect)));
    if button.is_some_and(|b| b.clicked()) {
        crate::canvas::deselect_balloon(app);
        if wordcraft_engine::cmd::review::go_to_next_other(&mut app.session, open) {
            app.canvas.scroll_to_caret = true;
        }
    }
}

/// The suggestions, one row each. Only the rows in sight are drawn: a document can have hundreds, and
/// each is a card with buttons. The others keep their place, with the height they had when last drawn,
/// or that of the row above them until then.
fn suggestion_rows(app: &mut WordApp, ui: &mut Ui, look: &CommentsLook, open: &wordcraft_engine::cmd::review::OpenChanges) {
    let document = app.session.document_id();
    let mut height = 60.0_f32;
    for g in open.in_order() {
        let key = egui::Id::unique(("host_pane_suggestion_h", document, &g.start().path, g.start().off, g.kind()));
        height = ui.data(|d| d.get_temp(key)).unwrap_or(height);
        let area = egui::Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height));
        if ui.is_rect_visible(area) {
            // Its own ids, whichever rows are drawn before it.
            height = ui.scope_builder(egui::UiBuilder::new().scope_id(key.with("row")), |ui| suggestion_row(app, ui, look, g, (key, height))).inner;
            ui.data_mut(|d| d.insert_temp(key, height));
        } else {
            // The height kept has the space after the row in it, which egui adds here itself.
            ui.allocate_space(vec2(area.width(), (height - ui.spacing().item_spacing.y).max(0.0)));
        }
        ui.add_space(look.card_gap);
    }
}

/// One suggestion, of words or formatting, as a row of the pane: the card the margin shows (who, when,
/// the one line, tick and cross for someone who may settle it). The tick and the cross settle the whole
/// suggestion; a click anywhere else on the row selects its text, and Accept and Reject in the menu then
/// settle this one. `last` is its height when last drawn; returns the height now.
fn suggestion_row(
    app: &mut WordApp,
    ui: &mut Ui,
    look: &CommentsLook,
    g: wordcraft_engine::cmd::review::Card<'_>,
    (key, last): (egui::Id, f32),
) -> f32 {
    use crate::canvas::suggestion_card;
    let area = egui::Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), last));
    let hit = ui.interact(area, key.with("click"), egui::Sense::click());
    let buttons = suggestion_card::may_settle(app);
    let top = ui.cursor().min.y;
    let (settle, (accept, reject)) = suggestion_card::contents(app, ui, look, look.card, g, buttons);
    let height = (ui.cursor().min.y - top).max(20.0);
    let drawn = egui::Rect::from_min_size(area.min, vec2(area.width(), height));
    let line = suggestion_card::card_line(app, g);
    app.canvas.pane_suggestion_rows.push(crate::canvas::PaneSuggestionRow {
        rect: drawn,
        author: g.author().to_string(),
        line,
        buttons,
        accept,
        reject,
    });
    // The tick and the cross settle what this row says; the engine refuses when it has gone.
    if let Some(accept) = settle
        && buttons
    {
        let _ = app.run(if accept { "review.accept" } else { "review.reject" }, json!({ "card": g.id() }));
        return height;
    }
    // Anywhere else on the row (the buttons keep their own click): all of it is selected.
    if hit.clicked() || (ui.rect_contains_pointer(drawn) && ui.input(|i| i.pointer.primary_clicked()) && settle.is_none()) {
        crate::canvas::deselect_balloon(app);
        wordcraft_engine::cmd::review::go_to_card(&mut app.session, g);
        app.canvas.scroll_to_caret = true;
    }
    height
}

/// One thread: the comment, its replies, and the reply box (or Comment / Cancel on a new one),
/// in `frame` (the pane's card, or a selected card beside the page, StarDocs 0009).
pub(crate) fn card(app: &mut WordApp, ui: &mut Ui, look: &CommentsLook, frame: egui::Frame, c: &Value, replies: &[&Value]) {
    let id = c.get("id").and_then(Value::as_u64).and_then(|i| u32::try_from(i).ok()).unwrap_or(0);
    let resolved = c.get("resolved").and_then(Value::as_bool).unwrap_or(false);
    let document = app.session.document_id();
    // A comment is "new" from when it is drawn with no text until Comment or Cancel.
    let new_key = egui::Id::unique(("host_comment_new", document, id));
    let empty = c.get("text").and_then(Value::as_str).is_none_or(|t| t.trim().is_empty());
    if empty {
        ui.data_mut(|d| d.insert_temp(new_key, true));
    }
    let is_new = ui.data(|d| d.get_temp::<bool>(new_key)).unwrap_or(false);
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        header(app, ui, look, c, true, resolved);
        ui.add_space(4.0);
        let field = field_id(app, ui, "comment_edit", id);
        comment_editor(app, ui, id, Some(look.text_font.clone()), false);
        if is_new {
            ui.add_space(8.0);
            let typed = drafts(app).edits.get(&id).is_some_and(|t| !t.trim().is_empty()) || !empty;
            button_row(ui, |ui| {
                // Far side first: Comment at the end, Cancel before it.
                if ui.add_enabled_ui(typed, |ui| pill(ui, &look.buttons, tl!("Comment"), true)).inner.clicked() {
                    let _ = commit_comment(app, id);
                    ui.data_mut(|d| d.remove::<bool>(new_key));
                    ui.memory_mut(|m| m.surrender_focus(field));
                    // As in Google Docs: the keyboard goes back to the page (StarDocs card 359).
                    app.canvas.want_focus = true;
                }
                if pill(ui, &look.buttons, tl!("Cancel"), false).clicked() {
                    drafts(app).edits.remove(&id);
                    drafts(app).live = None;
                    ui.data_mut(|d| d.remove::<bool>(new_key));
                    let _ = app.run("review.deleteComment", json!({"id": id}));
                    app.canvas.want_focus = true;
                }
            });
            return;
        }
        for r in replies {
            let rid = r.get("id").and_then(Value::as_u64).and_then(|i| u32::try_from(i).ok()).unwrap_or(0);
            ui.add_space(8.0);
            header(app, ui, look, r, false, false);
            ui.add_space(2.0);
            comment_editor(app, ui, rid, Some(look.text_font.clone()), false);
        }
        if resolved {
            return;
        }
        ui.add_space(8.0);
        reply_field(app, ui, id, Some(look.text_font.clone()), false, false);
        if drafts(app).replies.get(&id).is_some_and(|t| !t.trim().is_empty()) {
            ui.add_space(6.0);
            button_row(ui, |ui| {
                if pill(ui, &look.buttons, tl!("Reply"), true).clicked() {
                    let _ = commit_reply(app, id);
                    app.canvas.want_focus = true;
                }
                if pill(ui, &look.buttons, tl!("Cancel"), false).clicked() {
                    drafts(app).replies.remove(&id);
                }
            });
        }
    });
}

/// A row of pill buttons at the far side, one button tall.
fn button_row(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.with_layout(crate::rtl::far_side(ui, Align::Center), add);
    });
}

/// Author (bold), time (grey) and, on a thread's first comment, Resolve and the ⋮ menu.
pub(crate) fn header(app: &mut WordApp, ui: &mut Ui, look: &CommentsLook, c: &Value, root: bool, resolved: bool) {
    let id = c.get("id").and_then(Value::as_u64).unwrap_or(0);
    let author = c.get("author").and_then(Value::as_str).unwrap_or("").to_string();
    let when = u32::try_from(id).ok().and_then(|i| app.session.doc.comments.get(&i)).map(crate::local_time::comment_time).unwrap_or_default();
    let hover = look.icon_color.gamma_multiply(0.1);
    let meta = if resolved { format!("{when} · {}", tl!("Resolved")) } else { when };
    let colour = app.author_avatar_colour(&author, look.buttons.fill);
    person_header(ui, look, &author, colour, &meta, root.then_some(|ui: &mut Ui| {
        let more = round_icon(ui, "more", tl!("More options"), ICON, look.icon_color, hover);
        egui::Popup::menu(&more).show(|ui| {
            if ui.button(tl!("Go to")).clicked()
                && let Some(a) = c.get("anchor").filter(|a| !a.is_null())
            {
                let _ = app.run("caret.set", json!({"pos": a}));
            }
            if resolved && ui.button(tl!("Reopen")).clicked() {
                let _ = app.run("review.resolveComment", json!({"id": id}));
            }
            if ui.button(tl!("Delete")).clicked() {
                let _ = app.run("review.deleteComment", json!({"id": id}));
                app.canvas.want_focus = true;
            }
        });
        if !resolved && round_icon(ui, "check", tl!("Resolve"), ICON, look.buttons.fill, hover).clicked() {
            let _ = app.run("review.resolveComment", json!({"id": id}));
        }
    }));
}

/// A card's top row: the person's round initial, their name over `meta` (the time), and `buttons`
/// at the far side, all on one vertical centre. The comment cards and the suggestion card
/// (StarDocs card 360) share it.
pub(crate) fn person_header(ui: &mut Ui, look: &CommentsLook, author: &str, colour: Color32, meta: &str, buttons: Option<impl FnOnce(&mut Ui)>) {
    ui.horizontal(|ui| {
        avatar(ui, author, colour);
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            // Words, not text to copy: the arrow, and a click goes to the card (StarDocs 0061).
            ui.add(egui::Label::new(RichText::new(author).font(look.author_font.clone()).color(look.author_color)).selectable(false));
            ui.add(egui::Label::new(RichText::new(meta).font(look.meta_font.clone()).color(look.meta_color)).selectable(false));
        });
        if let Some(buttons) = buttons {
            ui.with_layout(crate::rtl::far_side(ui, Align::Center), buttons);
        }
    });
}

/// The look's round icon button size, for cards that add their own buttons.
pub(crate) const ICON_SIZE: f32 = ICON;

/// The author's first letter, white on a filled circle.
fn avatar(ui: &mut Ui, author: &str, fill: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(AVATAR, AVATAR), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), AVATAR / 2.0, fill);
    let initial: String = author.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, initial, egui::FontId::proportional(15.0), Color32::WHITE);
}

#[cfg(test)]
mod person_colour_tests {
    use super::*;

    fn red(_: &str) -> Color32 {
        Color32::from_rgb(0xD9, 0x30, 0x25)
    }

    #[test]
    fn comment_avatar_takes_the_hosts_person_colour() {
        let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
        let blue = Color32::from_rgb(0x0B, 0x57, 0xD0);
        assert_eq!(app.author_avatar_colour("Ada", blue), blue);
        app.set_person_colour(red);
        assert_eq!(app.author_avatar_colour("Ada", blue), red("Ada"));
    }
}
