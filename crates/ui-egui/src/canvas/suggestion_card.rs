//! The suggestion card (StarDocs card 360): a real click on a suggestion's removed or added
//! text opens one card beside the page for the whole suggestion, like a comment's card: who,
//! when, and one line ("Replace: old with new", "Add: new", "Delete: old", "Add 2 rows: new"). A tick accepts the
//! whole suggestion, a cross rejects it. Someone who may not change the document (viewing,
//! commenting, a protected document) sees the same card without the buttons.
//!
//! Suggested formatting has the same card (0088): "Format: Bold". In one place the words come first;
//! once they are settled, a click opens the formatting's card. The Comments panel lists both. A comment
//! on the clicked text goes before formatting, and a paragraph's card opens only beside the page.
//!
//! The card is opened by a click only, never by the caret moving or typing, and closes when the
//! selection changes (the caret moves, anything is typed) or another click lands.

use std::collections::HashMap;
use std::sync::Arc;

use egui::{Rect, Sense, Ui, vec2};
use serde_json::json;
use wordcraft_doc::Pos;
use wordcraft_engine::Selection;
use wordcraft_engine::cmd::review::{Card, CardId, CardKind, FormatChange, OpenChanges, Suggestion};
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
    /// What it is about: the card never turns into another one in the same place.
    pub kind: CardKind,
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

/// One suggestion row of the Comments pane as last drawn (tests, control channel).
#[derive(Clone, Debug, PartialEq)]
pub struct PaneSuggestionRow {
    pub rect: Rect,
    pub author: String,
    pub line: String,
    pub buttons: bool,
    pub accept: Rect,
    pub reject: Rect,
}

fn rgb(r: u8, g: u8, b: u8) -> egui::Color32 {
    egui::Color32::from_rgb(r, g, b)
}

/// A piece of the card's line: what is done, and to which text.
struct Part {
    /// "Add 2 rows"; "with" goes on from the part before it.
    label: String,
    goes_on: bool,
    /// Whether the text is named after the label; an empty row has none.
    names: bool,
    text: String,
    shown: Shown,
}

/// How a part's text is drawn.
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Removed,
    Added,
    /// What formatting it is: no text of the document.
    Plain,
}

/// What a card says: its parts in order, and the one line of text they make.
pub(crate) struct CardText {
    parts: Vec<Part>,
    line: String,
}

/// Which card in one version of the document: what it is about, where, and whose.
type CardKey = (CardKind, Pos, Pos, String);

/// The texts of the cards drawn, for as long as the document and the language stay the same: a list of
/// hundreds is drawn many times a second.
#[derive(Default)]
pub(crate) struct CardTexts {
    of: Option<((u64, u64), crate::i18n::Lang)>,
    texts: HashMap<CardKey, Arc<CardText>>,
}

/// What `card`, one of the document's open changes as it is now, says.
fn card_text(app: &WordApp, card: Card<'_>) -> Arc<CardText> {
    let now = ((app.session.document_id(), app.session.rev()), crate::i18n::current());
    let key = (card.kind(), card.start().clone(), card.end().clone(), card.author().to_string());
    let mut kept = app.canvas.card_texts.borrow_mut();
    if kept.of != Some(now) {
        *kept = CardTexts { of: Some(now), texts: HashMap::new() };
    }
    kept.texts
        .entry(key)
        .or_insert_with(|| {
            let parts = match card {
                Card::Words(g) => words_parts(g),
                Card::Format(f) => vec![format_part(app, f)],
            };
            let line = one_line(&parts);
            Arc::new(CardText { parts, line })
        })
        .clone()
}

/// "Format: Bold, Size: 14 pt".
fn format_part(app: &WordApp, f: &FormatChange) -> Part {
    let what = crate::panes::describe_change(&f.props, &app.session.doc, f.paragraph).join(", ");
    Part { label: tl!("Format").to_string(), goes_on: false, names: !what.is_empty(), text: what, shown: Shown::Plain }
}

fn words_parts(g: &Suggestion) -> Vec<Part> {
    let named = |text: &str| !text.is_empty() || g.rows_deleted + g.rows_added == 0;
    let part = |label: String, text: &str, removed| Part {
        label,
        goes_on: false,
        names: named(text),
        text: text.into(),
        shown: if removed { Shown::Removed } else { Shown::Added },
    };
    let rows = |one: &str, more: &str, n: usize| if n == 1 { one.to_string() } else { crate::i18n::fmt(more, &[("n", &n.to_string())]) };
    let kind = g.kind();
    if kind == "replace" && g.rows_deleted + g.rows_added == 0 {
        return vec![part(tl!("Replace").to_string(), &g.old, true), Part { goes_on: true, ..part(tl!("with").to_string(), &g.new, false) }];
    }
    let mut out = Vec::new();
    if kind != "insert" {
        let label = if g.rows_deleted == 0 { tl!("Delete").to_string() } else { rows(tl!("Delete row"), tl!("Delete {n} rows"), g.rows_deleted) };
        out.push(part(label, &g.old, true));
    }
    if kind != "delete" {
        let label = if g.rows_added == 0 { tl!("Add").to_string() } else { rows(tl!("Add row"), tl!("Add {n} rows"), g.rows_added) };
        out.push(part(label, &g.new, false));
    }
    out
}

/// The card's one line of text, as shown (and as its accessible label).
pub fn card_line(app: &WordApp, card: Card<'_>) -> String {
    card_text(app, card).line.clone()
}

fn one_line(parts: &[Part]) -> String {
    let mut line = String::new();
    for p in parts {
        if !line.is_empty() {
            line.push_str(if p.goes_on { " " } else { "; " });
        }
        line.push_str(&p.label);
        if p.names {
            line.push_str(if p.goes_on { " " } else { ": " });
            line.push_str(&p.text);
        }
    }
    line
}

/// A real primary click on the page: opens the card when it landed on a suggestion's removed or
/// added text or on suggested formatting, else closes any open one. Called after the click has moved the caret.
pub(super) fn on_click(app: &mut WordApp, resp: &egui::Response, rects: &[Rect], layout: &DocLayout, scale: f32) {
    if !resp.clicked_by(egui::PointerButton::Primary) {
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
    let kind = app.open_changes().card_at(&app.session.doc, &pos, before, None).map(Card::kind);
    if let Some(kind) = kind.filter(|k| opens(app, *k, rects.get(page))) {
        app.canvas.suggestion = Some(SuggestionCard { pos, before, kind, caret: app.session.sel.clone(), rect: Rect::NOTHING, buttons: false, author: String::new(), line: String::new(), accept_rect: Rect::NOTHING, reject_rect: Rect::NOTHING });
    }
}

/// Whether a click on `page` opens a card of this kind. Words always have theirs. A comment on the
/// clicked text, where comments show, goes before formatting. A paragraph's card needs room beside the
/// page: over the page it would cover the text with every click in it; the Comments panel has it too.
fn opens(app: &WordApp, kind: CardKind, page: Option<&Rect>) -> bool {
    if kind == CardKind::Words {
        return true;
    }
    let column = super::geometry::host_margin(app).is_some();
    let commented = || {
        let id = wordcraft_engine::cmd::review::comment_range_at_caret(&app.session);
        id.and_then(|id| app.session.doc.comments.get(&id)).is_some_and(|c| c.parent.is_none())
    };
    if column && commented() {
        return false;
    }
    let room = || {
        let reserved = column && app.comments_beside != crate::CommentsBeside::Icons;
        let margin = super::geometry::host_margin_look(app);
        reserved || margin.zip(page).is_some_and(|(m, page)| beside(m, app.canvas.cards_view, *page).is_some())
    };
    kind != CardKind::Paragraph || room()
}

/// Where a card starts beside `page` when the window (`view`) has the room for it there.
pub(super) fn beside(margin: &MarginLook, view: Rect, page: Rect) -> Option<f32> {
    let x = page.max.x + margin.gap;
    (x + card_width(margin, view) <= view.max.x - 8.0).then_some(x)
}

pub(super) fn card_width(margin: &MarginLook, view: Rect) -> f32 {
    margin.card_width.min(view.width() - 16.0)
}

/// The open card's change, and the list it is in. Closes the card when the selection has moved or
/// the change is gone (settled, undone, edited away).
pub(super) fn open(app: &mut WordApp) -> Option<(Arc<OpenChanges>, CardId)> {
    let card = app.canvas.suggestion.as_ref()?;
    let found = if app.session.sel == card.caret {
        let open = app.open_changes();
        let id = open.card_at(&app.session.doc, &card.pos, card.before, Some(card.kind)).map(Card::id);
        id.map(|id| (open, id))
    } else {
        None
    };
    if found.is_none() {
        app.canvas.suggestion = None;
    }
    found
}

/// Whether this person may accept or reject: not while viewing or only commenting (also a public
/// link), not in a protected document (the engine refuses there too).
pub(crate) fn may_settle(app: &WordApp) -> bool {
    !app.session.view.viewing && !app.session.view.commenting && app.session.doc.settings.protection.is_none()
}

/// Draws the card at `at`, `width` wide, and returns its rect. The card's own click area goes in
/// first (at last frame's height), so a click on its padding stays on the card. It takes drags too, so
/// the page behind is not under the pointer there (StarDocs 0061, as `host_cards::card`).
pub(super) fn draw(app: &mut WordApp, ui: &mut Ui, look: &CommentsLook, margin: &MarginLook, g: Card<'_>, at: egui::Pos2, width: f32, last: f32) -> Rect {
    let _ = ui.interact(Rect::from_min_size(at, vec2(width, last)), ui.scope_id().with("suggestion_card"), Sense::click_and_drag());
    let buttons = may_settle(app);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(at, vec2(width, 20_000.0))).layout(egui::Layout::top_down(egui::Align::Min)));
    let (settle, spots) = contents(app, &mut child, look, margin.active_card, g, buttons);
    let rect = child.min_rect();
    let line = card_line(app, g);
    if let Some(card) = app.canvas.suggestion.as_mut() {
        card.rect = rect;
        card.buttons = buttons;
        (card.accept_rect, card.reject_rect) = spots;
        card.author = g.author().to_string();
        card.line = line;
    }
    app.canvas.balloon_rects.push((CARD_ID, rect));
    // The tick and the cross settle the whole change this card says, and never another one there.
    if let Some(accept) = settle
        && buttons
    {
        app.canvas.suggestion = None;
        let _ = app.run(if accept { "review.accept" } else { "review.reject" }, json!({ "card": g.id() }));
    }
    rect
}

/// The card's content in `frame`, as the margin card and a Comments panel row both draw it: who,
/// when, the tick and cross (only when `buttons`) and the one line. Returns which button was
/// clicked (true = Accept) and where the tick and the cross were drawn.
pub(crate) fn contents(app: &WordApp, ui: &mut Ui, look: &CommentsLook, frame: egui::Frame, g: Card<'_>, buttons: bool) -> (Option<bool>, (Rect, Rect)) {
    let t = crate::theme::Tokens::get(ui.ctx());
    let colour = app.author_avatar_colour(g.author(), look.buttons.fill);
    let meta = crate::local_time::revision_time(g.date());
    let hover = look.icon_color.gamma_multiply(0.1);
    let mut settle: Option<bool> = None;
    let mut spots = (Rect::NOTHING, Rect::NOTHING);
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let who = if g.author().is_empty() { tl!("Author").to_string() } else { g.author().to_string() };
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
        // As the approved mockup draws it: a bold label, the removed text struck out on a rounded red
        // chip, the added text on a rounded green chip, the words between plain.
        let (dim, red, red_bg, green, green_bg) = if t.dark {
            (rgb(0x9A, 0xA0, 0xA6), rgb(0xF2, 0xB8, 0xB5), rgb(0x5C, 0x2B, 0x29), rgb(0x81, 0xC9, 0x95), rgb(0x1E, 0x46, 0x20))
        } else {
            (rgb(0x5F, 0x63, 0x68), rgb(0xB3, 0x26, 0x1E), rgb(0xFA, 0xD2, 0xCF), rgb(0x13, 0x73, 0x33), rgb(0xCE, 0xEA, 0xD6))
        };
        let size = look.text_font.size;
        let chip = |ui: &mut Ui, text: &str, color: egui::Color32, bg: egui::Color32, strike: bool| {
            egui::Frame::new().fill(bg).corner_radius(3).inner_margin(egui::Margin::symmetric(2, 1)).show(ui, |ui| {
                let mut rt = egui::RichText::new(text).font(look.text_font.clone()).color(color);
                if strike {
                    rt = rt.strikethrough();
                }
                ui.add(egui::Label::new(rt).selectable(false));
            });
        };
        let text = card_text(app, g);
        let row = ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for p in &text.parts {
                let colon = if p.goes_on || !p.names { "" } else { ":" };
                let font = if p.goes_on { look.text_font.clone() } else { crate::theme::semibold(size) };
                ui.add(egui::Label::new(egui::RichText::new(format!("{}{colon}", p.label)).font(font).color(dim)).selectable(false));
                match p.shown {
                    _ if p.text.is_empty() => {}
                    Shown::Plain => {
                        ui.add(egui::Label::new(egui::RichText::new(&p.text).font(look.text_font.clone()).color(look.author_color)).selectable(false));
                    }
                    Shown::Removed => chip(ui, &p.text, red, red_bg, true),
                    Shown::Added => chip(ui, &p.text, green, green_bg, false),
                }
            }
        });
        // The line as one label: what the card says, for a screen reader and for tests.
        let r = ui.interact(row.response.rect, ui.scope_id().with("suggestion_line"), Sense::hover());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &text.line));
    });
    (settle, spots)
}

/// Where the card goes: level with the change's first line.
pub(super) fn top_left(g: Card<'_>, layout: &DocLayout, rects: &[Rect], scale: f32, page_hint: usize) -> Option<(usize, f32, f32)> {
    let caret = layout.caret_on(g.start(), page_hint)?;
    let pr = rects.get(caret.page)?;
    let s = layout.pages.get(caret.page).map_or(scale, |p| super::pages::page_screen_scale(*pr, p, scale));
    let top = pr.min.y + caret.top * s;
    Some((caret.page, top, top + caret.height * s))
}
