use super::{Counters, Document, LevelSuffix, NumFormat, Path, Pos, StoryRef, Stroke, Tokens, Ui, WordApp, json, regular, semibold, vec2};

/// Draws the Navigation pane: search box and tabs, page list, find results and heading outline.
pub(super) fn nav(app: &mut WordApp, ui: &mut Ui) {
    let qid = app.window_id("nav_query");
    let mut q = ui.data(|d| d.get_temp::<String>(qid)).unwrap_or_default();
    // Ctrl+F with text selected searches for it, as Word does (a selection within one line).
    let focus = std::mem::take(&mut app.nav_search_focus);
    let picked = focus.then(|| app.session.selected_text()).filter(|t| !t.is_empty() && !t.contains(['\n', '\r']) && t.chars().count() <= 255);
    if let Some(t) = &picked {
        q = t.clone();
    }
    let mut out = egui::TextEdit::singleline(&mut q).hint_text(tl!("Search document")).desired_width(f32::INFINITY).show(ui);
    let r = out.response.clone();
    if focus {
        // Focused with its text selected, so typing replaces it.
        r.request_focus();
        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(q.chars().count()));
        out.state.cursor.set_char_range(Some(all));
        out.state.store(ui.ctx(), r.id);
    }
    // The search runs once typing has paused (#353): on a document of a page or two, at once.
    let pending_id = app.window_id("nav_query_pending");
    if r.gained_focus() || picked.is_some() {
        // A new visit to the box starts from where the caret is now.
        app.session.find.anchor = None;
    }
    if r.changed() || picked.is_some() {
        app.ui.nav_tab = "results".into();
        ui.data_mut(|d| d.insert_temp(qid, q.clone()));
        let now = ui.input(|i| i.time);
        ui.data_mut(|d| d.insert_temp(pending_id, now));
    }
    if let Some(at) = ui.data(|d| d.get_temp::<f64>(pending_id)) {
        let now = ui.input(|i| i.time);
        let small = app.session.layout().pages.len() <= 2;
        if q.is_empty() || small || now - at >= 0.15 {
            ui.data_mut(|d| d.remove_temp::<f64>(pending_id));
            let ok = app.session.run("edit.find", &json!({"text": q, "live": true})).is_ok();
            ui.data_mut(|d| d.insert_temp(app.window_id("nav_query_bad"), !ok));
            // The first match after the caret is current: bring it into view if it is not.
            app.canvas.scroll_to_caret |= ok && app.session.find.live && !app.session.find.results.is_empty();
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
        }
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for (k, l) in [("headings", "Headings"), ("pages", "Pages"), ("results", "Results")] {
            if ui.selectable_label(app.ui.nav_tab == k, tl!(l)).clicked() {
                app.ui.nav_tab = k.into();
            }
        }
    });
    ui.separator();
    // Enter / Shift+Enter in the box step through the matches, as the arrows do (#353). A search
    // still waiting for typing to pause has run by now (above), so the step is on the new list.
    // (Shift is read from the key event itself, which carries it in every host.)
    let enter_key = ui.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Key { key: egui::Key::Enter, pressed: true, modifiers, .. } => Some(modifiers.shift),
            _ => None,
        })
    });
    let (enter, shift) = (enter_key.is_some(), enter_key == Some(true));
    if r.lost_focus() && enter && app.session.find.live {
        find_step(app, if shift { -1 } else { 1 });
        r.request_focus();
    }
    // Where the Results tab's own part (count, arrows, list) starts: a click there is not a click
    // away from the box, so the keyboard stays in it and Enter keeps stepping (#353 D: a click on
    // an arrow handed the page the keyboard and the next Enter replaced the selected match).
    let results_top = ui.cursor().top();
    if app.ui.nav_tab == "results" && !q.is_empty() {
        let bad = ui.data(|d| d.get_temp::<bool>(app.window_id("nav_query_bad"))).unwrap_or(false);
        if let Some(dir) = find_header(app, ui, bad) {
            find_step(app, dir);
        }
    }
    if app.ui.nav_tab == "results" {
        results_list(app, ui);
        let below = egui::Rect::from_min_max(egui::pos2(ui.max_rect().left(), results_top), ui.max_rect().max);
        if !q.is_empty() && ui.input(|i| (i.pointer.primary_pressed() || i.pointer.primary_released()) && i.pointer.interact_pos().is_some_and(|p| below.contains(p))) {
            r.request_focus();
            // The page's click-on-chrome hook (app/input.rs) must not hand it the keyboard this pass.
            let pass = ui.ctx().cumulative_pass_nr();
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("nav_box_keeps_keyboard"), pass));
        }
        return;
    }
    egui::ScrollArea::vertical().show(ui, |ui| match app.ui.nav_tab.as_str() {
        "pages" => {
            let l = app.session.layout();
            for (i, p) in l.pages.iter().enumerate() {
                let label = crate::i18n::fmt(tl!("Page {page}"), &[("page", &p.number.to_string())]);
                if ui.selectable_label(app.session.page_hint == i, label).clicked() {
                    let _ = app.run("edit.goto", json!({"page": i + 1}));
                }
            }
        }
        "results" => {}
        _ => {
            let caret = app.session.sel.focus.clone();
            let items = nav_headings(&app.session.doc);
            let current = items.iter().rposition(|(path, ..)| *path <= caret.path);
            if items.is_empty() {
                ui.label(egui::RichText::new(tl!("Create an interactive outline of your document.\n\nIt's a great way to keep track of where you are or quickly move your content around.\n\nTo get started, go to the Home tab and apply Heading styles to the headings in your document.")).weak());
            }
            // A heading has children when the next heading is a deeper level (#1997).
            let has_children: Vec<bool> = items.iter().enumerate().map(|(i, (_, lv, _))| items.get(i + 1).is_some_and(|n| n.1 > *lv)).collect();
            let collapsed_flags: Vec<bool> = items.iter().enumerate().map(|(i, (p, _, _))| has_children[i] && app.ui.nav_collapsed.contains(p)).collect();
            let levels: Vec<u8> = items.iter().map(|(_, lv, _)| *lv).collect();
            let visible = visible_headings(&levels, &collapsed_flags);
            for (i, (path, lv, txt)) in items.into_iter().enumerate() {
                if !visible[i] {
                    continue;
                }
                let collapsed = collapsed_flags[i];
                let (toggle, r) = nav_heading(ui, lv, &txt, current == Some(i), has_children[i].then_some(collapsed));
                if toggle {
                    if !app.ui.nav_collapsed.remove(&path) {
                        app.ui.nav_collapsed.insert(path);
                    }
                } else if r.clicked() {
                    let _ = app.run("caret.set", json!({"pos": Pos { story: StoryRef::Body, path, off: 0 }}));
                    // Align the chosen heading's page immediately against this pane, rather
                    // than the indeterminate minimum movement from scroll_to_rect.
                    app.canvas.nav_to_caret = true;
                    app.canvas.scroll_to_caret = false;
                    app.canvas.want_focus = true;
                }
            }
        }
    });
}

/// Height of one row of the Results list: two lines of 13 px text and the padding.
const RESULT_ROW_H: f32 = 40.0;

/// The Results tab's list. Only the rows in view are laid out (a 100-page document can have tens
/// of thousands of matches, and laying out hundreds of rows every frame made each step slow); the
/// rows are two lines at most so they all have the same height.
fn results_list(app: &mut WordApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let n = app.session.find.results.len().min(500);
    let current = app.session.find.live.then_some(app.session.find.current);
    // The current row scrolls into view when it changes (a step, a click, a new search).
    let seen_id = app.window_id("nav_current_seen");
    let range_id = app.window_id("nav_rows_seen");
    let changed = ui.data(|d| d.get_temp::<Option<usize>>(seen_id)) != Some(current);
    let seen_rows = ui.data(|d| d.get_temp::<(usize, usize)>(range_id)).unwrap_or((0, 0));
    ui.data_mut(|d| d.insert_temp(seen_id, current));
    app.canvas.find_rects.retain(|(k, _)| *k != "row");
    let mut area = egui::ScrollArea::vertical();
    if changed && let Some(c) = current.filter(|c| *c < n && !(seen_rows.0 < *c && *c + 1 < seen_rows.1)) {
        // Not among the rows drawn last frame: put it a little below the top.
        let step = RESULT_ROW_H + ui.spacing().item_spacing.y;
        area = area.vertical_scroll_offset((c.saturating_sub(2)) as f32 * step);
    }
    let mut clicked = None;
    let mut rects: Vec<(&'static str, [f32; 4])> = Vec::new();
    let mut shown = (0, 0);
    area.show_rows(ui, RESULT_ROW_H, n, |ui, range| {
        shown = (range.start, range.end);
        for i in range {
            let (a, b) = app.session.find.results[i].clone();
            let Some(p) = app.session.doc.para_at(&a) else { continue };
            let is_current = current == Some(i);
            let from = p.clamp(a.off.saturating_sub(30));
            let to = p.clamp((b.off + 40).min(p.len()));
            let pre = p.text.get(from..a.off).unwrap_or("");
            let hit = p.text.get(a.off..b.off).unwrap_or("");
            let post = p.text.get(b.off..to).unwrap_or("");
            let label = format!("{pre}{hit}{post}");
            let mut job = egui::text::LayoutJob::default();
            let fmt = |c| egui::TextFormat { font_id: regular(13.0), color: c, ..Default::default() };
            job.append(pre, 0.0, fmt(ui.visuals().text_color()));
            // The match is marked the way Find marks it on the page, per theme (#656); the
            // current one in the stronger colour.
            let mark = if is_current { t.find_current } else { t.find_highlight };
            let hit_ink = if is_current { current_hit_ink(&t, ui.visuals().text_color()) } else { ui.visuals().text_color() };
            job.append(hit, 0.0, egui::TextFormat { font_id: semibold(13.0), background: mark, color: hit_ink, ..Default::default() });
            job.append(post, 0.0, fmt(ui.visuals().text_color()));
            job.wrap.max_width = ui.available_width() - 12.0;
            job.wrap.max_rows = 2;
            job.wrap.overflow_character = Some('\u{2026}');
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), RESULT_ROW_H), egui::Sense::click());
            if is_current {
                ui.painter().rect_filled(rect, 0.0, t.selection);
            } else if resp.hovered() {
                ui.painter().rect_filled(rect, 0.0, t.hover);
            }
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(rect.min + vec2(6.0, 4.0), galley, ui.visuals().text_color());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            rects.push(("row", [resp.rect.min.x, resp.rect.min.y, resp.rect.width(), resp.rect.height()]));
            if is_current {
                // A bar at the left edge, as the selected row of a list has.
                let bar = egui::Rect::from_min_size(resp.rect.min, vec2(3.0, resp.rect.height()));
                ui.painter().rect_filled(bar, 0.0, t.accent);
                if changed {
                    resp.scroll_to_me(None);
                }
            }
            if resp.clicked() {
                clicked = Some(i);
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(range_id, shown));
    app.canvas.find_rects.extend(rects);
    // That match becomes the current one: strong mark, selected, page scrolled to it.
    if let Some(i) = clicked
        && app.run("edit.findGoto", json!({"index": i})).is_ok()
    {
        app.canvas.scroll_to_caret = true;
    }
}

/// `top` (translucent) painted over the opaque `under`, as the screen mixes them.
fn over(top: egui::Color32, under: egui::Color32) -> egui::Color32 {
    let [r, g, b, a] = top.to_srgba_unmultiplied();
    let a = f32::from(a) / 255.0;
    let mix = |t: u8, u: u8| (f32::from(t) * a + f32::from(u) * (1.0 - a)).round() as u8;
    egui::Color32::from_rgb(mix(r, under.r()), mix(g, under.g()), mix(b, under.b()))
}

/// WCAG contrast ratio of two opaque colours.
fn contrast(a: egui::Color32, b: egui::Color32) -> f32 {
    let lum = |c: egui::Color32| {
        let f = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The ink of the current match inside its list row (#353 C): the pane's text colour while that
/// reads at 4.5:1 or better on the row as painted (row tint, then the strong mark over it);
/// otherwise black or white, whichever reads better. Dark mode's light text on the orange mark
/// was 4.28:1.
fn current_hit_ink(t: &Tokens, text: egui::Color32) -> egui::Color32 {
    let bg = over(t.find_current, over(t.selection, t.panel));
    if contrast(text, bg) >= 4.5 {
        return text;
    }
    [egui::Color32::BLACK, egui::Color32::WHITE].into_iter().max_by(|a, b| contrast(*a, bg).total_cmp(&contrast(*b, bg))).unwrap_or(text)
}

#[cfg(test)]
mod find_ink_tests {
    use super::*;

    /// The current match in the list reads at 4.5:1 or better in both themes (the dark one was 4.28:1).
    #[test]
    fn the_current_hit_in_the_list_reads_at_4_5_to_1_in_both_themes() {
        for (t, text) in [(Tokens::light(), egui::Color32::from_rgb(0x20, 0x21, 0x24)), (Tokens::dark(), egui::Color32::from_rgb(0xE8, 0xEA, 0xED))] {
            let bg = over(t.find_current, over(t.selection, t.panel));
            let ink = current_hit_ink(&t, text);
            assert!(contrast(ink, bg) >= 4.5, "{ink:?} on {bg:?} is {:.2}:1", contrast(ink, bg));
        }
    }
}

/// Steps the current match of the pane's search one way (wrapping) and brings it into view.
fn find_step(app: &mut WordApp, dir: i64) {
    if app.run("edit.findStep", json!({"dir": dir})).is_ok() {
        app.canvas.scroll_to_caret = true;
    }
}

/// The row under the Results tab's tabs: "n of N" and the up / down arrows (the look of the
/// Sheets find bar). `Some(dir)` when an arrow was clicked. Nothing to step: "No results" and
/// the arrows greyed.
fn find_header(app: &mut WordApp, ui: &mut Ui, bad: bool) -> Option<i64> {
    let t = Tokens::get(ui.ctx());
    let n = app.session.find.results.len();
    let mut go = None;
    app.canvas.find_rects.clear();
    let mut rects = Vec::new();
    let enabled = n > 0 && !bad;
    let text = if bad {
        "Not a valid pattern".to_string()
    } else if n == 0 {
        "No results".to_string()
    } else {
        format!("{} of {n}", app.session.find.current.min(n - 1) + 1)
    };
    if let Some(host) = app.host_find_stepper {
        // The host's own row (Starbase draws this one for Docs and Sheets alike).
        let out = ui.horizontal(|ui| host(ui, &text, enabled)).inner;
        rects = vec![("prev", out.prev), ("next", out.next)];
        go = out.step.filter(|_| enabled);
        app.canvas.find_rects = rects;
        return go;
    }
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(&text).size(13.0).color(t.text_dim));
        for (icon, tip, dir) in [("chevronUp", "Previous match", -1), ("chevronDown", "Next match", 1)] {
            let (r, resp) = ui.allocate_exact_size(vec2(28.0, 24.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
            if enabled && resp.hovered() {
                ui.painter().rect_filled(r, 3.0, t.hover);
            }
            let c = if enabled { t.icon } else { t.text_disabled };
            crate::icons::paint(ui.painter(), egui::Rect::from_center_size(r.center(), vec2(18.0, 18.0)), icon, c, c);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tip));
            rects.push((if dir < 0 { "prev" } else { "next" }, [r.min.x, r.min.y, r.width(), r.height()]));
            if resp.on_hover_text(tip).clicked() {
                go = Some(dir);
            }
        }
    });
    app.canvas.find_rects = rects;
    go
}

/// Which headings the pane shows: those under a collapsed heading (every following heading
/// of a deeper level) are hidden (#1997).
pub(super) fn visible_headings(levels: &[u8], collapsed: &[bool]) -> Vec<bool> {
    let mut hide_below: Option<u8> = None;
    levels
        .iter()
        .zip(collapsed)
        .map(|(&lv, &c)| {
            if hide_below.is_some_and(|h| lv > h) {
                return false;
            }
            hide_below = c.then_some(lv);
            true
        })
        .collect()
}

/// The body's headings (paragraphs with an outline level) in document order, as (path, level,
/// text). A numbered heading starts with the number it shows (`2.1 Method`), as in Word.
pub(super) fn nav_headings(doc: &Document) -> Vec<(Path, u8, String)> {
    // Every numbered paragraph advances the list counters, headings or not.
    let mut counters = Counters::default();
    let mut items = Vec::new();
    for path in doc.para_paths(StoryRef::Body) {
        let Some(p) = doc.para(StoryRef::Body, &path) else { continue };
        let rp = doc.styles.resolve_para(&p.props);
        let number = p
            .props
            .numbering
            .or(rp.numbering)
            .filter(|n| n.num != 0)
            .and_then(|n| counters.next_label(&doc.numbering, n.num, n.level))
            .filter(|(label, def)| !label.is_empty() && !matches!(def.format, NumFormat::Bullet | NumFormat::None));
        if let Some(lv) = rp.outline_level {
            let txt = p.plain_text().trim().to_string();
            if txt.is_empty() || rp.style.starts_with("TOC") {
                continue;
            }
            let txt = match number {
                Some((label, def)) if def.suffix == LevelSuffix::Nothing => format!("{label}{txt}"),
                Some((label, _)) => format!("{label} {txt}"),
                None => txt,
            };
            items.push((path, lv, txt));
        }
    }
    items
}

/// Constrain each heading to the available pane width so long document text cannot
/// enlarge the panel. A heading too long for the width wraps onto further lines — a word
/// wider than the pane is broken too — and the row grows with it, so the label reads whole
/// instead of ending in an ellipsis (#3015).
pub(super) fn nav_heading(ui: &mut Ui, level: u8, text: &str, selected: bool, collapsed: Option<bool>) -> (bool, egui::Response) {
    ui.horizontal(|ui| {
        ui.add_space(level as f32 * 14.0);
        // The triangle is drawn in code; headings without children keep an empty slot so text aligns.
        let mut toggled = false;
        let (rect, tri) = ui.allocate_exact_size(vec2(14.0, ui.spacing().interact_size.y), egui::Sense::click());
        if let Some(c) = collapsed {
            let ctr = rect.center();
            let col = ui.visuals().text_color();
            let pts = if c {
                vec![ctr + vec2(-2.5, -4.0), ctr + vec2(-2.5, 4.0), ctr + vec2(3.0, 0.0)]
            } else {
                vec![ctr + vec2(-4.0, -2.5), ctr + vec2(4.0, -2.5), ctr + vec2(0.0, 3.0)]
            };
            ui.painter().add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
            toggled = tri.clicked();
        }
        let label = egui::RichText::new(text).font(if level == 0 { semibold(12.5) } else { regular(12.5) });
        let width = ui.available_width();
        let r = ui.add(
            // The trailing grow atom takes the spare width, so the text starts flush left
            // under its parent instead of centred, as in Word (#1199). A minimum height
            // keeps short headings on one row; a wrapped one becomes as tall as it needs.
            egui::Button::selectable(selected, (label, egui::Atom::grow())).wrap().min_size(vec2(width, ui.spacing().interact_size.y)),
        );
        (toggled, r)
    })
    .inner
}
