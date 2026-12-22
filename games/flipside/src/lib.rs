// SPDX-License-Identifier: GPL-2.0-or-later
//! Flipside: shared canvas drawing, pure rules, and the standard gamekit shell.
day_localization_ui::locales!();

use day_pieces::prelude::*;
use day_spec::Key;
use gamekit::chrome::{self, Feedback, Help, Sfx, cues, sfx};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
mod model;
use model::{Board, SaveState};

pub const SURFACE: Color = Color::hex(0x102822);
const SAVE: &str = "flipside.v1";
const SETTINGS: &str = "flipside.settings";
/// Where the game and its settings were saved before the game took its current name.
const OLD_SAVE: &str = "reversi.v1";
const OLD_SETTINGS: &str = "reversi.settings";
const PLACE: chrome::Cue = cues::with("sounds/flipside/place.wav", cues::LIGHT_BEAT);
pub const SOUNDS: &[Sfx] = &[sfx("sounds/flipside/place.wav")];

#[derive(Clone, Serialize, Deserialize, Default)]
struct Settings {
    shell: chrome::GameSettings,
    #[serde(default)]
    difficulty: Option<usize>,
}
#[derive(Clone, Copy, PartialEq)]
enum Overlay {
    None,
    Pause,
    NewGame,
    Settings,
    Help,
    Result,
}

struct Ui {
    game: RefCell<SaveState>,
    overlay: Signal<Overlay>,
    back: Cell<Overlay>,
    repaint: Trigger,
    cursor: Cell<usize>,
    size: Cell<Size>,
    // Flips use the pre-move color for their first half, then the new color.
    before: Cell<Board>,
    flipped: Cell<u64>,
    age: Cell<f64>,
    wait: Cell<f64>,
    passed: Cell<bool>,
    last: Cell<Option<usize>>,
    sounds: Signal<bool>,
    vibrations: Signal<bool>,
    focus: Signal<bool>,
    fixed_players: bool,
    difficulty: Signal<usize>,
}
impl Ui {
    fn cue(&self, cue: &chrome::Cue) {
        chrome::cue(
            Feedback {
                sounds: self.sounds.get_untracked(),
                vibrations: self.vibrations.get_untracked(),
            },
            cue,
        );
    }
    fn show(&self, overlay: Overlay) {
        self.overlay.set(overlay);
        self.focus.set(overlay == Overlay::None);
        self.cue(&cues::SELECT);
    }
    fn push(&self, overlay: Overlay) {
        if overlay == Overlay::NewGame && self.fixed_players {
            let mode = self.game.borrow().mode;
            self.start(mode, self.difficulty.get_untracked());
            return;
        }
        self.back.set(self.overlay.get_untracked());
        self.show(overlay);
    }
    fn pop(&self) {
        self.show(self.back.get());
    }
    fn pause(&self) {
        if self.overlay.get_untracked() == Overlay::None {
            self.show(Overlay::Pause);
        }
    }
    fn human_turn(&self) -> bool {
        let g = self.game.borrow();
        g.mode == 1 || g.board.turn
    }
    fn play(&self, square: usize) {
        if self.overlay.get_untracked() != Overlay::None
            || !self.human_turn()
            || self.age.get() < 0.32
        {
            return;
        }
        self.commit(square);
    }
    fn commit(&self, square: usize) {
        let before = self.game.borrow().board;
        let flips = self.game.borrow_mut().board.play(square);
        let Some(flips) = flips else {
            self.cue(&cues::WARNING);
            return;
        };
        let after = self.game.borrow().board;
        self.before.set(before);
        self.flipped.set(flips);
        self.last.set(Some(square));
        self.age.set(0.0);
        self.wait.set(0.0);
        self.passed
            .set(before.turn == after.turn && !after.finished());
        self.cue(&PLACE);
        self.repaint.notify();
    }
    fn start(&self, mode: usize, difficulty: usize) {
        *self.game.borrow_mut() = SaveState::new(mode, difficulty, gamekit::seed());
        self.difficulty.set(difficulty);
        self.cursor.set(19);
        self.age.set(1.0);
        self.flipped.set(0);
        self.last.set(None);
        self.passed.set(false);
        self.wait.set(0.0);
        self.show(Overlay::None);
        self.cue(&cues::START);
        self.repaint.notify();
    }
    fn tick(&self, dt: f64) {
        if self.overlay.get_untracked() != Overlay::None {
            return;
        }
        if self.age.get() < 0.4 {
            self.age.set(self.age.get() + dt);
            self.repaint.notify();
            return;
        }
        let board = self.game.borrow().board;
        if board.finished() {
            self.show(Overlay::Result);
            self.cue(&cues::OVER_PUZZLE);
        } else if !self.human_turn() {
            self.wait.set(self.wait.get() + dt);
            if self.wait.get() >= 0.45 {
                let choice = self.game.borrow_mut().computer_move();
                if let Some(i) = choice {
                    self.commit(i);
                }
            }
        }
    }
    fn key(&self, key: Key) {
        // Escape pauses the game in play (below), and closes the pause menu to resume it.
        if key == Key::Escape && self.overlay.get_untracked() == Overlay::Pause {
            return self.show(Overlay::None);
        }
        if self.overlay.get_untracked() != Overlay::None {
            return;
        }
        let i = self.cursor.get();
        match key {
            Key::ArrowLeft => self.cursor.set(i / 8 * 8 + (i + 7) % 8),
            Key::ArrowRight => self.cursor.set(i / 8 * 8 + (i + 1) % 8),
            Key::ArrowUp => self.cursor.set((i + 56) % 64),
            Key::ArrowDown => self.cursor.set((i + 8) % 64),
            Key::Character(' ') | Key::Enter => self.play(i),
            Key::Escape | Key::Character('p' | 'P') => self.pause(),
            _ => return,
        }
        self.repaint.notify();
    }
    fn selection_text(&self) -> String {
        self.repaint.track();
        let i = self.cursor.get();
        let b = self.game.borrow().board;
        let state = if b.black & (1 << i) != 0 {
            crate::res::str::fs_black()
        } else if b.white & (1 << i) != 0 {
            crate::res::str::fs_white()
        } else if b.flips(i, b.turn) != 0 {
            crate::res::str::fs_legal()
        } else {
            crate::res::str::fs_empty()
        };
        crate::res::str::fs_selection(crate::res::str::FsSelection {
            column: ((b'A' + (i % 8) as u8) as char).to_string(),
            row: (i / 8 + 1) as f64,
            state: state.format(),
        })
        .format()
    }
    fn status(&self) -> String {
        self.repaint.track();
        let b = self.game.borrow().board;
        if b.finished() {
            return result(b).format();
        }
        let turn = if !self.human_turn() {
            crate::res::str::fs_thinking()
        } else if b.turn {
            crate::res::str::fs_black_turn()
        } else {
            crate::res::str::fs_white_turn()
        };
        if self.passed.get() {
            crate::res::str::fs_passed(turn.format()).format()
        } else {
            turn.format()
        }
    }
}
fn result(b: Board) -> day_localization_ui::LocalizedText {
    match b.count(true).cmp(&b.count(false)) {
        std::cmp::Ordering::Greater => crate::res::str::fs_black_wins(),
        std::cmp::Ordering::Less => crate::res::str::fs_white_wins(),
        std::cmp::Ordering::Equal => crate::res::str::fs_draw(),
    }
}

/// The save under `key`, or, the first time, the one under the name it had before: moved to
/// `key` and deleted, so a game in progress survives the rename.
fn restore_renamed<T: Serialize + DeserializeOwned>(key: &str, old: &str) -> Option<T> {
    gamekit::restore(key).or_else(|| {
        let state = gamekit::restore::<T>(old)?;
        gamekit::save(key, &state);
        gamekit::clear(old);
        Some(state)
    })
}

pub fn flipside_page() -> AnyPiece {
    flipside_page_for_players(None)
}

pub fn flipside_page_for_players(players: Option<usize>) -> AnyPiece {
    let settings = restore_renamed::<Settings>(SETTINGS, OLD_SETTINGS).unwrap_or_default();
    let saved = restore_renamed::<SaveState>(SAVE, OLD_SAVE).and_then(SaveState::apply_save);
    let difficulty = settings
        .difficulty
        .filter(|&level| level <= 2)
        .or_else(|| saved.as_ref().map(|g| g.difficulty))
        .unwrap_or(1);
    let mode = usize::from(players.is_some_and(|p| p > 1));
    let game = saved
        .filter(|g| players.is_none() || g.mode == mode)
        .unwrap_or_else(|| SaveState::new(mode, difficulty, gamekit::seed()));
    let ui = Rc::new(Ui {
        fixed_players: players.is_some(),
        difficulty: Signal::new(difficulty),
        before: Cell::new(game.board),
        game: RefCell::new(game),
        overlay: Signal::new(Overlay::None),
        back: Cell::new(Overlay::None),
        repaint: Trigger::new(),
        cursor: Cell::new(19),
        size: Cell::new(Size::new(0.0, 0.0)),
        flipped: Cell::new(0),
        age: Cell::new(1.0),
        wait: Cell::new(0.0),
        passed: Cell::new(false),
        last: Cell::new(None),
        sounds: Signal::new(settings.shell.sounds),
        vibrations: Signal::new(settings.shell.vibrations),
        focus: Signal::new(true),
    });
    gamekit::sounds(SOUNDS);
    gamekit::autosave(SAVE, {
        let u = ui.clone();
        move || u.game.borrow().clone()
    });
    gamekit::on_background(SAVE, {
        let u = ui.clone();
        move || u.pause()
    });
    Effect::new({
        let u = ui.clone();
        move || {
            let difficulty = u.difficulty.get();
            u.game.borrow_mut().difficulty = difficulty;
            gamekit::save(
                SETTINGS,
                &Settings {
                    difficulty: Some(difficulty),
                    shell: chrome::GameSettings {
                        sounds: u.sounds.get(),
                        vibrations: u.vibrations.get(),
                        instructions_shown: true,
                    },
                },
            )
        }
    });
    if !settings.shell.instructions_shown {
        ui.push(Overlay::Help);
    }
    let (p, s, b, w) = (ui.clone(), ui.clone(), ui.clone(), ui.clone());
    let header = chrome::game_header(crate::res::str::nav_flipside(), id!(fs_pause), move || {
        p.pause()
    });
    let info = column((
        chrome::info_row(vec![
            chrome::info_stat(
                crate::res::str::fs_black(),
                move || {
                    b.repaint.track();
                    b.game.borrow().board.count(true).to_string()
                },
                Color::WHITE,
                id!(fs_black_score),
            )
            .min_width(72.0)
            .any(),
            chrome::info_stat(
                crate::res::str::fs_white(),
                move || {
                    w.repaint.track();
                    w.game.borrow().board.count(false).to_string()
                },
                Color::WHITE,
                id!(fs_white_score),
            )
            .min_width(72.0)
            .any(),
        ]),
        label(move || s.status())
            .color(chrome::TEXT)
            .align(TextAlign::Center)
            .id(id!(fs_status)),
    ))
    .spacing(6.0)
    .align(HAlign::Center)
    .any();
    let selected = ui.clone();
    // Below the board: what the keyboard cursor is on, and how the board reads.
    let footer = column((
        label(move || selected.selection_text())
            .font(Font::Caption)
            .color(chrome::TEXT)
            .align(TextAlign::Center)
            .id(id!(fs_selection)),
        label(crate::res::str::fs_board_hint())
            .font(Font::Caption)
            .color(chrome::TEXT_DIM)
            .align(TextAlign::Center),
    ))
    .spacing(Space::XS)
    .align(HAlign::Center)
    .padding(Space::M)
    .any();
    let content = chrome::game_frame(header, Some(info), board_canvas(ui.clone()), Some(footer));
    let (c, t) = (ui.clone(), ui.clone());
    let clock = when(
        move || c.overlay.get() == Overlay::None,
        move || {
            let u = t.clone();
            let step = u.clone();
            gamekit::animation::clock(
                move || {
                    u.repaint.track();
                    u.overlay.get() == Overlay::None
                        && (u.age.get() < 0.4
                            || !u.human_turn()
                            || u.game.borrow().board.finished())
                },
                move |dt| step.tick(dt.as_secs_f64().min(0.1)),
            )
        },
    );
    zstack((content, overlays(ui), clock))
        .background(SURFACE)
        .any()
}

fn board_canvas(ui: Rc<Ui>) -> AnyPiece {
    let (d, t, k, a) = (ui.clone(), ui.clone(), ui.clone(), ui.clone());
    canvas(move |draw, size| {
        d.repaint.track();
        d.size.set(size);
        let b = d.game.borrow().board;
        draw_board(
            draw,
            size,
            b,
            d.before.get(),
            d.flipped.get(),
            // Under reduced motion the discs show their new color at once, without the flip.
            if day_core::reduce_motion() {
                1.0
            } else {
                d.age.get()
            },
            Some(d.cursor.get()),
            d.last.get(),
            true,
        );
    })
    .on_tap_at(move |p| {
        if t.overlay.get_untracked() != Overlay::None || !t.human_turn() {
            return;
        }
        let (x, y, cell) = board_layout(t.size.get());
        if cell <= 0.0 || p.x < x || p.y < y || p.x >= x + cell * 8.0 || p.y >= y + cell * 8.0 {
            return;
        }
        let i = ((p.y - y) / cell) as usize * 8 + ((p.x - x) / cell) as usize;
        t.cursor.set(i);
        t.play(i);
        t.repaint.notify();
    })
    .on_key(move |event| k.key(event.key))
    .focused(ui.focus)
    // The square under the keyboard cursor, as the caption under the board says it.
    .a11y(move |v| {
        v.label(crate::res::str::fs_board_a11y())
            .value(move || a.selection_text())
    })
    .id(id!(fs_board))
    .grow(Dimension::Both)
    .any()
}
fn board_layout(size: Size) -> (f64, f64, f64) {
    let side = (size.width.min(size.height) - 16.0).clamp(0.0, 560.0);
    (
        (size.width - side) / 2.0,
        (size.height - side) / 2.0,
        side / 8.0,
    )
}
#[allow(clippy::too_many_arguments)]
fn draw_board(
    d: &mut Draw,
    size: Size,
    b: Board,
    before: Board,
    flipped: u64,
    age: f64,
    cursor: Option<usize>,
    last: Option<usize>,
    hints: bool,
) {
    let (ox, oy, cell) = board_layout(size);
    if cell <= 4.0 {
        return;
    }
    d.fill(
        Shape::RoundedRect(
            Rect::new(ox - 4.0, oy - 4.0, cell * 8.0 + 8.0, cell * 8.0 + 8.0),
            10.0,
        ),
        Color::hex(0x456D58),
    );
    for i in 0..64 {
        let (x, y) = (ox + (i % 8) as f64 * cell, oy + (i / 8) as f64 * cell);
        d.fill(
            Shape::Rect(Rect::new(x, y, cell, cell)),
            if (i / 8 + i % 8) % 2 == 0 {
                Color::hex(0x24674F)
            } else {
                Color::hex(0x205E48)
            },
        );
        d.stroke(
            Shape::Rect(Rect::new(x, y, cell, cell)),
            Color::rgba(0.0, 0.0, 0.0, 0.15),
            0.7,
        );
        let bit = 1 << i;
        if (b.black | b.white) & bit != 0 {
            let animating = flipped & bit != 0 && age < 0.32;
            let black = if animating && age < 0.16 {
                before.black & bit != 0
            } else {
                b.black & bit != 0
            };
            let squeeze = if animating {
                (age / 0.32 * std::f64::consts::PI).cos().abs().max(0.06)
            } else {
                1.0
            };
            let diameter = cell * 0.76;
            let width = diameter * squeeze;
            d.fill(
                Shape::Ellipse(Rect::new(
                    x + (cell - diameter) / 2.0,
                    y + (cell - diameter) / 2.0 + cell * 0.06,
                    diameter,
                    diameter,
                )),
                Color::rgba(0.0, 0.0, 0.0, 0.28),
            );
            let disc = Rect::new(
                x + (cell - width) / 2.0,
                y + (cell - diameter) / 2.0,
                width,
                diameter,
            );
            d.fill(
                Shape::Ellipse(disc),
                if black {
                    Color::hex(0x182225)
                } else {
                    Color::hex(0xF4EEDA)
                },
            );
            d.stroke(
                Shape::Ellipse(disc),
                if black {
                    Color::hex(0x485453)
                } else {
                    Color::WHITE
                },
                1.2,
            );
            if last == Some(i) {
                d.fill(
                    Shape::Ellipse(Rect::new(
                        x + cell * 0.45,
                        y + cell * 0.45,
                        cell * 0.1,
                        cell * 0.1,
                    )),
                    chrome::GOLD,
                );
            }
        } else if hints && b.flips(i, b.turn) != 0 {
            let r = cell * 0.12;
            d.fill(
                Shape::Ellipse(Rect::new(
                    x + cell / 2.0 - r,
                    y + cell / 2.0 - r,
                    2.0 * r,
                    2.0 * r,
                )),
                Color::rgba(0.92, 0.94, 0.72, 0.48),
            );
        }
        if cursor == Some(i) {
            d.stroke(
                Shape::RoundedRect(Rect::new(x + 2.0, y + 2.0, cell - 4.0, cell - 4.0), 4.0),
                chrome::GOLD,
                2.0,
            );
        }
    }
}
fn overlays(ui: Rc<Ui>) -> AnyPiece {
    let (u, v) = (ui.clone(), ui.clone());
    let scrim = when(move || u.overlay.get() != Overlay::None, chrome::scrim);
    let cards = switch(
        move || v.overlay.get(),
        move |kind| (*kind != Overlay::None).then(|| overlay_card(ui.clone(), *kind)),
    );
    zstack((scrim, cards)).any()
}
fn difficulty_picker(selection: Signal<usize>) -> AnyPiece {
    column((
        label(gamekit::res::str::gk_difficulty()).color(chrome::TEXT),
        picker(
            selection,
            [
                (0, gamekit::res::str::gk_easy()),
                (1, gamekit::res::str::gk_medium()),
                (2, gamekit::res::str::gk_hard()),
            ],
        )
        .segmented()
        .id(id!(fs_difficulty)),
    ))
    .spacing(8.0)
    .align(HAlign::Center)
    .any()
}

fn overlay_card(ui: Rc<Ui>, kind: Overlay) -> AnyPiece {
    if kind == Overlay::Help {
        return chrome::instructions_card(
            crate::res::str::nav_flipside(),
            vec![
                Help::Para(crate::res::str::fs_help_rules()),
                Help::Para(crate::res::str::fs_help_pass()),
                Help::Para(crate::res::str::fs_help_solo()),
                Help::Para(crate::res::str::fs_help_keys()),
            ],
            id!(fs_help_done),
            move || ui.pop(),
        )
        .id(id!(fs_help))
        .any();
    }
    let mut items: Vec<AnyPiece> = Vec::new();
    let action = |title: day_localization_ui::LocalizedText,
                  id: ElementId,
                  tint: Color,
                  overlay: Overlay| {
        let u = ui.clone();
        chrome::menu_button(title, tint, id, move || u.push(overlay))
    };
    match kind {
        Overlay::Pause => {
            items.push(chrome::card_title(
                gamekit::res::str::gk_paused(),
                Color::WHITE,
            ));
            let u = ui.clone();
            items.push(chrome::menu_button(
                gamekit::res::str::gk_resume(),
                chrome::GREEN,
                id!(fs_resume),
                move || u.show(Overlay::None),
            ));
            items.push(action(
                gamekit::res::str::gk_new_game(),
                id!(fs_new_game),
                chrome::BLUE,
                Overlay::NewGame,
            ));
            items.push(action(
                gamekit::res::str::gk_settings(),
                id!(fs_settings),
                chrome::SLATE,
                Overlay::Settings,
            ));
            items.push(action(
                gamekit::res::str::gk_instructions(),
                id!(fs_instructions),
                chrome::INDIGO,
                Overlay::Help,
            ));
            items.push(chrome::close_game_button(chrome::RED, id!(fs_quit)));
        }
        Overlay::NewGame => {
            // Commit the desktop setup choices only when Start is pressed.
            let mode = Signal::new(ui.game.borrow().mode);
            let difficulty = Signal::new(ui.difficulty.get_untracked());
            items.push(chrome::card_title(
                gamekit::res::str::gk_new_game(),
                Color::WHITE,
            ));
            items.push(label(crate::res::str::fs_mode()).color(chrome::TEXT).any());
            items.push(
                picker(
                    mode,
                    [
                        (0, crate::res::str::fs_solo()),
                        (1, gamekit::res::str::gk_two_players()),
                    ],
                )
                .segmented()
                .id(id!(fs_mode))
                .any(),
            );
            items.push(difficulty_picker(difficulty));
            let u = ui.clone();
            items.push(chrome::menu_button(
                crate::res::str::fs_start(),
                chrome::GREEN,
                id!(fs_start),
                move || u.start(mode.get_untracked(), difficulty.get_untracked()),
            ));
            let u = ui.clone();
            items.push(chrome::menu_button(
                gamekit::res::str::gk_cancel(),
                chrome::SLATE,
                id!(fs_cancel),
                move || u.pop(),
            ));
        }
        Overlay::Settings => {
            items.push(chrome::card_title(
                gamekit::res::str::gk_settings(),
                Color::WHITE,
            ));
            if ui.game.borrow().mode == 0 {
                items.push(difficulty_picker(ui.difficulty));
            }
            items.push(chrome::setting_row(
                gamekit::res::str::gk_sounds(),
                toggle(ui.sounds).id(id!(fs_sounds)).any(),
            ));
            items.push(chrome::setting_row(
                gamekit::res::str::gk_vibrations(),
                toggle(ui.vibrations).id(id!(fs_vibrations)).any(),
            ));
            let u = ui.clone();
            items.push(chrome::menu_button(
                gamekit::res::str::gk_done(),
                chrome::GREEN,
                id!(fs_done),
                move || u.pop(),
            ));
        }
        Overlay::Result => {
            let b = ui.game.borrow().board;
            items.push(gamekit::multiplayer::result_banner(
                result(b),
                match b.count(true).cmp(&b.count(false)) {
                    std::cmp::Ordering::Greater => Some(Color::hex(0x3C4656)),
                    std::cmp::Ordering::Less => Some(Color::hex(0xEEE5CF)),
                    std::cmp::Ordering::Equal => None,
                },
            ));
            items.push(
                label(crate::res::str::fs_final_score(
                    crate::res::str::FsFinalScore {
                        black: f64::from(b.count(true)),
                        white: f64::from(b.count(false)),
                    },
                ))
                .color(chrome::TEXT)
                .id(id!(fs_result_score))
                .any(),
            );
            items.push(action(
                gamekit::res::str::gk_new_game(),
                id!(fs_play_again),
                chrome::GREEN,
                Overlay::NewGame,
            ));
            items.push(chrome::close_game_button(
                chrome::SLATE,
                id!(fs_result_quit),
            ));
        }
        _ => {}
    }
    let id = match kind {
        Overlay::Pause => id!(fs_pause_menu),
        Overlay::NewGame => id!(fs_new_card),
        Overlay::Settings => id!(fs_settings_card),
        _ => id!(fs_result),
    };
    chrome::card(column(items).spacing(14.0).align(HAlign::Center))
        .id(id)
        .any()
}

pub fn flipside_preview() -> AnyPiece {
    let mut g = SaveState::new(1, 0, 15);
    for _ in 0..20 {
        if let Some(i) = g.computer_move() {
            g.board.play(i);
        }
    }
    let board = g.board;
    canvas(move |d, size| {
        d.fill(
            Shape::Rect(Rect::new(0.0, 0.0, size.width, size.height)),
            SURFACE,
        );
        draw_board(d, size, board, board, 0, 1.0, None, None, false);
    })
    .grow(Dimension::Both)
    .any()
}
