//! The terminal front end (`gdr --tui`): the form on the left, the
//! proposal on the right. It drives the same [`Session`] as the window;
//! only drawing and keys live here.

#![expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "rows and columns of the screen, and entries of the lists drawn on it"
)]

use std::io::{self, Write};
use std::time::Duration;

use ratatui::Frame;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
    MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph, Wrap};

use crate::form::{Field, Kind};
use crate::guide::LineKind;
use crate::item::Rarity;
use crate::paths::{Environment, PathSettings};
use crate::report::{Paint, Part, Row};
use crate::session::{Entry, START, Session};

/// The longest wait for a key: a finished search shows at least this often.
const FRAME: Duration = Duration::from_millis(100);
/// The width of the form.
const FORM_WIDTH: u16 = 48;

/// Which half takes the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Form,
    Proposal,
}

/// What a click on the bottom line does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
    /// Search, or stop while a search runs; plan in the wizard.
    Search,
    /// Back to the start screen.
    Start,
    OtherHalf,
    Quit,
}

/// Where things were drawn last, for the mouse to find them.
#[derive(Default)]
struct Areas {
    /// The lines of the form, and the entry each line that is shown
    /// belongs to: a field that was read has lines of reason under it.
    form: Rect,
    form_lines: Vec<usize>,
    /// The names of the open menu, and the number of the first one shown.
    menu: Option<(Rect, usize)>,
    /// The text of the proposal.
    proposal: Rect,
    /// The line of the proposal each row is drawn on.
    rows: Vec<u16>,
    /// The two copy buttons in the top border: the tasks, then all.
    copy: [Rect; 2],
    /// The entries of the start screen.
    start: Vec<Rect>,
    /// The bottom line, with the columns of its buttons.
    keys: u16,
    buttons: Vec<(u16, u16, Button)>,
}

/// The columns of a row's marks for the mouse: lock, then rule out.
const LOCK_MARK: std::ops::Range<u16> = 0..3;
const RULE_OUT_MARK: std::ops::Range<u16> = 4..7;
/// How many lines one notch of the wheel scrolls the proposal.
const WHEEL: u16 = 3;

/// The terminal front end.
pub struct Tui {
    pub session: Session,
    pub pane: Pane,
    /// The chosen line of the form.
    pub line: usize,
    /// True while a text of the form is typed into.
    pub editing: bool,
    /// The chosen name in the open menu of a pick field, when one is open.
    pub menu: Option<usize>,
    /// The names Tab found for the path that is typed, when there are several.
    pub matches: Vec<String>,
    /// The chosen row of the proposal, the second set's after the main set's.
    pub row: usize,
    /// The chosen entry of the start screen: 0 gear search, 1 build wizard.
    pub entry: usize,
    /// How far the proposal is scrolled.
    scroll: u16,
    /// The height the proposal had when it was drawn last.
    height: u16,
    areas: Areas,
    /// Text on its way to the clipboard of the terminal.
    clip: Option<String>,
    /// True when the user asked to leave.
    pub quit: bool,
}

impl Tui {
    pub fn new(session: Session) -> Self {
        Self {
            session,
            pane: Pane::Form,
            line: 0,
            editing: false,
            menu: None,
            matches: Vec::new(),
            row: 0,
            entry: 0,
            scroll: 0,
            height: 0,
            areas: Areas::default(),
            clip: None,
            quit: false,
        }
    }

    /// The rows of the proposal that can be chosen, with whether each
    /// belongs to the second weapon set.
    fn rows(&self) -> Vec<(bool, &Row)> {
        let Some(proposal) = &self.session.proposal else {
            return Vec::new();
        };
        let main = proposal.main.rows.iter().map(|row| (false, row));
        let second = proposal
            .second
            .iter()
            .flat_map(|part| part.rows.iter().map(|row| (true, row)));
        main.chain(second).collect()
    }

    /// The text the chosen line of the form types into, if it is one.
    fn text(&mut self) -> Option<&mut String> {
        match self.session.entries().get(self.line).copied()? {
            Entry::Field(field) if field.kind == Kind::Text => self.session.form.text_mut(field.id),
            Entry::GameDir => Some(&mut self.session.game_dir),
            Entry::SaveDir => Some(&mut self.session.save_dir),
            _ => None,
        }
    }

    /// The pick field on the chosen line of the form, with the names its
    /// menu offers.
    fn pick(&self) -> Option<(&'static Field, Vec<String>)> {
        match self.session.entries().get(self.line).copied()? {
            Entry::Field(field) if matches!(field.kind, Kind::Pick(_)) => {
                Some((field, self.session.choices(field)))
            }
            _ => None,
        }
    }

    /// A key while a menu is open: move, tick, close.
    fn menu_key(&mut self, code: KeyCode) {
        let (Some(row), Some((field, names))) = (self.menu, self.pick()) else {
            self.menu = None;
            return;
        };
        match code {
            KeyCode::Up => self.menu = Some(row.saturating_sub(1)),
            KeyCode::Down => self.menu = Some((row + 1).min(names.len().saturating_sub(1))),
            KeyCode::Home => self.menu = Some(0),
            KeyCode::End => self.menu = Some(names.len().saturating_sub(1)),
            KeyCode::Enter => {
                if let Some(name) = names.get(row) {
                    self.session.form.toggle(field.id, name);
                }
            }
            KeyCode::Char(' ') if self.session.menu_filter.is_empty() => {
                if let Some(name) = names.get(row) {
                    self.session.form.toggle(field.id, name);
                }
            }
            // The menu of items is searched by typing.
            KeyCode::Char(letter) if matches!(field.kind, Kind::Pick(crate::form::List::Items)) => {
                self.session.menu_filter.push(letter);
                self.menu = Some(0);
            }
            KeyCode::Backspace => {
                self.session.menu_filter.pop();
                self.menu = Some(0);
            }
            KeyCode::Esc | KeyCode::Left | KeyCode::Tab | KeyCode::Char('q') => {
                self.menu = None;
                self.session.menu_filter.clear();
            }
            _ => {}
        }
    }

    /// Takes in what happened in the background. True when auto mode found
    /// a better outfit: time to beep.
    pub fn tick(&mut self) -> bool {
        self.session.poll();
        let rows = match self.session.items {
            true => self.session.found().len(),
            false => self.rows().len(),
        };
        self.row = self.row.min(rows.saturating_sub(1));
        self.line = self.line.min(self.session.entries().len().saturating_sub(1));
        self.session.take_beep()
    }

    /// Handles the mouse: the wheel scrolls what is under the pointer, a
    /// click chooses, and a click on what is chosen acts like Enter.
    pub fn mouse(&mut self, event: MouseEvent) {
        let at = Position::new(event.column, event.row);
        let step = match event.kind {
            MouseEventKind::ScrollUp => KeyCode::Up,
            MouseEventKind::ScrollDown => KeyCode::Down,
            MouseEventKind::Down(MouseButton::Left) => return self.click(at),
            _ => return,
        };
        if let Some((menu, _)) = self.areas.menu {
            if menu.contains(at) {
                self.menu_key(step);
            }
        } else if self.areas.form.contains(at) {
            if !self.editing {
                self.form_key(step);
            }
        } else if self.areas.proposal.contains(at) {
            self.scroll = match step {
                KeyCode::Up => self.scroll.saturating_sub(WHEEL),
                _ => self.scroll.saturating_add(WHEEL),
            };
        }
    }

    fn click(&mut self, at: Position) {
        // An open menu takes every click: on a name it ticks, elsewhere it closes.
        if let Some((menu, skip)) = self.areas.menu {
            let row = skip + usize::from(at.y.saturating_sub(menu.y));
            match self.pick() {
                Some((field, names)) if menu.contains(at) && row < names.len() => {
                    self.menu = Some(row);
                    self.session.form.toggle(field.id, &names[row]);
                }
                _ => self.menu = None,
            }
            return;
        }
        // A click anywhere ends the typing.
        self.editing = false;
        self.matches.clear();
        if self.session.start_screen
            && let Some(entry) = self.areas.start.iter().position(|area| area.contains(at))
        {
            self.entry = entry;
            self.open();
            return;
        }
        if at.y == self.areas.keys {
            let button = self
                .areas
                .buttons
                .iter()
                .find(|(from, to, _)| (*from..*to).contains(&at.x))
                .map(|(_, _, button)| *button);
            match button {
                Some(Button::Search) if self.session.searching().is_some() => self.session.stop(),
                Some(Button::Search) => self.act(),
                Some(Button::Start) => self.home(),
                Some(Button::OtherHalf) => self.other_half(),
                Some(Button::Quit) => self.quit = true,
                None => {}
            }
        } else if let Some(button) = self.areas.copy.iter().position(|area| area.contains(at)) {
            self.copy(button == 1);
        } else if self.areas.form.contains(at) {
            let Some(line) = self
                .areas
                .form_lines
                .get(usize::from(at.y - self.areas.form.y))
                .copied()
            else {
                return;
            };
            if self.pane == Pane::Form && line == self.line {
                self.form_key(KeyCode::Enter);
            } else {
                self.pane = Pane::Form;
                self.line = line;
            }
        } else if self.areas.proposal.contains(at) && self.session.items {
            // A click chooses a row, a click on the chosen one opens its
            // card; a click on a card closes it.
            self.pane = Pane::Proposal;
            let line = usize::from(self.scroll + (at.y - self.areas.proposal.y));
            if self.session.card.is_some() || line == self.row {
                self.items_key(KeyCode::Enter);
            } else if line < self.session.found().len() {
                self.row = line;
            }
        } else if self.areas.proposal.contains(at) {
            self.pane = Pane::Proposal;
            let line = self.scroll + (at.y - self.areas.proposal.y);
            if let Some(row) = self.areas.rows.iter().position(|drawn| *drawn == line) {
                self.row = row;
                let column = at.x - self.areas.proposal.x;
                if LOCK_MARK.contains(&column) {
                    self.proposal_key(KeyCode::Char('l'));
                } else if RULE_OUT_MARK.contains(&column) {
                    self.proposal_key(KeyCode::Char('o'));
                }
            }
        }
    }

    /// Handles one key.
    pub fn key(&mut self, key: KeyEvent) {
        if key.kind == KeyEventKind::Release {
            return;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        if self.editing {
            self.type_key(key.code);
            return;
        }
        if self.menu.is_some() {
            self.menu_key(key.code);
            return;
        }
        if self.session.start_screen {
            // The main page: the character and the build on the left, what
            // gdr does on the right.
            match (key.code, self.pane) {
                (KeyCode::Char('q'), _) => self.quit = true,
                (KeyCode::Tab | KeyCode::BackTab, _) => self.other_half(),
                (code, Pane::Form) => self.form_key(code),
                (KeyCode::Left, _) => self.entry = self.entry.saturating_sub(1),
                (KeyCode::Right, _) => self.entry = (self.entry + 1).min(START.len() - 1),
                // Two columns: a row up or down is two entries away.
                (KeyCode::Up, _) if self.entry >= 2 => self.entry -= 2,
                (KeyCode::Down, _) if self.entry + 2 < START.len() => self.entry += 2,
                (KeyCode::Enter | KeyCode::Char(' '), _) => self.open(),
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Esc => self.home(),
            KeyCode::Tab | KeyCode::BackTab => self.other_half(),
            KeyCode::Char('s') | KeyCode::F(5) => self.act(),
            KeyCode::Char('x') => self.session.stop(),
            code => match self.pane {
                Pane::Form => self.form_key(code),
                Pane::Proposal => self.proposal_key(code),
            },
        }
    }

    /// What `s` does: the search, or in the wizard the plan.
    fn act(&mut self) {
        if self.session.items {
            self.session.read_items();
            self.scroll = 0;
        } else if self.session.wizard {
            self.session.plan();
            self.scroll = 0;
        } else {
            self.session.search();
        }
    }

    /// Opens the chosen entry of the start screen.
    fn open(&mut self) {
        self.session.open_entry(self.entry);
        self.row = 0;
        // An entry without options of its own has nothing to choose on the left.
        self.pane = match self.session.entries().is_empty() {
            true => Pane::Proposal,
            false => Pane::Form,
        };
        self.line = 0;
        self.scroll = 0;
    }

    /// Gives the keys to the other half; a form without lines takes none.
    fn other_half(&mut self) {
        self.pane = match self.pane {
            Pane::Form => Pane::Proposal,
            Pane::Proposal if self.session.entries().is_empty() => Pane::Proposal,
            Pane::Proposal => Pane::Form,
        };
    }

    /// Goes back to the main page, to the entry that was open.
    fn home(&mut self) {
        self.session.leave();
        self.pane = Pane::Proposal;
        self.line = 0;
    }

    /// Whether the chosen line holds a path, and whether it has to be a folder.
    fn path_line(&self) -> Option<bool> {
        match self.session.entries().get(self.line).copied()? {
            Entry::GameDir | Entry::SaveDir => Some(true),
            _ => None,
        }
    }

    /// Tab in a path: completes it as far as the names in its folder agree.
    fn complete(&mut self, folders_only: bool) {
        let Some(text) = self.text() else {
            return;
        };
        match crate::complete::complete(text, folders_only) {
            Some(done) => {
                *text = done.text;
                self.matches = if done.matches.len() > 1 {
                    done.matches
                } else {
                    Vec::new()
                };
            }
            None => self.matches = vec!["no match".to_string()],
        }
    }

    fn type_key(&mut self, code: KeyCode) {
        if let (KeyCode::Tab, Some(folders_only)) = (code, self.path_line()) {
            self.complete(folders_only);
            return;
        }
        self.matches.clear();
        match code {
            KeyCode::Char(c) => {
                if let Some(text) = self.text() {
                    text.push(c);
                }
            }
            KeyCode::Backspace => {
                if let Some(text) = self.text() {
                    text.pop();
                }
            }
            KeyCode::Enter | KeyCode::Esc | KeyCode::Up | KeyCode::Down | KeyCode::Tab => {
                self.editing = false;
                let folder = matches!(
                    self.session.entries().get(self.line),
                    Some(Entry::GameDir | Entry::SaveDir)
                );
                if folder && code == KeyCode::Enter && self.session.searching().is_none() {
                    self.session.apply_folders();
                }
                match code {
                    KeyCode::Up | KeyCode::Down => self.form_key(code),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn form_key(&mut self, code: KeyCode) {
        let entries = self.session.entries();
        let Some(entry) = entries.get(self.line).copied() else {
            return;
        };
        match code {
            KeyCode::Up => self.line = self.line.saturating_sub(1),
            KeyCode::Down => self.line = (self.line + 1).min(entries.len() - 1),
            KeyCode::Home => self.line = 0,
            KeyCode::End => self.line = entries.len() - 1,
            KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Right | KeyCode::Left | KeyCode::Delete => {
                let forward = code != KeyCode::Left;
                match entry {
                    Entry::Character => {
                        let count = self.session.characters.len();
                        if let Some(now) = self.session.selected.filter(|_| count > 0) {
                            let next = if forward { now + 1 } else { now + count - 1 };
                            self.session.select(next % count);
                        }
                    }
                    Entry::ReadBuild => {
                        if matches!(code, KeyCode::Enter | KeyCode::Char(' ')) {
                            self.session.read_build();
                        }
                    }
                    Entry::Field(field) if matches!(field.kind, Kind::Pick(_)) => {
                        if code != KeyCode::Left && code != KeyCode::Delete {
                            self.menu = Some(0);
                        }
                    }
                    Entry::Field(field) if field.kind == Kind::Text => {
                        self.editing = matches!(code, KeyCode::Enter);
                    }
                    Entry::Field(field) => {
                        if code != KeyCode::Delete {
                            self.session.form.step(field, forward);
                        }
                    }
                    Entry::RuledOut(index) => {
                        if matches!(code, KeyCode::Enter | KeyCode::Delete) {
                            self.session.restore(index);
                        }
                    }
                    Entry::GameDir | Entry::SaveDir => self.editing = matches!(code, KeyCode::Enter),
                }
            }
            _ => {}
        }
    }

    /// Copies what is shown: the tasks, or all of it. The text leaves
    /// with the next frame, see [`Self::take_clip`].
    pub fn copy(&mut self, all: bool) {
        if let Some(text) = self.session.copy_text(all) {
            self.clip = Some(text);
            self.session.note_copied(all);
        }
    }

    /// The text to hand to the terminal's clipboard, once.
    pub fn take_clip(&mut self) -> Option<String> {
        self.clip.take()
    }

    fn proposal_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('c') => return self.copy(false),
            KeyCode::Char('C') => return self.copy(true),
            _ => {}
        }
        if self.session.items {
            return self.items_key(code);
        }
        let rows = self.rows();
        let chosen = rows.get(self.row).map(|(second, row)| (*second, (*row).clone()));
        let last = rows.len().saturating_sub(1);
        let page = self.height.max(2) - 1;
        match code {
            // The plan of the wizard has no rows to choose: it scrolls.
            KeyCode::Up if self.session.wizard => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::Down if self.session.wizard => self.scroll = self.scroll.saturating_add(1),
            KeyCode::Char('l' | 'o') if self.session.wizard => {}
            KeyCode::Up => self.row = self.row.saturating_sub(1),
            KeyCode::Down => self.row = (self.row + 1).min(last),
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(page),
            KeyCode::PageDown => self.scroll = self.scroll.saturating_add(page),
            // A lock on a row of the second set would lock the main set's hand.
            KeyCode::Char('l') => {
                if let Some((false, row)) = chosen {
                    self.session.toggle_lock(row.slot);
                }
            }
            KeyCode::Char('o') => {
                if let Some((_, row)) = chosen
                    && let Some((name, key)) = &row.proposed
                {
                    self.session.rule_out(name, key);
                }
            }
            _ => {}
        }
        if matches!(code, KeyCode::Up | KeyCode::Down) && !self.session.wizard {
            self.follow_row();
        }
    }

    /// The keys of the item database: the rows of the list, the card of
    /// the chosen one, and remembering it.
    fn items_key(&mut self, code: KeyCode) {
        let names: Vec<String> = self
            .session
            .found()
            .iter()
            .map(|entry| entry.name.clone())
            .collect();
        let last = names.len().saturating_sub(1);
        let page = usize::from(self.height.max(2) - 1);
        let open = self.session.card.is_some();
        match code {
            // An open card scrolls; the list moves its chosen row.
            KeyCode::Up if open => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::Down if open => self.scroll = self.scroll.saturating_add(1),
            KeyCode::Up => self.row = self.row.saturating_sub(1),
            KeyCode::Down => self.row = (self.row + 1).min(last),
            KeyCode::PageUp if !open => self.row = self.row.saturating_sub(page),
            KeyCode::PageDown if !open => self.row = (self.row + page).min(last),
            KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Backspace if open => {
                self.session.card = None;
                self.scroll = 0;
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                self.session.card = names.get(self.row).cloned();
                self.scroll = 0;
            }
            KeyCode::Char('r') => {
                let name = self.session.card.clone().or_else(|| names.get(self.row).cloned());
                if let Some(name) = name {
                    self.session.toggle_remembered(&name);
                }
            }
            _ => {}
        }
        if self.session.card.is_none() {
            // The chosen row stays on screen.
            let line = self.row as u16;
            if line < self.scroll {
                self.scroll = line;
            } else if self.height > 0 && line >= self.scroll + self.height {
                self.scroll = line + 1 - self.height;
            }
        }
    }

    /// The line of the proposal that the chosen row is drawn on.
    fn row_line(&self) -> u16 {
        let Some(proposal) = &self.session.proposal else {
            return 0;
        };
        let main = &proposal.main;
        let above = |part: &Part| part.header.trim().lines().count() + 1;
        let mut line = above(main) + self.row;
        if self.row >= main.rows.len() {
            // Past the main set: its details, a gap and the second header.
            line += 1 + main.details.trim_matches('\n').lines().count() + 1;
            line += proposal.second.as_ref().map_or(0, above);
        }
        line as u16
    }

    /// Scrolls so that the chosen row is on screen.
    fn follow_row(&mut self) {
        let line = self.row_line();
        if line < self.scroll {
            self.scroll = line;
        } else if self.height > 0 && line >= self.scroll + self.height {
            self.scroll = line + 1 - self.height;
        }
    }

    /// Draws the whole screen.
    pub fn draw(&mut self, frame: &mut Frame) {
        let [status, body, keys] =
            Layout::vertical([Constraint::Length(2), Constraint::Min(3), Constraint::Length(1)])
                .areas(frame.area());
        let [form, proposal] =
            Layout::horizontal([Constraint::Length(FORM_WIDTH), Constraint::Min(10)]).areas(body);
        if self.session.start_screen {
            let first = match &self.session.message {
                Some(message) => Line::from(message.clone()).fg(Color::Red),
                None if !self.matches.is_empty() => Line::from(self.matches.join("  ")),
                None if self.session.loading().is_some() => {
                    let (what, time) = self.session.loading().unwrap_or_default();
                    Line::from(format!("{what}, {} s", time.as_secs()))
                }
                None => {
                    Line::from("Choose the character and describe its build, then open what you want to do.")
                }
            };
            frame.render_widget(Paragraph::new(vec![first, Line::from("")]), status);
            self.draw_form(frame, form);
            self.draw_start(frame, proposal);
            self.draw_menu(frame, form);
            let line = self.keys(keys);
            frame.render_widget(Paragraph::new(line).dim(), keys);
            return;
        }
        self.areas.start.clear();
        self.draw_status(frame, status);
        // A page without options of its own is all content.
        if self.session.entries().is_empty() {
            self.areas.form = Rect::default();
            self.areas.form_lines.clear();
            self.areas.menu = None;
            self.draw_proposal(frame, body);
        } else {
            self.draw_form(frame, form);
            self.draw_menu(frame, form);
            self.draw_proposal(frame, proposal);
        }
        let line = self.keys(keys);
        frame.render_widget(Paragraph::new(line).dim(), keys);
    }

    /// The right half of the main page: what gdr does, as large entries
    /// in two columns.
    fn draw_start(&mut self, frame: &mut Frame, area: Rect) {
        // A narrow half wraps the two lines of an entry.
        let height: u16 = if area.width / 2 < 62 { 7 } else { 5 };
        self.areas.proposal = Rect::default();
        self.areas.rows.clear();
        self.areas.copy = [Rect::default(); 2];
        let rows = START.len().div_ceil(2) as u16;
        let [title, body, _] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Length(rows * height),
            Constraint::Fill(1),
        ])
        .areas(area);
        frame.render_widget(
            Paragraph::new("gdr: what do you want to do?").bold().centered(),
            title,
        );
        let half = body.width / 2;
        self.areas.start = (0..START.len() as u16)
            .map(|n| Rect::new(body.x + (n % 2) * half, body.y + (n / 2) * height, half, height))
            .map(|entry| entry.intersection(area))
            .collect();
        for (n, (name, what, more)) in START.into_iter().enumerate() {
            let chosen = self.entry == n && self.pane == Pane::Proposal;
            let name = name.to_uppercase();
            let mut block = Block::bordered();
            let mut head = Line::from(name.clone()).bold();
            if chosen {
                block = block.border_style(Style::new().fg(Color::Yellow).bold());
                head = Line::from(format!("> {name} <")).bold().fg(Color::Yellow);
            }
            let text = vec![head, Line::from(what), Line::from(more).dim()];
            frame.render_widget(
                Paragraph::new(text)
                    .centered()
                    .wrap(Wrap { trim: true })
                    .block(block),
                self.areas.start[n],
            );
        }
    }

    fn draw_status(&mut self, frame: &mut Frame, area: Rect) {
        if self.session.items {
            let found = self.session.found().len();
            let session = &self.session;
            let first = match (&session.message, session.loading()) {
                (Some(message), _) => Line::from(message.clone()).fg(Color::Red),
                (None, Some((what, time))) => Line::from(format!("{what}, {} s", time.as_secs())),
                (None, None) => Line::from(format!("{found} items and sets found.")),
            };
            let remembered = &session.form.shop.remembered;
            let second = match remembered.is_empty() {
                true => Line::from(""),
                false => Line::from(format!(
                    "Remembered for {}: {}",
                    session.character().unwrap_or("nobody"),
                    remembered.join(", ")
                )),
            };
            frame.render_widget(Paragraph::new(vec![first, second]), area);
            return;
        }
        let session = &self.session;
        if session.wizard {
            let first = if let Some(message) = &session.message {
                Line::from(message.clone()).fg(Color::Red)
            } else if !self.matches.is_empty() {
                Line::from(self.matches.join("  "))
            } else if let Some((what, time)) = session.loading() {
                Line::from(format!("{what}, {} s", time.as_secs()))
            } else if let Some((_, what)) = session.list() {
                Line::from(what)
            } else if session.plan_changed() {
                Line::from("The description of the build changed since this plan. Plan again to take it in.")
            } else if session.guide.is_none() {
                Line::from(
                    "Plan to see the skills and the devotion for the build described on the main page.",
                )
            } else {
                Line::from("The plan is shown, nothing is written into a savegame.")
            };
            frame.render_widget(Paragraph::new(vec![first, Line::from("")]), area);
            return;
        }
        let first = if let Some(message) = &session.message {
            Line::from(message.clone()).fg(Color::Red)
        } else if let Some(copied) = session.copied {
            Line::from(format!(
                "{copied} Sent to the terminal; some terminals refuse it."
            ))
        } else if !self.matches.is_empty() {
            Line::from(self.matches.join("  "))
        } else if let Some((what, time)) = session.loading() {
            Line::from(format!("{what}, {} s", time.as_secs()))
        } else if let Some(time) = session.searching() {
            Line::from(format!("Searching, {} s", time.as_secs()))
        } else if session.saves_changed {
            Line::from("The savegames changed since this search. Search again to take them in.")
        } else if session.proposal.is_none() {
            Line::from("Set the options and search.")
        } else {
            Line::from("")
        };
        let second = match &session.proposal {
            Some(proposal) => Line::from(crate::ui::verdict(proposal, session.took)),
            None => Line::from(""),
        };
        frame.render_widget(Paragraph::new(vec![first, second]), area);
    }

    fn draw_form(&mut self, frame: &mut Frame, area: Rect) {
        let session = &self.session;
        let width = usize::from(area.width.saturating_sub(4)).max(10);
        let mut lines = Vec::new();
        // The entry each line belongs to, and the lines of the chosen one.
        let mut owners = Vec::new();
        let mut chosen_lines = 0..0;
        for (n, entry) in session.entries().into_iter().enumerate() {
            let (label, value) = match entry {
                Entry::Character => (
                    "Character".to_string(),
                    session.character().unwrap_or("none found").to_string(),
                ),
                Entry::ReadBuild => (
                    "Read from character".to_string(),
                    "Enter: fill in what it shows".to_string(),
                ),
                Entry::Field(field) => (field.label.to_string(), session.form.shown(field)),
                Entry::RuledOut(index) => (
                    "Ruled out".to_string(),
                    session.form.ruled_out[index].name.clone(),
                ),
                Entry::GameDir => ("Game folder".to_string(), session.game_dir.clone()),
                Entry::SaveDir => ("Save folder".to_string(), session.save_dir.clone()),
            };
            let chosen = n == self.line && self.pane == Pane::Form;
            let cursor = if chosen && self.editing { "_" } else { "" };
            // A field that was read from the character is marked by its
            // colour and says under it what it was read from.
            let reason = match entry {
                Entry::Field(field) => session.form.build.reason(field.id),
                _ => None,
            };
            let line = match reason {
                Some(_) => Line::from(vec![
                    Span::raw(format!("{label:<20} ")),
                    Span::styled(format!("{value}{cursor}"), Style::new().fg(Color::Cyan)),
                ]),
                None => Line::from(format!("{label:<20} {value}{cursor}")),
            };
            let from = lines.len();
            lines.push(if chosen { line.reversed() } else { line });
            owners.push(n);
            for part in wrap(&format!("read: {}", reason.unwrap_or_default()), width)
                .into_iter()
                .filter(|_| reason.is_some())
            {
                lines.push(Line::from(format!("  {part}")).fg(Color::Cyan).dim());
                owners.push(n);
            }
            if n == self.line {
                chosen_lines = from..lines.len();
            }
        }
        // The chosen entry is on screen, its first line before its reason.
        let inner = area.height.saturating_sub(2) as usize;
        let skip = chosen_lines.end.saturating_sub(inner).min(chosen_lines.start);
        // The character is chosen on the main page; an entry names it.
        let who = self.session.character().unwrap_or("no character");
        let block = Block::bordered().title(if self.session.start_screen {
            " Character and build ".to_string()
        } else if self.session.items {
            format!(" Filters: {who} ")
        } else if self.session.duplicates || self.session.locked {
            match self.session.list() {
                Some((name, _)) => format!(" {name} "),
                None => String::new(),
            }
        } else if let Some((name, _)) = self.session.list() {
            format!(" {name}: {who} ")
        } else if self.session.wizard {
            format!(" Build wizard: {who} ")
        } else {
            format!(" Form: {who} ")
        });
        self.areas.form = block.inner(area);
        self.areas.form_lines = owners.into_iter().skip(skip).collect();
        frame.render_widget(
            Paragraph::new(lines.into_iter().skip(skip).collect::<Vec<_>>()).block(block),
            area,
        );
    }

    /// The open menu, over the form: every name with its tick mark.
    fn draw_menu(&mut self, frame: &mut Frame, form: Rect) {
        self.areas.menu = None;
        let (Some(row), Some((field, names))) = (self.menu, self.pick()) else {
            return;
        };
        let picked = self.session.form.picked(field.id);
        let height = (names.len() as u16 + 2).min(form.height);
        let area = Rect {
            x: form.x + 2,
            y: form.y + (form.height - height) / 2,
            width: form.width.saturating_sub(4),
            height,
        };
        let inner = height.saturating_sub(2) as usize;
        let skip = (row + 1).saturating_sub(inner);
        let lines: Vec<Line> = names
            .iter()
            .enumerate()
            .skip(skip)
            .map(|(n, name)| {
                let on = picked.iter().any(|have| have.eq_ignore_ascii_case(name));
                let line = Line::from(format!("[{}] {name}", if on { 'x' } else { ' ' }));
                if n == row { line.reversed() } else { line }
            })
            .collect();
        let block = Block::bordered().title(format!(" {} ", field.label));
        self.areas.menu = Some((block.inner(area), skip));
        frame.render_widget(Clear, area);
        frame.render_widget(Paragraph::new(lines).block(block), area);
    }

    fn draw_proposal(&mut self, frame: &mut Frame, area: Rect) {
        self.height = area.height.saturating_sub(2);
        let mut lines: Vec<Line> = Vec::new();
        let mut drawn = Vec::new();
        if self.session.items {
            let card = self.session.open_card().map(crate::itemdb::card);
            match card {
                Some(card) => {
                    for (n, line) in card.into_iter().enumerate() {
                        lines.push(match n {
                            0 => Line::from(line).bold(),
                            _ => Line::from(line),
                        });
                    }
                }
                None => {
                    let chosen = self.row;
                    let active = self.pane == Pane::Proposal;
                    let rows: Vec<(String, String)> = self
                        .session
                        .found()
                        .iter()
                        .map(|entry| (entry.name.clone(), crate::itemdb::row(entry)))
                        .collect();
                    for (n, (name, row)) in rows.into_iter().enumerate() {
                        let mark = match self.session.is_remembered(&name) {
                            true => "[r] ",
                            false => "    ",
                        };
                        let line = Line::from(format!("{mark}{row}"));
                        lines.push(match n == chosen && active {
                            true => line.reversed(),
                            false => line,
                        });
                    }
                }
            }
        } else if self.session.wizard {
            for line in self.session.shown().into_iter().flat_map(|guide| &guide.lines) {
                let text = Line::from(line.text.clone());
                match line.kind {
                    LineKind::Title => {
                        if !lines.is_empty() {
                            lines.push(Line::from(""));
                        }
                        lines.push(text.bold());
                    }
                    LineKind::Turn => lines.push(text.style(style_of(Paint::Task))),
                    LineKind::Note => lines.push(text.style(style_of(Paint::Dim))),
                    LineKind::Step => lines.push(text),
                }
            }
        } else if let Some(proposal) = &self.session.proposal {
            let locked = self.session.locked();
            let mut number = 0;
            let parts = [(false, Some(&proposal.main)), (true, proposal.second.as_ref())];
            for (second, part) in parts {
                let Some(part) = part else {
                    continue;
                };
                for text in part.header.trim().lines() {
                    lines.push(Line::from(text.to_string()));
                }
                lines.push(Line::from(""));
                let width = |f: fn(&Row) -> usize| part.rows.iter().map(f).max().unwrap_or(0);
                let (action, item) = (
                    width(|r| r.action.chars().count()),
                    width(|r| r.item.chars().count()),
                );
                for row in &part.rows {
                    // The marks the mouse clicks: lock, and rule out.
                    let lock = match (second, locked.contains(&row.slot)) {
                        (true, _) => "   ",
                        (false, true) => "[L]",
                        (false, false) => "[ ]",
                    };
                    let rule_out = if row.proposed.is_some() { "[o]" } else { "   " };
                    drawn.push(lines.len() as u16);
                    let (marks, rest) = (style_of(row.action_paint()), style_of(row.rest_paint()));
                    let mut spans = vec![
                        Span::styled(format!("{lock} {rule_out}"), marks),
                        Span::styled(format!(" {:<9}  ", row.slot.name()), rest),
                        Span::styled(format!("{:<action$}", row.action), marks),
                        Span::raw("  "),
                    ];
                    for (text, paint) in row.item_pieces() {
                        spans.push(Span::styled(text, style_of(paint)));
                    }
                    let filled = row.item.chars().count();
                    spans.push(Span::styled(
                        format!("{:<1$}  {2}", "", item - filled, row.place),
                        rest,
                    ));
                    let chosen = number == self.row && self.pane == Pane::Proposal;
                    let line = Line::from(spans);
                    lines.push(if chosen { line.reversed() } else { line });
                    number += 1;
                }
                lines.push(Line::from(""));
                for pieces in part.detail_pieces() {
                    let spans: Vec<Span> = pieces
                        .into_iter()
                        .map(|(text, paint)| Span::styled(text, style_of(paint)))
                        .collect();
                    lines.push(Line::from(spans));
                }
                lines.push(Line::from(""));
            }
        }
        let most = (lines.len() as u16).saturating_sub(self.height.min(1));
        self.scroll = self.scroll.min(most);
        // A page that is all content names the character itself.
        let who = self.session.character().unwrap_or("no character");
        let block = Block::bordered().title(if self.session.items {
            match self.session.card.is_some() {
                true => " Item ".to_string(),
                false => " Item database ".to_string(),
            }
        } else if self.session.duplicates {
            " Duplicates ".to_string()
        } else if self.session.quests {
            " Quests ".to_string()
        } else if self.session.locked {
            " Locked places ".to_string()
        } else if self.session.shrines {
            format!(" Shrines: {who} ")
        } else if self.session.wizard {
            format!(" Build plan: {who} ")
        } else {
            " Proposal ".to_string()
        });
        // The copy buttons sit in the top border, at its right end.
        self.areas.copy = [Rect::default(); 2];
        let block = match self.session.copy_text(true) {
            Some(_) => {
                let (tasks, all) = (" c Copy tasks ", " C Copy all ");
                let width = (tasks.len() + all.len()) as u16;
                if area.width > width + 16 {
                    let from = area.right() - 1 - width;
                    self.areas.copy = [
                        Rect::new(from, area.y, tasks.len() as u16, 1),
                        Rect::new(from + tasks.len() as u16, area.y, all.len() as u16, 1),
                    ];
                    block.title_top(Line::from(vec![tasks.bold(), all.bold()]).right_aligned())
                } else {
                    block
                }
            }
            None => block,
        };
        self.areas.proposal = block.inner(area);
        self.areas.rows = drawn;
        let mut text = Paragraph::new(lines).block(block).scroll((self.scroll, 0));
        if self.session.wizard {
            // The lines of a plan are long: they wrap, the rows of a proposal do not.
            text = text.wrap(Wrap { trim: false });
        }
        frame.render_widget(text, area);
    }

    /// The keys that do something right now. The first three can be
    /// clicked, and where they are drawn is noted for the mouse.
    fn keys(&mut self, area: Rect) -> Line<'static> {
        let search = if self.session.shrines || self.session.items {
            "s read again"
        } else if self.session.wizard {
            "s plan"
        } else if self.session.searching().is_some() {
            "x stop"
        } else {
            "s search"
        };
        let pane = if self.editing {
            match self.path_line() {
                Some(_) => "type, Tab complete, Enter done".to_string(),
                None => "type, Enter done".to_string(),
            }
        } else if self.menu.is_some() {
            "Up/Down name  Space tick  Esc close".to_string()
        } else {
            match self.pane {
                Pane::Proposal if self.session.start_screen => {
                    "Arrows choose  Enter open  (or click)".to_string()
                }
                Pane::Form => {
                    "Up/Down line  Enter edit or switch  Left/Right change  Del restore".to_string()
                }
                Pane::Proposal if self.session.items && self.session.card.is_some() => {
                    "Enter back to the list  r remember or forget  Up/Down scroll".to_string()
                }
                Pane::Proposal if self.session.items => {
                    "Up/Down row  Enter card  r remember or forget".to_string()
                }
                Pane::Proposal if self.session.wizard => "Up/Down, PgUp/PgDn scroll".to_string(),
                Pane::Proposal => "Up/Down row  l lock  o rule out  PgUp/PgDn scroll".to_string(),
            }
        };
        let buttons: &[(&str, Button)] = match self.session.start_screen {
            true => &[("Tab other half", Button::OtherHalf), ("q quit", Button::Quit)],
            false => &[
                (search, Button::Search),
                ("Esc start screen", Button::Start),
                ("Tab other half", Button::OtherHalf),
                ("q quit", Button::Quit),
            ],
        };
        self.areas.keys = area.y;
        self.areas.buttons.clear();
        let mut text = String::new();
        for (label, button) in buttons.iter().copied() {
            let from = area.x + text.chars().count() as u16;
            text.push_str(label);
            self.areas
                .buttons
                .push((from, area.x + text.chars().count() as u16, button));
            text.push_str("  ");
        }
        Line::from(vec![
            Span::raw(format!("{text}|  ")),
            Span::styled(pane, Style::new()),
        ])
    }
}

/// The text in lines of `width` letters at most, broken between words.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

/// How a piece of a row looks in the terminal.
fn style_of(paint: Paint) -> Style {
    match paint {
        Paint::Plain | Paint::Name(Rarity::Common) => Style::new(),
        Paint::Dim => Style::new().fg(Color::DarkGray),
        Paint::Task => Style::new().fg(Color::Yellow).bg(Color::Black).bold(),
        Paint::Name(Rarity::Magical) => Style::new().fg(Color::Yellow),
        Paint::Name(Rarity::Rare) => Style::new().fg(Color::Green),
        Paint::Name(Rarity::Epic) => Style::new().fg(Color::LightBlue),
        Paint::Name(Rarity::Legendary) => Style::new().fg(Color::Magenta),
    }
}

/// What makes a terminal put `text` on the clipboard: the sequence OSC 52
/// with the text in base64.
pub fn clipboard_sequence(text: &str) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut coded = String::new();
    for group in text.as_bytes().chunks(3) {
        let bits = (0..3).fold(0u32, |bits, n| {
            (bits << 8) | u32::from(*group.get(n).unwrap_or(&0))
        });
        for n in 0..4 {
            coded.push(match n <= group.len() {
                true => LETTERS[(bits >> (18 - 6 * n) & 63) as usize] as char,
                false => '=',
            });
        }
    }
    format!("\x1b]52;c;{coded}\x07")
}

/// The clipboard tools of a desktop, each reading the text from its input.
pub const CLIPBOARD_TOOLS: [&[&str]; 3] = [
    &["wl-copy"],
    &["xclip", "-selection", "clipboard"],
    &["xsel", "--clipboard", "--input"],
];

/// Hands `text` to the first of `tools` that starts; false when none
/// does. Not every terminal takes OSC 52, and a desktop has such a tool.
pub fn hand_to_tool(text: &str, tools: &[&[&str]]) -> bool {
    use std::process::{Command, Stdio};
    for tool in tools {
        let Some((program, arguments)) = tool.split_first() else {
            continue;
        };
        let started = Command::new(program)
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = started else {
            continue;
        };
        let written = child
            .stdin
            .take()
            .is_some_and(|mut input| input.write_all(text.as_bytes()).is_ok());
        // The tool goes on by itself; the front end only takes its end.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        if written {
            return true;
        }
    }
    false
}

/// Runs the terminal front end until the user leaves it.
pub fn run(given: PathSettings) -> io::Result<()> {
    let mut tui = Tui::new(Session::start(Environment::current(), given));
    let mut terminal = ratatui::init();
    // The terminal reports the mouse only when asked, and has to be told
    // to stop on every way out, a panic included.
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = ratatui::crossterm::execute!(io::stdout(), DisableMouseCapture);
        before(info);
    }));
    let result = (|| -> io::Result<()> {
        ratatui::crossterm::execute!(io::stdout(), EnableMouseCapture)?;
        while !tui.quit {
            if tui.tick() {
                crate::beep::play();
                // The terminal bell, for a machine without a sound player.
                let mut out = io::stdout();
                out.write_all(b"\x07")?;
                out.flush()?;
            }
            terminal.draw(|frame| tui.draw(frame))?;
            if let Some(text) = tui.take_clip() {
                let mut out = io::stdout();
                out.write_all(clipboard_sequence(&text).as_bytes())?;
                out.flush()?;
                hand_to_tool(&text, &CLIPBOARD_TOOLS);
            }
            if event::poll(FRAME)? {
                match event::read()? {
                    Event::Key(key) => tui.key(key),
                    Event::Mouse(mouse) => tui.mouse(mouse),
                    _ => {}
                }
            }
        }
        Ok(())
    })();
    let _ = ratatui::crossterm::execute!(io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}
