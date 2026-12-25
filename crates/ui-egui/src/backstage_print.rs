//! The Print page alone, for a host with its own File menu (feature `print-page-only`): it stands
//! in for `backstage.rs`, whose side menu and other pages (Home, New, Open, Info, Recover, Save As,
//! Export, Options) are then not in the program at all. The names below are the ones the rest of
//! the crate calls in `backstage.rs`, so nothing else needs to know which of the two is built.

use egui::{Ui, vec2};
use serde_json::json;

use crate::WordApp;
use crate::theme::{Tokens, regular};

/// Leaves only the Print page open. Every way into another page (a command, a key, a start-up
/// check) ends here, before the window is drawn.
pub(crate) fn only_print(app: &mut WordApp) {
    if app.ui.backstage && (app.ui.backstage_page != "print" || !app.has_document()) {
        app.ui.backstage = false;
        app.canvas.want_focus = true;
    }
}

/// The Print page: one way back, the print options, and [`crate::print_page`].
pub fn show(app: &mut WordApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    // Read before drawing: an open list, a dialog or the file browser takes Escape for itself.
    let taken = egui::Popup::is_any_open(ui.ctx()) || app.dialog.is_some() || app.file_dialog_open();
    let look = app.host_look.dialog.clone();
    let mut back = false;
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(t.ribbon).inner_margin(egui::Margin::symmetric(40, 16))).show(ui, |ui| {
        crate::rtl::root(ui, |ui| {
            crate::host_look::with_buttons(&ui.ctx().clone(), look.as_ref().map(|l| &l.buttons), || {
                if let Some(l) = &look {
                    crate::host_look::apply_body(ui, l);
                }
                let row = crate::rtl::row_layout(ui, egui::Align::Center);
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 40.0), row, |ui| {
                    let icon = if crate::rtl::on() { "chevronRight" } else { "chevronLeft" };
                    back = crate::host_look::round_icon(ui, icon, tl!("Back"), 40.0, t.icon, t.hover).clicked();
                    ui.label(egui::RichText::new(tl!("Print")).font(regular(22.0)));
                });
                ui.add_space(8.0);
                options(app, ui);
                ui.add_space(12.0);
                crate::print_page::show(app, ui);
            });
        });
    });
    if back || (!taken && ui.input(|i| i.key_pressed(egui::Key::Escape))) {
        app.ui.backstage = false;
        app.canvas.want_focus = true;
        // This frame's other keys were pressed on Print too: none of them reaches the document.
        ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { pressed: true, .. })));
    }
}

/// What goes on the paper beside the text; the last two are kept with the other settings.
fn options(app: &mut WordApp, ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(24.0, 4.0);
        let mut markup = app.session.prefs.print_markup;
        if ui
            .checkbox(&mut markup, "Print comments and changes")
            .on_hover_text(tl!(
                "Comments beside each page and tracked changes in PDFs, prints and images; a comment list at the end of web pages, Markdown and text."
            ))
            .changed()
        {
            let _ = app.run("file.printMarkup", json!({"value": markup}));
        }
        ui.checkbox(&mut app.ui.print_backgrounds, "Print the page colour").on_hover_text("Also in \"Save these pages as PDF\". Every other PDF always has the page colour.");
        // Updating changes the document (one step to undo), so somebody who may only read or
        // comment is not offered it.
        let may = app.session.why_disabled("references.updateFields").is_none();
        ui.add_enabled_ui(may, |ui| {
            let mut update = may && app.ui.update_fields_before_print;
            let tip = "Page numbers, contents lists and dates in the document are brought up to date first.";
            if ui.checkbox(&mut update, "Update fields before printing").on_hover_text(tip).changed() {
                app.ui.update_fields_before_print = update;
            }
        });
    });
}

/// No key tips: the pages they opened are not here.
pub(crate) fn keytip_page(_letter: &str) -> Option<&'static str> {
    None
}

/// See [`keytip_page`].
pub(crate) fn go_to_page(_app: &mut WordApp, _id: &str) {}

/// No Recent list, so no error of its own.
pub(crate) fn forget_open_error(_ctx: &egui::Context) {}

/// Where a failed save's reason is kept (there is no Save As page to show it).
pub(crate) fn save_as_error_id() -> egui::Id {
    egui::Id::unique("backstage_save_as_error")
}

/// Drops that reason.
pub(crate) fn forget_save_as_error(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<String>(save_as_error_id()));
}
