// SPDX-License-Identifier: GPL-2.0-or-later
day_localization_ui::locales!();

mod model;

use day_core::Bitmap;
use day_localization_ui::LocalizedText;
use day_pieces::prelude::*;
use day_spec::TouchPhase;
use gamekit::{
    art::COLORS,
    board_game::{self as host, BoardGame, Feedback, GameOption, circle, line, text},
    sprites::{Ink, VectorSprite},
};
use model::{Game, Pick, SLOTS};
use std::f64::consts::TAU;

pub const SURFACE: Color = Color::hex(0x202637);
const DEAL_IN: f64 = 0.18;
const PAPER: Color = Color::hex(0xFFFCF5);

struct Card {
    center: Point,
    radius: f64,
}
impl Card {
    fn layout(size: Size, side: usize) -> Self {
        Self {
            center: Point::new(
                size.width * 0.5,
                size.height * if side == 0 { 0.75 } else { 0.25 },
            ),
            radius: (size.width * 0.456).min(size.height * 0.227),
        }
    }
    fn spot(&self, slot: usize, twist: f64) -> Point {
        if slot == 0 {
            return self.center;
        }
        let angle = TAU * (slot - 1) as f64 / 7.0 + twist;
        Point::new(
            self.center.x + angle.cos() * self.radius * 0.65,
            self.center.y + angle.sin() * self.radius * 0.65,
        )
    }
    fn hit(&self, point: Point, twist: f64) -> Option<usize> {
        (0..SLOTS).find(|&i| {
            let p = self.spot(i, twist);
            (point.x - p.x).hypot(point.y - p.y) <= self.radius * if i == 0 { 0.34 } else { 0.275 }
        })
    }
}

fn twist(game: &Game, side: usize) -> f64 {
    f64::from(game.cards[side][0]) * 0.41
}
fn symbol(d: &mut Draw, sheet: &Bitmap, id: u8, at: Point, width: f64, angle: f64, opacity: f64) {
    let cell = sheet.info().pixels.width / 8.;
    let source = Rect::new(
        f64::from(id % 8) * cell,
        f64::from(id / 8) * cell,
        cell,
        cell,
    );
    d.transformed(
        Affine::rotate(Angle::rad(angle)).then(Affine::translate(at.x, at.y)),
        |d| {
            d.image_region_with_opacity(
                sheet,
                source,
                Rect::new(-width / 2., -width / 2., width, width),
                opacity,
            );
        },
    );
}
fn draw_card(d: &mut Draw, game: &Game, sheet: &Bitmap, card: &Card, side: usize) {
    let r = card.radius;
    let border = (r * 0.034).max(1.);
    circle(
        d,
        Point::new(card.center.x + r * 0.022, card.center.y + r * 0.034),
        r,
        Color::rgba(0.08, 0.12, 0.16, 0.34),
    );
    circle(d, card.center, r, SURFACE);
    circle(d, card.center, r - border, PAPER);
    let deal = (game.deal_age / DEAL_IN).min(1.);
    for (i, &id) in game.cards[side].iter().enumerate() {
        let at = card.spot(i, twist(game, side));
        let correct = id == game.answer && game.reveal > 0.;
        let width = r * if i == 0 { 0.67 } else { 0.54 } * (0.78 + 0.22 * deal);
        if correct {
            circle(d, at, width * 0.56, Color::hex(0xFFDB70));
            circle(d, at, width * 0.49, PAPER);
            if side == game.last {
                let t = 1. - game.reveal / model::REVEAL;
                for ray in 0..8 {
                    let a = ray as f64 * TAU / 8. + t * 0.25;
                    let point = |radius: f64| {
                        Point::new(
                            at.x + a.cos() * width * radius,
                            at.y + a.sin() * width * radius,
                        )
                    };
                    line(
                        d,
                        point(0.59 + t * 0.1),
                        point(0.66 + t * 0.14),
                        border * 0.72,
                        Color::rgba(1., 0.65, 0.08, 1. - t),
                    );
                }
            }
        }
        let angle = (f64::from(id) * 0.67 + i as f64 * 0.53).sin() * 0.65
            + if side == 1 { TAU / 2. } else { 0. };
        symbol(
            d,
            sheet,
            id,
            at,
            width,
            angle,
            if game.reveal > 0. && !correct {
                0.23
            } else {
                1.
            },
        );
        if game.cooldown[side] > 0. && game.misses[side] == Some(i) {
            let delta = width * 0.22;
            for sign in [-1., 1.] {
                line(
                    d,
                    Point::new(at.x - delta, at.y - sign * delta),
                    Point::new(at.x + delta, at.y + sign * delta),
                    border * 1.8,
                    Color::hex(0xCC334B),
                );
            }
        }
    }
}
fn event(pick: Option<Pick>) -> Vec<Feedback> {
    match pick {
        Some(Pick::Correct) => vec![Feedback::Score],
        Some(Pick::Wrong) => vec![Feedback::Miss],
        None => vec![],
    }
}
impl BoardGame for Game {
    fn new(players: usize, seed: u64) -> Self {
        Self::new(players, seed)
    }
    fn restart(&self, players: usize, seed: u64) -> Self {
        let mut g = Self::new(players, seed);
        g.difficulty = self.difficulty;
        g.set_cpu_timer();
        g
    }
    fn simultaneous_touches() -> bool {
        true
    }
    fn valid(&self) -> bool {
        self.valid()
    }
    fn humans(&self) -> usize {
        self.humans
    }
    fn players(&self) -> usize {
        2
    }
    fn turn(&self) -> usize {
        self.last
    }
    fn score(&self, p: usize) -> u32 {
        u32::from(self.scores[p])
    }
    fn finished(&self) -> bool {
        self.finished()
    }
    fn status(&self) -> LocalizedText {
        if self.finished() {
            return self.result_title();
        }
        let score = |p| {
            gamekit::res::str::party_series_score(gamekit::res::str::PartySeriesScore {
                player: self.player_name(p).format(),
                wins: f64::from(self.scores[p]),
            })
            .format()
        };
        gamekit::res::str::party_status_detail(gamekit::res::str::PartyStatusDetail {
            status: score(0),
            detail: score(1),
        })
    }
    fn needs_frame(&self) -> bool {
        self.humans == 1
            || self.deal_age < DEAL_IN
            || self.reveal > 0.0
            || self.cooldown.iter().any(|&remaining| remaining > 0.0)
    }
    fn tick(&mut self, dt: f64) -> Vec<Feedback> {
        event(self.advance(dt))
    }
    fn touch(&mut self, phase: TouchPhase, p: Point, s: Size) -> Vec<Feedback> {
        if phase != TouchPhase::Began {
            return vec![];
        }
        let side = usize::from(p.y < 0.5);
        if side >= self.humans {
            return vec![];
        }
        let card = Card::layout(s, side);
        let at = Point::new(p.x * s.width, p.y * s.height);
        event(
            card.hit(at, twist(self, side))
                .and_then(|slot| self.pick(side, slot)),
        )
    }
    fn options(&self) -> Vec<GameOption> {
        if self.humans == 2 {
            return vec![];
        }
        vec![GameOption {
            title: gamekit::res::str::gk_difficulty(),
            choices: vec![
                gamekit::res::str::gk_easy(),
                gamekit::res::str::gk_medium(),
                gamekit::res::str::gk_hard(),
            ],
            selected: self.difficulty,
        }]
    }
    fn set_option(&mut self, i: usize, v: usize) {
        if self.humans == 1 && i == 0 && v < 3 {
            self.difficulty = v;
            self.set_cpu_timer();
        }
    }
    fn draw(&self, d: &mut Draw, s: Size, sprites: &[Option<Bitmap>]) {
        let half = s.height * 0.5;
        for (side, &color) in COLORS[..2].iter().enumerate() {
            let y = if side == 0 { half } else { 0. };
            d.fill(Shape::Rect(Rect::new(0., y, s.width, half)), color);
            let card = Card::layout(s, side);
            if let Some(Some(sheet)) = sprites.first() {
                draw_card(d, self, sheet, &card, side);
            }
            if self.finished() && self.scores[side] != model::GOAL {
                d.fill(
                    Shape::Rect(Rect::new(0., y, s.width, half)),
                    Color::rgba(0.08, 0.10, 0.17, 0.68),
                );
            }
            let trailing = side == 0;
            let at = Point::new(
                if trailing { s.width - 22. } else { 22. },
                if trailing { s.height - 18. } else { 18. },
            );
            d.fill(
                Shape::RoundedRect(Rect::new(at.x - 21., at.y - 14., 42., 28.), 14.),
                SURFACE,
            );
            let rotation = if side == 1 && self.humans == 2 {
                TAU / 2.
            } else {
                0.
            };
            d.transformed(
                Affine::rotate(Angle::rad(rotation)).then(Affine::translate(at.x, at.y)),
                |d| {
                    text(
                        d,
                        &gamekit::res::str::party_count(f64::from(self.scores[side])).format(),
                        Point::new(0., 0.),
                        21.,
                        color,
                    );
                },
            );
            if self.finished() && self.scores[side] == model::GOAL {
                d.transformed(
                    Affine::rotate(Angle::rad(rotation))
                        .then(Affine::translate(card.center.x, card.center.y)),
                    |d| {
                        d.fill(
                            Shape::RoundedRect(
                                Rect::new(-card.radius, -24., 2. * card.radius, 48.),
                                20.,
                            ),
                            SURFACE,
                        );
                        let title = self.result_title().format();
                        let font = gamekit::chrome::canvas_font(FontWeight::Bold);
                        text(
                            d,
                            &title,
                            Point::new(0., 0.),
                            gamekit::chrome::fit_text(&title, 25., &font, 1.85 * card.radius),
                            color,
                        );
                    },
                );
            }
        }
        line(
            d,
            Point::new(0., half),
            Point::new(s.width, half),
            4.,
            SURFACE,
        );
    }
}
fn atlas() -> VectorSprite {
    VectorSprite::new(
        game_resources::res::assets::samething::objects_svg,
        Ink::Original,
    )
}
pub fn page(players: usize) -> AnyPiece {
    let art = atlas();
    host::page_with_art::<Game>(
        players,
        host::Config {
            key: "samething.v1",
            settings_key: "samething.settings",
            title: crate::res::str::nav_samething,
            rules: crate::res::str::samething_rules,
            board_id: id!(samething_board),
            pause_id: id!(samething_pause),
            help_id: id!(samething_help_done),
            background: SURFACE,
            sprites: vec![],
            sounds: SOUNDS,
        },
        move |s, sprites| sprites.push(art.at_width(Card::layout(s, 0).radius * 5.4)),
    )
}
pub fn preview() -> AnyPiece {
    let mut g = Game::new(2, 72);
    g.deal_age = 1.;
    let art = atlas();
    canvas(move |d, s| {
        let r = s.width.min(s.height) * 0.48;
        for (side, &color) in COLORS[..2].iter().enumerate() {
            d.fill(
                Shape::Rect(Rect::new(
                    side as f64 * s.width * 0.5,
                    0.,
                    s.width * 0.5,
                    s.height,
                )),
                color,
            );
        }
        if let Some(sheet) = art.at_width(r * 5.4) {
            for side in 0..2 {
                draw_card(
                    d,
                    &g,
                    &sheet,
                    &Card {
                        center: Point::new(
                            s.width * (0.24 + 0.52 * side as f64),
                            s.height * (0.66 - 0.32 * side as f64),
                        ),
                        radius: r * 0.77,
                    },
                    side,
                );
            }
        }
    })
    .grow(Dimension::Both)
    .any()
}
pub const SOUNDS: &[gamekit::chrome::Sfx] = &[
    game_resources::res::assets::sounds::shared::tap_wav,
    game_resources::res::assets::sounds::shared::success_wav,
    game_resources::res::assets::sounds::shared::pluck_wav,
    game_resources::res::assets::sounds::shared::warning_wav,
];
