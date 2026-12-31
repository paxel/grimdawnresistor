//! The window: the form on the left, the proposal on the right. It only
//! draws the [`Session`] and passes on what the user does.

#![expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "columns made here, points on the screen and entries of the lists drawn on it"
)]

use std::time::Duration;

use egui::containers::menu::{MenuButton, MenuConfig};
use egui::{Color32, PopupCloseBehavior, RichText};

use crate::form::{Field, Kind};
use crate::guide::LineKind;
use crate::item::Rarity;
use crate::paths::{Environment, PathSettings};
use crate::report::{Paint, Part, Proposal};
use crate::session::{Entry, START, Session};

/// The colour of what was read from the character.
const READ: Color32 = Color32::from_rgb(0x5A, 0xB4, 0xC8);

/// What a row of the proposal was asked to do.
enum Act {
    Lock(crate::item::Slot),
    RuleOut(String, crate::save::ItemKey),
}

/// The window as eframe runs it.
pub struct Window {
    pub session: Session,
}

impl eframe::App for Window {
    // Runs while the window is hidden too: auto mode matters most when
    // the game covers the window.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        tick(&mut self.session, ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        show(&mut self.session, ui);
    }
}

/// Opens the window and runs it until it is closed.
pub fn run(given: PathSettings) -> Result<(), String> {
    let viewport = egui::ViewportBuilder::default()
        .with_title("gdr")
        .with_app_id(crate::launcher::APP_ID)
        .with_inner_size([1200.0, 800.0]);
    let viewport = match eframe::icon_data::from_png_bytes(crate::launcher::ICON_PNG) {
        Ok(icon) => viewport.with_icon(icon),
        Err(_) => viewport,
    };
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "gdr",
        options,
        Box::new(move |_| {
            // Only a window that came up gets its menu entry.
            crate::launcher::register_in_background();
            Ok(Box::new(Window {
                session: Session::start(Environment::current(), given),
            }))
        }),
    )
    .map_err(|error| error.to_string())
}

/// Takes in what happened in the background, beeps when auto mode found
/// a better outfit, and asks to be called again.
pub fn tick(session: &mut Session, ctx: &egui::Context) {
    session.poll();
    if session.take_beep() {
        crate::beep::play();
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
            egui::UserAttentionType::Informational,
        ));
    }
    // Nothing else wakes the window when a search ends or the saves change.
    let busy = session.searching().is_some() || session.loading().is_some();
    let wait = if busy { 100 } else { 1000 };
    ctx.request_repaint_after(Duration::from_millis(wait));
}

/// Draws one frame of the window.
pub fn show(session: &mut Session, ui: &mut egui::Ui) {
    if session.start_screen {
        // The main page: the character and its build on the left, what
        // gdr does on the right.
        egui::Panel::left("description")
            .default_size(420.0)
            .resizable(true)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| form(session, ui));
            });
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(message) = &session.message {
                ui.colored_label(Color32::from_rgb(0xE0, 0x60, 0x50), message);
            }
            egui::ScrollArea::vertical().show(ui, |ui| start(session, ui));
        });
        return;
    }
    // Esc goes back to the start screen, unless it closes a menu or ends typing.
    let ctx = ui.ctx().clone();
    if !ctx.any_popup_open()
        && !ctx.text_edit_focused()
        && ctx.input(|input| input.key_pressed(egui::Key::Escape))
    {
        session.leave();
        return;
    }
    egui::Panel::left("form")
        .default_size(380.0)
        .resizable(true)
        .show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| form(session, ui));
        });
    egui::CentralPanel::default().show(ui, |ui| {
        status(session, ui);
        copy_buttons(session, ui);
        ui.separator();
        if session.items {
            items(session, ui);
            return;
        }
        egui::ScrollArea::both().show(ui, |ui| match session.wizard {
            true => plan(session, ui),
            false => proposal(session, ui),
        });
    });
}

/// The right half of the main page: what gdr does, as large buttons in
/// two columns.
fn start(session: &mut Session, ui: &mut egui::Ui) {
    ui.vertical_centered(|ui| {
        ui.add_space(12.0);
        ui.heading("What do you want to do?");
        ui.add_space(24.0);
    });
    let mut open = None;
    ui.columns(2, |columns| {
        for (entry, (name, what, more)) in START.into_iter().enumerate() {
            columns[entry % 2].vertical_centered(|ui| {
                let button = egui::Button::new(RichText::new(name).size(26.0).strong())
                    .min_size(egui::vec2(300.0, 70.0));
                if ui.add(button).clicked() {
                    open = Some(entry);
                }
                ui.add_space(4.0);
                ui.label(format!("{what} {more}"));
                ui.add_space(22.0);
            });
        }
    });
    if let Some(entry) = open {
        session.open_entry(entry);
    }
}

/// The most rows the list of the item database draws; a search that
/// finds more is to be narrowed.
const ITEM_ROWS: usize = 300;

/// The item database: what the filters find on the left, the card of the
/// chosen item or set on the right.
fn items(session: &mut Session, ui: &mut egui::Ui) {
    let found = session.found();
    let total = found.len();
    let rows: Vec<(String, String)> = found
        .iter()
        .take(ITEM_ROWS)
        .map(|entry| (entry.name.clone(), crate::itemdb::row(entry)))
        .collect();
    let card = session
        .open_card()
        .map(|entry| (entry.name.clone(), crate::itemdb::card(entry)));
    let remembered = session.form.shop.remembered.clone();
    ui.label(match total > ITEM_ROWS {
        true => format!("{total} items and sets found, the first {ITEM_ROWS} shown: narrow the search."),
        false => format!("{total} items and sets found."),
    });
    if !remembered.is_empty() {
        ui.label(format!(
            "Remembered for {}: {}",
            session.character().unwrap_or("nobody"),
            remembered.join(", ")
        ));
    }
    let mut chosen = None;
    let mut toggled = None;
    ui.columns(2, |columns| {
        egui::ScrollArea::vertical()
            .id_salt("found")
            .show(&mut columns[0], |ui| {
                for (name, row) in &rows {
                    let mark = match remembered.iter().any(|have| have.eq_ignore_ascii_case(name)) {
                        true => "[r] ",
                        false => "",
                    };
                    let open = card.as_ref().is_some_and(|(open, _)| open == name);
                    if ui.selectable_label(open, format!("{mark}{row}")).clicked() {
                        chosen = Some(name.clone());
                    }
                }
            });
        egui::ScrollArea::vertical()
            .id_salt("card")
            .show(&mut columns[1], |ui| match &card {
                Some((name, lines)) => {
                    let kept = remembered.iter().any(|have| have.eq_ignore_ascii_case(name));
                    let label = if kept { "Forget" } else { "Remember" };
                    if ui
                        .button(label)
                        .on_hover_text("\"Build around\" of this character offers only what is remembered")
                        .clicked()
                    {
                        toggled = Some(name.clone());
                    }
                    for (n, line) in lines.iter().enumerate() {
                        match n {
                            0 => ui.label(RichText::new(line).strong()),
                            _ => ui.label(RichText::new(line).monospace()),
                        };
                    }
                }
                None => {
                    ui.label("Choose an item or a set on the left to see what it gives.");
                }
            });
    });
    if let Some(name) = chosen {
        session.card = Some(name);
    }
    if let Some(name) = toggled {
        session.toggle_remembered(&name);
    }
}

fn form(session: &mut Session, ui: &mut egui::Ui) {
    let searching = session.searching().is_some();
    if session.start_screen {
        ui.strong("Character and build");
        if let Some((what, time)) = session.loading() {
            ui.label(format!("{what}, {} s", time.as_secs()));
        }
        ui.add_space(4.0);
        fields(session, ui, searching);
        return;
    }
    ui.horizontal(|ui| {
        if ui
            .button("Start screen")
            .on_hover_text("back to the character, its build and the choice of what to do (Esc)")
            .clicked()
        {
            session.leave();
        }
        ui.strong(if session.items {
            "Item database"
        } else if let Some((name, _)) = session.list() {
            name
        } else if session.wizard {
            "Build wizard"
        } else {
            "Gear search"
        });
    });
    ui.horizontal(|ui| {
        if session.items {
            if ui
                .button("Read again")
                .on_hover_text("read the game and the savegames again")
                .clicked()
            {
                session.read_items();
            }
        } else if session.wizard {
            if ui
                .button(if session.shrines { "Read again" } else { "Plan" })
                .on_hover_text("shown only, nothing is written into a savegame")
                .clicked()
            {
                session.plan();
            }
        } else if searching {
            if ui.button("Stop").clicked() {
                session.stop();
            }
        } else if ui.button("Search").clicked() {
            session.search();
        }
    });
    // The character is chosen on the main page; an entry names it.
    if !session.duplicates && !session.locked {
        ui.label(format!("For {}", session.character().unwrap_or("no character")));
    }
    ui.add_space(4.0);
    fields(session, ui, searching);
}

/// The lines of the form, each with its label.
fn fields(session: &mut Session, ui: &mut egui::Ui, searching: bool) {
    let mut folders = false;
    let with_folders = session.start_screen;
    egui::Grid::new("fields").num_columns(2).show(ui, |ui| {
        for entry in session.entries() {
            match entry {
                Entry::Character => {
                    let label = ui.label("Character");
                    character(session, ui, searching, label.id);
                }
                Entry::ReadBuild => {
                    ui.label("");
                    if ui
                        .button("Read from character")
                        .on_hover_text(
                            "fill in what the skills, the devotion and the gear of the character show; \
                             overwrites masteries, damage sources and types, weapons and the ways of staying alive",
                        )
                        .clicked()
                    {
                        session.read_build();
                    }
                }
                Entry::Field(field) => {
                    // A field that was read from the character is marked
                    // and says under it what it was read from.
                    let reason = session.form.build.reason(field.id).map(str::to_string);
                    let label = ui
                        .horizontal(|ui| {
                            let label = ui.label(field.label).on_hover_text(field.hint);
                            if reason.is_some() {
                                ui.label(RichText::new("read").small().color(READ));
                            }
                            label
                        })
                        .inner;
                    input(session, field, ui, label.id);
                    if let Some(reason) = reason {
                        ui.end_row();
                        ui.label("");
                        ui.scope(|ui| {
                            ui.set_max_width(260.0);
                            let text = RichText::new(format!("Read from the character: {reason}"))
                                .small()
                                .color(READ);
                            ui.add(egui::Label::new(text).wrap());
                        });
                    }
                }
                Entry::RuledOut(index) => {
                    let name = session.form.ruled_out[index].name.clone();
                    ui.label(if index == 0 { "Ruled out" } else { "" });
                    ui.horizontal(|ui| {
                        if ui
                            .button("Restore")
                            .on_hover_text("the search may choose this item again")
                            .clicked()
                        {
                            session.restore(index);
                        }
                        ui.label(name);
                    });
                }
                Entry::GameDir => {
                    let label = ui
                        .label("Game folder")
                        .on_hover_text("the game installation; empty: found on its own");
                    let input = ui.text_edit_singleline(&mut session.game_dir);
                    folders |= input.labelled_by(label.id).lost_focus();
                }
                Entry::SaveDir => {
                    let label = ui
                        .label("Save folder")
                        .on_hover_text("the savegame folder; empty: found on its own");
                    let input = ui.text_edit_singleline(&mut session.save_dir);
                    folders |= input.labelled_by(label.id).lost_focus();
                }
            }
            ui.end_row();
        }
    });
    if with_folders
        && (ui.button("Use these folders").clicked()
            || (folders && ui.input(|i| i.key_pressed(egui::Key::Enter))))
        && !searching
    {
        session.apply_folders();
    }
}

fn character(session: &mut Session, ui: &mut egui::Ui, searching: bool, label: egui::Id) {
    let shown = session.character().unwrap_or("none found").to_string();
    let mut chosen = session.selected;
    ui.add_enabled_ui(!searching, |ui| {
        egui::ComboBox::from_id_salt("character")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for (index, name) in session.characters.iter().enumerate() {
                    ui.selectable_value(&mut chosen, Some(index), name);
                }
            })
            .response
            .labelled_by(label);
    });
    if let Some(index) = chosen
        && chosen != session.selected
    {
        session.select(index);
    }
}

fn input(session: &mut Session, field: &'static Field, ui: &mut egui::Ui, label: egui::Id) {
    match field.kind {
        Kind::Text => {
            if let Some(text) = session.form.text_mut(field.id) {
                ui.text_edit_singleline(text)
                    .on_hover_text(field.hint)
                    .labelled_by(label);
            }
        }
        Kind::Pick(_) => {
            let picked = session.form.picked(field.id);
            let shown = if picked.is_empty() {
                "none".to_string()
            } else {
                picked.join(", ")
            };
            // The menu stays open while names are ticked.
            let stay = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
            let mut ticked = None;
            let search = matches!(field.kind, Kind::Pick(crate::form::List::Items));
            let (button, _) = MenuButton::new(shown).config(stay).ui(ui, |ui| {
                // The menu of items is searched by typing.
                if search {
                    ui.text_edit_singleline(&mut session.menu_filter)
                        .on_hover_text("type a part of the name");
                }
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for name in session.choices(field) {
                        let mut on = picked.iter().any(|have| have.eq_ignore_ascii_case(&name));
                        if ui.checkbox(&mut on, name.as_str()).changed() {
                            ticked = Some(name);
                        }
                    }
                });
            });
            button.on_hover_text(field.hint).labelled_by(label);
            if let Some(name) = ticked {
                session.form.toggle(field.id, &name);
            }
        }
        Kind::Flag => {
            if let Some(flag) = session.form.flag_mut(field.id) {
                ui.checkbox(flag, "").on_hover_text(field.hint).labelled_by(label);
            }
        }
        Kind::Choice(values) => {
            let shown = session.form.shown(field);
            if let Some(text) = session.form.text_mut(field.id) {
                egui::ComboBox::from_id_salt(field.label)
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (value, shown) in values {
                            ui.selectable_value(text, (*value).to_string(), *shown);
                        }
                    })
                    .response
                    .labelled_by(label);
            }
        }
    }
}

fn status(session: &Session, ui: &mut egui::Ui) {
    if let Some(message) = &session.message {
        ui.colored_label(Color32::from_rgb(0xE0, 0x60, 0x50), message);
    }
    // What the page waits for, with the seconds counting.
    if let Some((what, time)) = session.loading() {
        ui.label(format!("{what}, {} s", time.as_secs()));
        return;
    }
    if session.items {
        return;
    }
    if session.wizard {
        if let Some((_, what)) = session.list() {
            if session.shown().is_some() {
                ui.label(what);
            }
        } else if session.plan_changed() {
            ui.label("The description of the build changed since this plan. Plan again to take it in.");
        } else if session.guide.is_none() && session.message.is_none() {
            ui.label("Plan to see the skills and the devotion for the build described on the main page.");
        } else if session.guide.is_some() {
            ui.label("The plan is shown, nothing is written into a savegame.");
        }
        return;
    }
    if let Some(time) = session.searching() {
        ui.label(format!("Searching, {} s", time.as_secs()));
    } else if session.saves_changed {
        ui.label("The savegames changed since this search. Search again to take them in.");
    } else if session.proposal.is_none() && session.message.is_none() {
        ui.label("Set the options and search.");
    }
    if let Some(proposal) = &session.proposal {
        ui.label(verdict(proposal, session.took));
    }
}

/// One line on how far a proposal can be trusted.
pub fn verdict(proposal: &Proposal, took: Option<Duration>) -> String {
    let verdict = if proposal.proven {
        "Proven: no better set exists among these items."
    } else if proposal.stopped {
        "Not proven: the search was stopped; this is the best set found so far."
    } else {
        "Not proven: see the notes below the set."
    };
    match took {
        Some(took) => format!("{verdict} Searched for {} s.", took.as_secs()),
        None => verdict.to_string(),
    }
}

/// The sketches under the list of shrines: riftgates as squares,
/// restored shrines grey, open ones bright with the legs of their way,
/// entrances as rings, bright on the way to an open shrine and faint
/// otherwise. North is up, as on the map of the game. An entrance opens
/// the sketch of the area behind it.
fn sketches(session: &mut Session, ui: &mut egui::Ui) {
    let mut open = None;
    if let Some(sketch) = session.area_sketch() {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button("Back").clicked() {
                session.leave_area();
            }
            ui.label(RichText::new(format!("Sketch of {}", sketch.part)).strong());
        });
        ui.label("ring with \"in:\": where the entrance lets out; rings: entrances to further areas");
        open = sketch_of(&sketch, ui);
    } else {
        for sketch in session.sketches() {
            ui.add_space(12.0);
            ui.label(RichText::new(format!("Sketch of {}", sketch.part)).strong());
            ui.label(
                "squares: riftgates; bright: open shrines; grey: restored; rings: entrances, \
                 bright on the way to an open shrine; north is up",
            );
            open = open.or(sketch_of(&sketch, ui));
        }
    }
    if let Some(door) = open {
        session.open_area(door);
    }
}

/// Draws a sketch, and under it a link for each entrance in it: those on
/// the way to an open shrine first. Gives the entrance that was chosen,
/// by its link or by a click on its ring.
fn sketch_of(sketch: &crate::shrines::Sketch, ui: &mut egui::Ui) -> Option<usize> {
    use crate::shrines::DotKind;
    const GATE: Color32 = Color32::from_rgb(0x70, 0xB0, 0xF0);
    const OPEN: Color32 = Color32::from_rgb(0xFF, 0xD0, 0x40);
    const DONE: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
    const WAY: Color32 = Color32::from_rgb(0xFF, 0x90, 0x50);
    const FAINT: Color32 = Color32::from_rgb(0x58, 0x60, 0x70);
    const ARRIVAL: Color32 = Color32::from_rgb(0x80, 0xE0, 0x90);
    // Room for the names around the dots.
    const EDGE: f32 = 70.0;
    // From this many points a metre on, a faint entrance has its name.
    const NAMED: f32 = 0.3;
    let mut chosen = None;
    let width = ui.available_width().clamp(360.0, 760.0) - 2.0 * EDGE;
    let scale = (width / sketch.size[0].max(100.0)).min(420.0 / sketch.size[1].max(100.0));
    let size = egui::vec2(
        sketch.size[0] * scale + 2.0 * EDGE,
        sketch.size[1] * scale + 2.0 * EDGE,
    );
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let place = |at: [f32; 2]| rect.min + egui::vec2(EDGE + at[0] * scale, EDGE + at[1] * scale);
    // A click chooses the entrance whose ring is nearest to it.
    if let Some(click) = response.interact_pointer_pos().filter(|_| response.clicked()) {
        chosen = sketch
            .dots
            .iter()
            .filter_map(|dot| Some((place(dot.at).distance(click), dot.leads?)))
            .filter(|(far, _)| *far <= 12.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, door)| door);
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, Color32::from_rgb(0x18, 0x1C, 0x24));
        for (from, to) in &sketch.lines {
            painter.line_segment([place(*from), place(*to)], egui::Stroke::new(1.5, OPEN));
        }
        let font = egui::FontId::proportional(11.0);
        let small = egui::FontId::proportional(9.0);
        // The faint entrances first, so that what matters lies on top.
        let mut dots: Vec<&crate::shrines::Dot> = sketch.dots.iter().collect();
        dots.sort_by_key(|dot| dot.kind != DotKind::Entrance);
        for dot in dots {
            let at = place(dot.at);
            let color = match dot.kind {
                DotKind::Gate => GATE,
                DotKind::Open => OPEN,
                DotKind::Restored => DONE,
                DotKind::Way => WAY,
                DotKind::Entrance => FAINT,
                DotKind::Arrival => ARRIVAL,
            };
            match dot.kind {
                DotKind::Gate => {
                    painter.rect_filled(egui::Rect::from_center_size(at, egui::vec2(8.0, 8.0)), 1.0, color);
                }
                DotKind::Open | DotKind::Restored => {
                    painter.circle_filled(at, 4.0, color);
                }
                DotKind::Way | DotKind::Arrival => {
                    painter.circle_stroke(at, 5.0, egui::Stroke::new(2.0, color));
                }
                DotKind::Entrance => {
                    painter.circle_stroke(at, 3.0, egui::Stroke::new(1.0, color));
                }
            }
            // The name of a riftgate above its square, of a shrine or an
            // entrance below its dot.
            let (anchor, shift) = match dot.kind {
                DotKind::Gate => (egui::Align2::CENTER_BOTTOM, -6.0),
                _ => (egui::Align2::CENTER_TOP, 6.0),
            };
            let (name, font) = match dot.kind {
                DotKind::Way => (format!("-> {}", dot.name), font.clone()),
                // In a sketch of kilometres the names of the faint
                // entrances would lie on top of each other.
                DotKind::Entrance if scale < NAMED => continue,
                DotKind::Entrance => (format!("-> {}", dot.name), small.clone()),
                _ => (dot.name.clone(), font.clone()),
            };
            painter.text(at + egui::vec2(0.0, shift), anchor, name, font, color);
        }
    }
    // The links: each entrance once, those on the way first.
    let mut links: Vec<(bool, &str, usize)> = Vec::new();
    for dot in &sketch.dots {
        if let Some(door) = dot.leads
            && !links.iter().any(|(_, _, have)| *have == door)
        {
            links.push((dot.kind != DotKind::Way, &dot.name, door));
        }
    }
    links.sort();
    if !links.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for (faint, name, door) in links {
                let text = RichText::new(format!("-> to {name}")).small();
                let text = if faint { text } else { text.color(WAY) };
                if ui.add(egui::Button::new(text).small()).clicked() {
                    chosen = Some(door);
                }
            }
        });
    }
    chosen
}

/// The plan of the wizard: headings strong, turning points marked like
/// the tasks of a proposal.
fn plan(session: &mut Session, ui: &mut egui::Ui) {
    let Some(guide) = session.shown() else {
        return;
    };
    for line in &guide.lines {
        match line.kind {
            LineKind::Title => {
                ui.add_space(8.0);
                ui.label(RichText::new(&line.text).strong());
            }
            LineKind::Turn => {
                ui.label(job(ui, session.shrines, vec![(line.text.clone(), Paint::Task)]));
            }
            LineKind::Note => {
                ui.label(job(ui, session.shrines, vec![(line.text.clone(), Paint::Dim)]));
            }
            LineKind::Step => {
                ui.label(job(ui, session.shrines, vec![(line.text.clone(), Paint::Plain)]));
            }
        }
    }
    sketches(session, ui);
}

/// The two buttons above what is shown: the tasks, or all of it, to the
/// clipboard.
fn copy_buttons(session: &mut Session, ui: &mut egui::Ui) {
    if session.copy_text(true).is_none() {
        return;
    }
    ui.horizontal(|ui| {
        for (label, all) in [("Copy tasks", false), ("Copy all", true)] {
            if ui.button(label).clicked()
                && let Some(text) = session.copy_text(all)
            {
                ui.ctx().copy_text(text);
                session.note_copied(all);
            }
        }
        if let Some(copied) = session.copied {
            ui.label(copied);
        }
    });
}

fn proposal(session: &mut Session, ui: &mut egui::Ui) {
    let Some(proposal) = session.proposal.clone() else {
        return;
    };
    let locked = session.locked();
    let mut act = None;
    part(ui, "main", &proposal.main, Some(&locked), &mut act);
    if let Some(second) = &proposal.second {
        part(ui, "second", second, None, &mut act);
    }
    match act {
        Some(Act::Lock(slot)) => session.toggle_lock(slot),
        Some(Act::RuleOut(name, key)) => session.rule_out(&name, &key),
        None => {}
    }
}

/// Text in the paints of its pieces, as one label. Every piece names its
/// colour: the theme's own text colour would override a default.
fn job(ui: &egui::Ui, monospace: bool, pieces: Vec<(String, Paint)>) -> egui::text::LayoutJob {
    let style = if monospace {
        egui::TextStyle::Monospace
    } else {
        egui::TextStyle::Body
    };
    let font = style.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    for (text, paint) in pieces {
        let mut format = egui::TextFormat::simple(font.clone(), ui.visuals().text_color());
        match paint {
            Paint::Plain | Paint::Name(Rarity::Common) => {}
            Paint::Dim => format.color = ui.visuals().weak_text_color(),
            Paint::Task => {
                format.color = Color32::from_rgb(0xFF, 0xD8, 0x00);
                format.background = Color32::BLACK;
            }
            Paint::Name(Rarity::Magical) => format.color = Color32::from_rgb(0xE6, 0xC8, 0x3C),
            Paint::Name(Rarity::Rare) => format.color = Color32::from_rgb(0x40, 0xC0, 0x40),
            Paint::Name(Rarity::Epic) => format.color = Color32::from_rgb(0x50, 0x90, 0xFF),
            Paint::Name(Rarity::Legendary) => format.color = Color32::from_rgb(0xB0, 0x60, 0xE0),
        }
        job.append(&text, 0.0, format);
    }
    job
}

/// One part of the proposal. `locked` is given for the main set only: a
/// lock on a row of the second set would lock the hand of the main set.
fn part(
    ui: &mut egui::Ui,
    id: &str,
    part: &Part,
    locked: Option<&[crate::item::Slot]>,
    act: &mut Option<Act>,
) {
    ui.label(RichText::new(part.header.trim()).monospace());
    ui.add_space(4.0);
    egui::Grid::new(id).striped(true).show(ui, |ui| {
        for row in &part.rows {
            ui.label(job(
                ui,
                false,
                vec![(row.slot.name().to_string(), row.rest_paint())],
            ));
            ui.label(job(ui, false, vec![(row.action.clone(), row.action_paint())]));
            // One label in several colours: it reads as one text.
            ui.label(job(ui, false, row.item_pieces()));
            ui.label(job(ui, false, vec![(row.place.clone(), row.rest_paint())]));
            match locked {
                Some(locked) => {
                    let (text, hint) = if locked.contains(&row.slot) {
                        ("Unlock", "the next search may change this slot again")
                    } else {
                        ("Lock", "the next search leaves this slot as it is worn now")
                    };
                    if ui.button(text).on_hover_text(hint).clicked() {
                        *act = Some(Act::Lock(row.slot));
                    }
                }
                None => {
                    ui.label("");
                }
            }
            if let Some((name, key)) = &row.proposed
                && ui
                    .button("Rule out")
                    .on_hover_text("the next search does not choose this item")
                    .clicked()
            {
                *act = Some(Act::RuleOut(name.clone(), key.clone()));
            }
            ui.end_row();
        }
    });
    ui.add_space(4.0);
    let mut details = Vec::new();
    for (number, line) in part.detail_pieces().into_iter().enumerate() {
        if number > 0 {
            details.push(("\n".to_string(), Paint::Plain));
        }
        details.extend(line);
    }
    ui.label(job(ui, true, details));
    ui.add_space(8.0);
}
