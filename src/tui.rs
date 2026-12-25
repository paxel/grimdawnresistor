//! The terminal front end (`gdr --tui`): the form on the left, the
//! proposal on the right. It drives the same [`Session`] as the window;
//! only drawing and keys live here.

use std::io::{self, Write};
use std::time::Duration;

use ratatui::Frame;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};

use crate::form::{Field, FieldId, Kind};
use crate::paths::{Environment, PathSettings};
use crate::report::{Part, Row};
use crate::session::{Entry, Session};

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
    /// How far the proposal is scrolled.
    scroll: u16,
    /// The height the proposal had when it was drawn last.
    height: u16,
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
            scroll: 0,
            height: 0,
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
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(name) = names.get(row) {
                    self.session.form.toggle(field.id, name);
                }
            }
            KeyCode::Esc | KeyCode::Left | KeyCode::Tab | KeyCode::Char('q') => self.menu = None,
            _ => {}
        }
    }

    /// Takes in what happened in the background. True when auto mode found
    /// a new outfit: time to beep.
    pub fn tick(&mut self) -> bool {
        self.session.poll();
        let rows = self.rows().len();
        self.row = self.row.min(rows.saturating_sub(1));
        self.line = self.line.min(self.session.entries().len().saturating_sub(1));
        self.session.take_beep()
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
        match key.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Tab | KeyCode::BackTab => {
                self.pane = match self.pane {
                    Pane::Form => Pane::Proposal,
                    Pane::Proposal => Pane::Form,
                };
            }
            KeyCode::Char('s') | KeyCode::F(5) => self.session.search(),
            KeyCode::Char('x') => self.session.stop(),
            code => match self.pane {
                Pane::Form => self.form_key(code),
                Pane::Proposal => self.proposal_key(code),
            },
        }
    }

    /// Whether the chosen line holds a path, and whether it has to be a folder.
    fn path_line(&self) -> Option<bool> {
        match self.session.entries().get(self.line).copied()? {
            Entry::GameDir | Entry::SaveDir => Some(true),
            Entry::Field(field) if field.id == FieldId::Profile => Some(false),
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

    fn proposal_key(&mut self, code: KeyCode) {
        let rows = self.rows();
        let chosen = rows.get(self.row).map(|(second, row)| (*second, (*row).clone()));
        let last = rows.len().saturating_sub(1);
        let page = self.height.max(2) - 1;
        match code {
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
        if matches!(code, KeyCode::Up | KeyCode::Down) {
            self.follow_row();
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
        self.draw_status(frame, status);
        self.draw_form(frame, form);
        self.draw_menu(frame, form);
        self.draw_proposal(frame, proposal);
        frame.render_widget(Paragraph::new(self.keys()).dim(), keys);
    }

    fn draw_status(&self, frame: &mut Frame, area: Rect) {
        let session = &self.session;
        let first = if let Some(message) = &session.message {
            Line::from(message.clone()).fg(Color::Red)
        } else if !self.matches.is_empty() {
            Line::from(self.matches.join("  "))
        } else if let Some(time) = session.searching() {
            Line::from(format!("Searching, {} s", time.as_secs()))
        } else if session.saves_changed {
            Line::from("The savegames changed since this search. Search again to take them in.")
        } else if session.proposal.is_none() {
            Line::from("Choose a character, set the options and search.")
        } else {
            Line::from("")
        };
        let second = match &session.proposal {
            Some(proposal) => Line::from(crate::ui::verdict(proposal)),
            None => Line::from(""),
        };
        frame.render_widget(Paragraph::new(vec![first, second]), area);
    }

    fn draw_form(&self, frame: &mut Frame, area: Rect) {
        let session = &self.session;
        let mut lines = Vec::new();
        for (n, entry) in session.entries().into_iter().enumerate() {
            let (label, value) = match entry {
                Entry::Character => (
                    "Character".to_string(),
                    session.character().unwrap_or("none found").to_string(),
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
            let line = Line::from(format!("{label:<20} {value}{cursor}"));
            lines.push(if chosen { line.reversed() } else { line });
        }
        let inner = area.height.saturating_sub(2) as usize;
        let skip = (self.line + 1).saturating_sub(inner);
        let block = Block::bordered().title(" Form ");
        frame.render_widget(
            Paragraph::new(lines.into_iter().skip(skip).collect::<Vec<_>>()).block(block),
            area,
        );
    }

    /// The open menu, over the form: every name with its tick mark.
    fn draw_menu(&self, frame: &mut Frame, form: Rect) {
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
        frame.render_widget(Clear, area);
        frame.render_widget(Paragraph::new(lines).block(block), area);
    }

    fn draw_proposal(&mut self, frame: &mut Frame, area: Rect) {
        self.height = area.height.saturating_sub(2);
        let mut lines: Vec<Line> = Vec::new();
        if let Some(proposal) = &self.session.proposal {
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
                    let mark = if !second && locked.contains(&row.slot) {
                        "L"
                    } else {
                        " "
                    };
                    let text = format!(
                        "{mark} {:<9}  {:<action$}  {:<item$}  {}",
                        row.slot.name(),
                        row.action,
                        row.item,
                        row.place
                    );
                    let chosen = number == self.row && self.pane == Pane::Proposal;
                    let line = Line::from(text);
                    lines.push(if chosen { line.reversed() } else { line });
                    number += 1;
                }
                lines.push(Line::from(""));
                for text in part.details.trim_matches('\n').lines() {
                    lines.push(Line::from(text.to_string()));
                }
                lines.push(Line::from(""));
            }
        }
        let most = (lines.len() as u16).saturating_sub(self.height.min(1));
        self.scroll = self.scroll.min(most);
        let block = Block::bordered().title(" Proposal ");
        frame.render_widget(Paragraph::new(lines).block(block).scroll((self.scroll, 0)), area);
    }

    /// The keys that do something right now.
    fn keys(&self) -> Line<'static> {
        let search = if self.session.searching().is_some() {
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
                Pane::Form => {
                    "Up/Down line  Enter edit or switch  Left/Right change  Del restore".to_string()
                }
                Pane::Proposal => "Up/Down row  l lock  o rule out  PgUp/PgDn scroll".to_string(),
            }
        };
        Line::from(vec![
            Span::raw(format!("{search}  Tab other half  q quit  |  ")),
            Span::styled(pane, Style::new()),
        ])
    }
}

/// Runs the terminal front end until the user leaves it.
pub fn run(given: PathSettings) -> io::Result<()> {
    let mut tui = Tui::new(Session::start(Environment::current(), given));
    let mut terminal = ratatui::init();
    let result = (|| -> io::Result<()> {
        while !tui.quit {
            if tui.tick() {
                crate::beep::play();
                // The terminal bell, for a machine without a sound player.
                let mut out = io::stdout();
                out.write_all(b"\x07")?;
                out.flush()?;
            }
            terminal.draw(|frame| tui.draw(frame))?;
            if event::poll(FRAME)?
                && let Event::Key(key) = event::read()?
            {
                tui.key(key);
            }
        }
        Ok(())
    })();
    ratatui::restore();
    result
}
