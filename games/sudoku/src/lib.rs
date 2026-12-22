// SPDX-License-Identifier: GPL-2.0-or-later
//! Sudoku is a classic 9×9 with notes, unlimited undo/redo, checkpoints, hints, pause, a
//! difficulty picker, settings, per-difficulty best times, and a how-to-play sheet, following
//! Sudoku. The board is built with Day's grid layout
//! (docs/grid.md): 9 `grid_row`s of 9 interactive cell canvases; the keypad and action
//! buttons are canvases too, so the dark game surface reads the same on every toolkit; the
//! pause, solved, difficulty, settings, and instructions surfaces are in-page overlays with
//! native buttons. A hardware keyboard types a digit into the selected cell, clears it with 0
//! (and with Delete or Backspace where no menu bar owns them), and moves the selection with the
//! arrows; every canvas on the page hears the same keys. All user-facing strings resolve
//! through the game’s Fluent catalog.

day_localization_ui::locales!();

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use day_pieces::prelude::*;
use day_spec::{Key, KeyEvent, LineCap, LineJoin, Proposal, StrokeStyle};
use gamekit::chrome::cues::{self, with};
use gamekit::chrome::{self, Cue, Feedback, Sfx, sfx};

mod model;
use model::{
    DIFFICULTIES, DIGIT_FONTS, Difficulty, DigitFont, Model, Records, Settings, fmt_time, idx,
};

/// The prefs keys this game persists under (gamekit; bump the puzzle key on schema change).
const SAVE_KEY: &str = "sudoku.v2";
const RECORDS_KEY: &str = "sudoku.records";
const SETTINGS_KEY: &str = "sudoku.settings";

const BOARD_PAD: f64 = 4.0;
/// Keys are square: as tall as they are wide.
const KEY_W: f64 = 64.0;
const KEY_H: f64 = KEY_W;
const KEY_GAP: f64 = 6.0;
const ACTION_W: f64 = 64.0;
/// The gap between the two action buttons stacked in each of the keypad's side columns.
const ACTION_GAP: f64 = 8.0;
/// Two action buttons stacked with their gap span the keypad's height.
const ACTION_H: f64 = (KEY_H * 3.0 + KEY_GAP * 2.0 - ACTION_GAP) / 2.0;
/// The keypad: five equal columns (Notes and Hint, the three digit columns, Undo and
/// Checkpoint), three keys tall.
const PAD_W: f64 = KEY_W * 5.0 + KEY_GAP * 4.0;
const PAD_H: f64 = KEY_H * 3.0 + KEY_GAP * 2.0;
const MENU_W: f64 = 180.0;

// Palette (night-blue).
const BG_TOP: Color = Color::rgb(0.06, 0.07, 0.14);
const BG_BOTTOM: Color = Color::rgb(0.04, 0.04, 0.10);
const BOARD_BG: Color = Color::rgb(0.10, 0.12, 0.22);
const CELL_BG: Color = Color::rgb(0.08, 0.10, 0.18);
const SEL_BG: Color = Color::rgba(0.25, 0.45, 0.85, 0.65);
const SAME_BG: Color = Color::rgba(0.20, 0.40, 0.75, 0.40);
const PEER_BG: Color = Color::rgba(0.14, 0.18, 0.32, 0.70);
const LINE_THIN: Color = Color::rgba(1.0, 1.0, 1.0, 0.12);
const LINE_THICK: Color = Color::rgba(1.0, 1.0, 1.0, 0.55);
const BOARD_RIM: Color = Color::rgba(1.0, 1.0, 1.0, 0.35);
const INK_GIVEN: Color = Color::rgba(1.0, 1.0, 1.0, 0.62);
const INK_USER: Color = Color::rgb(0.65, 0.85, 1.0);
const INK_PROVISIONAL: Color = Color::rgb(1.0, 0.78, 0.40);
const INK_FILLED: Color = Color::rgb(0.45, 0.92, 0.55);
const INK_WRONG: Color = Color::rgb(1.0, 0.45, 0.45);
const NOTE: Color = Color::rgba(1.0, 1.0, 1.0, 0.55);
const NOTE_PROVISIONAL: Color = Color::rgba(1.0, 0.78, 0.40, 0.85);
const TEXT: Color = Color::rgba(1.0, 1.0, 1.0, 0.85);
const TEXT_DIM: Color = Color::rgba(1.0, 1.0, 1.0, 0.55);
const TIME_TINT: Color = Color::rgb(0.60, 0.75, 0.95);
const OVER_TINT: Color = Color::rgb(1.0, 0.55, 0.55);
const CARD: Color = Color::rgb(0.08, 0.08, 0.18);
const SCRIM: Color = Color::rgba(0.0, 0.0, 0.0, 0.72);
const KEY_BLUE: Color = Color::rgb(0.30, 0.55, 0.95);
const GOLD: Color = Color::rgb(1.0, 0.84, 0.25);
const GREEN: Color = Color::rgb(0.30, 0.70, 0.40);
const RED: Color = Color::rgb(0.85, 0.30, 0.30);
const SLATE: Color = Color::rgb(0.30, 0.40, 0.60);
const INDIGO: Color = Color::rgb(0.40, 0.40, 0.70);
const AMBER: Color = Color::rgb(0.70, 0.40, 0.10);

/// The game's cover surface color (edge-to-edge behind the safe area).
pub const SURFACE: Color = BG_BOTTOM;

type Game = Rc<RefCell<Model>>;

/// Each difficulty's accent (the status pill, the picker card, the check mark).
fn accent(d: Difficulty) -> Color {
    match d {
        Difficulty::Easy => Color::rgb(0.35, 0.75, 0.45),
        Difficulty::Medium => Color::rgb(0.30, 0.60, 0.95),
        Difficulty::Hard => Color::rgb(0.95, 0.55, 0.15),
        Difficulty::Expert => Color::rgb(0.90, 0.30, 0.40),
    }
}

/// The difficulty display name from the Sudoku catalog.
fn difficulty_label(d: Difficulty) -> day_localization_ui::LocalizedText {
    match d {
        Difficulty::Easy => gamekit::res::str::su_easy(),
        Difficulty::Medium => gamekit::res::str::su_medium(),
        Difficulty::Hard => gamekit::res::str::su_hard(),
        Difficulty::Expert => crate::res::str::su_expert(),
    }
}

/// The picker's one-line description of each difficulty.
fn difficulty_detail(d: Difficulty) -> day_localization_ui::LocalizedText {
    match d {
        Difficulty::Easy => crate::res::str::su_detail_easy(),
        Difficulty::Medium => crate::res::str::su_detail_medium(),
        Difficulty::Hard => crate::res::str::su_detail_hard(),
        Difficulty::Expert => crate::res::str::su_detail_expert(),
    }
}

fn difficulty_id(d: Difficulty) -> ElementId {
    match d {
        Difficulty::Easy => id!(su_diff_easy),
        Difficulty::Medium => id!(su_diff_medium),
        Difficulty::Hard => id!(su_diff_hard),
        Difficulty::Expert => id!(su_diff_expert),
    }
}

/// The digit font the player chose in settings. One for the
/// app, read from the saved settings the first time anything draws a digit, so the home-screen
/// tile uses the chosen face before the game has been opened, and every canvas that draws
/// digits follows a change at once: reading it is what subscribes them.
fn digit_choice() -> Signal<DigitFont> {
    thread_local! {
        static CHOICE: Signal<DigitFont> = Signal::global(
            gamekit::restore::<Settings>(SETTINGS_KEY)
                .unwrap_or_default()
                .digit_font,
        );
    }
    CHOICE.with(|s| *s)
}

/// The digits' face: the chosen bundled font at its regular weight, so each numeral keeps its
/// distinguishing shape instead of thickening toward its neighbors. A tracked read.
fn digit_font() -> CanvasFont {
    CanvasFont {
        family: Some(digit_choice().get().family().to_string()),
        weight: None,
        italic: false,
    }
}

fn canvas_font(weight: FontWeight) -> CanvasFont {
    CanvasFont {
        family: None,
        weight: Some(weight),
        italic: false,
    }
}

/// The in-page surfaces that sit over the board.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Overlay {
    None,
    Pause,
    Solved,
    Difficulty,
    Settings,
    Instructions,
}

// Sounds, each with the haptic it plays beside (gamekit::chrome::Cue).
static PLACE: Cue = with("sounds/sudoku/place.wav", cues::MEDIUM_BEAT);
/// A digit taken back out, by the keypad, a repeated digit, or the delete keys: PLACE's key
/// clicking back up.
static CLEAR: Cue = with("sounds/sudoku/clear.wav", cues::LIGHT_BEAT);
static NOTES: Cue = with("sounds/sudoku/notes.wav", cues::TICK_BEAT);
static HINT: Cue = with("sounds/shared/hint.wav", cues::MEDIUM_BEAT);
static UNDO: Cue = with("sounds/sudoku/undo.wav", cues::LIGHT_BEAT);
static REDO: Cue = with("sounds/sudoku/redo.wav", cues::LIGHT_BEAT);
static CHECKPOINT: Cue = with("sounds/sudoku/checkpoint.wav", cues::TICK_BEAT);
static SOLVED: Cue = with("sounds/sudoku/solved.wav", chrome::BIG_CELEBRATE);

/// Every clip this game plays besides the shared ones (gamekit preloads both).
pub const SOUNDS: &[Sfx] = &[
    sfx("sounds/sudoku/place.wav"),
    sfx("sounds/sudoku/clear.wav"),
    sfx("sounds/sudoku/notes.wav"),
    sfx("sounds/sudoku/undo.wav"),
    sfx("sounds/sudoku/redo.wav"),
    sfx("sounds/sudoku/checkpoint.wav"),
    sfx("sounds/sudoku/solved.wav"),
];

/// Everything the page's closures share: the model, the two invalidation triggers, the
/// overlay state, and the settings signals.
struct Ui {
    game: Game,
    /// Invalidates the cells, keypad, and buttons on every state edit.
    board: Trigger,
    /// Invalidates the time pill once a second, so the 81 cell bindings stay idle.
    clock: Trigger,
    overlay: Signal<Overlay>,
    /// Where Cancel/Done returns to: the pause menu, the solved card, or the board.
    return_to: Cell<Overlay>,
    sounds: Signal<bool>,
    vibrations: Signal<bool>,
    default_difficulty: Signal<Difficulty>,
    /// Whether the page's backdrop holds the keyboard. It takes it as the page mounts, and
    /// `show` hands it back whenever the board is uncovered, since a card's buttons can take it.
    board_focus: Signal<bool>,
}

impl Ui {
    fn feedback(&self) -> Feedback {
        Feedback {
            sounds: self.sounds.get_untracked(),
            vibrations: self.vibrations.get_untracked(),
        }
    }

    fn cue(&self, c: &Cue) {
        chrome::cue(self.feedback(), c);
    }

    /// Run an edit against the model, then react to what it did: a solve records the time,
    /// opens the solved card, and celebrates; everything else repaints.
    fn edit(&self, f: impl FnOnce(&mut Model)) {
        let was_complete = self.game.borrow().complete;
        f(&mut self.game.borrow_mut());
        let (complete, records) = {
            let g = self.game.borrow();
            (g.complete, g.records.clone())
        };
        if complete && !was_complete {
            gamekit::save(RECORDS_KEY, &records);
            self.show(Overlay::Solved);
            self.cue(&SOLVED);
        }
        self.board.notify();
    }

    /// Present `kind` (or clear with `Overlay::None`). The clock stops while any surface
    /// covers the board of a live game, and uncovering it hands the keyboard back to the page.
    fn show(&self, kind: Overlay) {
        {
            let mut g = self.game.borrow_mut();
            if !g.locked() {
                g.paused = kind != Overlay::None;
            }
        }
        self.overlay.set(kind);
        self.board.notify();
        if kind == Overlay::None {
            self.board_focus.set(true);
        }
    }

    /// Present a secondary surface (the picker, settings, instructions) and remember what to
    /// come back to.
    fn push(&self, kind: Overlay) {
        self.return_to.set(self.overlay.get_untracked());
        self.show(kind);
    }

    fn pop(&self) {
        let back = self.return_to.replace(Overlay::None);
        self.show(back);
    }

    fn new_game(&self, d: Difficulty) {
        self.default_difficulty.set(d);
        self.game.borrow_mut().new_game(d, gamekit::seed());
        gamekit::save(SAVE_KEY, &self.game.borrow().save_state());
        self.return_to.set(Overlay::None);
        self.show(Overlay::None);
        self.cue(&cues::START);
    }

    /// Enter `digit` into the selected cell: the keypad's action, and a typed digit's. A digit
    /// the cell already holds clears it, with the lighter tick.
    fn enter(&self, digit: u8) {
        let clears = self.game.borrow().clears_with(digit);
        let mut placed = false;
        self.edit(|g| placed = g.place(digit));
        if placed {
            self.cue(if clears { &CLEAR } else { &PLACE });
        }
    }

    fn erase(&self) {
        let mut erased = false;
        self.edit(|g| erased = g.erase());
        if erased {
            self.cue(&CLEAR);
        }
    }

    /// A hardware key, heard by whichever of the page's canvases has focus (docs/menus.md): a
    /// digit fills the selected cell, 0 and the delete keys clear it, and the arrows move the
    /// selection. Menu-bar platforms keep Delete and Backspace for their menus, so 0 is the
    /// clear key every keyboard delivers.
    fn key(&self, k: &KeyEvent) {
        // Escape pauses the game, and closes the pause menu to resume it.
        if k.key == Key::Escape {
            match self.overlay.get_untracked() {
                Overlay::None => {
                    self.show(Overlay::Pause);
                    self.cue(&cues::SELECT);
                }
                Overlay::Pause => self.show(Overlay::None),
                _ => {}
            }
            return;
        }
        if self.overlay.get_untracked() != Overlay::None {
            return;
        }
        if let Some(digit) = k.digit() {
            if digit == 0 {
                self.erase();
            } else {
                self.enter(digit);
            }
            return;
        }
        let (dr, dc) = match k.key {
            Key::ArrowLeft => (0, -1),
            Key::ArrowRight => (0, 1),
            Key::ArrowUp => (-1, 0),
            Key::ArrowDown => (1, 0),
            Key::Delete | Key::Backspace => {
                self.erase();
                return;
            }
            _ => return,
        };
        let before = self.game.borrow().selected;
        self.edit(|g| g.move_selection(dr, dc));
        if self.game.borrow().selected != before {
            self.cue(&cues::TICK);
        }
    }

    fn settings(&self) -> Settings {
        Settings {
            sounds: self.sounds.get_untracked(),
            vibrations: self.vibrations.get_untracked(),
            default_difficulty: self.default_difficulty.get_untracked(),
            instructions_shown: true,
            digit_font: digit_choice().get_untracked(),
        }
    }
}

// ---------------------------------------------------------------------------
// Drawing shared by the board, the keypad, and the home-tile preview
// ---------------------------------------------------------------------------

/// The palette for one cell's digit.
fn cell_ink(g: &Model, i: usize) -> Color {
    if g.given_up && g.given_up_fill[i] {
        INK_FILLED
    } else if g.is_user_wrong(i) || g.is_obvious_mistake(i) {
        INK_WRONG
    } else if g.original[i] {
        INK_GIVEN
    } else if g.provisional[i] {
        INK_PROVISIONAL
    } else {
        INK_USER
    }
}

/// What a cell holds, in words: the digit and the kind of digit its ink shows (a clue, a
/// mistake, a checkpoint placement), its notes, or that it is empty.
fn spoken_cell(g: &Model, i: usize) -> String {
    let value = g.values[i];
    if value == 0 {
        let notes = (1..=9u16)
            .filter(|digit| g.notes[i] & (1 << digit) != 0)
            .map(|digit| digit.to_string())
            .collect::<Vec<_>>();
        return if notes.is_empty() {
            gamekit::res::str::party_empty().format()
        } else {
            crate::res::str::su_cell_notes(notes.join(", ").as_str()).format()
        };
    }
    let n = f64::from(value);
    if g.given_up && g.given_up_fill[i] {
        gamekit::res::str::party_count(n)
    } else if g.is_user_wrong(i) || g.is_obvious_mistake(i) {
        crate::res::str::su_cell_wrong(n)
    } else if g.original[i] {
        crate::res::str::su_cell_given(n)
    } else if g.provisional[i] {
        crate::res::str::su_cell_tentative(n)
    } else {
        gamekit::res::str::party_count(n)
    }
    .format()
}

/// Highlight: the selected cell, the same digit elsewhere (not in Expert), then its peers.
fn cell_background(g: &Model, i: usize) -> Color {
    let Some(sel) = g.selected else {
        return CELL_BG;
    };
    if sel == i {
        return SEL_BG;
    }
    let v = g.values[sel];
    if v != 0 && g.values[i] == v && g.difficulty.highlights_same_digit() {
        return SAME_BG;
    }
    if Model::is_peer(sel, i) {
        return PEER_BG;
    }
    CELL_BG
}

/// One board cell's full rendering: background, box lines, value or pencil marks.
#[allow(clippy::too_many_arguments)]
fn draw_cell(
    d: &mut Draw,
    sz: Size,
    row: usize,
    col: usize,
    value: u8,
    notes: u16,
    bg: Color,
    ink: Color,
    provisional: bool,
) {
    let (w, h) = (sz.width, sz.height);
    d.fill(Shape::Rect(Rect::new(0.0, 0.0, w, h)), bg);
    // Interior lines only: thick on the 3×3 boundaries, hairline elsewhere; the board's
    // rounded rim frames the outside.
    if col > 0 {
        let thick = col.is_multiple_of(3);
        let lw = if thick { 2.0 } else { 0.5 };
        d.fill(
            Shape::Rect(Rect::new(0.0, 0.0, lw, h)),
            if thick { LINE_THICK } else { LINE_THIN },
        );
    }
    if row > 0 {
        let thick = row.is_multiple_of(3);
        let lw = if thick { 2.0 } else { 0.5 };
        d.fill(
            Shape::Rect(Rect::new(0.0, 0.0, w, lw)),
            if thick { LINE_THICK } else { LINE_THIN },
        );
    }
    if value != 0 {
        d.text(
            &value.to_string(),
            Point::new(w / 2.0, h / 2.0),
            TextStyle {
                size: h * 0.55,
                color: ink.into(),
                anchor: TextAnchor::CENTERED,
                font: digit_font(),
            },
        );
    } else if notes != 0 {
        let color = if provisional { NOTE_PROVISIONAL } else { NOTE };
        for digit in 1..=9u8 {
            if notes & (1 << digit) != 0 {
                let (nc, nr) = (((digit - 1) % 3) as f64, ((digit - 1) / 3) as f64);
                d.text(
                    &digit.to_string(),
                    Point::new(w * (0.5 + nc) / 3.0, h * (0.5 + nr) / 3.0),
                    TextStyle {
                        size: h * 0.24,
                        color: color.into(),
                        anchor: TextAnchor::CENTERED,
                        font: digit_font(),
                    },
                );
            }
        }
    }
}

/// The home-grid tile preview: nine mini boxes of canonical digits on the game's gradient,
/// drawn with the same palette as gameplay.
pub fn sudoku_preview() -> AnyPiece {
    const PATTERN: [&str; 9] = [
        "5..678.12",
        "67..953.8",
        ".983.256.",
        ".597.1.23",
        "4.6.5.7..",
        "71..2485.",
        ".61.3.284",
        ".8.41.6..",
        "3.5.86.79",
    ];
    canvas(|d, sz| {
        if sz.width < 4.0 || sz.height < 4.0 {
            return;
        }
        d.fill(
            Shape::Rect(Rect::new(0.0, 0.0, sz.width, sz.height)),
            LinearGradient::new(
                UnitPoint::TOP_LEADING,
                UnitPoint::BOTTOM_TRAILING,
                vec![
                    (0.0, Color::rgb(0.10, 0.15, 0.30)),
                    (1.0, Color::rgb(0.05, 0.08, 0.18)),
                ],
            ),
        );
        let pad = sz.width * 0.06;
        let side = sz.width.min(sz.height) - pad * 2.0;
        let gap = side * 0.02;
        let boxw = (side - gap * 2.0) / 3.0;
        let (ox, oy) = ((sz.width - side) / 2.0, (sz.height - side) / 2.0);
        let palette = [Color::WHITE, INK_USER, Color::rgb(1.0, 0.75, 0.55)];
        for (b, digits) in PATTERN.iter().enumerate() {
            let (br, bc) = ((b / 3) as f64, (b % 3) as f64);
            let x = ox + bc * (boxw + gap);
            let y = oy + br * (boxw + gap);
            let rect = Rect::new(x, y, boxw, boxw);
            d.fill(
                Shape::RoundedRect(rect, 3.0),
                Color::rgba(1.0, 1.0, 1.0, 0.04),
            );
            d.stroke(Shape::RoundedRect(rect, 3.0), BOARD_RIM, 0.5);
            let cell = boxw / 3.0;
            for (k, ch) in digits.bytes().enumerate() {
                if ch == b'.' {
                    continue;
                }
                let (r, c) = ((k / 3) as f64, (k % 3) as f64);
                let digit = (ch - b'0') as usize;
                d.text(
                    &(ch as char).to_string(),
                    Point::new(x + (c + 0.5) * cell, y + (r + 0.5) * cell),
                    TextStyle {
                        size: cell * 0.72,
                        color: palette[(b + digit) % palette.len()].into(),
                        anchor: TextAnchor::CENTERED,
                        font: digit_font(),
                    },
                );
            }
        }
    })
    .any()
}

// ---------------------------------------------------------------------------
// Glyphs for the canvas-drawn buttons
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Glyph {
    Pencil,
    Bulb,
    Undo,
    Redo,
    Flag,
    Check,
    Cross,
    Pause,
}

/// Draw `glyph` centered at `c` inside a `size`-point square, in `color`.
fn draw_glyph(d: &mut Draw, glyph: Glyph, c: Point, size: f64, color: Color) {
    let s = size / 2.0;
    let stroke = (size * 0.12).max(1.5);
    let style = StrokeStyle {
        width: stroke,
        cap: LineCap::Round,
        join: LineJoin::Round,
        ..Default::default()
    };
    let p = |x: f64, y: f64| Point::new(c.x + x * s, c.y + y * s);
    match glyph {
        Glyph::Pencil => {
            d.stroke_styled(
                Shape::Line(p(-0.7, 0.7), p(0.5, -0.5)),
                color,
                style.clone(),
            );
            d.stroke_styled(Shape::Line(p(0.5, -0.5), p(0.8, -0.8)), color, style);
            d.fill(
                Shape::Polygon(vec![p(-0.7, 0.7), p(-0.95, 0.95), p(-0.45, 0.95)]),
                color,
            );
        }
        Glyph::Bulb => {
            d.stroke_styled(
                Shape::Ellipse(Rect::new(c.x - 0.55 * s, c.y - 0.9 * s, 1.1 * s, 1.1 * s)),
                color,
                style.clone(),
            );
            d.stroke_styled(
                Shape::Line(p(-0.3, 0.55), p(0.3, 0.55)),
                color,
                style.clone(),
            );
            d.stroke_styled(Shape::Line(p(-0.22, 0.9), p(0.22, 0.9)), color, style);
        }
        Glyph::Undo | Glyph::Redo => {
            let m = if matches!(glyph, Glyph::Undo) {
                1.0
            } else {
                -1.0
            };
            d.stroke_styled(
                Shape::Arc {
                    rect: Rect::new(c.x - 0.7 * s, c.y - 0.55 * s, 1.4 * s, 1.4 * s),
                    start: Angle::deg(if m > 0.0 { 200.0 } else { 340.0 }),
                    sweep: Angle::deg(220.0 * m),
                },
                color,
                style,
            );
            d.fill(
                Shape::Polygon(vec![
                    p(-0.95 * m, -0.05),
                    p(-0.35 * m, -0.05),
                    p(-0.65 * m, -0.7),
                ]),
                color,
            );
        }
        Glyph::Flag => {
            d.stroke_styled(Shape::Line(p(-0.6, 0.95), p(-0.6, -0.9)), color, style);
            d.fill(
                Shape::Polygon(vec![p(-0.6, -0.9), p(0.75, -0.55), p(-0.6, -0.2)]),
                color,
            );
        }
        Glyph::Check => {
            d.stroke_styled(
                PathBuilder::new()
                    .move_to(p(-0.8, 0.05))
                    .line_to(p(-0.25, 0.65))
                    .line_to(p(0.85, -0.6))
                    .build(),
                color,
                style,
            );
        }
        Glyph::Cross => {
            d.stroke_styled(
                Shape::Line(p(-0.7, -0.7), p(0.7, 0.7)),
                color,
                style.clone(),
            );
            d.stroke_styled(Shape::Line(p(-0.7, 0.7), p(0.7, -0.7)), color, style);
        }
        Glyph::Pause => {
            d.stroke_styled(
                Shape::Ellipse(Rect::new(c.x - s, c.y - s, 2.0 * s, 2.0 * s)),
                color,
                style.clone(),
            );
            d.stroke_styled(
                Shape::Line(p(-0.25, -0.4), p(-0.25, 0.4)),
                color,
                style.clone(),
            );
            d.stroke_styled(Shape::Line(p(0.25, -0.4), p(0.25, 0.4)), color, style);
        }
    }
}

// ---------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------

/// Forget the best times and solve counts per difficulty. An open game's live copy follows
/// through [`gamekit::on_reset_records`]. The settings card's button and the shell's Reset all
/// records both come here.
pub fn reset_records() {
    gamekit::clear(RECORDS_KEY);
    gamekit::reset_live_records(RECORDS_KEY);
}

/// The Sudoku screen.
pub fn sudoku_page() -> AnyPiece {
    let settings = gamekit::restore::<Settings>(SETTINGS_KEY).unwrap_or_default();
    let mut model = Model::new(gamekit::seed(), settings.default_difficulty);
    model.records = gamekit::restore::<Records>(RECORDS_KEY).unwrap_or_default();
    if let Some(s) = gamekit::restore::<model::SaveState>(SAVE_KEY)
        && !model.apply_save(s)
    {
        gamekit::clear(SAVE_KEY);
    }
    let game: Game = Rc::new(RefCell::new(model));
    gamekit::autosave(SAVE_KEY, {
        let game = game.clone();
        move || game.borrow().save_state()
    });

    let ui = Rc::new(Ui {
        game: game.clone(),
        board: Trigger::new(),
        clock: Trigger::new(),
        overlay: Signal::new(Overlay::None),
        return_to: Cell::new(Overlay::None),
        sounds: Signal::new(settings.sounds),
        vibrations: Signal::new(settings.vibrations),
        default_difficulty: Signal::new(settings.default_difficulty),
        board_focus: Signal::new(true),
    });
    gamekit::sounds(SOUNDS);
    gamekit::on_reset_records(RECORDS_KEY, {
        let u = ui.clone();
        move || {
            u.game.borrow_mut().records = Records::default();
            u.board.notify();
        }
    });

    // Settings persist as they change; the first run also records that the instructions
    // have been offered.
    Effect::new({
        let ui = ui.clone();
        move || {
            ui.sounds.track();
            ui.vibrations.track();
            ui.default_difficulty.track();
            digit_choice().track();
            gamekit::save(SETTINGS_KEY, &ui.settings());
        }
    });
    if !settings.instructions_shown {
        ui.push(Overlay::Instructions);
    }

    // Leaving the foreground pauses the clock (gamekit saves right after).
    gamekit::on_background(SAVE_KEY, {
        let ui = ui.clone();
        move || {
            if ui.overlay.get_untracked() == Overlay::None && !ui.game.borrow().locked() {
                ui.show(Overlay::Pause);
            }
        }
    });

    let demand = ui.clone();
    let ticker = gamekit::animation::clock(
        move || {
            demand.board.track();
            demand.overlay.get() == Overlay::None && !demand.game.borrow().busy()
        },
        {
            let ui = ui.clone();
            move |dt| {
                let mut g = ui.game.borrow_mut();
                let before = g.elapsed as u64;
                g.tick(dt.as_secs_f64());
                let after = g.elapsed as u64;
                drop(g);
                if before != after {
                    ui.clock.notify();
                }
            }
        },
    );

    // The keyboard's home: the backdrop takes focus as the page mounts and again whenever a
    // card closes, and every canvas a press can land on hears the same keys, so a click
    // anywhere on the page keeps them coming.
    let backdrop = canvas(|d, sz| {
        d.fill(
            Shape::Rect(Rect::new(0.0, 0.0, sz.width, sz.height)),
            LinearGradient::new(
                UnitPoint::TOP,
                UnitPoint::BOTTOM,
                vec![(0.0, BG_TOP), (1.0, BG_BOTTOM)],
            ),
        );
    })
    .on_key(keys(&ui))
    .focused(ui.board_focus)
    .id(id!(su_backdrop))
    .grow(Dimension::Both);

    let page = game_page(ui.clone()).id(id!(su_page));
    zstack((backdrop, page, overlays(ui), ticker)).any()
}

/// The close button, the title, and the pause button.
fn header(ui: &Rc<Ui>) -> AnyPiece {
    let pu = ui.clone();
    chrome::game_header(crate::res::str::nav_sudoku(), id!(su_pause), move || {
        if pu.overlay.get_untracked() == Overlay::None {
            pu.show(Overlay::Pause);
            pu.cue(&cues::SELECT);
        }
    })
}

/// Keep the same cells and controls mounted when the window rotates or resizes.
fn game_page(ui: Rc<Ui>) -> impl Piece {
    let heading = column((header(&ui), status_bar(ui.clone()))).align(HAlign::Center);
    let board = board_grid(ui.clone());
    let pad = control_pad(ui);
    day_core::piece_fn(move |cx| {
        let page = cx.layout_only(
            Rc::new(SudokuLayout),
            day_core::Flex {
                grow_w: true,
                grow_h: true,
                ..Default::default()
            },
            day_core::Boundary::No,
        );
        cx.under(page, |cx| {
            heading.build(cx);
            board.build(cx);
            pad.build(cx);
        });
        page
    })
}

struct SudokuLayout;

impl day_core::Layout for SudokuLayout {
    fn measure(
        &self,
        _: &mut dyn day_core::LayoutOps,
        _: &[day_core::RNode],
        proposal: Proposal,
    ) -> Size {
        Size::new(
            proposal.width.unwrap_or(PAD_W),
            proposal.height.unwrap_or(PAD_H + PAD_W),
        )
    }

    fn place(&self, cx: &mut dyn day_core::LayoutOps, children: &[day_core::RNode], bounds: Rect) {
        let &[heading, board, pad] = children else {
            return;
        };
        let gap = chrome::EDGE;
        let w = (bounds.size.width - 2.0 * gap).max(0.0);
        let h = (bounds.size.height - 2.0 * gap).max(0.0);
        let aspect = PAD_W / PAD_H;
        // Keep digit keys at least as wide as the game's other touch targets where space permits.
        let min_pad = w.min(5.0 * chrome::BUTTON + 4.0 * KEY_GAP);
        let heading_h = cx
            .measure_child(heading, Proposal::new(Some(w), None))
            .height
            .min(h);
        let stacked = w.min((h - heading_h - 2.0 * gap - min_pad / aspect).max(0.0));
        let beside = h.min((w - min_pad - gap).max(0.0));

        if beside > stacked {
            let panel_w = w - beside - gap;
            let panel_x = 2.0 * gap + beside;
            let heading_h = cx
                .measure_child(heading, Proposal::new(Some(panel_w), None))
                .height
                .min(h);
            let pad_w = PAD_W
                .min(panel_w)
                .min((h - heading_h - gap).max(0.0) * aspect);
            let pad_h = pad_w / aspect;
            cx.place_child(
                board,
                Rect::new(gap, gap + (h - beside) / 2.0, beside, beside),
            );
            cx.place_child(heading, Rect::new(panel_x, gap, panel_w, heading_h));
            let pad_y = ((h - pad_h) / 2.0).max(heading_h + gap).min(h - pad_h);
            cx.place_child(
                pad,
                Rect::new(panel_x + (panel_w - pad_w) / 2.0, gap + pad_y, pad_w, pad_h),
            );
        } else {
            // Target the center of the whole page. Stop where the header or the keypad needs room.
            let latest_top = h - stacked - gap - min_pad / aspect;
            let top = ((h - stacked) / 2.0)
                .min(latest_top)
                .max((heading_h + gap).min(h));
            let pad_w = PAD_W
                .min(w)
                .min((h - top - stacked - gap).max(0.0) * aspect);
            let pad_h = pad_w / aspect;
            cx.place_child(heading, Rect::new(gap, gap, w, heading_h));
            cx.place_child(
                board,
                Rect::new(gap + (w - stacked) / 2.0, gap + top, stacked, stacked),
            );
            cx.place_child(
                pad,
                Rect::new(gap + (w - pad_w) / 2.0, gap + h - pad_h, pad_w, pad_h),
            );
        }
    }
}

/// The page's key handler, for every canvas a press can focus (docs/menus.md).
fn keys(ui: &Rc<Ui>) -> impl Fn(&KeyEvent) + 'static {
    let ui = ui.clone();
    move |k| ui.key(k)
}

/// Title and pause button; the leading gutter clears the cover's close button.
/// Difficulty • time (or "Game Over" once the puzzle is revealed), as two pills.
fn status_bar(ui: Rc<Ui>) -> impl Piece {
    // The same readout every game wears under its header, with room for "00:00" from the first
    // layout so a ticking value never truncates.
    fn pill(
        title: day_localization_ui::LocalizedText,
        value: impl Fn() -> String + 'static,
        tint: impl Fn() -> Color + 'static,
        id: ElementId,
    ) -> AnyPiece {
        chrome::info_stat(title, value, tint, id)
            .min_width(96.0)
            .any()
    }
    let (u1, u2, u3, u4) = (ui.clone(), ui.clone(), ui.clone(), ui);
    let difficulty = pill(
        gamekit::res::str::su_difficulty(),
        move || {
            u1.board.track();
            difficulty_label(u1.game.borrow().difficulty).format()
        },
        move || {
            u2.board.track();
            accent(u2.game.borrow().difficulty)
        },
        id!(su_difficulty),
    );
    let time = pill(
        crate::res::str::su_time(),
        move || {
            u3.board.track();
            u3.clock.track();
            let g = u3.game.borrow();
            if g.given_up {
                gamekit::res::str::gk_game_over().format()
            } else {
                fmt_time(g.elapsed as u64)
            }
        },
        move || {
            u4.board.track();
            if u4.game.borrow().given_up {
                OVER_TINT
            } else {
                TIME_TINT
            }
        },
        id!(su_time),
    );
    chrome::info_row(vec![difficulty, time])
}

/// The 9×9 board: Day's eager grid of interactive cell canvases, with the pause cover over it.
fn board_grid(ui: Rc<Ui>) -> impl Piece {
    let mut rows = Vec::new();
    for r in 0..9usize {
        let mut cells = Vec::new();
        for c in 0..9usize {
            cells.push(cell_piece(ui.clone(), r, c));
        }
        rows.push(grid_row(cells).any());
    }
    // The board's fill and rim sit under the cells: a canvas above them would take every
    // press on the web, where the topmost element gets the pointer (native toolkits let a
    // handler-less canvas fall through). The cells leave the 4pt padding band for the rim.
    let rim = canvas(|d, sz| {
        d.fill(
            Shape::RoundedRect(Rect::new(0.0, 0.0, sz.width, sz.height), 10.0),
            BOARD_BG,
        );
        d.stroke(
            Shape::RoundedRect(Rect::new(1.0, 1.0, sz.width - 2.0, sz.height - 2.0), 10.0),
            BOARD_RIM,
            2.0,
        );
    })
    .on_key(keys(&ui))
    .grow(Dimension::Both);
    let pause_cover = {
        let u = ui.clone();
        when(
            move || {
                u.board.track();
                let g = u.game.borrow();
                g.paused && !g.locked()
            },
            || {
                canvas(|d, sz| {
                    d.fill(
                        Shape::RoundedRect(Rect::new(0.0, 0.0, sz.width, sz.height), 10.0),
                        Color::rgba(0.0, 0.0, 0.0, 0.82),
                    );
                    let c = Point::new(sz.width / 2.0, sz.height / 2.0 - 24.0);
                    draw_glyph(d, Glyph::Pause, c, 54.0, Color::rgba(1.0, 1.0, 1.0, 0.75));
                    d.text(
                        &gamekit::res::str::gk_paused().format(),
                        Point::new(sz.width / 2.0, sz.height / 2.0 + 34.0),
                        TextStyle {
                            size: 22.0,
                            color: Color::rgba(1.0, 1.0, 1.0, 0.75).into(),
                            anchor: TextAnchor::CENTERED,
                            font: canvas_font(FontWeight::Heavy),
                        },
                    );
                })
                .a11y(|a| a.label(gamekit::res::str::gk_paused()))
                .grow(Dimension::Both)
                .id(id!(su_pause_cover))
            },
        )
    };
    zstack((
        rim,
        grid(rows).padding(BOARD_PAD).id(id!(su_board)),
        pause_cover,
    ))
    .aspect_ratio(1.0)
}

fn cell_piece(ui: Rc<Ui>, r: usize, c: usize) -> AnyPiece {
    let i = idx(r, c);
    let (draw_ui, tap_ui, key_ui, value_ui, selected_ui) =
        (ui.clone(), ui.clone(), ui.clone(), ui.clone(), ui);
    canvas(move |d, sz| {
        draw_ui.board.track();
        let g = draw_ui.game.borrow();
        draw_cell(
            d,
            sz,
            r,
            c,
            g.values[i],
            g.notes[i],
            cell_background(&g, i),
            cell_ink(&g, i),
            g.provisional[i],
        );
    })
    .on_tap(move || {
        let mut g = tap_ui.game.borrow_mut();
        if g.busy() {
            return;
        }
        g.selected = Some(i);
        drop(g);
        tap_ui.board.notify();
        tap_ui.cue(&cues::TICK);
    })
    .on_key(move |k| key_ui.key(k))
    .a11y(move |a| {
        a.label(
            crate::res::str::su_cell_a11y(crate::res::str::SuCellA11y {
                row: (r + 1) as f64,
                col: (c + 1) as f64,
            })
            .format(),
        )
        .role(Role::Button)
        .value(move || {
            value_ui.board.track();
            spoken_cell(&value_ui.game.borrow(), i)
        })
        .selected(move || {
            selected_ui.board.track();
            selected_ui.game.borrow().selected == Some(i)
        })
    })
    .id(id!(su_cell, i))
    // Each cell takes a ninth of the board's width and is as tall as it is wide.
    .aspect_ratio(1.0)
    .grow(Dimension::Width)
    .any()
}

/// Notes and Hint on the left, the 3×3 number pad in the middle, Undo/Redo and
/// Checkpoint/Commit/Revert on the right.
fn control_pad(ui: Rc<Ui>) -> impl Piece {
    let notes = {
        let (u1, u2, u3, tu) = (ui.clone(), ui.clone(), ui.clone(), ui.clone());
        action_button(
            Glyph::Pencil,
            move || {
                if u1.game.borrow().notes_mode {
                    crate::res::str::su_notes_on().format()
                } else {
                    crate::res::str::su_notes().format()
                }
            },
            move || u2.game.borrow().notes_mode,
            move || u3.game.borrow().busy(),
            move || {
                tu.edit(|g| {
                    if !g.busy() {
                        g.notes_mode = !g.notes_mode;
                    }
                });
                tu.cue(&NOTES);
            },
            ui.clone(),
            id!(su_notes),
        )
    };
    let hint = {
        let (u1, u2, tu) = (ui.clone(), ui.clone(), ui.clone());
        action_button(
            Glyph::Bulb,
            move || {
                let g = u1.game.borrow();
                if g.difficulty.unlimited_hints() {
                    crate::res::str::su_hint_unlimited().format()
                } else if !g.difficulty.hints_enabled() {
                    crate::res::str::su_hint().format()
                } else {
                    crate::res::str::su_hint_n(g.hints_remaining as f64).format()
                }
            },
            || false,
            move || !u2.game.borrow().can_hint(),
            move || {
                tu.edit(|g| {
                    g.hint();
                });
                tu.cue(&HINT);
            },
            ui.clone(),
            id!(su_hint),
        )
    };
    let undo = {
        let (cu, au, su) = (ui.clone(), ui.clone(), ui.clone());
        when(
            move || {
                cu.board.track();
                cu.game.borrow().can_redo()
            },
            move || {
                let (u1, u2, u3, u4) = (su.clone(), su.clone(), su.clone(), su.clone());
                split_button(
                    Glyph::Undo,
                    crate::res::str::su_undo(),
                    move || !u1.game.borrow().can_undo(),
                    move || {
                        u2.edit(|g| g.undo());
                        u2.cue(&UNDO);
                    },
                    id!(su_undo),
                    Glyph::Redo,
                    crate::res::str::su_redo(),
                    move || !u3.game.borrow().can_redo(),
                    move || {
                        u4.edit(|g| g.redo());
                        u4.cue(&REDO);
                    },
                    id!(su_redo),
                    su.clone(),
                )
            },
        )
        .otherwise(move || {
            let (u1, u2) = (au.clone(), au.clone());
            action_button(
                Glyph::Undo,
                || crate::res::str::su_undo().format(),
                || false,
                move || !u1.game.borrow().can_undo(),
                move || {
                    u2.edit(|g| g.undo());
                    u2.cue(&UNDO);
                },
                au.clone(),
                id!(su_undo),
            )
        })
    };
    let checkpoint = {
        let (cu, au, su) = (ui.clone(), ui.clone(), ui.clone());
        when(
            move || {
                cu.board.track();
                cu.game.borrow().checkpoint_active
            },
            move || {
                let (u1, u2, u3, u4) = (su.clone(), su.clone(), su.clone(), su.clone());
                split_button(
                    Glyph::Check,
                    crate::res::str::su_commit(),
                    move || u1.game.borrow().busy(),
                    move || {
                        u2.edit(|g| g.commit_checkpoint());
                        u2.cue(&cues::SUCCESS);
                    },
                    id!(su_commit),
                    Glyph::Cross,
                    crate::res::str::su_revert(),
                    move || u3.game.borrow().busy(),
                    move || {
                        u4.edit(|g| g.revert_checkpoint());
                        u4.cue(&cues::LETDOWN);
                    },
                    id!(su_revert),
                    su.clone(),
                )
            },
        )
        .otherwise(move || {
            let (u1, u2) = (au.clone(), au.clone());
            action_button(
                Glyph::Flag,
                || crate::res::str::su_checkpoint().format(),
                || false,
                move || u1.game.borrow().busy(),
                move || {
                    u2.edit(|g| g.enter_checkpoint());
                    u2.cue(&CHECKPOINT);
                },
                au.clone(),
                id!(su_checkpoint),
            )
        })
    };
    // Five equal columns, the digits spanning the middle three, so the keypad keeps its
    // proportions at any width: as wide as it is offered up to its natural size, and no taller
    // than its share of the page (it fits whichever of the two runs out first).
    grid((grid_row((
        column((notes, hint))
            .spacing(ACTION_GAP)
            .grow(Dimension::Width),
        number_pad(ui).grow(Dimension::Width).grid_span(3),
        column((undo, checkpoint))
            .spacing(ACTION_GAP)
            .grow(Dimension::Width),
    )),))
    .column_spacing(KEY_GAP)
    .aspect_ratio(PAD_W / PAD_H)
    .max_width(PAD_W)
}

/// The keypad: digit and remaining count on a keycap that reads raised (available), lowered
/// (the selected cell holds this digit: tapping clears it), or flat (dead).
fn number_pad(ui: Rc<Ui>) -> impl Piece {
    let mut rows = Vec::new();
    for r in 0..3u8 {
        let mut keys = Vec::new();
        for c in 1..=3u8 {
            keys.push(number_key(ui.clone(), r * 3 + c));
        }
        rows.push(grid_row(keys).any());
    }
    grid(rows).spacing(KEY_GAP).id(id!(su_keypad))
}

fn number_key(ui: Rc<Ui>, digit: u8) -> AnyPiece {
    let (du, tu, ku) = (ui.clone(), ui.clone(), ui);
    canvas(move |d, sz| {
        du.board.track();
        let g = du.game.borrow();
        let remaining = 9usize.saturating_sub(g.placed_count(digit));
        let clue = g.clue_selected();
        let exhausted = g.is_exhausted(digit);
        let clears = g.clears_with(digit);
        let lowered = clears && !clue;
        let flat = clue || (exhausted && !clears) || g.busy();
        let digit_color = if clue || g.busy() {
            Color::rgba(1.0, 1.0, 1.0, 0.18)
        } else if exhausted {
            Color::rgba(1.0, 1.0, 1.0, 0.25)
        } else if g.notes_mode {
            Color::rgb(0.75, 0.85, 1.0)
        } else {
            Color::WHITE
        };
        let count_color = Color::rgba(1.0, 1.0, 1.0, if clue { 0.18 } else { 0.45 });
        let outline = Color::rgba(1.0, 1.0, 1.0, if flat { 0.18 } else { 0.42 });
        let face = if flat {
            Color::rgba(1.0, 1.0, 1.0, 0.04)
        } else if lowered {
            Color::rgba(1.0, 1.0, 1.0, 0.06)
        } else if g.notes_mode {
            Color::rgba(0.20, 0.32, 0.65, 0.55)
        } else {
            Color::rgba(1.0, 1.0, 1.0, 0.22)
        };
        let (w, h) = (sz.width, sz.height);
        // The keycap is drawn for a KEY_W-point key; a smaller one scales it down.
        let k = (w / KEY_W).min(h / KEY_H);
        let offset = if lowered {
            2.0 * k
        } else if flat {
            0.0
        } else {
            -2.0 * k
        };
        d.stroke(
            Shape::RoundedRect(Rect::new(1.25, 1.25, w - 2.5, h - 2.5), 10.0),
            outline,
            2.5,
        );
        d.fill(
            Shape::RoundedRect(Rect::new(4.0, 4.0 + offset, w - 8.0, h - 8.0), 6.0),
            face,
        );
        d.text(
            &digit.to_string(),
            Point::new(w / 2.0, h / 2.0 - 5.0 * k + offset),
            TextStyle {
                size: 28.0 * k,
                color: digit_color.into(),
                anchor: TextAnchor::CENTERED,
                font: digit_font(),
            },
        );
        d.text(
            &remaining.to_string(),
            Point::new(w / 2.0, h - 10.0 * k + offset),
            TextStyle {
                size: 10.0 * k,
                color: count_color.into(),
                anchor: TextAnchor::CENTERED,
                font: digit_font(),
            },
        );
    })
    .on_tap(move || tu.enter(digit))
    .on_key(move |k| ku.key(k))
    .a11y(move |a| {
        a.label(crate::res::str::su_key_a11y(digit as f64))
            .role(Role::Button)
    })
    .id(id!(su_key, digit))
    .aspect_ratio(1.0)
    .grow(Dimension::Width)
    .any()
}

/// A stacked icon + caption button.
#[allow(clippy::too_many_arguments)]
fn action_button(
    glyph: Glyph,
    title: impl Fn() -> String + 'static,
    highlighted: impl Fn() -> bool + 'static,
    disabled: impl Fn() -> bool + 'static,
    action: impl Fn() + 'static,
    ui: Rc<Ui>,
    id: ElementId,
) -> AnyPiece {
    // The caption and the highlight change with the game (Notes on, hints left), so the spoken
    // name and selected state follow them as the drawing does.
    let (title, highlighted) = (Rc::new(title), Rc::new(highlighted));
    let (spoken_title, spoken_on) = (title.clone(), highlighted.clone());
    let (du, ku, au) = (ui.clone(), ui.clone(), ui);
    canvas(move |d, sz| {
        du.board.track();
        let (w, h) = (sz.width, sz.height);
        let on = highlighted();
        let off = disabled();
        d.fill(
            Shape::RoundedRect(Rect::new(0.0, 0.0, w, h), 10.0),
            if on {
                KEY_BLUE.with_alpha(0.6)
            } else {
                Color::rgba(1.0, 1.0, 1.0, 0.06)
            },
        );
        let ink = if on {
            Color::WHITE
        } else {
            Color::rgba(1.0, 1.0, 1.0, if off { 0.35 } else { 0.80 })
        };
        // Drawn for an ACTION_W-point button; a smaller one scales it down, and a caption
        // longer than the button narrows to fit.
        let k = (w / ACTION_W).min(h / ACTION_H);
        draw_glyph(
            d,
            glyph,
            Point::new(w / 2.0, h / 2.0 - 9.0 * k),
            18.0 * k,
            ink,
        );
        let caption = title();
        let font = canvas_font(FontWeight::Semibold);
        d.text(
            &caption,
            Point::new(w / 2.0, h / 2.0 + 12.0 * k),
            TextStyle {
                size: chrome::fit_text(&caption, 10.0 * k, &font, w - 4.0),
                color: ink.into(),
                anchor: TextAnchor::CENTERED,
                font,
            },
        );
    })
    .on_tap(action)
    .on_key(move |k| ku.key(k))
    .a11y(move |a| {
        let selected_ui = au.clone();
        a.label(move || {
            au.board.track();
            spoken_title()
        })
        .role(Role::Button)
        .selected(move || {
            selected_ui.board.track();
            spoken_on()
        })
    })
    .id(id)
    .aspect_ratio(ACTION_W / ACTION_H)
    .any()
}

/// Two half-height buttons sharing one action button's footprint, split by a hairline.
#[allow(clippy::too_many_arguments)]
fn split_button(
    top_glyph: Glyph,
    top_title: day_localization_ui::LocalizedText,
    top_disabled: impl Fn() -> bool + 'static,
    top_action: impl Fn() + 'static,
    top_id: ElementId,
    bottom_glyph: Glyph,
    bottom_title: day_localization_ui::LocalizedText,
    bottom_disabled: impl Fn() -> bool + 'static,
    bottom_action: impl Fn() + 'static,
    bottom_id: ElementId,
    ui: Rc<Ui>,
) -> AnyPiece {
    let half = |glyph: Glyph,
                title: day_localization_ui::LocalizedText,
                disabled: Box<dyn Fn() -> bool>,
                action: Box<dyn Fn()>,
                id: ElementId,
                top: bool| {
        let (du, ku) = (ui.clone(), ui.clone());
        let a11y_title = title.clone();
        canvas(move |d, sz| {
            du.board.track();
            let (w, h) = (sz.width, sz.height);
            // The shared rounded background, clipped to this half.
            let bg = Rect::new(0.0, if top { 0.0 } else { -h }, w, 2.0 * h);
            d.clipped(Shape::Rect(Rect::new(0.0, 0.0, w, h)), |d| {
                d.fill(
                    Shape::RoundedRect(bg, 10.0),
                    Color::rgba(1.0, 1.0, 1.0, 0.06),
                );
            });
            if !top {
                d.fill(
                    Shape::Rect(Rect::new(0.0, 0.0, w, 1.0)),
                    Color::rgba(1.0, 1.0, 1.0, 0.18),
                );
            }
            let ink = Color::rgba(1.0, 1.0, 1.0, if disabled() { 0.35 } else { 0.80 });
            let k = (w / ACTION_W).min(h * 2.0 / ACTION_H);
            draw_glyph(d, glyph, Point::new(w * 0.2, h / 2.0), 12.0 * k, ink);
            let caption = title.format();
            let font = canvas_font(FontWeight::Semibold);
            d.text(
                &caption,
                Point::new(w * 0.33, h / 2.0),
                TextStyle {
                    size: chrome::fit_text(&caption, 10.0 * k, &font, w * 0.67 - 2.0),
                    color: ink.into(),
                    anchor: TextAnchor {
                        h: TextAlign::Leading,
                        v: TextVAlign::Middle,
                    },
                    font,
                },
            );
        })
        .on_tap(action)
        .on_key(move |k| ku.key(k))
        .a11y(move |a| a.label(a11y_title.clone()).role(Role::Button))
        .id(id)
        .aspect_ratio(ACTION_W * 2.0 / ACTION_H)
    };
    column((
        half(
            top_glyph,
            top_title,
            Box::new(top_disabled),
            Box::new(top_action),
            top_id,
            true,
        ),
        half(
            bottom_glyph,
            bottom_title,
            Box::new(bottom_disabled),
            Box::new(bottom_action),
            bottom_id,
            false,
        ),
    ))
    .spacing(0.0)
    .any()
}

// ---------------------------------------------------------------------------
// Overlays
// ---------------------------------------------------------------------------

/// The scrim and card of whichever surface is up.
fn overlays(ui: Rc<Ui>) -> impl Piece {
    let scrim = {
        let u = ui.clone();
        when(
            move || u.overlay.get() != Overlay::None,
            || {
                canvas(|d, sz| {
                    d.fill(Shape::Rect(Rect::new(0.0, 0.0, sz.width, sz.height)), SCRIM);
                })
                // Absorbs taps so the board underneath never hears them.
                .on_tap(|| {})
                .grow(Dimension::Both)
            },
        )
    };
    let u = ui.clone();
    let card = switch(
        move || u.overlay.get(),
        move |kind| match kind {
            Overlay::None => None,
            Overlay::Pause => Some(pause_menu(ui.clone())),
            Overlay::Solved => Some(solved_card(ui.clone())),
            Overlay::Difficulty => Some(difficulty_picker(ui.clone())),
            Overlay::Settings => Some(settings_card(ui.clone())),
            Overlay::Instructions => Some(instructions_card(ui.clone())),
        },
    );
    zstack((scrim, card))
}

fn card_frame(content: impl Piece) -> AnyPiece {
    content
        .padding(Space::XL)
        .background(CARD)
        .corner_radius(20.0)
        .max_width(380.0)
        // Clear of the screen's sides on a phone narrower than the card.
        .padding(chrome::EDGE)
        .any()
}

/// A menu button: filled in `tint`, one fixed width so the stack lines up.
fn menu_button(
    title: day_localization_ui::LocalizedText,
    tint: Color,
    id: ElementId,
    action: impl Fn() + 'static,
) -> AnyPiece {
    button(title)
        .prominent()
        .tint(tint)
        .action(action)
        .id(id)
        .width(MENU_W)
        .any()
}

fn pause_menu(ui: Rc<Ui>) -> AnyPiece {
    let live = !ui.game.borrow().locked();
    // Resume is always offered: over a finished puzzle it just puts the menu away.
    let resume = {
        let u = ui.clone();
        menu_button(
            gamekit::res::str::gk_resume(),
            GREEN,
            id!(su_resume),
            move || {
                u.show(Overlay::None);
            },
        )
    };
    let give_up = {
        let u = ui.clone();
        when(
            move || live,
            move || {
                let u = u.clone();
                menu_button(
                    crate::res::str::su_give_up(),
                    AMBER,
                    id!(su_give_up),
                    move || {
                        let u = u.clone();
                        day_core::task(async move {
                            let sure = Alert::new(crate::res::str::su_give_up_title())
                                .message(crate::res::str::su_give_up_message())
                                .destructive(crate::res::str::su_give_up_confirm(), true)
                                .cancel(gamekit::res::str::gk_cancel())
                                .present()
                                .await;
                            if sure == Some(true) {
                                u.edit(|g| g.give_up());
                                u.show(Overlay::None);
                                u.cue(&cues::OVER_PUZZLE);
                            }
                        });
                    },
                )
            },
        )
    };
    let (u1, u2, u3) = (ui.clone(), ui.clone(), ui.clone());
    card_frame(
        column((
            label(gamekit::res::str::gk_paused())
                .font(Font::LargeTitle)
                .weight(FontWeight::Black)
                .color(Color::WHITE),
            resume,
            menu_button(
                gamekit::res::str::gk_new_game(),
                KEY_BLUE,
                id!(su_new_game),
                move || u1.push(Overlay::Difficulty),
            ),
            menu_button(
                gamekit::res::str::gk_settings(),
                SLATE,
                id!(su_settings),
                move || u2.push(Overlay::Settings),
            ),
            menu_button(
                gamekit::res::str::gk_instructions(),
                INDIGO,
                id!(su_instructions),
                move || u3.push(Overlay::Instructions),
            ),
            give_up,
            menu_button(gamekit::res::str::gk_close(), RED, id!(su_quit), || {
                nav_back();
            }),
        ))
        .spacing(14.0)
        .align(HAlign::Center),
    )
    .id(id!(su_pause_menu))
    .any()
}

fn solved_card(ui: Rc<Ui>) -> AnyPiece {
    let (elapsed, best, new_best) = {
        let g = ui.game.borrow();
        (
            g.elapsed as u64,
            g.records.best[g.difficulty.index()],
            g.new_best,
        )
    };
    let record = if new_best {
        Some(
            label(crate::res::str::su_new_best())
                .font(Font::Title3)
                .bold()
                .color(GOLD)
                .any(),
        )
    } else if best > 0 {
        Some(
            label(crate::res::str::su_best(fmt_time(best)))
                .font(Font::Subheadline)
                .color(TEXT_DIM)
                .any(),
        )
    } else {
        None
    };
    let u = ui;
    card_frame(
        column((
            label(crate::res::str::su_stars()).font(Font::Title),
            label(crate::res::str::su_solved_title())
                .font(Font::LargeTitle)
                .weight(FontWeight::Black)
                .color(GOLD)
                .align(TextAlign::Center),
            column((
                label(crate::res::str::su_time())
                    .font(Font::Caption)
                    .color(TEXT_DIM),
                label(fmt_time(elapsed))
                    .font(Font::Title3)
                    .bold()
                    .tabular()
                    .color(INK_USER)
                    .id(id!(su_solved_time)),
            ))
            .spacing(2.0)
            .align(HAlign::Center),
            record,
            menu_button(
                gamekit::res::str::gk_play_again(),
                KEY_BLUE,
                id!(su_play_again),
                move || u.push(Overlay::Difficulty),
            ),
            menu_button(gamekit::res::str::gk_close(), RED, id!(su_quit), || {
                nav_back();
            }),
        ))
        .spacing(14.0)
        .align(HAlign::Center),
    )
    .id(id!(su_solved))
    .any()
}

fn difficulty_picker(ui: Rc<Ui>) -> AnyPiece {
    let current = ui.game.borrow().difficulty;
    let mut cards = Vec::new();
    for d in DIFFICULTIES {
        let u = ui.clone();
        let tint = accent(d);
        let check = when(
            move || d == current,
            move || {
                canvas(move |dr, sz| {
                    draw_glyph(
                        dr,
                        Glyph::Check,
                        Point::new(sz.width / 2.0, sz.height / 2.0),
                        18.0,
                        tint,
                    );
                })
                .frame(24.0, 24.0)
            },
        );
        cards.push(
            row((
                column((
                    label(difficulty_label(d))
                        .font(Font::Title3)
                        .bold()
                        .color(Color::WHITE),
                    label(difficulty_detail(d))
                        .font(Font::Caption)
                        .color(TEXT_DIM),
                ))
                .spacing(Space::XS)
                .align(HAlign::Leading)
                .grow(Dimension::Width),
                check,
            ))
            .align(VAlign::Center)
            .padding(14.0)
            .background(tint.with_alpha(0.18))
            .corner_radius(14.0)
            .on_tap(move || u.new_game(d))
            .a11y(move |a| {
                a.label(difficulty_label(d))
                    .role(Role::Button)
                    .selected(d == current)
            })
            .id(difficulty_id(d))
            .grow(Dimension::Width)
            .max_width(chrome::CARD_W)
            .any(),
        );
    }
    let u = ui;
    card_frame(
        column((
            label(crate::res::str::su_choose_difficulty())
                .font(Font::Title2)
                .bold()
                .color(Color::WHITE),
            column(cards).spacing(Space::M),
            button(gamekit::res::str::gk_cancel())
                .action(move || u.pop())
                .id(id!(su_cancel)),
        ))
        .spacing(Space::L)
        .align(HAlign::Center),
    )
    .id(id!(su_difficulty_picker))
    .any()
}

fn settings_card(ui: Rc<Ui>) -> AnyPiece {
    let heading = |t: day_localization_ui::LocalizedText| {
        label(t)
            .font(Font::Caption)
            .weight(FontWeight::Semibold)
            .color(TEXT_DIM)
    };
    let setting_row = |t: day_localization_ui::LocalizedText, control: AnyPiece| {
        row((label(t).color(TEXT).grow(Dimension::Width), control))
            .align(VAlign::Center)
            .grow(Dimension::Width)
            .max_width(chrome::CARD_W)
    };
    let mut record_rows = Vec::new();
    for d in DIFFICULTIES {
        let u = ui.clone();
        record_rows.push(
            setting_row(
                difficulty_label(d),
                label(move || {
                    u.board.track();
                    match u.game.borrow().records.best[d.index()] {
                        0 => "—".to_string(),
                        b => fmt_time(b),
                    }
                })
                .tabular()
                .color(TEXT_DIM)
                .any(),
            )
            .any(),
        );
    }
    let solved = {
        let u = ui.clone();
        setting_row(
            crate::res::str::su_puzzles_solved(),
            label(move || {
                u.board.track();
                u.game.borrow().records.solved.to_string()
            })
            .tabular()
            .color(TEXT_DIM)
            .id(id!(su_puzzles_solved))
            .any(),
        )
    };
    let reset = button(crate::res::str::su_reset_records())
        .tint(RED)
        .action(|| {
            day_core::task(async {
                let sure = Alert::new(crate::res::str::su_reset_title())
                    .message(crate::res::str::su_reset_message())
                    .destructive(gamekit::res::str::gk_reset_confirm(), true)
                    .cancel(gamekit::res::str::gk_cancel())
                    .present()
                    .await;
                if sure == Some(true) {
                    reset_records();
                }
            });
        })
        .id(id!(su_reset_records));
    let done = ui.clone();
    card_frame(
        scroll(
            column((
                label(gamekit::res::str::gk_settings())
                    .font(Font::Title2)
                    .bold()
                    .color(Color::WHITE),
                heading(crate::res::str::nav_sudoku()),
                setting_row(
                    gamekit::res::str::gk_sounds(),
                    toggle(ui.sounds).id(id!(su_sounds)).any(),
                ),
                setting_row(
                    gamekit::res::str::gk_vibrations(),
                    toggle(ui.vibrations).id(id!(su_vibrations)).any(),
                ),
                setting_row(
                    crate::res::str::su_default_difficulty(),
                    picker(
                        ui.default_difficulty,
                        DIFFICULTIES.map(|d| (d, difficulty_label(d))),
                    )
                    .menu()
                    .id(id!(su_default_difficulty))
                    .any(),
                ),
                setting_row(
                    crate::res::str::su_digit_font(),
                    // Font names are the fonts' own, the same in every language.
                    picker(digit_choice(), DIGIT_FONTS.map(|f| (f, f.family())))
                        .menu()
                        .id(id!(su_digit_font))
                        .any(),
                ),
                // The nine digits in the chosen face, so a choice can be judged before the
                // board is back in view.
                canvas(|d, size| {
                    d.text(
                        "123456789",
                        Point::new(size.width / 2.0, size.height / 2.0),
                        TextStyle {
                            size: 30.0,
                            color: TEXT.into(),
                            anchor: TextAnchor::CENTERED,
                            font: digit_font(),
                        },
                    );
                })
                .id(id!(su_digit_font_sample))
                .grow(Dimension::Width)
                .max_width(chrome::CARD_W)
                .height(44.0),
                heading(crate::res::str::su_records()),
                column(record_rows).spacing(Space::S),
                solved,
                heading(gamekit::res::str::gk_data()),
                reset,
                button(gamekit::res::str::gk_done())
                    .prominent()
                    .action(move || done.pop())
                    .id(id!(su_done)),
            ))
            .spacing(Space::M)
            .align(HAlign::Center),
        )
        .max_height(440.0),
    )
    .id(id!(su_settings_card))
    .any()
}

/// The how-to-play sheet: headings and bullets as labels, inline markdown for the emphasis.
fn instructions_card(ui: Rc<Ui>) -> AnyPiece {
    let heading = |t: day_localization_ui::LocalizedText| {
        label(t)
            .font(Font::Headline)
            .color(Color::WHITE)
            .align(TextAlign::Leading)
    };
    let para = |t: day_localization_ui::LocalizedText| {
        label(t)
            .font(Font::Body)
            .color(TEXT)
            .markdown()
            .align(TextAlign::Leading)
    };
    let done = ui;
    let body = column((
        para(crate::res::str::su_help_intro()),
        heading(crate::res::str::su_help_play()),
        para(crate::res::str::su_help_play_1()),
        para(crate::res::str::su_help_play_2()),
        para(crate::res::str::su_help_play_3()),
        para(crate::res::str::su_help_play_4()),
        para(crate::res::str::su_help_play_5()),
        heading(crate::res::str::su_help_checkpoint()),
        para(crate::res::str::su_help_checkpoint_1()),
        para(crate::res::str::su_help_checkpoint_2()),
    ))
    .spacing(10.0)
    .align(HAlign::Leading);
    let tail = column((
        heading(crate::res::str::su_help_undo()),
        para(crate::res::str::su_help_undo_1()),
        para(crate::res::str::su_help_undo_2()),
        heading(crate::res::str::su_help_win()),
        para(crate::res::str::su_help_win_1()),
        para(crate::res::str::su_help_win_2()),
        para(crate::res::str::su_help_win_3()),
        para(crate::res::str::su_help_win_4()),
    ))
    .spacing(10.0)
    .align(HAlign::Leading);
    // The title and Done stay in the card's chrome; only the text between them scrolls.
    card_frame(
        column((
            label(crate::res::str::nav_sudoku())
                .font(Font::Title2)
                .bold()
                .color(Color::WHITE),
            scroll(
                column((body, tail))
                    .spacing(10.0)
                    .align(HAlign::Leading)
                    .grow(Dimension::Width)
                    .max_width(chrome::CARD_W),
            )
            .max_height(360.0),
            button(gamekit::res::str::gk_done())
                .prominent()
                .action(move || done.pop())
                .id(id!(su_help_done)),
        ))
        .spacing(Space::M)
        .align(HAlign::Leading)
        .grow(Dimension::Width)
        .max_width(chrome::CARD_W),
    )
    .id(id!(su_instructions_card))
    .any()
}
