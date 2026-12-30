//! Comments beside the page as Google Docs shows them, under a host's [`MarginLook`] (StarDocs
//! 0009): one card per thread right of the page, level with the text it is about, and no
//! markup column or leader lines (the layout fills the commented text instead,
//! [`wordcraft_layout::display::CommentFill`]). The selected card (clicked, or the comment the
//! caret is in) sits exactly level with its text and the others make way above and below it; it
//! is the Comments pane's card, with its fields, Reply and Resolve. A window too narrow for the
//! cards shows a comment icon at the page's edge per thread, and the clicked one's card over the
//! page under its line. A host can ask for those icons in any window
//! ([`crate::CommentsBeside::Icons`], StarDocs 0019): then a thread's short card also opens
//! while the pointer is on its icon or on that card.

use std::collections::HashMap;

use egui::{Rect, Sense, Ui, pos2, vec2};
use serde_json::{Value, json};
use wordcraft_layout::DocLayout;

use super::balloons::{deselect_balloon, select_balloon};
use super::geometry::shown_comment;
use super::suggestion_card::{self, CARD_ID};
use super::pages::page_screen_scale;
use crate::WordApp;
use crate::host_look::{CommentsLook, MarginLook};

/// Space between cards, and a card's height before it has been drawn once.
const CARD_GAP: f32 = 8.0;
const FIRST_HEIGHT: f32 = 96.0;
/// The comment icons of a narrow window.
pub(super) const ICON: f32 = 28.0;

/// One thread's card: its comment, where its text is on screen, and where the caret goes when
/// it is clicked.
struct Thread {
    id: u32,
    page: usize,
    /// The commented line's top and bottom (screen).
    top: f32,
    bottom: f32,
    pos: wordcraft_doc::Pos,
}

fn heights_key(app: &WordApp) -> egui::Id {
    egui::Id::unique(("host_card_heights", app.session.document_id()))
}

/// The cards (or icons) for every thread with an anchor on a page in `rects`.
pub(super) fn host_cards(app: &mut WordApp, ui: &mut Ui, rects: &[Rect], layout: &DocLayout, scale: f32, view: Rect) {
    app.canvas.balloon_rects.clear();
    app.canvas.cards_view = view;
    let Some(look) = app.host_look.comments.clone() else { return };
    let Some(margin) = look.margin.clone() else { return };
    if app.canvas.balloon.is_some_and(|id| !app.session.doc.comments.contains_key(&id)) {
        deselect_balloon(app);
    }
    // A comment just made (Insert › Comment) is selected so its card opens for typing.
    if let Some(id) = crate::panes::focused_comment(app)
        && app.canvas.balloon != Some(id)
        && app.session.doc.comments.contains_key(&id)
    {
        select_balloon(app, id);
    }
    let list: Vec<Value> = app.session.run("review.comments", &json!({})).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
    let is_root = |c: &Value| c.get("parent").is_none_or(Value::is_null);
    // Comments the host hides (Comments pane open or set to Hidden, markup comments off, inline balloons) get no
    // card or icon, even while a suggestion's card is open.
    let show_comments = super::geometry::host_margin(app).is_some();
    let mut threads = Vec::new();
    for (id, pos) in wordcraft_engine::cmd::review::comment_list(&app.session).into_iter().filter(|_| show_comments) {
        let Some(pos) = pos else { continue };
        if !list.iter().any(|c| is_root(c) && c.get("id").and_then(Value::as_u64) == Some(u64::from(id))) {
            continue;
        }
        let Some(caret) = layout.caret_on(&pos, app.session.page_hint) else { continue };
        let Some(pr) = rects.get(caret.page) else { continue };
        let s = layout.pages.get(caret.page).map_or(scale, |p| page_screen_scale(*pr, p, scale));
        let top = pr.min.y + caret.top * s;
        threads.push(Thread { id, page: caret.page, top, bottom: top + caret.height * s, pos });
    }
    // An open suggestion card (StarDocs card 360) joins the cards, level with its first line.
    let kept = suggestion_card::open(app);
    let suggestion = kept.as_ref().and_then(|(open, id)| open.card(id));
    if let Some(g) = suggestion
        && let Some((page, top, bottom)) = suggestion_card::top_left(g, layout, rects, scale, app.session.page_hint)
    {
        // The mockup puts the card's header level with the suggestion's line, so the card starts above it.
        threads.push(Thread { id: CARD_ID, page, top: top - 25.0, bottom, pos: g.start().clone() });
    }
    threads.sort_by(|a, b| a.top.total_cmp(&b.top));
    let active = if suggestion.is_some() && threads.iter().any(|t| t.id == CARD_ID) {
        Some(CARD_ID)
    } else {
        shown_comment(app).filter(|id| threads.iter().any(|t| t.id == *id))
    };
    // Only the pages that have a thread count: with pages side by side the last page may be off
    // to the right, and then the cards beside the first are still the right thing (StarDocs 0017).
    let icons_only = app.comments_beside == crate::CommentsBeside::Icons;
    // Expanded always shows the cards: `geometry` reserves their column beside every page (the
    // window scrolls sideways when it is too narrow), so there is no "no room" case to fall back
    // from (card 282: Expanded showed icons only whenever the page sat near the window's edge).
    // (No column is reserved when only a suggestion's card is open: it goes beside the page as room allows.)
    let wide = !icons_only && super::geometry::host_margin(app).is_some();
    let mut clicked: Option<usize> = None;
    if wide {
        let mut heights: HashMap<u32, f32> = ui.data(|d| d.get_temp(heights_key(app))).unwrap_or_default();
        let hs: Vec<f32> = threads.iter().map(|t| heights.get(&t.id).copied().unwrap_or(FIRST_HEIGHT)).collect();
        // Each card as near its text as the cards around it allow; the selected one exactly.
        let mut tops: Vec<f32> = threads.iter().map(|t| t.top).collect();
        let first = active.and_then(|a| threads.iter().position(|t| t.id == a)).unwrap_or(0);
        for i in first + 1..threads.len() {
            tops[i] = tops[i].max(tops[i - 1] + hs[i - 1] + CARD_GAP);
        }
        for i in (0..first).rev() {
            tops[i] = tops[i].min(tops[i + 1] - hs[i] - CARD_GAP);
        }
        for (i, t) in threads.iter().enumerate() {
            let Some(pr) = rects.get(t.page) else { continue };
            let at = pos2(pr.max.x + margin.gap, tops[i]);
            let shown = Rect::from_min_size(at, vec2(margin.card_width, hs[i]));
            if !shown.intersects(view.expand(200.0)) {
                continue;
            }
            let selected = active == Some(t.id);
            if let (CARD_ID, Some(g)) = (t.id, suggestion) {
                let last = heights.get(&t.id).copied().unwrap_or(FIRST_HEIGHT);
                let r = suggestion_card::draw(app, ui, &look, &margin, g, at, margin.card_width, last);
                heights.insert(t.id, r.height());
                continue;
            }
            if card(app, ui, &look, &margin, &list, t.id, at, selected, &mut heights) {
                clicked = Some(i);
            }
        }
        ui.data_mut(|d| d.insert_temp(heights_key(app), heights));
    } else {
        // Narrow: an icon per thread at the page's edge (inside its right margin when even the
        // icon has no room beside it), and the selected thread's card over the page.
        // The thread whose card the pointer opened (icons only), and that card's place last
        // frame: it stays open while the pointer is on the icon, the card or the gap between.
        let hover_key = egui::Id::unique(("host_card_hover", app.session.document_id()));
        let was: Option<(u32, Rect)> = ui.data(|d| d.get_temp(hover_key));
        let pointer = ui.input(|i| i.pointer.hover_pos()).filter(|p| view.contains(*p));
        let mut hovered: Option<(usize, Rect)> = None;
        let mut last: Option<(usize, f32)> = None;
        for (i, t) in threads.iter().enumerate() {
            let Some(pr) = rects.get(t.page) else { continue };
            let x = if view.max.x - pr.max.x >= ICON + 8.0 { pr.max.x + 4.0 } else { pr.max.x - ICON - 4.0 };
            if t.id == CARD_ID {
                continue;
            }
            // Threads on one line get one icon (the first), as Docs shows a count there.
            if last.is_some_and(|(p, y)| p == t.page && (y - t.top).abs() < 2.0) {
                continue;
            }
            last = Some((t.page, t.top));
            let r = Rect::from_min_size(pos2(x, t.top), vec2(ICON, ICON));
            let resp = ui.interact(r, ui.scope_id().with(("host_comment_icon", t.id)), Sense::click_and_drag());
            let on = active == Some(t.id);
            if resp.hovered() || on {
                ui.painter().circle_filled(r.center(), ICON / 2.0, margin.highlight);
            }
            let s = ICON * 0.7;
            crate::icons::paint(ui.painter(), Rect::from_center_size(r.center(), vec2(s, s)), "comment", margin.icon_color, margin.icon_color);
            app.canvas.balloon_rects.push((t.id, r));
            if icons_only {
                let kept = was.filter(|(id, c)| *id == t.id && pointer.is_some_and(|p| c.union(r).expand(4.0).contains(p)));
                if resp.hovered() || (hovered.is_none() && kept.is_some()) {
                    hovered = Some((i, r));
                }
                if resp.clicked() {
                    clicked = Some(i);
                }
            } else if resp.on_hover_text(tl!("Show comment")).clicked() {
                clicked = Some(i);
            }
        }
        // Beside its icon when the window has the room, else over the page under its line.
        let place = |t: &Thread, icon: Option<Rect>| {
            let w = margin.card_width.min(view.width() - 16.0);
            match icon {
                Some(r) if view.max.x - r.max.x >= w + 12.0 => (w, pos2(r.max.x + 4.0, t.top)),
                _ => (w, pos2((view.max.x - w - 8.0).max(view.min.x + 8.0), t.bottom + 4.0)),
            }
        };
        let icon_of = |app: &WordApp, id: u32| app.canvas.balloon_rects.iter().find(|(i, _)| *i == id).map(|(_, r)| *r).filter(|_| icons_only);
        let mut open: Option<(u32, Rect)> = None;
        if let Some((i, r)) = hovered
            && let Some(t) = threads.get(i)
            && active != Some(t.id)
        {
            let (w, at) = place(t, Some(r));
            // Its height last frame, so the whole card takes the click.
            let mut heights: HashMap<u32, f32> = was.filter(|(id, _)| *id == t.id).map(|(id, c)| (id, c.height())).into_iter().collect();
            let m = MarginLook { card_width: w, ..margin.clone() };
            if card(app, ui, &look, &m, &list, t.id, at, false, &mut heights) {
                clicked = Some(i);
            }
            let h = heights.get(&t.id).copied().unwrap_or(FIRST_HEIGHT);
            open = Some((t.id, Rect::from_min_size(at, vec2(w, h))));
        }
        ui.data_mut(|d| match open {
            Some(o) => {
                d.insert_temp(hover_key, o);
            }
            None => d.remove::<(u32, Rect)>(hover_key),
        });
        if icons_only && pointer.is_some() && open.map(|o| o.0) != was.map(|w| w.0) {
            ui.ctx().request_repaint();
        }
        if let (Some(t), Some(g)) = (threads.iter().find(|t| t.id == CARD_ID), suggestion) {
            // Beside the page when the window has the room, else over the page under the line.
            let w = suggestion_card::card_width(&margin, view);
            let beside = rects.get(t.page).and_then(|page| suggestion_card::beside(&margin, view, *page));
            let at = beside.map_or_else(|| place(t, None).1, |x| pos2(x, t.top));
            let key = egui::Id::unique(("suggestion_card_height", app.session.document_id()));
            let last = ui.data(|d| d.get_temp::<f32>(key)).unwrap_or(FIRST_HEIGHT);
            let r = suggestion_card::draw(app, ui, &look, &margin, g, at, w, last);
            ui.data_mut(|d| d.insert_temp(key, r.height()));
        } else if let Some(t) = active.and_then(|a| threads.iter().find(|t| t.id == a)) {
            let (w, at) = place(t, icon_of(app, t.id));
            let mut heights = HashMap::new();
            let m = MarginLook { card_width: w, ..margin.clone() };
            card(app, ui, &look, &m, &list, t.id, at, true, &mut heights);
        }
    }
    if let Some(i) = clicked
        && let Some(t) = threads.get(i)
    {
        select_balloon(app, t.id);
        app.session.sel = wordcraft_engine::Selection::caret(t.pos.clone());
    }
}

/// Rows of a comment an unselected card shows before "Show more".
const CARD_ROWS: usize = 3;

/// One thread's card at `at`: the Comments pane's card when `selected`, else a short one
/// (author, time, the text's first lines, how many replies) that selects the thread when
/// clicked. Notes its height in `heights`; true when clicked.
#[allow(clippy::too_many_arguments, reason = "one card's inputs, drawn in one place")]
fn card(
    app: &mut WordApp,
    ui: &mut Ui,
    look: &CommentsLook,
    margin: &MarginLook,
    list: &[Value],
    id: u32,
    at: egui::Pos2,
    selected: bool,
    heights: &mut HashMap<u32, f32>,
) -> bool {
    let Some(c) = list.iter().find(|c| c.get("id").and_then(Value::as_u64) == Some(u64::from(id))) else { return false };
    let replies: Vec<&Value> = list.iter().filter(|r| r.get("parent").and_then(Value::as_u64) == Some(u64::from(id))).collect();
    // Its height when last drawn, kept per card: the card opened over a narrow page has no `heights` from before.
    let height_key = egui::Id::unique(("host_card_height", app.session.document_id(), id));
    let last = heights.get(&id).copied().or_else(|| ui.data(|d| d.get_temp(height_key))).unwrap_or(FIRST_HEIGHT);
    let area = Rect::from_min_size(at, vec2(margin.card_width, last));
    // The card's own area goes in first, so its buttons and fields (drawn after, on top) keep their
    // clicks and the rest of the card takes the others. It takes drags too: the page behind senses
    // them, and egui counts what a drag would reach as under the pointer, so over a card that took
    // clicks only the page's text cursor won (StarDocs 0061).
    let resp = ui.interact(area, ui.scope_id().with(("host_card", id)), Sense::click_and_drag());
    let mut child = ui.new_child(
        egui::UiBuilder::new().max_rect(Rect::from_min_size(at, vec2(margin.card_width, 20_000.0))).layout(egui::Layout::top_down(egui::Align::Min)),
    );
    if selected {
        // A click on the card itself, not on a button or a field, leaves the keyboard where it is: whoever is
        // writing here goes on writing (StarDocs 0062).
        let on_card = ui.ctx().viewport(|v| v.hits.click.is_some_and(|w| w.id == resp.id));
        let surrender = ui.memory(|m| m.options.input_options.surrender_focus_on);
        if on_card {
            ui.memory_mut(|m| m.options.input_options.surrender_focus_on = egui::SurrenderFocusOn::Never);
        }
        crate::panes::host_card(app, &mut child, look, margin.active_card, c, &replies);
        ui.memory_mut(|m| m.options.input_options.surrender_focus_on = surrender);
        // "Show less" under a card whose text would be cut when it is not selected.
        let text = c.get("text").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let job = egui::text::LayoutJob::simple(text, look.text_font.clone(), look.author_color, margin.card_width);
        if child.fonts_mut(|f| f.layout_job(job).rows.len()) > CARD_ROWS {
            let less = child.add(egui::Label::new(egui::RichText::new(tl!("Show less")).font(look.meta_font.clone()).color(look.buttons.fill).underline()).selectable(false).sense(Sense::click()));
            if less.clicked() {
                crate::canvas::deselect_balloon(app);
            }
        }
    } else {
        let resolved = c.get("resolved").and_then(Value::as_bool).unwrap_or(false);
        look.card.show(&mut child, |ui| {
            ui.set_width(ui.available_width());
            crate::panes::host_card_header(app, ui, look, c, true, resolved);
            ui.add_space(4.0);
            let text = c.get("text").and_then(Value::as_str).unwrap_or("").trim().to_string();
            let mut job = egui::text::LayoutJob::simple(text, look.text_font.clone(), look.author_color, ui.available_width());
            // The full text's rows decide whether it is cut: only then is there more to show.
            let mut full = job.clone();
            full.wrap.max_rows = usize::MAX;
            let cut = ui.fonts_mut(|f| f.layout_job(full).rows.len()) > CARD_ROWS;
            job.wrap.max_rows = CARD_ROWS;
            // Not selectable: a selectable label takes the click, so only the avatar (which takes none)
            // opened the card (#282).
            ui.add(egui::Label::new(job).selectable(false));
            if cut {
                // A look-alike link: the click lands on the card, which selects it and shows all of it.
                ui.add(egui::Label::new(egui::RichText::new(tl!("Show more")).font(look.meta_font.clone()).color(look.buttons.fill).underline()).selectable(false));
            }
            if !replies.is_empty() {
                ui.add_space(4.0);
                let n = replies.len();
                let count = n.to_string();
                let words = if n == 1 { tl!("1 reply").to_string() } else { crate::i18n::fmt(tl!("{n} replies"), &[("n", count.as_str())]) };
                ui.add(egui::Label::new(egui::RichText::new(words).font(look.meta_font.clone()).color(look.buttons.fill)).selectable(false));
            }
        });
    }
    let drawn = child.min_rect();
    heights.insert(id, drawn.height());
    ui.data_mut(|d| d.insert_temp(height_key, drawn.height()));
    app.canvas.balloon_rects.push((id, drawn));
    !selected && resp.clicked()
}
