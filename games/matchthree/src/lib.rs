// SPDX-License-Identifier: GPL-2.0-or-later
//! Match Three: six levels of shape matching with native vector artwork and animated cascades.
day_localization_ui::locales!();

use day_localization_ui::LocalizedText;
use day_pieces::prelude::*;
use day_spec::Key;
use gamekit::chrome::{self, Feedback, Help, cues};
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
};
mod fx;
mod gesture;
mod model;
mod theme;
use day_part_haptics::Haptic;
use gesture::{Hold, Preview};
use model::*;
pub use theme::SOUNDS;
use theme::{Style, THEMES, Theme};
pub const SURFACE: Color = Color::hex(0x18132E);
const SAVE: &str = "matchthree.v1";
const SETTINGS: &str = "matchthree.settings";
const ACCENT: Color = Color::hex(0x9EBFE9);
const MINT: Color = Color::hex(0x87F4D1);
/// The moves count once few are left (amber), and once very few are (red, throbbing).
const AMBER: Color = Color::hex(0xFFC46B);
const ALARM: Color = Color::hex(0xFF4F63);
const ALARM_BRIGHT: Color = Color::hex(0xFFB0B8);
/// At or under this many moves the count turns amber: the three-star line (help: "Finish with 10
/// moves for three stars").
const FEW_MOVES: u32 = 10;
/// Seconds a board must rest untouched before its starlight begins.
const IDLE_AFTER: f64 = 1.5;
/// At or under this many it turns red and throbs, the status line warns, and crossing it flashes
/// the board with a warning haptic: the two-star line, and a real risk of running out.
const LOW_MOVES: u32 = 5;

/// How urgent the moves count is: what decides its color, its throb, and the warning line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Urgency {
    Plenty,
    Few,
    /// The last [`LOW_MOVES`]: red, throbbing, and announced.
    Low,
}

fn urgency(moves: u32) -> Urgency {
    match moves {
        0 => Urgency::Plenty, // the game is over; the results card says so
        m if m <= LOW_MOVES => Urgency::Low,
        m if m <= FEW_MOVES => Urgency::Few,
        _ => Urgency::Plenty,
    }
}
const PALETTE: [u32; 6] = [0xEB7889, 0x60B9D7, 0xE5BE69, 0xA594D6, 0x74BD98, 0xD89571];
/// Felt, not heard: a gem lifted, gems landing, the board reshuffling.
static PICK: chrome::Cue = felt(cues::LIGHT_BEAT);
static LAND: chrome::Cue = felt(&[(0, Haptic::Light)]);
static RIPPLE: chrome::Cue = felt(&[
    (0, Haptic::Selection),
    (90, Haptic::Selection),
    (180, Haptic::Selection),
    (270, Haptic::Light),
]);
const fn felt(haptic: chrome::Pattern) -> chrome::Cue {
    chrome::Cue {
        sound: None,
        sound_at: 0,
        volume: 0.0,
        haptic,
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
struct Settings {
    shell: chrome::GameSettings,
    #[serde(default)]
    reduced: bool,
    #[serde(default)]
    theme: Theme,
}
#[derive(Clone, Copy, PartialEq)]
enum Overlay {
    None,
    Pause,
    Map,
    Help,
    Settings,
    Result,
}
struct Ui {
    save: RefCell<Save>,
    frames: RefCell<VecDeque<Frame>>,
    elapsed: Cell<f64>,
    time: Cell<f64>,
    selected: Cell<Option<usize>>,
    cursor: Cell<usize>,
    hint: Cell<Option<(usize, usize)>>,
    size: Cell<Size>,
    drag: Cell<Option<Hold>>,
    settling: Cell<Option<Preview>>,
    /// A two-finger trackpad swipe in progress: where the pointer was when it began, and how
    /// far the fingers have moved since.
    swipe: Cell<Option<(Point, Point)>>,
    suppress_tap_until: Cell<f64>,
    overlay: Signal<Overlay>,
    back: Cell<Overlay>,
    repaint: Trigger,
    focus: Signal<bool>,
    sounds: Signal<bool>,
    vibrations: Signal<bool>,
    reduced: Signal<bool>,
    /// The chosen theme.
    theme: Signal<Theme>,
    sparks: RefCell<fx::Sparks>,
    /// The resting board's starlight, and how long the board has been still (any touch or key
    /// resets it, and the starlight fades away).
    idle: RefCell<fx::Idle>,
    calm: Cell<f64>,
    /// Board shake in points and a full-board flash (0..1, and its tint), both decaying; set in
    /// the same tick as the haptic they go with.
    shake: Cell<f64>,
    flash: Cell<(f64, Color)>,
}
/// Where each moving gem is `elapsed` into `f`, in board cells, with its color.
fn gliding(f: &Frame, elapsed: f64) -> Vec<(f64, f64, u8)> {
    let dur = match f.phase {
        Phase::Fall => 0.32,
        Phase::Swap | Phase::Return => 0.18,
        _ => return vec![],
    };
    let t = (elapsed / dur).clamp(0.0, 1.0);
    let p = 1.0 - (1.0 - t).powi(3);
    f.motion
        .iter()
        .filter_map(|&(from, to)| {
            let cv = f.grid[to]?;
            let (tx, ty) = cell_center(to);
            let (fx, fy) = if from >= LEN {
                (tx, ty - (from - LEN) as f64)
            } else {
                cell_center(from)
            };
            Some((fx + (tx - fx) * p, fy + (ty - fy) * p, cv.color))
        })
        .collect()
}
fn cell_center(i: usize) -> (f64, f64) {
    ((i % N) as f64 + 0.5, (i / N) as f64 + 0.5)
}
impl Ui {
    /// Whether to calm the effects: the game's own Reduce motion setting, or the system's.
    fn reduced_motion(&self) -> bool {
        self.reduced.get_untracked() || day_core::reduce_motion()
    }
    fn style(&self) -> &'static Style {
        self.theme.get_untracked().style()
    }
    /// The cell under the keyboard cursor, in words: its piece with any special power and the
    /// ice beneath it, a gap in the board, or nothing yet; and whether it is chosen to swap.
    fn spoken_cursor(&self) -> String {
        self.repaint.track();
        let i = self.cursor.get();
        let save = self.save.borrow();
        let g = &save.game;
        let mut state = if !active(g.level, i) {
            crate::res::str::mt_a11y_gap().format()
        } else if let Some(candy) = g.grid[i] {
            spoken_candy(candy)
        } else {
            gamekit::res::str::party_empty().format()
        };
        if g.frost[i] > 0 {
            state = crate::res::str::mt_a11y_iced(crate::res::str::MtA11yIced {
                cell: state,
                layers: crate::res::str::mt_need_layers(f64::from(g.frost[i])).format(),
            })
            .format();
        }
        if self.selected.get() == Some(i) {
            state = crate::res::str::mt_a11y_selected(state.as_str()).format();
        }
        gamekit::res::str::party_selection(gamekit::res::str::PartySelection {
            row: (i / N + 1) as f64,
            column: (i % N + 1) as f64,
            state,
        })
        .format()
    }
    fn tint(&self, i: u8) -> Color {
        (self.style().tint)(i)
    }
    fn cue(&self, c: &chrome::Cue) {
        chrome::cue(
            Feedback {
                sounds: self.sounds.get_untracked(),
                vibrations: self.vibrations.get_untracked(),
            },
            c,
        );
    }
    fn show(&self, o: Overlay) {
        if o != Overlay::None {
            self.cancel_hold();
        }
        self.overlay.set(o);
        self.focus.set(o == Overlay::None);
        self.cue(&cues::SELECT);
    }
    fn push(&self, o: Overlay) {
        self.back.set(self.overlay.get_untracked());
        self.show(o);
    }
    fn busy(&self) -> bool {
        self.overlay.get_untracked() != Overlay::None
            || !self.frames.borrow().is_empty()
            || self.save.borrow().game.over()
            || self.drag.get().is_some()
            || self.settling.get().is_some()
    }
    fn start(&self, level: usize) {
        if !self.save.borrow().unlocked(level) {
            return;
        }
        self.save.borrow_mut().game = Game::new(level, gamekit::seed());
        self.frames.borrow_mut().clear();
        self.drag.set(None);
        self.settling.set(None);
        self.selected.set(None);
        self.hint.set(None);
        self.cursor.set(
            (0..LEN)
                .find(|&i| active(level, i))
                .expect("every level has at least one active cell"),
        );
        self.elapsed.set(0.0);
        self.sparks.borrow_mut().clear();
        self.shake.set(0.0);
        self.flash.set((0.0, Color::WHITE));
        self.show(Overlay::None);
        self.repaint.notify();
        self.cue(&cues::START);
        self.persist();
    }
    fn persist(&self) {
        gamekit::save(SAVE, &*self.save.borrow());
    }
    fn swap(&self, a: usize, b: usize) {
        if self.busy() {
            return;
        }
        let before = self.save.borrow().game.moves;
        let turn = self.save.borrow_mut().game.swap(a, b);
        let after = self.save.borrow().game.moves;
        // Crossing into the last few moves is worth a moment's alarm, once: a red wash over
        // the board and a warning haptic, on top of the count turning red.
        if urgency(before) != Urgency::Low && urgency(after) == Urgency::Low {
            self.cue(&cues::WARNING);
            if !self.reduced_motion() {
                self.flash.set((0.45, ALARM));
            }
        }
        self.selected.set(None);
        self.hint.set(None);
        self.elapsed.set(0.0);
        *self.frames.borrow_mut() = turn.frames.into();
        self.cue(if turn.valid {
            self.style().cues.swap
        } else {
            &cues::WARNING
        });
        self.save.borrow_mut().record();
        self.persist();
        self.repaint.notify();
    }
    fn choose(&self, i: usize) {
        self.calm.set(0.0);
        if self.busy() || self.save.borrow().game.grid[i].is_none() {
            return;
        }
        self.cursor.set(i);
        if let Some(a) = self.selected.get() {
            if a == i {
                self.selected.set(None);
            } else if Game::adjacent(a, i) {
                self.swap(a, i);
                return;
            } else {
                self.selected.set(Some(i));
            }
        } else {
            self.selected.set(Some(i));
        }
        self.cue(&cues::TICK);
        self.repaint.notify();
    }
    fn hint(&self) {
        if self.busy() {
            return;
        }
        let pair = self.save.borrow().game.hint();
        self.hint.set(pair);
        if let Some((a, b)) = pair {
            self.selected.set(Some(a));
            self.cursor.set(b);
        }
        self.cue(&cues::HINT);
        self.repaint.notify();
    }
    fn key(&self, key: Key) {
        self.calm.set(0.0);
        // Escape pauses the game in play (below), and closes the pause menu to resume it.
        if key == Key::Escape && self.overlay.get_untracked() == Overlay::Pause {
            return self.show(Overlay::None);
        }
        if self.overlay.get_untracked() != Overlay::None {
            return;
        }
        if self.drag.get().is_some() {
            if matches!(key, Key::Escape | Key::Character('p' | 'P')) {
                self.show(Overlay::Pause);
            }
            return;
        }
        let i = self.cursor.get();
        let next = match key {
            Key::Home => Some(0),
            Key::ArrowLeft => Some(i / N * N + (i % N + N - 1) % N),
            Key::ArrowRight => Some(i / N * N + (i % N + 1) % N),
            Key::ArrowUp => Some((i + LEN - N) % LEN),
            Key::ArrowDown => Some((i + N) % LEN),
            Key::Character(' ') | Key::Enter => {
                self.choose(i);
                None
            }
            Key::Character('h' | 'H') => {
                self.hint();
                None
            }
            Key::Escape | Key::Character('p' | 'P') => {
                self.show(Overlay::Pause);
                None
            }
            _ => None,
        };
        if let Some(j) = next {
            self.cursor.set(j);
            self.repaint.notify();
        }
    }
    /// Whether the moves count is throbbing: few enough moves left to warn about, with motion
    /// allowed and the game still being played.
    fn throbbing(&self) -> bool {
        let g = &self.save.borrow().game;
        !self.reduced_motion() && urgency(g.moves) == Urgency::Low && !g.over()
    }
    /// The moves count's color: plain while there are plenty, amber past the three-star line,
    /// and red at the end, pulsing between two reds while motion is allowed.
    fn moves_color(&self) -> Color {
        match urgency(self.save.borrow().game.moves) {
            Urgency::Plenty => Color::WHITE,
            Urgency::Few => AMBER,
            Urgency::Low if self.throbbing() => {
                let t = 0.5 + 0.5 * (self.time.get() * std::f64::consts::TAU * 1.4).sin();
                ALARM.lerp(ALARM_BRIGHT, t)
            }
            Urgency::Low => ALARM,
        }
    }
    /// The moves count's size: a heartbeat while it throbs, steady otherwise.
    fn moves_scale(&self) -> f64 {
        if self.throbbing() {
            1.0 + 0.12 * (0.5 + 0.5 * (self.time.get() * std::f64::consts::TAU * 1.4).sin())
        } else {
            1.0
        }
    }
    /// Whether the board is at rest: nothing moving, held, chosen or hinted, and the level still
    /// in play. A resting board fills with slow starlight (see `fx::Idle`).
    fn resting(&self) -> bool {
        self.overlay.get_untracked() == Overlay::None
            && self.frames.borrow().is_empty()
            && self.drag.get().is_none()
            && self.settling.get().is_none()
            && self.selected.get().is_none()
            && self.hint.get().is_none()
            && !self.save.borrow().game.over()
    }
    fn idle_wanted(&self) -> bool {
        !self.reduced_motion() && self.resting()
    }
    fn needs_frame(&self) -> bool {
        self.throbbing()
            || !self.frames.borrow().is_empty()
            || self.settling.get().is_some()
            || self.drag.get().is_some()
            || self.selected.get().is_some()
            || self.hint.get().is_some()
            // Keep the gesture's duplicate-tap guard advancing even after a reduced-motion
            // return has already settled; otherwise an idle board could suppress taps forever.
            || self.time.get() < self.suppress_tap_until.get()
            || self.save.borrow().game.over()
            || !self.sparks.borrow().is_empty()
            || self.idle_wanted()
            || self.idle.borrow().is_live()
            || self.shake.get() > 0.0
            || self.flash.get().0 > 0.0
    }
    /// Age the sparks, the shake and the flash. True while any of them was still showing, so the
    /// tick that retires the last one still repaints it away.
    fn step_fx(&self, dt: f64) -> bool {
        let live =
            !self.sparks.borrow().is_empty() || self.shake.get() > 0.0 || self.flash.get().0 > 0.0;
        self.sparks.borrow_mut().step(dt);
        let shake = self.shake.get() * (-9.0 * dt).exp();
        self.shake.set(if shake < 0.2 { 0.0 } else { shake });
        let (flash, tint) = self.flash.get();
        let flash = flash * (-6.0 * dt).exp();
        self.flash
            .set((if flash < 0.02 { 0.0 } else { flash }, tint));
        live
    }
    /// A burst frame starting: its sparks, shake and flash, and the cue whose haptic they match.
    fn burst(&self, f: &Frame) -> &'static chrome::Cue {
        let specials: Vec<Special> = f
            .cleared
            .iter()
            .filter_map(|&i| f.grid[i].map(|c| c.special))
            .filter(|&s| s != Special::Plain)
            .collect();
        let rainbow = specials.contains(&Special::Rainbow);
        if !self.reduced_motion() {
            let power = 1.0
                + 0.35 * f.chain.saturating_sub(1) as f64
                + if specials.is_empty() { 0.0 } else { 0.8 };
            let mut sparks = self.sparks.borrow_mut();
            for &i in &f.cleared {
                let Some(cv) = f.grid[i] else { continue };
                let (x, y) = cell_center(i);
                let color = self.tint(cv.color);
                sparks.burst(x, y, color, power);
                match cv.special {
                    Special::Row => sparks.beam(x, y, true, color),
                    Special::Column => sparks.beam(x, y, false, color),
                    Special::Wrapped => sparks.burst(x, y, Color::WHITE, power + 1.0),
                    Special::Rainbow => {
                        for k in 0..6 {
                            sparks.burst(x, y, self.tint(k), 0.8);
                        }
                    }
                    Special::Plain => {}
                }
            }
            let shake = if !specials.is_empty() {
                6.0
            } else if f.chain >= 3 {
                4.0
            } else if f.chain == 2 || f.cleared.len() >= 5 {
                2.0
            } else {
                0.0
            };
            self.shake
                .set(self.shake.get().max(shake * self.style().motion.shake));
            let flash = if rainbow {
                0.55
            } else if !specials.is_empty() {
                0.35
            } else if f.chain >= 3 {
                0.22
            } else {
                0.0
            };
            let flash = flash * self.style().motion.flash;
            if flash > 0.0 {
                self.flash.set((flash, Color::WHITE));
            }
        }
        let cues = &self.style().cues;
        if !specials.is_empty() {
            cues.magic
        } else if f.chain >= 3 {
            cues.surge
        } else if f.chain > 1 {
            cues.cascade
        } else {
            cues.bloom
        }
    }
    fn tick(&self, dt: f64) {
        if self.overlay.get_untracked() != Overlay::None {
            return;
        }
        self.time.set(self.time.get() + dt);
        let reduced = self.reduced_motion();
        let fx_live = self.step_fx(dt);
        let rest = !reduced && self.resting();
        self.calm.set(if rest { self.calm.get() + dt } else { 0.0 });
        let idle_live = {
            let mut idle = self.idle.borrow_mut();
            if self.calm.get() >= IDLE_AFTER {
                let save = self.save.borrow();
                let gems: Vec<fx::Resting> = (0..LEN)
                    .filter_map(|i| {
                        let cv = save.game.grid[i]?;
                        let (x, y) = cell_center(i);
                        Some(fx::Resting {
                            cell: i,
                            x,
                            y,
                            color: self.tint(cv.color),
                        })
                    })
                    .collect();
                idle.step(dt, Some(&gems), N as f64);
            } else {
                idle.step(dt, None, N as f64);
            }
            idle.is_live()
        };
        if !reduced && let Some(hold) = self.drag.get().filter(|h| h.moved) {
            let (x, y) = cell_center(hold.preview.from);
            let at = hold.preview.offset(hold.preview.from);
            if let Some(cv) = self.save.borrow().game.grid[hold.preview.from] {
                self.sparks
                    .borrow_mut()
                    .trail(x + at.x, y + at.y, self.tint(cv.color), 20.0 * dt);
            }
        }
        let duration = self.frames.borrow().front().map(|f| match f.phase {
            Phase::Swap | Phase::Return => 0.18,
            Phase::Burst => 0.28,
            Phase::Fall => 0.32,
            Phase::Shuffle => 0.4,
        });
        if let Some(duration) = duration {
            let t = self.elapsed.get() + dt;
            self.elapsed.set(t);
            if !reduced && let Some(f) = self.frames.borrow().front() {
                // Moving gems shed sparkles: a swap's pair brightly, a fall's many more lightly.
                let rate = if f.phase == Phase::Fall { 5.0 } else { 16.0 };
                let mut sparks = self.sparks.borrow_mut();
                for (x, y, color) in gliding(f, t) {
                    sparks.trail(x, y, self.tint(color), rate * dt);
                }
            }
            if t >= if reduced { 0.04 } else { duration } {
                let done = self.frames.borrow_mut().pop_front();
                self.settling.set(None);
                self.elapsed.set(0.0);
                let next = self.frames.borrow().front().map(|f| {
                    if f.phase == Phase::Burst {
                        Some(self.burst(f))
                    } else if f.phase == Phase::Shuffle {
                        if !reduced {
                            let mut sparks = self.sparks.borrow_mut();
                            for i in (0..LEN).filter(|&i| f.grid[i].is_some()) {
                                let (x, y) = cell_center(i);
                                sparks.trail(x, y, Color::WHITE, 0.6);
                            }
                        }
                        Some(&RIPPLE)
                    } else {
                        None
                    }
                });
                // Gems that just landed click down, unless a burst's own haptic fires this tick.
                if let Some(done) = done.filter(|d| d.phase == Phase::Fall) {
                    if !reduced {
                        let mut sparks = self.sparks.borrow_mut();
                        for &(_, to) in &done.motion {
                            let (x, y) = cell_center(to);
                            sparks.land(x, y);
                        }
                    }
                    if !matches!(next, Some(Some(_))) {
                        self.cue(&LAND);
                    }
                }
                if let Some(Some(c)) = next {
                    self.cue(c);
                }
            }
        }
        let returning = duration.is_none() && self.settling.get().is_some();
        if returning {
            self.elapsed.set(self.elapsed.get() + dt);
            if self.elapsed.get() >= 0.16 || self.reduced_motion() {
                self.settling.set(None);
            }
        }
        if self.frames.borrow().is_empty() && self.save.borrow().game.over() {
            self.show(Overlay::Result);
            self.cue(if self.save.borrow().game.won() {
                self.style().cues.victory
            } else {
                &cues::LETDOWN
            });
        }
        if duration.is_some()
            || returning
            || fx_live
            || idle_live
            || self.throbbing()
            || self.drag.get().is_some()
            || self.selected.get().is_some()
            || self.hint.get().is_some()
        {
            self.repaint.notify();
        }
    }
    fn cancel_hold(&self) {
        if self.drag.take().is_some() {
            self.selected.set(None);
            self.hint.set(None);
            self.repaint.notify();
        }
        // A partially animated committed turn still owns its start positions.
        if self.frames.borrow().is_empty() {
            self.settling.set(None);
        }
    }
    fn preview(&self) -> Option<Preview> {
        if let Some(hold) = self.drag.get() {
            return Some(hold.preview);
        }
        if self.frames.borrow().is_empty() {
            return self
                .settling
                .get()
                .map(|p| p.scaled((1.0 - self.elapsed.get() / 0.16).clamp(0.0, 1.0).powi(3)));
        }
        None
    }
    fn gesture(&self, e: Drag) {
        self.calm.set(0.0);
        if e.phase == DragPhase::Began {
            // A swipe may start while the last one's pieces are still settling home: that
            // snap-back is only the drawing catching up, so waiting for it dropped quick swipes.
            if self.overlay.get_untracked() != Overlay::None
                || !self.frames.borrow().is_empty()
                || self.save.borrow().game.over()
                || self.drag.get().is_some()
            {
                return;
            }
            // Native pan recognizers report Began after touch slop; recover the actual press.
            let start = Point::new(
                e.location.x - e.translation.x,
                e.location.y - e.translation.y,
            );
            // A press just outside the board, which a finger on an edge gem easily lands, takes
            // the nearest gem rather than nothing.
            let Some(from) = self.at(start).or_else(|| self.near(start)) else {
                return;
            };
            self.settling.set(None);
            if self.save.borrow().game.grid[from].is_none() {
                return;
            }
            self.drag.set(Some(Hold::new(from, start)));
            self.hint.set(None);
            self.cursor.set(from);
            self.cue(&PICK);
            if !self.reduced_motion()
                && let Some(cv) = self.save.borrow().game.grid[from]
            {
                let (x, y) = cell_center(from);
                self.sparks
                    .borrow_mut()
                    .trail(x, y, self.tint(cv.color), 6.0);
            }
        }
        let Some(mut hold) = self.drag.get() else {
            return;
        };
        let old = hold.preview.to;
        let (_, _, cell) = layout(self.size.get());
        hold.update(&self.save.borrow().game, e.location, cell);
        if hold.moved {
            self.selected.set(None);
        }
        if e.phase == DragPhase::Ended {
            self.drag.set(None);
            if hold.moved {
                // Some recognizers also report a tap after a pan that returns to its origin.
                self.suppress_tap_until.set(self.time.get() + 0.15);
                self.elapsed.set(0.0);
                if let Some((a, b)) = hold.release() {
                    self.swap(a, b);
                }
                self.settling.set(Some(hold.preview));
            }
        } else {
            self.drag.set(Some(hold));
            if let Some(to) = hold.preview.to.filter(|&to| Some(to) != old) {
                self.cue(&cues::TICK);
                if !self.reduced_motion()
                    && let Some(cv) = self.save.borrow().game.grid[to]
                {
                    let (x, y) = cell_center(to);
                    self.sparks
                        .borrow_mut()
                        .trail(x, y, self.tint(cv.color), 4.0);
                }
            }
        }
        self.repaint.notify();
    }
    /// A two-finger trackpad swipe (desktop): it picks up the gem under the pointer, moves it
    /// with the fingers, and drops it when they lift, exactly as a press-drag does. Only a swipe
    /// the platform brackets with Began and Ended counts, so a mouse wheel's lone ticks and the
    /// momentum that follows a lifted swipe move nothing. The deltas follow the fingers under
    /// the system's default (natural) scrolling.
    fn swipe(&self, p: Pan) {
        let (start, moved) = match p.phase {
            DragPhase::Began => (p.location, Point::new(0.0, 0.0)),
            _ => {
                let Some((start, moved)) = self.swipe.get() else {
                    return;
                };
                (start, Point::new(moved.x + p.delta.x, moved.y + p.delta.y))
            }
        };
        self.swipe
            .set((p.phase != DragPhase::Ended).then_some((start, moved)));
        self.gesture(Drag::new(
            p.phase,
            Point::new(start.x + moved.x, start.y + moved.y),
            moved,
        ));
    }
    /// The gem nearest `p` when it lies within half a cell outside the board's edge.
    fn near(&self, p: Point) -> Option<usize> {
        let (x, y, c) = layout(self.size.get());
        let side = c * N as f64;
        let margin = c / 2.0;
        if c <= 0.0
            || p.x < x - margin
            || p.y < y - margin
            || p.x >= x + side + margin
            || p.y >= y + side + margin
        {
            return None;
        }
        let inside = Point::new(p.x.clamp(x, x + side - 1e-6), p.y.clamp(y, y + side - 1e-6));
        self.at(inside)
    }
    fn at(&self, p: Point) -> Option<usize> {
        let (x, y, c) = layout(self.size.get());
        if c <= 0.0 || p.x < x || p.y < y || p.x >= x + c * N as f64 || p.y >= y + c * N as f64 {
            None
        } else {
            Some(((p.y - y) / c) as usize * N + ((p.x - x) / c) as usize)
        }
    }
}
pub fn matchthree_page() -> AnyPiece {
    let settings = gamekit::restore::<Settings>(SETTINGS).unwrap_or_default();
    let save = gamekit::restore::<Save>(SAVE)
        .and_then(Save::valid)
        .unwrap_or_else(|| Save::new(gamekit::seed()));
    let ui = Rc::new(Ui {
        save: RefCell::new(save),
        frames: RefCell::new(VecDeque::new()),
        elapsed: Cell::new(0.0),
        time: Cell::new(0.0),
        selected: Cell::new(None),
        cursor: Cell::new(0),
        hint: Cell::new(None),
        size: Cell::new(Size::ZERO),
        drag: Cell::new(None),
        settling: Cell::new(None),
        swipe: Cell::new(None),
        suppress_tap_until: Cell::new(0.0),
        overlay: Signal::new(Overlay::None),
        back: Cell::new(Overlay::None),
        repaint: Trigger::new(),
        focus: Signal::new(true),
        sounds: Signal::new(settings.shell.sounds),
        vibrations: Signal::new(settings.shell.vibrations),
        reduced: Signal::new(settings.reduced),
        theme: Signal::new(settings.theme),
        sparks: RefCell::new(fx::Sparks::new()),
        idle: RefCell::new(fx::Idle::new()),
        calm: Cell::new(0.0),
        shake: Cell::new(0.0),
        flash: Cell::new((0.0, Color::WHITE)),
    });
    gamekit::sounds(theme::SOUNDS);
    // A new theme starts its effects afresh: particles and ambience of its own kind.
    let u = ui.clone();
    Effect::new(move || {
        let motion = &u.theme.get().style().motion;
        let mut sparks = u.sparks.borrow_mut();
        sparks.clear();
        sparks.finish = motion.finish;
        u.idle.borrow_mut().set_ambience(motion.ambience);
        u.repaint.notify();
    });
    let u = ui.clone();
    gamekit::autosave(SAVE, move || u.save.borrow().clone());
    let u = ui.clone();
    gamekit::on_background(SAVE, move || {
        if u.overlay.get_untracked() == Overlay::None {
            u.show(Overlay::Pause);
        }
    });
    let u = ui.clone();
    Effect::new(move || {
        gamekit::save(
            SETTINGS,
            &Settings {
                shell: chrome::GameSettings {
                    sounds: u.sounds.get(),
                    vibrations: u.vibrations.get(),
                    instructions_shown: true,
                },
                reduced: u.reduced.get(),
                theme: u.theme.get(),
            },
        )
    });
    if !settings.shell.instructions_shown {
        ui.push(Overlay::Help);
    }
    let u = ui.clone();
    let header = chrome::game_header(
        crate::res::str::nav_matchthree(),
        id!(mt_pause),
        move || u.show(Overlay::Pause),
    );
    let mut stats = vec![];
    for (key, id, kind, color) in [
        (gamekit::res::str::gk_score(), id!(mt_score), 0, ACCENT),
        (crate::res::str::mt_moves(), id!(mt_moves), 1, Color::WHITE),
        (crate::res::str::mt_goals(), id!(mt_goal), 2, MINT),
    ] {
        let u = ui.clone();
        // The moves count carries its urgency: amber, then red and throbbing (`moves_color`).
        let (tint, pulse) = (ui.clone(), ui.clone());
        let color = move || {
            tint.repaint.track();
            if kind == 1 { tint.moves_color() } else { color }
        };
        let stat = chrome::info_stat(
            key,
            move || {
                u.repaint.track();
                let s = u.save.borrow();
                let g = &s.game;
                match kind {
                    0 => g.score.to_string(),
                    1 => g.moves.to_string(),
                    _ => {
                        let goals = g.goals();
                        let done = goals.iter().filter(|x| x.done()).count();
                        format!("{done} / {}", goals.len())
                    }
                }
            },
            color,
            id,
        );
        stats.push(
            Decorated::new(stat)
                .apply_if(kind == 1, |s| {
                    s.scale(move || {
                        pulse.repaint.track();
                        pulse.moves_scale()
                    })
                })
                .any(),
        );
    }
    let u = ui.clone();
    // What is still missing, in words. Once the score is reached but other goals are not, it
    // says so plainly, since the score alone does not win those levels.
    let to_go_ui = ui.clone();
    let to_go_tint = ui.clone();
    let to_go = label(move || {
        to_go_ui.repaint.track();
        still_needed(&to_go_ui.save.borrow().game).0
    })
    .font(Font::Caption)
    .bold()
    .color(move || {
        to_go_tint.repaint.track();
        still_needed(&to_go_tint.save.borrow().game).1
    })
    .align(TextAlign::Center)
    .id(id!(mt_to_go));
    let info = column((
        label(move || {
            u.repaint.track();
            let g = &u.save.borrow().game;
            format!(
                "{:02}  /  {}",
                g.level + 1,
                (STAGES[g.level].name)().format()
            )
        })
        .font(Font::Subheadline)
        .bold()
        .color(MINT)
        .id(id!(mt_level)),
        chrome::info_row(stats),
        goal_list(ui.clone(), |slot| id!(mt_goal_row, slot)),
        to_go,
    ))
    .spacing(6.0)
    .any();
    let (h, m, s, s2) = (ui.clone(), ui.clone(), ui.clone(), ui.clone());
    let footer = column((
        label(move || {
            s.repaint.track();
            if let Some(f) = s.frames.borrow().front() {
                if f.phase == Phase::Shuffle {
                    return crate::res::str::mt_shuffling().format();
                }
                if f.chain > 1 {
                    return crate::res::str::mt_cascade(f.chain as f64).format();
                }
                return crate::res::str::mt_matching().format();
            }
            let moves = s.save.borrow().game.moves;
            if urgency(moves) == Urgency::Low {
                return crate::res::str::mt_moves_low(moves as f64).format();
            }
            crate::res::str::mt_swap_hint().format()
        })
        .font(Font::Caption)
        .color({
            let s = s2.clone();
            move || {
                s.repaint.track();
                let moves = s.save.borrow().game.moves;
                if s.frames.borrow().is_empty() && urgency(moves) == Urgency::Low {
                    ALARM
                } else {
                    Color::hex(0xC2B3D5)
                }
            }
        })
        .id(id!(mt_status)),
        row((
            footer_button(crate::res::str::mt_hint(), id!(mt_hint), move || h.hint()),
            footer_button(crate::res::str::mt_levels(), id!(mt_map), move || {
                m.push(Overlay::Map)
            }),
        ))
        .spacing(Space::XL),
    ))
    .spacing(Space::S)
    .padding(Space::M)
    .any();
    let content = chrome::game_frame(header, Some(info), board(ui.clone()), Some(footer));
    let (u, v) = (ui.clone(), ui.clone());
    let clock = when(
        move || u.overlay.get() == Overlay::None,
        move || {
            let u = v.clone();
            let step = u.clone();
            gamekit::animation::clock(
                move || {
                    u.repaint.track();
                    u.overlay.get() == Overlay::None && u.needs_frame()
                },
                move |dt| step.tick(dt.as_secs_f64().min(0.1)),
            )
        },
    );
    zstack((content, overlays(ui), clock))
        .background(SURFACE)
        .any()
}
/// The line under the goals: what is still missing, and its color. Amber when the score is
/// reached but other goals are not, mint once everything is done.
fn still_needed(g: &Game) -> (String, Color) {
    let goals = g.goals();
    let missing: Vec<String> = goals
        .iter()
        .filter(|x| !x.done())
        .map(|x| {
            match x.kind {
                GoalKind::Score => crate::res::str::mt_need_points(x.left() as f64),
                GoalKind::Collect => crate::res::str::mt_need_circles(x.left() as f64),
                GoalKind::Frost => crate::res::str::mt_need_layers(x.left() as f64),
            }
            .format()
        })
        .collect();
    if missing.is_empty() {
        return (crate::res::str::mt_goals_complete().format(), MINT);
    }
    let list = missing.join(", ");
    if goals[0].done() {
        (
            crate::res::str::mt_score_not_enough(list.as_str()).format(),
            AMBER,
        )
    } else {
        (
            crate::res::str::mt_still_needed(list.as_str()).format(),
            Color::hex(0xD4C8E9),
        )
    }
}
/// The level's goals as a checklist, one row each (see [`goal_row`]). `row_id` keeps the ids of
/// the results card's copy apart from the one on the game screen.
fn goal_list(ui: Rc<Ui>, row_id: fn(usize) -> ElementId) -> AnyPiece {
    let rows: Vec<AnyPiece> = (0..3)
        .map(|slot| {
            let u = ui.clone();
            let shown = ui.clone();
            when(
                move || {
                    shown.repaint.track();
                    shown.save.borrow().game.goals().len() > slot
                },
                move || goal_row(u.clone(), slot, row_id),
            )
            .any()
        })
        .collect();
    column(rows).spacing(Space::XS).any()
}
/// One goal: its icon (checked off once done), its name, a bar filling toward it, and its
/// count, "1,450 / 1,600".
fn goal_row(ui: Rc<Ui>, slot: usize, row_id: fn(usize) -> ElementId) -> AnyPiece {
    let goal = {
        let ui = ui.clone();
        move || {
            ui.repaint.track();
            ui.save.borrow().game.goals().get(slot).copied()
        }
    };
    let (icon_goal, bar_goal, name_goal, count_goal, tint_goal) = (
        goal.clone(),
        goal.clone(),
        goal.clone(),
        goal.clone(),
        goal.clone(),
    );
    let theme = ui.clone();
    let icon = canvas(move |d, size| {
        let Some(goal) = icon_goal() else { return };
        let style = theme.theme.get().style();
        let (x, y) = (size.width / 2.0, size.height / 2.0);
        match goal.kind {
            GoalKind::Score => d.fill(star(x, y, 8.5, 5), chrome::GOLD),
            GoalKind::Collect => (style.piece)(d, Candy::plain(0), x, y, 7.5, fx::Look::default()),
            GoalKind::Frost => {
                let tile = Shape::RoundedRect(Rect::new(x - 8.0, y - 8.0, 16.0, 16.0), 4.0);
                d.fill(
                    tile.clone(),
                    LinearGradient::vertical(Color::hex(0xBDDDF3), Color::hex(0x8A6DBD)),
                );
                d.stroke(tile, Color::hex(0xDCEBFF), 1.0);
                d.fill(star(x, y, 4.5, 6), Color::WHITE.with_alpha(0.85));
            }
        }
        if goal.done() {
            // A check badge on the icon's corner.
            let (bx, by, r) = (x + 6.0, y + 6.0, 5.5);
            d.fill(ellipse(bx - r, by - r, r * 2.0, r * 2.0), MINT);
            d.stroke(
                Shape::Polygon(vec![
                    Point::new(bx - 2.6, by + 0.2),
                    Point::new(bx - 0.6, by + 2.2),
                    Point::new(bx + 2.8, by - 2.0),
                    Point::new(bx - 0.6, by + 2.2),
                ]),
                SURFACE,
                1.6,
            );
        }
    })
    // The goal's name and count beside it say what it is and how far along it is.
    .a11y(|a| a.decorative())
    .frame(22.0, 22.0);
    let name = label(move || {
        let key = match name_goal().map(|g| g.kind) {
            Some(GoalKind::Collect) => crate::res::str::mt_goal_collect_name(),
            Some(GoalKind::Frost) => crate::res::str::mt_goal_frost_name(),
            _ => crate::res::str::mt_goal_score_name(),
        };
        key.format()
    })
    .font(Font::Caption)
    .bold()
    .color(Color::hex(0xD4C8E9))
    .align(TextAlign::Leading)
    .width(86.0);
    let bar = canvas(move |d, size| {
        let Some(goal) = bar_goal() else { return };
        let (h, y) = (8.0, (size.height - 8.0) / 2.0);
        d.fill(
            Shape::RoundedRect(Rect::new(0.0, y, size.width, h), h / 2.0),
            Color::hex(0x392E50),
        );
        let p = goal.fraction();
        if goal.done() {
            d.fill(
                Shape::RoundedRect(Rect::new(-2.0, y - 2.0, size.width + 4.0, h + 4.0), h),
                MINT.with_alpha(0.25),
            );
            d.fill(
                Shape::RoundedRect(Rect::new(0.0, y, size.width, h), h / 2.0),
                MINT,
            );
        } else if p > 0.0 {
            let tint = match goal.kind {
                GoalKind::Score => LinearGradient::horizontal(ACCENT, MINT),
                GoalKind::Collect => {
                    LinearGradient::horizontal(Color::hex(0xB0344E), Color::hex(0xFF7A93))
                }
                GoalKind::Frost => {
                    LinearGradient::horizontal(Color::hex(0x8A6DBD), Color::hex(0xBDDDF3))
                }
            };
            d.fill(
                Shape::RoundedRect(Rect::new(0.0, y, (size.width * p).max(h), h), h / 2.0),
                tint,
            );
        }
    })
    .a11y(|a| a.decorative())
    .width(110.0)
    .height(12.0);
    let count = label(move || {
        let Some(goal) = count_goal() else {
            return String::new();
        };
        crate::res::str::mt_goal_count(crate::res::str::MtGoalCount {
            have: goal.have as f64,
            need: goal.need as f64,
        })
        .format()
    })
    .font(Font::Caption)
    .bold()
    .tabular()
    .color(move || {
        if tint_goal().is_some_and(|g| g.done()) {
            MINT
        } else {
            Color::WHITE
        }
    })
    .align(TextAlign::Trailing)
    .width(78.0)
    .id(row_id(slot));
    row((icon, name, bar, count))
        .spacing(Space::S)
        .align(VAlign::Center)
        .any()
}
/// A piece in words: its silhouette, which every theme keeps, and its special power.
fn spoken_candy(candy: Candy) -> String {
    let shape = match candy.color {
        0 => crate::res::str::mt_a11y_circle(),
        1 => crate::res::str::mt_a11y_diamond(),
        2 => crate::res::str::mt_a11y_star(),
        3 => crate::res::str::mt_a11y_square(),
        4 => crate::res::str::mt_a11y_oval(),
        _ => crate::res::str::mt_a11y_hexagon(),
    }
    .format();
    match candy.special {
        Special::Plain => shape,
        Special::Row => crate::res::str::mt_a11y_striped_row(shape.as_str()).format(),
        Special::Column => crate::res::str::mt_a11y_striped_column(shape.as_str()).format(),
        Special::Wrapped => crate::res::str::mt_a11y_burst(shape.as_str()).format(),
        Special::Rainbow => crate::res::str::mt_a11y_wildcard().format(),
    }
}
fn board(ui: Rc<Ui>) -> AnyPiece {
    let (d, t, g, k, s) = (ui.clone(), ui.clone(), ui.clone(), ui.clone(), ui.clone());
    let a = ui.clone();
    canvas(move |draw, size| {
        d.repaint.track();
        d.size.set(size);
        let save = d.save.borrow();
        let frames = d.frames.borrow();
        render(
            draw,
            size,
            &save.game,
            frames.front(),
            d.elapsed.get(),
            d.time.get(),
            d.selected.get(),
            Some(d.cursor.get()),
            d.hint.get(),
            d.reduced_motion(),
            d.preview(),
            d.settling.get(),
            &Effects {
                style: d.theme.get().style(),
                sparks: Some(&d.sparks.borrow()),
                idle: Some(&d.idle.borrow()),
                shake: d.shake.get(),
                flash: d.flash.get(),
            },
        );
    })
    .on_tap_at(move |p| {
        if t.time.get() < t.suppress_tap_until.get() {
            return;
        }
        if let Some(i) = t.at(p) {
            t.choose(i);
        }
    })
    .on_drag(move |e| g.gesture(e))
    .on_pan(move |p| s.swipe(p))
    .on_key(move |e| k.key(e.key))
    .focused(ui.focus)
    .a11y(move |a11y| {
        a11y.label(crate::res::str::mt_board_a11y())
            .value(move || a.spoken_cursor())
    })
    .id(id!(mt_board))
    .grow(Dimension::Both)
    .any()
}
fn layout(s: Size) -> (f64, f64, f64) {
    let side = (s.width.min(s.height) - 24.0).clamp(0.0, 560.0);
    (
        (s.width - side) / 2.0,
        (s.height - side) / 2.0,
        side / N as f64,
    )
}
fn ellipse(x: f64, y: f64, w: f64, h: f64) -> Shape {
    Shape::Ellipse(Rect::new(x, y, w, h))
}
fn star(x: f64, y: f64, r: f64, points: usize) -> Shape {
    Shape::Polygon(
        (0..points * 2)
            .map(|i| {
                let a =
                    i as f64 * std::f64::consts::PI / points as f64 - std::f64::consts::FRAC_PI_2;
                let r = if i % 2 == 0 { r } else { r * 0.48 };
                Point::new(x + a.cos() * r, y + a.sin() * r)
            })
            .collect(),
    )
}
/// One piece at `scale`, drawn the way the theme draws it.
#[allow(clippy::too_many_arguments)]
fn draw_piece(
    d: &mut Draw,
    style: &Style,
    c: Candy,
    x: f64,
    y: f64,
    s: f64,
    scale: f64,
    look: fx::Look,
) {
    let r = s * 0.36 * scale;
    if r >= 0.5 {
        (style.piece)(d, c, x, y, r, look);
    }
}
/// How the board is dressed and what it draws over the pieces: the theme, the live sparks, the
/// resting ambience, the shake and the flash.
struct Effects<'a> {
    style: &'a Style,
    sparks: Option<&'a fx::Sparks>,
    idle: Option<&'a fx::Idle>,
    shake: f64,
    flash: (f64, Color),
}
impl<'a> Effects<'a> {
    /// A still board in `style`: nothing flying, nothing shaking.
    fn still(style: &'a Style) -> Self {
        Self {
            style,
            sparks: None,
            idle: None,
            shake: 0.0,
            flash: (0.0, Color::WHITE),
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn render(
    d: &mut Draw,
    size: Size,
    g: &Game,
    frame: Option<&Frame>,
    elapsed: f64,
    time: f64,
    selected: Option<usize>,
    cursor: Option<usize>,
    hint: Option<(usize, usize)>,
    reduced: bool,
    preview: Option<Preview>,
    settling: Option<Preview>,
    fx: &Effects,
) {
    let (mut ox, mut oy, c) = layout(size);
    if c < 2.0 {
        return;
    }
    if fx.shake > 0.0 {
        ox += (time * 73.0).sin() * fx.shake;
        oy += (time * 61.0).cos() * fx.shake;
    }
    let side = c * N as f64;
    let (board, motion) = (&fx.style.board, &fx.style.motion);
    // A quiet board frame keeps attention on the moving pieces.
    let accent = Color::hex(board.edges[g.level]);
    d.fill(
        Shape::RoundedRect(
            Rect::new(ox - 8.0, oy - 8.0, side + 16.0, side + 16.0),
            20.0,
        ),
        board.frame,
    );
    d.stroke(
        Shape::RoundedRect(
            Rect::new(ox - 8.0, oy - 8.0, side + 16.0, side + 16.0),
            20.0,
        ),
        accent.with_alpha(0.45),
        1.0,
    );
    let (grid, frost) = frame.map_or((&g.grid, &g.frost), |f| (&f.grid, &f.frost));
    for (i, &ice) in frost.iter().enumerate() {
        let (x, y) = (ox + (i % N) as f64 * c, oy + (i / N) as f64 * c);
        if !active(g.level, i) {
            d.fill(
                ellipse(x + c * 0.47, y + c * 0.47, c * 0.06, c * 0.06),
                board.dot.with_alpha(0.2),
            );
            continue;
        }
        let tile = Shape::RoundedRect(Rect::new(x + 1.5, y + 1.5, c - 3.0, c - 3.0), c * 0.16);
        d.fill(tile.clone(), board.tiles[(i / N + i % N) % 2]);
        if ice > 0 {
            d.fill(
                tile.clone(),
                LinearGradient::vertical(
                    Color::hex(0xBDDDF3).with_alpha(0.48),
                    Color::hex(0x8A6DBD).with_alpha(0.48),
                ),
            );
            d.stroke(
                tile.clone(),
                Color::hex(0xDCEBFF).with_alpha(0.7),
                if ice == 2 { 3.0 } else { 1.0 },
            );
            for k in 0..ice {
                d.fill(
                    star(x + c * (0.2 + k as f64 * 0.6), y + c * 0.8, c * 0.09, 6),
                    Color::WHITE.with_alpha(0.6),
                );
            }
        }
        if selected == Some(i)
            || hint.is_some_and(|(a, b)| i == a || i == b)
            || preview.is_some_and(|p| p.from == i || p.to == Some(i))
        {
            d.stroke(
                tile.clone(),
                board.mark,
                if reduced {
                    2.5
                } else {
                    2.5 + motion.pulse * (time * motion.pulse_rate).sin()
                },
            );
            d.fill(tile.clone(), board.mark.with_alpha(0.12));
        } else if cursor == Some(i) {
            d.stroke(tile, board.cursor.with_alpha(0.6), 1.0);
        }
    }
    if let Some(idle) = fx.idle {
        idle.draw_back(d, ox, oy, c);
    }
    // The held gem paints last so it follows the finger above every neighbor.
    let held = preview.map(|p| p.from);
    for i in (0..LEN).filter(|&i| held != Some(i)).chain(held) {
        let Some(cv) = grid[i].as_ref() else { continue };
        let (mut x, mut y) = (
            ox + (i % N) as f64 * c + c / 2.0,
            oy + (i / N) as f64 * c + c / 2.0,
        );
        let mut scale = 1.0;
        // The quick play twinkle gives way to the idle starlight as it fades in.
        let (still, light) = fx
            .idle
            .map_or((0.0, 0.0), |idle| (idle.fade(), idle.light(i)));
        let mut look = fx::Look {
            glint: if reduced || !motion.twinkle {
                0.0
            } else {
                fx::twinkle(time, i) * (1.0 - still)
            },
            glow: 0.0,
            shine: light,
            time: if reduced { 0.0 } else { time },
            seed: i as f64,
        };
        if selected == Some(i) {
            look.glow = if reduced {
                0.7
            } else {
                0.7 + 0.3 * (time * motion.pulse_rate * 1.25).sin()
            };
        }
        if !reduced && let Some(f) = frame {
            match f.phase {
                Phase::Swap | Phase::Return | Phase::Fall => {
                    let dur = if f.phase == Phase::Fall { 0.32 } else { 0.18 };
                    let t = (elapsed / dur).clamp(0.0, 1.0);
                    let p = 1.0 - (1.0 - t).powi(3);
                    if let Some(&(from, _)) = f.motion.iter().find(|&&(_, to)| to == i) {
                        let (mut fx, mut fy) = if from >= LEN {
                            (x, y - c * (from - LEN) as f64)
                        } else {
                            (
                                ox + (from % N) as f64 * c + c / 2.0,
                                oy + (from / N) as f64 * c + c / 2.0,
                            )
                        };
                        if f.phase == Phase::Swap
                            && let Some(preview) = settling
                        {
                            let offset = preview.offset(from);
                            fx += offset.x * c;
                            fy += offset.y * c;
                        }
                        x = fx + (x - fx) * p;
                        y = fy + (y - fy) * p;
                        if f.phase == Phase::Fall {
                            scale = 1.0 + motion.bounce * (t * std::f64::consts::PI * 2.0).sin();
                        }
                    }
                }
                Phase::Burst => {
                    if f.cleared.contains(&i) {
                        let t = (elapsed / 0.28).clamp(0.0, 1.0);
                        // Swell and flare, then collapse into the flash (or, calmer, just sink
                        // away).
                        scale = (1.0 - t) * (1.0 + motion.swell * (t * std::f64::consts::PI).sin());
                        if motion.twinkle {
                            look.glint = 1.0 - t;
                        }
                        look.glow = 1.0 - t;
                        let bloom = c * (0.35 + 0.55 * t);
                        d.fill(
                            ellipse(x - bloom, y - bloom, bloom * 2.0, bloom * 2.0),
                            RadialGradient::centered(
                                Color::WHITE.with_alpha(motion.bloom * (1.0 - t)),
                                (fx.style.tint)(cv.color).with_alpha(0.0),
                            ),
                        );
                        if cv.special == Special::Row || cv.special == Special::Column {
                            let (a, b) = if cv.special == Special::Row {
                                (Point::new(ox, y), Point::new(ox + side, y))
                            } else {
                                (Point::new(x, oy), Point::new(x, oy + side))
                            };
                            d.stroke(
                                Shape::Line(a, b),
                                (fx.style.tint)(cv.color)
                                    .with_alpha(0.7 * motion.bloom * (1.0 - t)),
                                c * 0.34 * (1.0 - t),
                            );
                            d.stroke(
                                Shape::Line(a, b),
                                Color::WHITE.with_alpha(1.2 * motion.bloom * (1.0 - t)),
                                c * 0.12 * (1.0 - t),
                            );
                        }
                    }
                }
                Phase::Shuffle => scale = (elapsed / 0.4).clamp(0.1, 1.0),
            }
        }
        if let Some(preview) = preview {
            let offset = preview.offset(i);
            x += offset.x * c;
            y += offset.y * c;
            if i == preview.from {
                scale = 1.1;
                look.glow = 1.0;
                if motion.twinkle {
                    look.glint = look.glint.max(0.6 + 0.4 * (time * 7.0).sin().abs());
                }
            }
        }
        d.clipped(
            Shape::RoundedRect(Rect::new(ox, oy, side, side), 12.0),
            |d| draw_piece(d, fx.style, *cv, x, y, c, scale, look),
        );
    }
    if fx.flash.0 > 0.0 {
        d.fill(
            Shape::RoundedRect(
                Rect::new(ox - 8.0, oy - 8.0, side + 16.0, side + 16.0),
                20.0,
            ),
            fx.flash.1.with_alpha(0.4 * fx.flash.0),
        );
    }
    if let Some(idle) = fx.idle {
        idle.draw(d, ox, oy, c);
    }
    if let Some(sparks) = fx.sparks {
        sparks.draw(d, ox, oy, c);
    }
    if let Some(f) = frame
        && f.phase == Phase::Burst
    {
        let at = Point::new(size.width / 2.0, oy + side * 0.42 - elapsed * 20.0);
        let text = format!("+{}", f.points);
        // The score punches in, bigger and warmer the longer the chain.
        let t = (elapsed / 0.28).clamp(0.0, 1.0);
        let pop = if reduced {
            1.0
        } else {
            1.0 + motion.pop * (1.0 - t).powi(2)
        };
        let size_pt = c * 0.65 * (1.0 + 0.15 * f.chain.saturating_sub(1) as f64).min(1.6) * pop;
        let ink = board.ink[f.chain.clamp(1, 3) as usize - 1];
        d.text(
            &text,
            Point::new(at.x + 1.0, at.y + 2.0),
            TextStyle {
                size: size_pt,
                color: SURFACE.into(),
                anchor: TextAnchor::CENTERED,
                font: chrome::canvas_font(FontWeight::Black),
            },
        );
        d.text(
            &text,
            at,
            TextStyle {
                size: size_pt,
                color: ink.into(),
                anchor: TextAnchor::CENTERED,
                font: chrome::canvas_font(FontWeight::Black),
            },
        );
    }
}
fn overlays(ui: Rc<Ui>) -> AnyPiece {
    let (u, v) = (ui.clone(), ui.clone());
    let scrim = when(move || u.overlay.get() != Overlay::None, chrome::scrim);
    let cards = switch(
        move || v.overlay.get(),
        move |kind| (*kind != Overlay::None).then(|| card(ui.clone(), *kind)),
    );
    zstack((scrim, cards)).any()
}
fn footer_button(title: LocalizedText, id: ElementId, action: impl Fn() + 'static) -> AnyPiece {
    let name = title.clone();
    // A one-line label hugs its text, so the column centers it in the button's minimum width.
    column((label(title)
        .font(Font::Headline)
        .color(Color::WHITE)
        .padding(10.0),))
    .min_width(90.0)
    .background(Color::hex(0x343047))
    .corner_radius(10.0)
    .on_tap(action)
    .a11y(move |a| a.label(name).role(Role::Button))
    .id(id)
    .any()
}

/// Explicit control colors keep their contrast in native light and dark appearances.
fn menu_button(
    title: LocalizedText,
    tint: Color,
    id: ElementId,
    action: impl Fn() + 'static,
) -> AnyPiece {
    let name = title.clone();
    label(title)
        .font(Font::Headline)
        .bold()
        .color(Color::WHITE)
        .align(TextAlign::Center)
        .padding(Space::M)
        .grow(Dimension::Width)
        .max_width(260.0)
        .background(tint.with_alpha(0.3))
        .corner_radius(14.0)
        .on_tap(action)
        .a11y(move |a| a.label(name).role(Role::Button))
        .id(id)
        .any()
}
fn card(ui: Rc<Ui>, kind: Overlay) -> AnyPiece {
    if kind == Overlay::Help {
        return chrome::instructions_card(
            crate::res::str::nav_matchthree(),
            vec![
                Help::Para(crate::res::str::mt_help_swap()),
                Help::Heading(crate::res::str::mt_help_special_title()),
                Help::Para(crate::res::str::mt_help_special()),
                Help::Para(crate::res::str::mt_help_combo()),
                Help::Heading(crate::res::str::mt_levels()),
                Help::Para(crate::res::str::mt_help_goals()),
                Help::Para(crate::res::str::mt_help_keys()),
            ],
            id!(mt_help_done),
            move || ui.show(ui.back.get()),
        )
        .id(id!(mt_help))
        .any();
    }
    let mut items = vec![];
    let nav = |title: day_localization_ui::LocalizedText, id: ElementId, o: Overlay| {
        let u = ui.clone();
        menu_button(title, chrome::INDIGO, id, move || u.push(o))
    };
    match kind {
        Overlay::Pause => {
            items.push(chrome::card_title(
                crate::res::str::nav_matchthree(),
                ACCENT,
            ));
            let u = ui.clone();
            items.push(menu_button(
                gamekit::res::str::gk_resume(),
                chrome::GREEN,
                id!(mt_resume),
                move || u.show(Overlay::None),
            ));
            items.push(nav(
                crate::res::str::mt_levels(),
                id!(mt_levels),
                Overlay::Map,
            ));
            let u = ui.clone();
            items.push(menu_button(
                crate::res::str::mt_retry(),
                chrome::AMBER,
                id!(mt_restart),
                move || {
                    let level = u.save.borrow().game.level;
                    u.start(level);
                },
            ));
            items.push(nav(
                gamekit::res::str::gk_settings(),
                id!(mt_settings),
                Overlay::Settings,
            ));
            items.push(nav(
                gamekit::res::str::gk_instructions(),
                id!(mt_instructions),
                Overlay::Help,
            ));
            items.push(menu_button(
                gamekit::res::str::gk_close(),
                chrome::RED,
                id!(mt_close),
                gamekit::close,
            ));
        }
        Overlay::Map => {
            items.push(chrome::card_title(crate::res::str::mt_levels(), ACCENT));
            items.push(
                label(crate::res::str::mt_map_intro())
                    .font(Font::Caption)
                    .color(chrome::TEXT_DIM)
                    .any(),
            );
            for (i, stage) in STAGES.iter().enumerate() {
                let s = ui.save.borrow();
                let unlocked = s.unlocked(i);
                let stars = s.stars[i];
                drop(s);
                let title = format!("{:02}  {}", i + 1, (stage.name)().format());
                let detail = if unlocked {
                    if stars == 0 {
                        "◇  ◇  ◇".into()
                    } else {
                        "★".repeat(stars as usize)
                    }
                } else {
                    crate::res::str::mt_locked().format()
                };
                let u = ui.clone();
                items.push(
                    row((
                        label(title)
                            .bold()
                            .color(if unlocked {
                                Color::WHITE
                            } else {
                                chrome::TEXT_DIM
                            })
                            .grow(Dimension::Width),
                        label(detail).font(Font::Caption).color(if unlocked {
                            chrome::GOLD
                        } else {
                            chrome::TEXT_DIM
                        }),
                    ))
                    .spacing(Space::S)
                    .padding(10.0)
                    .background(Color::hex(PALETTE[i]).with_alpha(if unlocked {
                        0.18
                    } else {
                        0.06
                    }))
                    .corner_radius(12.0)
                    .on_tap(move || u.start(i))
                    .a11y(move |a| {
                        // The stars and the lock are drawn as glyphs: say them in words.
                        a.label((stage.name)())
                            .role(Role::Button)
                            .value(if unlocked {
                                crate::res::str::mt_stars_a11y(f64::from(stars))
                            } else {
                                crate::res::str::mt_locked()
                            })
                    })
                    .id(id!(mt_stage, i + 1))
                    .grow(Dimension::Width)
                    .max_width(260.0)
                    .any(),
                );
            }
            let u = ui.clone();
            items.push(menu_button(
                gamekit::res::str::gk_done(),
                chrome::GREEN,
                id!(mt_map_done),
                move || u.show(u.back.get()),
            ));
        }
        Overlay::Settings => {
            items.push(chrome::card_title(
                gamekit::res::str::gk_settings(),
                Color::WHITE,
            ));
            items.push(chrome::setting_row(
                gamekit::res::str::gk_sounds(),
                toggle(ui.sounds).id(id!(mt_sounds)).any(),
            ));
            items.push(chrome::setting_row(
                gamekit::res::str::gk_vibrations(),
                toggle(ui.vibrations).id(id!(mt_vibrations)).any(),
            ));
            items.push(chrome::setting_row(
                crate::res::str::mt_reduced(),
                toggle(ui.reduced).id(id!(mt_reduced)).any(),
            ));
            items.push(chrome::setting_row(
                crate::res::str::mt_theme(),
                picker(ui.theme, THEMES.map(|t| (t, (t.style().name)())))
                    .menu()
                    .id(id!(mt_theme))
                    .any(),
            ));
            let u = ui.clone();
            items.push(menu_button(
                gamekit::res::str::gk_done(),
                chrome::GREEN,
                id!(mt_settings_done),
                move || u.show(u.back.get()),
            ));
        }
        Overlay::Result => {
            let s = ui.save.borrow();
            let g = &s.game;
            let won = g.won();
            let level = g.level;
            let stars = g.stars();
            items.push(chrome::card_title(
                if won {
                    if level == LEVELS - 1 {
                        crate::res::str::mt_complete()
                    } else {
                        crate::res::str::mt_win()
                    }
                } else {
                    crate::res::str::mt_out()
                },
                if won { ACCENT } else { Color::WHITE },
            ));
            if won {
                items.push(celebration(ui.reduced_motion()));
            }
            items.push(
                label(if won {
                    "★".repeat(stars as usize)
                } else {
                    "◇  ◇  ◇".to_string()
                })
                .font(Font::LargeTitle)
                .color(chrome::GOLD)
                .id(id!(mt_stars))
                .any(),
            );
            items.push(chrome::stat(
                gamekit::res::str::gk_score(),
                g.score.to_string(),
                Font::LargeTitle,
                MINT,
                id!(mt_final_score),
            ));
            items.push(
                label(if won {
                    if level == LEVELS - 1 {
                        crate::res::str::mt_complete_detail()
                    } else {
                        crate::res::str::mt_win_detail()
                    }
                } else {
                    crate::res::str::mt_retry_detail()
                })
                .color(chrome::TEXT_DIM)
                .align(TextAlign::Center)
                .any(),
            );
            if !won {
                // What was missing, so a lost level with a high score explains itself.
                items.push(goal_list(ui.clone(), |slot| id!(mt_result_goal_row, slot)));
            }
            if won && level + 1 < LEVELS {
                let u = ui.clone();
                items.push(menu_button(
                    crate::res::str::mt_next(),
                    chrome::GREEN,
                    id!(mt_next),
                    move || u.start(level + 1),
                ));
            }
            let u = ui.clone();
            items.push(menu_button(
                crate::res::str::mt_retry(),
                chrome::INDIGO,
                id!(mt_play_again),
                move || u.start(level),
            ));
            items.push(nav(
                crate::res::str::mt_levels(),
                id!(mt_result_map),
                Overlay::Map,
            ));
        }
        _ => {}
    }
    let id = match kind {
        Overlay::Pause => id!(mt_pause_card),
        Overlay::Map => id!(mt_levels_card),
        Overlay::Settings => id!(mt_settings_card),
        _ => id!(mt_result),
    };
    chrome::card(column(items).spacing(Space::M).align(HAlign::Center))
        .id(id)
        .any()
}
fn celebration(reduced: bool) -> AnyPiece {
    let time = Signal::new(0.0_f64);
    let art = canvas(move |d, size| {
        let t = time.get();
        let x = size.width / 2.0;
        let y = size.height / 2.0;
        d.fill(
            ellipse(x - 54.0, y - 54.0, 108.0, 108.0),
            RadialGradient::centered(chrome::GOLD.with_alpha(0.4), SURFACE.with_alpha(0.0)),
        );
        for i in 0..30 {
            let k = i as f64;
            let px = (k * 61.7) % size.width;
            let py = if reduced {
                (k * 37.3) % size.height
            } else {
                (k * 37.3 + t * (15.0 + (i % 5) as f64 * 8.0)) % size.height
            };
            d.fill(
                star(px, py, 2.5 + (i % 3) as f64, 4),
                Color::hex(PALETTE[i % 6]).with_alpha(0.65),
            );
        }
        d.fill(star(x, y + 3.0, 43.0, 5), Color::hex(0xBD651E));
        d.fill(
            star(x, y, 43.0, 5),
            LinearGradient::vertical(Color::hex(0xFFF4B8), chrome::GOLD),
        );
        d.fill(
            star(x - 9.0, y - 12.0, 8.0, 4),
            Color::WHITE.with_alpha(0.8),
        );
    })
    .grow(Dimension::Width)
    .max_width(270.0)
    .height(108.0);
    zstack((
        art,
        when(
            move || !reduced,
            move || {
                gamekit::animation::clock(
                    || true,
                    move |dt| time.set(time.get_untracked() + dt.as_secs_f64().min(0.1)),
                )
            },
        ),
    ))
    .any()
}
pub fn matchthree_preview() -> AnyPiece {
    let mut g = Game::new(0, 15);
    for (cell, special) in [
        (16, Special::Row),
        (24, Special::Rainbow),
        (32, Special::Wrapped),
    ] {
        g.grid[cell]
            .as_mut()
            .expect("level 0 fills every cell with a candy")
            .special = special;
    }
    // The thumbnail is the game's icon: always the default theme.
    let style = Theme::default().style();
    canvas(move |d, size| {
        render(
            d,
            size,
            &g,
            None,
            0.0,
            0.0,
            None,
            None,
            None,
            true,
            None,
            None,
            &Effects::still(style),
        )
    })
    .background(SURFACE)
    .any()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The count reads as plenty down to the three-star line, few down to the two-star line, and
    /// low (red, throbbing, announced) for the last five; an empty count is the results card's.
    #[test]
    fn the_moves_count_grows_more_urgent_as_it_runs_out() {
        assert_eq!(urgency(22), Urgency::Plenty);
        assert_eq!(urgency(11), Urgency::Plenty);
        assert_eq!(urgency(10), Urgency::Few);
        assert_eq!(urgency(6), Urgency::Few);
        assert_eq!(urgency(5), Urgency::Low);
        assert_eq!(urgency(1), Urgency::Low);
        assert_eq!(urgency(0), Urgency::Plenty);
    }
}
