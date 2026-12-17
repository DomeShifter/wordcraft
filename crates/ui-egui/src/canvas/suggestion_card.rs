//! The suggestion card (StarDocs card 360): a real click on a suggestion's removed or added
//! text opens one card beside the page for the whole suggestion, like a comment's card: who,
//! when, and one line ("Replace: old with new", "Add: new", "Delete: old"). A tick accepts the
//! whole suggestion, a cross rejects it. Someone who may not change the document (viewing,
//! commenting, a protected document) sees the same card without the buttons.
//!
//! The card is opened by a click only, never by the caret moving or typing, and closes when the
//! selection changes (the caret moves, anything is typed) or another click lands.

use egui::{Rect, Sense, Ui, vec2};
use serde_json::json;
use wordcraft_doc::Pos;
use wordcraft_engine::Selection;
use wordcraft_engine::cmd::pos_json;
use wordcraft_engine::cmd::review::{Suggestion, suggestion_at, suggestion_groups};
use wordcraft_layout::DocLayout;

use super::over_balloon;
use crate::WordApp;
use crate::host_look::{CommentsLook, MarginLook};

/// The key a suggestion card's height is kept under, beside the comment threads' ids.
pub(super) const CARD_ID: u32 = u32::MAX;

/// A suggestion card that is open: the letter that was clicked, and the selection it left, which
/// closes the card as soon as it changes.
#[derive(Clone, Debug, PartialEq)]
pub struct SuggestionCard {
    /// Where the click landed (a boundary), and whether the letter clicked is the one before it.
    pub pos: Pos,
    pub before: bool,
    caret: Selection,
    /// The card's rect and whether it has Accept / Reject, as last drawn (tests, control channel).
    pub rect: Rect,
    pub buttons: bool,
    /// Who made it and the one line it shows, as last drawn.
    pub author: String,
    pub line: String,
    /// Where the tick and the cross were drawn (screen), for the test hook.
    pub accept_rect: Rect,
    pub reject_rect: Rect,
}

/// The card's one line of text, as shown (and as its accessible label).
pub fn card_line(g: &Suggestion) -> String {
    match g.kind() {
        "replace" => format!("{}: {} {} {}", tl!("Replace"), g.old, tl!("with"), g.new),
        "insert" => format!("{}: {}", tl!("Add"), g.new),
        _ => format!("{}: {}", tl!("Delete"), g.old),
    }
}

/// A real primary click on the page: opens the card when it landed on a suggestion's removed or
/// added text, else closes any open one. Called after the click has moved the caret.
pub(super) fn on_click(app: &mut WordApp, resp: &egui::Response, rects: &[Rect], layout: &DocLayout, scale: f32) {
    if !resp.clicked() {
        return;
    }
    app.canvas.suggestion = None;
    let Some(p) = resp.interact_pointer_pos() else { return };
    if over_balloon(app, p) {
        return;
    }
    let Some((page, x, y)) = super::page_at(rects, layout, scale, p) else { return };
    let story = app.session.sel.focus.story;
    let Some(pos) = layout.hit(page, x, y, story) else { return };
    // The letter clicked is the one on the side of the boundary the pointer is on.
    let before = layout.caret_on(&pos, app.session.page_hint).is_some_and(|c| c.page == page && x < c.x);
    if suggestion_at(&suggestion_groups(&app.session, story), &pos, before).is_some() {
        app.canvas.suggestion = Some(SuggestionCard { pos, before, caret: app.session.sel.clone(), rect: Rect::NOTHING, buttons: false, author: String::new(), line: String::new(), accept_rect: Rect::NOTHING, reject_rect: Rect::NOTHING });
    }
}

/// The open card's suggestion. Closes the card when the selection has moved or the suggestion is
/// gone (settled, undone, edited away).
pub(super) fn open(app: &mut WordApp) -> Option<Suggestion> {
    let card = app.canvas.suggestion.as_ref()?;
    let found = (app.session.sel == card.caret)
        .then(|| {
            let list = suggestion_groups(&app.session, card.pos.story);
            suggestion_at(&list, &card.pos, card.before).and_then(|i| list.into_iter().nth(i))
        })
        .flatten();
    if found.is_none() {
        app.canvas.suggestion = None;
    }
    found
}

/// Whether this person may accept or reject: not while viewing or only commenting (also a public
/// link), not in a protected document (the engine refuses there too).
fn may_settle(app: &WordApp) -> bool {
    !app.session.view.viewing && !app.session.view.commenting && app.session.doc.settings.protection.is_none()
}

/// Draws the card at `at`, `width` wide, and returns its rect. The card's own click area goes in
/// first (at last frame's height), so a click on its padding stays on the card.
pub(super) fn draw(app: &mut WordApp, ui: &mut Ui, look: &CommentsLook, margin: &MarginLook, g: &Suggestion, at: egui::Pos2, width: f32, last: f32) -> Rect {
    let _ = ui.interact(Rect::from_min_size(at, vec2(width, last)), ui.scope_id().with("suggestion_card"), Sense::click());
    let buttons = may_settle(app);
    let t = crate::theme::Tokens::get(ui.ctx());
    let colour = app.author_avatar_colour(&g.author, look.buttons.fill);
    let meta = crate::local_time::revision_time(&g.date);
    let hover = look.icon_color.gamma_multiply(0.1);
    let mut settle: Option<bool> = None;
    let mut spots = (Rect::NOTHING, Rect::NOTHING);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(at, vec2(width, 20_000.0))).layout(egui::Layout::top_down(egui::Align::Min)));
    margin.active_card.show(&mut child, |ui| {
        ui.set_width(ui.available_width());
        let who = if g.author.is_empty() { tl!("Author").to_string() } else { g.author.clone() };
        crate::panes::host_person_header(ui, look, &who, colour, &meta, buttons.then_some(|ui: &mut Ui| {
            // Far side first: the cross at the end, the tick before it.
            let no = crate::host_look::round_icon(ui, "close", tl!("Reject"), crate::panes::HOST_ICON, look.icon_color, hover);
            spots.1 = no.rect;
            if no.clicked() {
                settle = Some(false);
            }
            let yes = crate::host_look::round_icon(ui, "check", tl!("Accept"), crate::panes::HOST_ICON, look.buttons.fill, hover);
            spots.0 = yes.rect;
            if yes.clicked() {
                settle = Some(true);
            }
        }));
        ui.add_space(4.0);
        // The removed text struck out on red, the added text on green; the words between plain.
        let font = look.text_font.clone();
        let part = |text: &str, color: egui::Color32, chip: Option<egui::Color32>, strike: bool| {
            let mut f = egui::TextFormat::simple(font.clone(), color);
            if let Some(c) = chip {
                f.background = c;
            }
            if strike {
                f.strikethrough = egui::Stroke::new(1.0, color);
            }
            (text.to_string(), f)
        };
        let (label, with) = match g.kind() {
            "replace" => (tl!("Replace"), true),
            "insert" => (tl!("Add"), false),
            _ => (tl!("Delete"), false),
        };
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = ui.available_width();
        let mut parts = vec![part(&format!("{label}: "), look.meta_color, None, false)];
        if !g.old.is_empty() {
            parts.push(part(&g.old, t.red, Some(t.red.gamma_multiply(0.18)), true));
        }
        if with {
            parts.push(part(&format!(" {} ", tl!("with")), look.meta_color, None, false));
        }
        if !g.new.is_empty() {
            parts.push(part(&g.new, t.green, Some(t.green.gamma_multiply(0.18)), false));
        }
        for (text, format) in parts {
            job.append(&text, 0.0, format);
        }
        let r = ui.add(egui::Label::new(job).selectable(false));
        // The line as one label: what the card says, for a screen reader and for tests.
        let line = card_line(g);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &line));
    });
    let rect = child.min_rect();
    if let Some(card) = app.canvas.suggestion.as_mut() {
        card.rect = rect;
        card.buttons = buttons;
        (card.accept_rect, card.reject_rect) = spots;
        card.author.clone_from(&g.author);
        card.line = card_line(g);
    }
    app.canvas.balloon_rects.push((CARD_ID, rect));
    // The tick and the cross settle the whole suggestion where it was clicked, whichever part.
    if let Some(accept) = settle
        && buttons
        && let Some(card) = app.canvas.suggestion.take()
    {
        let params = json!({ "pos": pos_json(&card.pos), "side": if card.before { "before" } else { "after" } });
        let _ = app.run(if accept { "review.accept" } else { "review.reject" }, params);
    }
    rect
}

/// Where the card goes: level with the suggestion's first line.
pub(super) fn top_left(g: &Suggestion, layout: &DocLayout, rects: &[Rect], scale: f32, page_hint: usize) -> Option<(usize, f32, f32)> {
    let caret = layout.caret_on(&g.start, page_hint)?;
    let pr = rects.get(caret.page)?;
    let s = layout.pages.get(caret.page).map_or(scale, |p| super::pages::page_screen_scale(*pr, p, scale));
    let top = pr.min.y + caret.top * s;
    Some((caret.page, top, top + caret.height * s))
}
