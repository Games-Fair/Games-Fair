// SPDX-License-Identifier: GPL-2.0-or-later
day_localization_ui::locales!();

use day_localization_ui::LocalizedText;
use day_pieces::prelude::*;
use day_spec::Key;
use day_spec::{Touch, TouchPhase};
use gamekit::chrome::{self, Help};
use gamekit::multiplayer::{self as party_ui, PlayerState};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};
mod model;
mod presentation;
mod rolling;
mod sound;
use model::{BALL_R, Game, GuidePoint, HEIGHT, PlacementArea, Vec2, WIDTH};
pub use sound::CLIPS as SOUNDS;
pub const SURFACE: Color = Color::hex(0x292139);
use gamekit::art::{self as party_art, COLORS};
#[derive(Clone, Copy, PartialEq)]
enum Overlay {
    None,
    Pause,
    Help,
    Settings,
    Result,
}
#[derive(Clone, Copy)]
enum Gesture {
    Aim { start: Vec2 },
    Place,
}
#[derive(Clone, Copy)]
struct Contact {
    id: u64,
    pos: Vec2,
    gesture: Gesture,
}
struct Ui {
    game: RefCell<Game>,
    overlay: Signal<Overlay>,
    back: Cell<Overlay>,
    repaint: Trigger,
    focus: Signal<bool>,
    size: Cell<Size>,
    players: Signal<usize>,
    sounds: Signal<bool>,
    vibrations: Signal<bool>,
    controls: Cell<[Option<Vec2>; 4]>,
    contacts: RefCell<HashMap<u64, usize>>,
    keys: Cell<[[bool; 4]; 4]>,
    contact: Cell<Option<Contact>>,
    finish_age: Cell<f64>,
    sound_wait: Cell<[f64; 2]>,
    drops: RefCell<Vec<presentation::Drop>>,
}
impl Ui {
    fn reset_input(&self) {
        self.controls.set([None; 4]);
        self.contacts.borrow_mut().clear();
        self.keys.set([[false; 4]; 4]);
        self.contact.set(None);
    }
    fn show(&self, overlay: Overlay) {
        self.reset_input();
        self.overlay.set(overlay);
        self.focus.set(overlay == Overlay::None);
        self.repaint.notify();
    }
    fn push(&self, overlay: Overlay) {
        self.back.set(self.overlay.get_untracked());
        self.show(overlay);
    }
    fn pause(&self) {
        if self.overlay.get_untracked() == Overlay::None {
            self.show(Overlay::Pause);
        }
    }
    fn start(&self) {
        let wins = if self.overlay.get_untracked() == Overlay::Result {
            self.game.borrow().round_wins
        } else {
            [0; 4]
        };
        *self.game.borrow_mut() = Game::new(self.players.get_untracked());
        self.game.borrow_mut().round_wins = wins;
        self.finish_age.set(0.0);
        self.drops.borrow_mut().clear();
        self.sound_wait.set([0.0; 2]);
        self.show(Overlay::None);
    }
    fn player(&self, i: usize) -> LocalizedText {
        if i >= self.game.borrow().humans {
            gamekit::res::str::party_computer()
        } else {
            gamekit::res::str::party_player((i + 1) as f64)
        }
    }
    fn outcome(&self) -> LocalizedText {
        let winners = self.game.borrow().winners();
        if winners.len() == 1 {
            gamekit::res::str::party_wins(self.player(winners[0]).format())
        } else {
            gamekit::res::str::party_draw()
        }
    }
    fn active_player(&self) -> Option<usize> {
        self.repaint.track();
        let g = self.game.borrow();
        (!g.finished).then_some(g.turn)
    }
    fn status(&self) -> String {
        self.repaint.track();
        let g = self.game.borrow();
        if g.finished {
            self.outcome().format()
        } else if g.countdown > 0.0 {
            gamekit::res::str::arena_countdown(g.countdown.ceil()).format()
        } else if g.moving || !self.drops.borrow().is_empty() {
            gamekit::res::str::party_status_detail(gamekit::res::str::PartyStatusDetail {
                status: gamekit::res::str::party_turn(self.player(g.turn).format()).format(),
                detail: crate::res::str::arena_rolling().format(),
            })
            .format()
        } else if let Some(area) = g.placement_area()
            && !g.computer_turn()
        {
            if !g.balls[0].pocketed {
                res::str::arena_pool_reposition().format()
            } else if area == PlacementArea::BehindHeadString {
                res::str::arena_pool_place_break().format()
            } else {
                res::str::arena_pool_place().format()
            }
        } else if !g.computer_turn() && near_rail(g.balls[0].pos) {
            res::str::arena_pool_rail_hint().format()
        } else {
            gamekit::res::str::party_turn(self.player(g.turn).format()).format()
        }
    }
    fn cue(&self, speed: f64) {
        sound::play(self.sounds.get_untracked(), sound::Contact::Cue, speed);
        chrome::haptic_pattern(
            self.vibrations.get_untracked(),
            party_ui::impact_pattern(speed),
        );
    }
    fn touches(&self, touches: &[Touch]) {
        if self.overlay.get_untracked() != Overlay::None || !self.drops.borrow().is_empty() {
            return;
        }
        let (ox, oy, scale) = layout(self.size.get());
        if scale <= 0.0 {
            return;
        }
        let mut game = self.game.borrow_mut();
        if game.moving || game.finished || game.countdown > 0.0 || game.computer_turn() {
            self.contact.set(None);
            return;
        }
        for t in touches {
            let pos = Vec2::new((t.location.x - ox) / scale, (t.location.y - oy) / scale);
            match (t.phase, self.contact.get()) {
                (TouchPhase::Began, None) => {
                    let gesture = if !game.balls[0].pocketed {
                        Gesture::Aim { start: pos }
                    } else if game.placement_area().is_some() {
                        Gesture::Place
                    } else {
                        continue;
                    };
                    self.contact.set(Some(Contact {
                        id: t.id,
                        pos,
                        gesture,
                    }));
                }
                (TouchPhase::Moved | TouchPhase::Stationary, Some(contact))
                    if contact.id == t.id =>
                {
                    self.contact.set(Some(Contact { pos, ..contact }));
                }
                (TouchPhase::Ended, Some(contact)) if contact.id == t.id => {
                    self.contact.set(None);
                    match contact.gesture {
                        Gesture::Place => {
                            game.place_cue(pos);
                        }
                        Gesture::Aim { start } => {
                            if game.shoot(start - pos) {
                                self.cue(game.cue_impact);
                            } else if game.placement_area().is_some() {
                                game.place_cue(pos);
                            }
                        }
                    }
                }
                (TouchPhase::Cancelled, Some(contact)) if contact.id == t.id => {
                    self.contact.set(None)
                }
                _ => {}
            }
        }
        drop(game);
        self.repaint.notify();
    }
    fn key(&self, key: Key, down: bool) {
        if down && key == Key::Escape {
            if self.overlay.get_untracked() == Overlay::Pause {
                self.show(Overlay::None);
            } else {
                self.pause();
            }
        }
    }
}
pub fn pool_page(players: usize) -> AnyPiece {
    gamekit::sounds(sound::CLIPS);
    let settings = gamekit::restore::<chrome::GameSettings>("pool.settings").unwrap_or_default();
    let saved = gamekit::restore::<Game>("pool.v1")
        .filter(|g| g.valid() && g.humans == players.clamp(1, 2));
    let initial = if !settings.instructions_shown {
        Overlay::Help
    } else if saved.as_ref().is_some_and(|g| g.finished) {
        Overlay::Result
    } else {
        Overlay::Pause
    };
    let fresh = saved.is_none();
    let initial = if fresh && settings.instructions_shown {
        Overlay::None
    } else {
        initial
    };
    let after_help = if fresh {
        Overlay::None
    } else if saved.as_ref().is_some_and(|g| g.finished) {
        Overlay::Result
    } else {
        Overlay::Pause
    };
    let mut game = saved.unwrap_or_else(|| Game::new(players));
    game.record_result();
    let ui = Rc::new(Ui {
        players: Signal::new(game.humans),
        game: RefCell::new(game),
        overlay: Signal::new(initial),
        back: Cell::new(after_help),
        repaint: Trigger::new(),
        focus: Signal::new(false),
        size: Cell::new(Size::ZERO),
        sounds: Signal::new(settings.sounds),
        vibrations: Signal::new(settings.vibrations),
        controls: Cell::new([None; 4]),
        contacts: RefCell::new(HashMap::new()),
        keys: Cell::new([[false; 4]; 4]),
        contact: Cell::new(None),
        finish_age: Cell::new(0.0),
        sound_wait: Cell::new([0.0; 2]),
        drops: RefCell::new(Vec::new()),
    });
    gamekit::autosave("pool.v1", {
        let u = ui.clone();
        move || u.game.borrow().clone()
    });
    gamekit::on_background("pool.v1", {
        let u = ui.clone();
        move || u.pause()
    });
    Effect::new({
        let u = ui.clone();
        move || {
            gamekit::save(
                "pool.settings",
                &chrome::GameSettings {
                    sounds: u.sounds.get(),
                    vibrations: u.vibrations.get(),
                    instructions_shown: true,
                },
            )
        }
    });
    let u = ui.clone();
    let s = ui.clone();
    let title_tint = ui.clone();
    let status_tint = ui.clone();
    let content = chrome::game_frame(
        party_ui::header(
            crate::res::str::nav_pool(),
            id!(pool_pause),
            move || u.pause(),
            move || title_tint.active_player(),
        ),
        Some(
            column((
                label(move || s.status())
                    .font(Font::Subheadline)
                    .bold()
                    .color(move || {
                        status_tint
                            .active_player()
                            .map_or(Color::WHITE, |i| COLORS[i])
                    })
                    .align(TextAlign::Center)
                    .id(id!(pool_status)),
                scores(ui.clone()),
            ))
            .spacing(2.0)
            .padding(Insets::horizontal(6.0))
            .grow(Dimension::Width)
            .any(),
        ),
        board(ui.clone()),
        None,
    );
    let u = ui.clone();
    let step = ui.clone();
    let clock = gamekit::animation::clock(
        move || {
            u.repaint.track();
            u.overlay.get() == Overlay::None
                && (u.game.borrow().needs_clock()
                    || u.game.borrow().finished
                    || !u.drops.borrow().is_empty())
        },
        move |dt| {
            let delta = dt.as_secs_f64().min(0.1);
            // Pause freezes both the physics and the drop; landing feedback fires once on resume.
            let mut landed = None;
            step.drops.borrow_mut().retain_mut(|drop| {
                let old = drop.age;
                drop.age += delta;
                if old < presentation::LAND_AT
                    && drop.age >= presentation::LAND_AT
                    && (drop.event.ball == 0 || landed.is_none())
                {
                    landed = Some(if drop.event.ball == 0 {
                        chrome::cues::WARNING_BEAT
                    } else {
                        chrome::cues::MEDIUM_BEAT
                    });
                }
                drop.alive()
            });
            if let Some(pulse) = landed {
                chrome::haptic_pattern(step.vibrations.get_untracked(), pulse);
            }
            step.game.borrow_mut().tick(delta, step.controls.get());
            step.game.borrow_mut().record_result();
            let events = std::mem::take(&mut step.game.borrow_mut().pocket_events);
            if !events.is_empty() {
                // A shared drop sound keeps a simultaneous multi-pot from clipping the mix.
                chrome::sound(
                    step.sounds.get_untracked(),
                    &game_resources::res::assets::sounds::pool::pocket_wav,
                    0.75,
                );
                step.drops
                    .borrow_mut()
                    .extend(events.into_iter().map(presentation::Drop::new));
            }
            let g = step.game.borrow();
            if g.cue_impact > 0.0 {
                step.cue(g.cue_impact);
            }
            let mut waits = step.sound_wait.get().map(|t| (t - delta).max(0.0));
            let mut pulse = 0.0_f64;
            for (i, (kind, speed)) in [
                (sound::Contact::Ball, g.ball_impact),
                (sound::Contact::Cushion, g.cushion_impact),
            ]
            .into_iter()
            .enumerate()
            {
                if speed > 8.0 && waits[i] <= 0.0 {
                    sound::play(step.sounds.get_untracked(), kind, speed);
                    pulse = pulse.max(speed);
                    waits[i] = if i == 0 { 0.035 } else { 0.055 };
                }
            }
            step.sound_wait.set(waits);
            if pulse > 30.0 && landed.is_none() {
                chrome::haptic_pattern(
                    step.vibrations.get_untracked(),
                    party_ui::impact_pattern(pulse),
                );
            }
            if g.finished {
                let age = step.finish_age.get() + delta;
                step.finish_age.set(age);
                if age >= 1.3 {
                    chrome::sound(
                        step.sounds.get_untracked(),
                        &game_resources::res::assets::sounds::shared::success_wav,
                        0.75,
                    );
                    chrome::haptic_pattern(
                        step.vibrations.get_untracked(),
                        chrome::cues::SUCCESS_BEAT,
                    );
                    step.show(Overlay::Result);
                }
            }
            drop(g);
            step.repaint.notify();
        },
    );
    let u = ui.clone();
    let v = ui.clone();
    zstack((
        content,
        clock,
        when(move || u.overlay.get() != Overlay::None, chrome::scrim),
        switch(
            move || v.overlay.get(),
            move |o| (*o != Overlay::None).then(|| card(ui.clone(), *o)),
        ),
    ))
    .background(SURFACE)
    .any()
}
fn near_rail(cue: Vec2) -> bool {
    cue.x.min(WIDTH - cue.x).min(cue.y).min(HEIGHT - cue.y) < 4.0 * BALL_R
}

fn score_ball(player: usize, score: u32) -> AnyPiece {
    let (number, description) = if score >= 7 {
        (8, res::str::arena_pool_eight())
    } else if player == 0 {
        (3, res::str::arena_pool_solids())
    } else {
        (10, res::str::arena_pool_stripes())
    };
    let mut orientation = rolling::Rotation::default();
    if number != 8 {
        // Show the group's pattern side-on; any remaining ball of this type is a legal target.
        orientation.roll(BALL_R * std::f64::consts::FRAC_PI_2, 0.0);
    }
    canvas(move |d, size| {
        let center = Vec2::new(size.width / 2.0, size.height / 2.0);
        presentation::ball(
            d,
            center,
            size.width.min(size.height) / 2.0 - 1.0,
            number,
            orientation,
            0.0,
            false,
        );
    })
    .frame(27.0, 27.0)
    .a11y(move |a| a.label(description))
    .any()
}

fn scores(ui: Rc<Ui>) -> AnyPiece {
    let u = ui.clone();
    switch(
        move || {
            u.repaint.track();
            let g = u.game.borrow();
            (g.count, g.scores, g.turn, g.finished, g.winners())
        },
        move |&(count, score, turn, finished, ref winners)| {
            row((0..count)
                .map(|i| {
                    let state = if finished {
                        if winners.len() == 1 && winners[0] == i {
                            PlayerState::Winner
                        } else {
                            PlayerState::Finished
                        }
                    } else if i == turn {
                        PlayerState::Turn
                    } else {
                        PlayerState::Waiting
                    };
                    party_ui::player_card(
                        ui.player(i),
                        i,
                        state,
                        Some(score[i] as f64 / 7.0),
                        |ink| {
                            let ball = score_ball(i, score[i]);
                            let value = party_ui::score_readout(
                                gamekit::res::str::party_count(score[i] as f64),
                                gamekit::res::str::party_count(8.0),
                                ink,
                            )
                            .width(20.0)
                            .any();
                            let pair = if i == 0 { [ball, value] } else { [value, ball] };
                            row(pair).spacing(5.0).any()
                        },
                    )
                })
                .collect::<Vec<_>>())
            .spacing(6.0)
            .grow(Dimension::Width)
            .any()
        },
    )
    .any()
}
fn board(ui: Rc<Ui>) -> AnyPiece {
    let d = ui.clone();
    let t = ui.clone();
    let k = ui.clone();
    let up = ui.clone();
    let a = ui.clone();
    canvas(move |draw, size| {
        d.repaint.track();
        d.size.set(size);
        draw_game(
            draw,
            size,
            &d.game.borrow(),
            &d.drops.borrow(),
            d.contact.get(),
        );
        let g = d.game.borrow();
        if g.finished {
            party_art::finish(draw, size, d.finish_age.get(), &d.game.borrow().winners());
        }
    })
    .on_touches(move |touches| t.touches(touches))
    .on_key(move |e| k.key(e.key, true))
    .on_key_up(move |e| up.key(e.key, false))
    .focused(ui.focus)
    .a11y(move |a11y| {
        a11y.label(gamekit::res::str::arena_board())
            .value(move || a.status())
    })
    .id(id!(pool_board))
    .grow(Dimension::Both)
    .any()
}
fn layout(size: Size) -> (f64, f64, f64) {
    let s = (size.width / WIDTH).min(size.height / HEIGHT).max(0.0);
    (
        (size.width - WIDTH * s) / 2.0,
        (size.height - HEIGHT * s) / 2.0,
        s,
    )
}
fn draw_game(
    d: &mut Draw,
    size: Size,
    g: &Game,
    drops: &[presentation::Drop],
    contact: Option<Contact>,
) {
    let (ox, oy, s) = layout(size);
    if s <= 0.0 {
        return;
    }
    let point = |p: Vec2| Point::new(ox + p.x * s, oy + p.y * s);
    let rect = |x: f64, y: f64, w: f64, h: f64| Rect::new(ox + x * s, oy + y * s, w * s, h * s);
    let bg = Color::hex(0x1A786C);
    d.fill(
        Shape::RoundedRect(rect(0.0, 0.0, WIDTH, HEIGHT), 12.0 * s),
        bg,
    );
    d.stroke(
        Shape::RoundedRect(rect(8.0, 8.0, WIDTH - 16.0, HEIGHT - 16.0), 12.0 * s),
        Color::hex(0x704D32),
        16.0 * s,
    );
    for y in [HEIGHT - model::HEAD_STRING, model::HEAD_STRING] {
        for x in [8.0, WIDTH - 8.0] {
            d.fill(
                Shape::Ellipse(rect(x - 2.0, y - 2.0, 4.0, 4.0)),
                Color::hex(0xE6CDA1),
            );
        }
    }
    for player in 0..2 {
        for i in 0..7 {
            let x = 126.0 + i as f64 * 18.0;
            let y = if player == 0 { HEIGHT - 8.0 } else { 8.0 };
            d.fill(
                Shape::Ellipse(rect(x - 5.0, y - 5.0, 10.0, 10.0)),
                if i < g.scores[player] {
                    COLORS[player]
                } else {
                    Color::hex(0x3D302B)
                },
            );
        }
    }
    let reduced_motion = day_core::reduce_motion();
    d.clipped(
        Shape::RoundedRect(rect(0.0, 0.0, WIDTH, HEIGHT), 12.0 * s),
        |d| {
            d.transformed(Affine::translate(ox, oy), |d| {
                d.transformed(Affine::scale(s, s), |d| {
                    for i in 0..6 {
                        presentation::pocket(d, i, if reduced_motion { &[] } else { drops });
                    }
                })
            });
        },
    );
    if g.placement_area() == Some(PlacementArea::BehindHeadString) && !g.computer_turn() {
        let y = model::HEAD_STRING;
        d.fill(
            Shape::Rect(rect(16.0, y, WIDTH - 32.0, HEIGHT - 16.0 - y)),
            Color::rgba(1.0, 1.0, 1.0, 0.09),
        );
        d.stroke(
            Shape::Line(point(Vec2::new(16.0, y)), point(Vec2::new(WIDTH - 16.0, y))),
            Color::rgba(1.0, 1.0, 1.0, 0.75),
            1.5 * s,
        );
    }
    if let Some(Contact {
        gesture: Gesture::Aim { start },
        pos,
        ..
    }) = contact
    {
        let v = start - pos;
        let cue = g.balls[0].pos;
        let len = v.x.hypot(v.y).max(1.0);
        let strength = model::shot_speed(len) / model::MAX_SHOT_SPEED;
        let dx = v.x / len;
        let dy = v.y / len;
        let pull = len.min(110.0) * 0.35 + 14.0;
        let tip = Vec2::new(cue.x - dx * pull, cue.y - dy * pull);
        let butt = Vec2::new(cue.x - dx * (pull + 86.0), cue.y - dy * (pull + 86.0));
        d.stroke(
            Shape::Line(point(tip), point(butt)),
            Color::hex(0x28202A),
            7.0 * s,
        );
        d.stroke(
            Shape::Line(point(tip), point(butt)),
            Color::hex(0xDFC492),
            4.5 * s,
        );
        let path = g.shot_guide(v);
        if let Some(end) = path.last() {
            draw_guide(d, &path, point, s);
            d.stroke(
                Shape::Ellipse(rect(
                    end.pos.x - BALL_R,
                    end.pos.y - BALL_R,
                    BALL_R * 2.0,
                    BALL_R * 2.0,
                )),
                Color::rgba(1.0, 1.0, 1.0, 0.8),
                1.5 * s,
            );
        }
        d.fill(
            Shape::RoundedRect(rect(120.0, HEIGHT - 10.0, 120.0 * strength, 5.0), 2.0 * s),
            chrome::GOLD,
        );
    }
    d.clipped(
        Shape::RoundedRect(rect(0.0, 0.0, WIDTH, HEIGHT), 12.0 * s),
        |d| {
            d.transformed(Affine::translate(ox, oy), |d| {
                d.transformed(Affine::scale(s, s), |d| {
                    for (i, b) in g.balls.iter().enumerate() {
                        if !b.pocketed && !drops.iter().any(|drop| drop.event.ball == i) {
                            presentation::ball(
                                d,
                                b.pos,
                                BALL_R,
                                i,
                                if reduced_motion {
                                    rolling::Rotation::default()
                                } else {
                                    b.orientation
                                },
                                0.0,
                                true,
                            );
                        }
                    }
                    for drop in drops {
                        presentation::drop(d, drop, reduced_motion);
                    }
                })
            });
        },
    );
    if let Some(Contact {
        gesture: Gesture::Place,
        pos,
        ..
    }) = contact
    {
        let ring = Shape::Ellipse(rect(
            pos.x - BALL_R,
            pos.y - BALL_R,
            BALL_R * 2.0,
            BALL_R * 2.0,
        ));
        if g.can_place_cue(pos) {
            d.fill(ring.clone(), Color::rgba(1.0, 1.0, 1.0, 0.5));
            d.stroke(ring, Color::WHITE, 1.5 * s);
        } else {
            d.stroke(ring, chrome::RED, 2.0 * s);
            d.stroke(
                Shape::Line(
                    point(Vec2::new(pos.x - 10.0, pos.y + 10.0)),
                    point(Vec2::new(pos.x + 10.0, pos.y - 10.0)),
                ),
                chrome::RED,
                2.0 * s,
            );
        }
    }
    if g.countdown > 0.0 {
        let pulse = 1.0 + (g.countdown.fract()) * 0.15;
        d.text(
            &gamekit::res::str::party_count(g.countdown.ceil()).format(),
            point(Vec2::new(WIDTH / 2.0, HEIGHT / 2.0)),
            TextStyle {
                size: 78.0 * s * pulse,
                color: Color::WHITE.into(),
                anchor: TextAnchor::CENTERED,
                font: chrome::canvas_font(FontWeight::Bold),
            },
        );
    }
}
fn draw_guide(d: &mut Draw, path: &[GuidePoint], point: impl Fn(Vec2) -> Point, scale: f64) {
    // Batch adjacent steps with the same visible opacity, preserving every change of direction.
    let launch_speed = path[0].speed;
    let shade = |p: &GuidePoint| ((p.speed / launch_speed).min(1.0) * 48.0).round() as u8;
    let mut start = point(path[0].pos);
    for run in path[1..].chunk_by(|a, b| shade(a) == shade(b)) {
        let mut line = day_spec::Path::default();
        line.segs.push(day_spec::PathSeg::Move(start));
        for sample in run {
            start = point(sample.pos);
            line.segs.push(day_spec::PathSeg::Line(start));
        }
        let opacity = 0.06 + 0.9 * f64::from(shade(&run[0])) / 48.0;
        d.stroke(
            Shape::Path(line),
            Color::rgba(1.0, 1.0, 1.0, opacity),
            2.0 * scale,
        );
    }
}
fn card(ui: Rc<Ui>, o: Overlay) -> AnyPiece {
    if o == Overlay::Help {
        return chrome::instructions_card(
            crate::res::str::nav_pool(),
            vec![
                Help::Para(crate::res::str::arena_pool_rules()),
                Help::Para(crate::res::str::arena_pool_controls()),
            ],
            id!(pool_help_done),
            move || ui.show(ui.back.get()),
        )
        .any();
    }
    let mut items = Vec::new();
    let action = |title, tint, id, next| {
        let u = ui.clone();
        chrome::menu_button(title, tint, id, move || u.push(next))
    };
    match o {
        Overlay::Pause => {
            items.push(chrome::card_title(
                gamekit::res::str::gk_paused(),
                Color::WHITE,
            ));
            let u = ui.clone();
            items.push(chrome::menu_button(
                gamekit::res::str::gk_resume(),
                chrome::GREEN,
                id!(pool_resume),
                move || u.show(Overlay::None),
            ));
            let u = ui.clone();
            items.push(chrome::menu_button(
                gamekit::res::str::gk_new_game(),
                chrome::BLUE,
                id!(pool_new_game),
                move || {
                    u.show(Overlay::None);
                    u.start();
                },
            ));
            items.push(action(
                gamekit::res::str::gk_settings(),
                chrome::SLATE,
                id!(pool_settings),
                Overlay::Settings,
            ));
            items.push(action(
                gamekit::res::str::gk_instructions(),
                chrome::INDIGO,
                id!(pool_instructions),
                Overlay::Help,
            ));
            items.push(chrome::close_game_button(chrome::RED, id!(pool_quit)));
        }
        Overlay::Settings => {
            items.push(chrome::card_title(
                gamekit::res::str::gk_settings(),
                Color::WHITE,
            ));
            items.push(chrome::setting_row(
                gamekit::res::str::gk_sounds(),
                toggle(ui.sounds).id(id!(pool_sounds)).any(),
            ));
            items.push(chrome::setting_row(
                gamekit::res::str::gk_vibrations(),
                toggle(ui.vibrations).id(id!(pool_vibrations)).any(),
            ));
            let u = ui.clone();
            items.push(chrome::menu_button(
                gamekit::res::str::gk_done(),
                chrome::GREEN,
                id!(pool_done),
                move || u.show(u.back.get()),
            ));
        }
        Overlay::Result => {
            items.push(party_ui::result_banner(
                ui.outcome(),
                party_ui::winner_color(&ui.game.borrow().winners()),
            ));
            items.push(scores(ui.clone()));
            items.push(
                label(gamekit::res::str::party_round_wins())
                    .color(chrome::TEXT)
                    .font(Font::Caption)
                    .any(),
            );
            let wins = ui.game.borrow().round_wins;
            items.push(
                row((0..ui.game.borrow().count)
                    .map(|i| {
                        label(gamekit::res::str::party_series_score(
                            gamekit::res::str::PartySeriesScore {
                                player: ui.player(i).format(),
                                wins: wins[i] as f64,
                            },
                        ))
                        .font(Font::Caption)
                        .color(COLORS[i])
                        .any()
                    })
                    .collect::<Vec<_>>())
                .spacing(10.0)
                .fit(RowFit::WrapColumns { run_spacing: 3.0 })
                .any(),
            );
            let u = ui.clone();
            items.push(chrome::menu_button(
                gamekit::res::str::gk_play_again(),
                chrome::GREEN,
                id!(pool_play_again),
                move || u.start(),
            ));
            let u = ui.clone();
            items.push(chrome::menu_button(
                gamekit::res::str::gk_new_game(),
                chrome::BLUE,
                id!(pool_change_players),
                move || {
                    u.show(Overlay::None);
                    u.start();
                },
            ));
            items.push(chrome::close_game_button(
                chrome::SLATE,
                id!(pool_result_quit),
            ));
        }
        _ => {}
    }
    party_ui::dialog(column(items).spacing(10.0).align(HAlign::Center))
        .id(id!(pool_menu))
        .any()
}
pub fn pool_preview() -> AnyPiece {
    let mut g = Game::new(2);
    g.countdown = 0.0;
    for b in &mut g.balls {
        b.pos.y += 70.0;
    }
    g.balls[0].pos = Vec2::new(145.0, 335.0);
    canvas(move |d, size| {
        let width = size.width * 1.8;
        let full = Size::new(width, width * HEIGHT / WIDTH);
        d.clipped(
            Shape::RoundedRect(Rect::new(0.0, 0.0, size.width, size.height), 12.0),
            |d| {
                d.transformed(
                    Affine::translate(
                        (size.width - full.width) / 2.0,
                        (size.height - full.height) / 2.0,
                    ),
                    |d| draw_game(d, full, &g, &[], None),
                );
            },
        );
    })
    .grow(Dimension::Both)
    .any()
}
#[cfg(test)]
mod input_tests {
    use super::*;
    fn ui(humans: usize) -> Ui {
        Ui {
            game: RefCell::new(Game::new(humans)),
            overlay: Signal::new(Overlay::None),
            back: Cell::new(Overlay::None),
            repaint: Trigger::new(),
            focus: Signal::new(true),
            size: Cell::new(Size::new(WIDTH, HEIGHT)),
            players: Signal::new(humans),
            sounds: Signal::new(false),
            vibrations: Signal::new(false),
            controls: Cell::new([None; 4]),
            contacts: RefCell::new(HashMap::new()),
            keys: Cell::new([[false; 4]; 4]),
            contact: Cell::new(None),
            finish_age: Cell::new(0.0),
            sound_wait: Cell::new([0.0; 2]),
            drops: RefCell::new(Vec::new()),
        }
    }
    fn contact(id: u64, phase: TouchPhase, x: f64, y: f64) -> Touch {
        Touch::new(id, phase, Point::new(x, y))
    }
    #[test]
    fn pool_cancel_does_not_shoot_and_release_shoots_once() {
        let scope = Scope::detached();
        scope.enter(|| {
            let u = ui(2);
            u.touches(&[
                contact(1, TouchPhase::Began, 180.0, 410.0),
                contact(2, TouchPhase::Began, 180.0, 410.0),
            ]);
            assert_eq!(u.contact.get().expect("first contact owns aim").id, 1);
            u.touches(&[contact(1, TouchPhase::Moved, 180.0, 490.0)]);
            u.touches(&[contact(1, TouchPhase::Cancelled, 180.0, 490.0)]);
            assert!(!u.game.borrow().moving);
            u.touches(&[contact(3, TouchPhase::Began, 180.0, 410.0)]);
            u.touches(&[contact(3, TouchPhase::Ended, 180.0, 490.0)]);
            assert!(u.game.borrow().moving);
            assert!(u.game.borrow().balls[0].velocity.y < 0.0);
            assert!(u.contact.get().is_none());
        });
        scope.dispose();
    }
    #[test]
    fn a_pull_from_mid_table_can_shoot_at_full_power_from_every_rail() {
        let scope = Scope::detached();
        scope.enter(|| {
            let center = Vec2::new(WIDTH / 2.0, HEIGHT / 2.0);
            for (cue, pull) in [
                (Vec2::new(26.0, 360.0), Vec2::new(-165.0, 0.0)),
                (Vec2::new(WIDTH - 26.0, 360.0), Vec2::new(165.0, 0.0)),
                (Vec2::new(100.0, 26.0), Vec2::new(0.0, -165.0)),
                (Vec2::new(100.0, HEIGHT - 26.0), Vec2::new(0.0, 165.0)),
            ] {
                let u = ui(2);
                u.game.borrow_mut().balls[0].pos = cue;
                assert!(near_rail(cue));
                let end = center + pull;
                u.touches(&[contact(1, TouchPhase::Began, center.x, center.y)]);
                u.touches(&[contact(1, TouchPhase::Moved, end.x, end.y)]);
                let aiming = u.contact.get().expect("mid-table drag starts a shot");
                let Gesture::Aim { start } = aiming.gesture else {
                    panic!("expected aim");
                };
                let guide = u.game.borrow().shot_guide(start - aiming.pos);
                assert_eq!(guide[0].pos.distance(cue), 0.0);
                assert_eq!(guide[0].speed, model::MAX_SHOT_SPEED);
                u.touches(&[contact(1, TouchPhase::Ended, end.x, end.y)]);
                let g = u.game.borrow();
                assert!(g.moving);
                assert_eq!(g.cue_impact, guide[0].speed);
                assert!(g.balls[0].velocity.dot(pull) < 0.0);
            }
        });
        scope.dispose();
    }
    #[test]
    fn scratch_drop_blocks_placement_until_the_drop_finishes() {
        let scope = Scope::detached();
        scope.enter(|| {
            let u = ui(2);
            u.game.borrow_mut().scratch = true;
            u.game.borrow_mut().balls[0].pocketed = true;
            u.drops
                .borrow_mut()
                .push(presentation::Drop::new(model::PocketEvent {
                    ball: 0,
                    pocket: 0,
                    entry: model::pockets()[0],
                    orientation: rolling::Rotation::default(),
                    velocity: Vec2::default(),
                }));
            u.touches(&[contact(1, TouchPhase::Began, 180.0, 410.0)]);
            assert!(u.contact.get().is_none());
            u.drops.borrow_mut().clear();
            u.touches(&[contact(2, TouchPhase::Began, 180.0, 410.0)]);
            u.touches(&[contact(2, TouchPhase::Cancelled, 100.0, 410.0)]);
            assert!(u.game.borrow().balls[0].pocketed);
            u.touches(&[contact(3, TouchPhase::Began, 170.0, 340.0)]);
            u.touches(&[contact(4, TouchPhase::Ended, 120.0, 360.0)]);
            assert!(u.game.borrow().balls[0].pocketed);
            u.touches(&[contact(3, TouchPhase::Ended, 170.0, 340.0)]);
            assert_eq!(u.game.borrow().balls[0].pos.x, 170.0);
            assert!(!u.game.borrow().moving);
            u.touches(&[contact(5, TouchPhase::Began, 80.0, 360.0)]);
            u.touches(&[contact(5, TouchPhase::Ended, 80.0, 360.0)]);
            assert_eq!(u.game.borrow().balls[0].pos.x, 80.0);
            u.touches(&[contact(6, TouchPhase::Began, 200.0, 300.0)]);
            u.touches(&[contact(6, TouchPhase::Ended, 200.0, 340.0)]);
            assert!(u.game.borrow().moving);
        });
        scope.dispose();
    }
}
