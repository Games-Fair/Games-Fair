// SPDX-License-Identifier: GPL-2.0-or-later
day_localization_ui::locales!();
mod board;
mod model;

use day_localization_ui::LocalizedText;
use day_pieces::prelude::*;
use day_spec::Key;
use gamekit::res::str as shared;
use gamekit::{
    art::COLORS,
    chrome::{self, Help},
    multiplayer,
};
use model::{Game, HOME, Phase};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub use board::SURFACE;

const SAVE: &str = "ludo.v1";
const SETTINGS: &str = "ludo.settings";
pub const SOUNDS: &[chrome::Sfx] = &[
    game_resources::res::assets::sounds::shared::tap_wav,
    game_resources::res::assets::sounds::shared::success_wav,
];

#[derive(Clone, Copy, PartialEq)]
enum Overlay {
    None,
    Help,
    Pause,
    Settings,
    Setup,
    Result,
}

#[derive(Clone, Copy)]
struct Ui {
    model: Signal<Rc<RefCell<Game>>>,
    overlay: Signal<Overlay>,
    back: Signal<Overlay>,
    focus: Signal<bool>,
    catalog_humans: Option<usize>,
    sounds: Signal<bool>,
    vibrations: Signal<bool>,
}

fn player(g: &Game) -> LocalizedText {
    if g.turn < g.humans {
        shared::party_player((g.turn + 1) as f64)
    } else if g.seats == 2 {
        shared::party_computer()
    } else {
        res::str::ludo_computer(g.turn as f64)
    }
}

fn status(g: &Game) -> LocalizedText {
    match g.phase {
        Phase::Won => shared::party_wins(player(g).format()),
        Phase::Pass => res::str::ludo_pass(g.die as f64),
        Phase::Choose if g.turn < g.humans => res::str::ludo_choose(g.die as f64),
        Phase::Choose | Phase::Moving { .. } => res::str::ludo_rolled(g.die as f64),
        Phase::Roll => {
            let home = g.pawns[g.turn].iter().filter(|&&pos| pos == HOME).count();
            res::str::ludo_home(home as f64)
        }
    }
}

impl Ui {
    fn game(self) -> Game {
        self.model.get().borrow().clone()
    }
    fn peek(self) -> Game {
        self.model.get_untracked().borrow().clone()
    }
    fn set_game(self, game: Game) {
        self.model.update(|model| *model.borrow_mut() = game);
    }
    fn show(self, overlay: Overlay) {
        self.focus.set(overlay == Overlay::None);
        self.overlay.set(overlay);
    }
    fn pause(self) {
        if self.overlay.get_untracked() == Overlay::None {
            self.show(Overlay::Pause);
        }
    }
    fn feedback(self, scored: bool) {
        chrome::sound(
            self.sounds.get_untracked(),
            &SOUNDS[usize::from(scored)],
            0.68,
        );
        chrome::haptic_pattern(
            self.vibrations.get_untracked(),
            if scored {
                chrome::cues::SUCCESS_BEAT
            } else {
                chrome::cues::LIGHT_BEAT
            },
        );
    }
    fn act(self, pawn: Option<usize>) {
        let mut g = self.peek();
        if self.overlay.get_untracked() != Overlay::None || g.turn >= g.humans {
            return;
        }
        match (g.phase, pawn) {
            (Phase::Roll, None) => g.roll(),
            (Phase::Choose, Some(i)) if g.can_move(i) => g.choose(i),
            _ => return,
        }
        self.set_game(g);
        self.feedback(false);
    }
}

pub fn ludo_page(catalog_humans: Option<usize>) -> AnyPiece {
    gamekit::sounds(SOUNDS);
    let settings = gamekit::restore::<chrome::GameSettings>(SETTINGS).unwrap_or_default();
    let saved = gamekit::restore::<Game>(SAVE)
        .filter(|g| g.valid() && catalog_humans.is_none_or(|n| n == g.humans));
    let landing = match &saved {
        Some(g) if g.phase == Phase::Won => Overlay::Result,
        Some(_) => Overlay::Pause,
        None => Overlay::None,
    };
    let initial = if settings.instructions_shown {
        landing
    } else {
        Overlay::Help
    };
    // The final autosave runs after the page's reactive signals are disposed.
    let model = Rc::new(RefCell::new(saved.unwrap_or_else(|| {
        Game::new(catalog_humans.unwrap_or(1), 1, gamekit::seed())
    })));
    let ui = Ui {
        model: Signal::new(model.clone()),
        overlay: Signal::new(initial),
        back: Signal::new(landing),
        focus: Signal::new(initial == Overlay::None),
        catalog_humans,
        sounds: Signal::new(settings.sounds),
        vibrations: Signal::new(settings.vibrations),
    };
    gamekit::autosave(SAVE, move || model.borrow().clone());
    gamekit::on_background(SAVE, move || ui.pause());
    Effect::new(move || {
        gamekit::save(
            SETTINGS,
            &chrome::GameSettings {
                sounds: ui.sounds.get(),
                vibrations: ui.vibrations.get(),
                instructions_shown: true,
            },
        )
    });

    let header = multiplayer::header(
        res::str::nav_ludo(),
        id!(ludo_pause),
        move || ui.pause(),
        move || Some(ui.game().turn),
    );
    let info = column((
        label(move || shared::party_turn(player(&ui.game()).format()).format())
            .bold()
            .color(move || COLORS[ui.game().turn])
            .id(id!(ludo_turn)),
        label(move || status(&ui.game()).format())
            .font(Font::Subheadline)
            .color(chrome::TEXT)
            .align(TextAlign::Center)
            .id(id!(ludo_status)),
    ))
    .align(HAlign::Center)
    .padding(Insets::horizontal(8.0))
    .any();

    let size = Rc::new(Cell::new(Size::ZERO));
    let drawn_size = size.clone();
    let play = canvas(move |d, s| {
        drawn_size.set(s);
        board::draw(d, s, &ui.game());
    })
    .on_tap_at(move |p| {
        if let Some(i) = board::hit(&ui.peek(), size.get(), p) {
            ui.act(Some(i));
        }
    })
    .on_key(move |e| match e.key {
        Key::Enter | Key::Character(' ') => ui.act(None),
        Key::Character(n @ '1'..='4') => ui.act(Some(n as usize - '1' as usize)),
        Key::Escape => ui.pause(),
        _ => {}
    })
    .focused(ui.focus)
    .a11y(move |a| {
        a.label(res::str::nav_ludo())
            .value(move || status(&ui.game()))
    })
    .id(id!(ludo_board))
    .grow(Dimension::Both)
    .any();
    let footer = row((
        canvas(move |d, s| {
            let g = ui.game();
            board::die(
                d,
                s,
                if g.die == 0 { 1 } else { g.die },
                Color::hex(0xFFF4D9),
            );
        })
        // The status line above the board already says what was rolled.
        .a11y(|a| a.decorative())
        .frame(40.0, 40.0),
        switch(
            move || {
                let g = ui.game();
                g.phase == Phase::Choose && g.turn < g.humans
            },
            move |choose| {
                if *choose {
                    row((0..4)
                        .map(|i| {
                            button(shared::party_count((i + 1) as f64))
                                .enabled(move || ui.game().can_move(i))
                                .action(move || ui.act(Some(i)))
                                .a11y(move |a| {
                                    a.label(res::str::ludo_pawn((i + 1) as f64)).value(move || {
                                        let g = ui.game();
                                        res::str::ludo_remaining((HOME - g.pawns[g.turn][i]) as f64)
                                    })
                                })
                                .id(id!(ludo_pawn, i))
                                .frame(44.0, 44.0)
                                .any()
                        })
                        .collect::<Vec<_>>())
                    .spacing(2.0)
                    .any()
                } else {
                    button(res::str::ludo_roll())
                        .prominent()
                        .tint(chrome::GREEN)
                        .enabled(move || {
                            let g = ui.game();
                            g.phase == Phase::Roll && g.turn < g.humans
                        })
                        .action(move || ui.act(None))
                        .id(id!(ludo_roll))
                        .any()
                }
            },
        ),
    ))
    .align(VAlign::Center)
    .spacing(8.0)
    .height(48.0)
    .padding(4.0)
    .any();
    let page = chrome::game_frame(header, Some(info), play, Some(footer));
    let elapsed = Cell::new(0.0);
    let clock = gamekit::animation::clock(
        move || ui.overlay.get() == Overlay::None && ui.game().automatic_delay().is_some(),
        move |dt| {
            let mut g = ui.peek();
            let Some(delay) = g.automatic_delay() else {
                return;
            };
            let time = elapsed.get() + dt.as_secs_f64();
            if time < delay {
                elapsed.set(time);
                return;
            }
            elapsed.set(0.0);
            let scored = g.advance();
            let won = g.phase == Phase::Won;
            ui.set_game(g);
            if scored {
                ui.feedback(true);
            }
            if won {
                ui.show(Overlay::Result);
            }
        },
    );
    zstack((
        page,
        clock,
        when(move || ui.overlay.get() != Overlay::None, chrome::scrim),
        switch(
            move || ui.overlay.get(),
            move |o| (*o != Overlay::None).then(|| menu(ui, *o)),
        ),
    ))
    .background(SURFACE)
    .any()
}

fn menu(ui: Ui, overlay: Overlay) -> AnyPiece {
    if overlay == Overlay::Help {
        return chrome::instructions_card(
            res::str::nav_ludo(),
            vec![Help::Para(res::str::ludo_rules())],
            id!(ludo_help_done),
            move || ui.show(ui.back.get_untracked()),
        )
        .any();
    }
    let back = move || ui.show(ui.back.get_untracked());
    let open = move |next| {
        ui.back.set(overlay);
        ui.show(next);
    };
    let mut items = Vec::new();
    match overlay {
        Overlay::Settings => {
            items.push(chrome::card_title(shared::gk_settings(), Color::WHITE));
            items.push(chrome::setting_row(
                shared::gk_sounds(),
                toggle(ui.sounds).any(),
            ));
            items.push(chrome::setting_row(
                shared::gk_vibrations(),
                toggle(ui.vibrations).any(),
            ));
            items.push(chrome::menu_button(
                shared::gk_done(),
                chrome::GREEN,
                id!(ludo_done),
                back,
            ));
        }
        Overlay::Setup => {
            let g = ui.peek();
            let humans = Signal::new(g.humans);
            let bots = Signal::new(if g.humans == 1 { g.seats - 1 } else { 1 });
            let counts = |max| {
                (1..=max)
                    .map(|n| (n, shared::party_count(n as f64)))
                    .collect::<Vec<_>>()
            };
            items.push(chrome::card_title(shared::gk_new_game(), Color::WHITE));
            if ui.catalog_humans.is_none() {
                items.push(chrome::setting_row(
                    shared::home_players_label(),
                    picker(humans, counts(4)).id(id!(ludo_humans)).any(),
                ));
            }
            items.push(
                when(
                    move || humans.get() == 1,
                    move || {
                        chrome::setting_row(
                            res::str::ludo_opponents(),
                            picker(bots, counts(3)).id(id!(ludo_bots)).any(),
                        )
                    },
                )
                .any(),
            );
            items.push(chrome::menu_button(
                shared::gk_new_game(),
                chrome::BLUE,
                id!(ludo_start),
                move || {
                    ui.set_game(Game::new(
                        humans.get_untracked(),
                        bots.get_untracked(),
                        gamekit::seed(),
                    ));
                    ui.show(Overlay::None);
                },
            ));
            items.push(chrome::menu_button(
                shared::gk_cancel(),
                chrome::SLATE,
                id!(ludo_cancel),
                back,
            ));
        }
        Overlay::Pause | Overlay::Result => {
            if overlay == Overlay::Result {
                let g = ui.peek();
                items.push(multiplayer::result_banner(status(&g), Some(COLORS[g.turn])));
            } else {
                items.push(chrome::card_title(shared::gk_paused(), Color::WHITE));
                items.push(chrome::menu_button(
                    shared::gk_resume(),
                    chrome::GREEN,
                    id!(ludo_resume),
                    move || ui.show(Overlay::None),
                ));
            }
            items.push(chrome::menu_button(
                if overlay == Overlay::Result {
                    shared::gk_play_again()
                } else {
                    shared::gk_new_game()
                },
                chrome::BLUE,
                id!(ludo_new_game),
                move || {
                    if ui.catalog_humans.is_some_and(|n| n > 1) {
                        ui.set_game(Game::new(ui.peek().humans, 0, gamekit::seed()));
                        ui.show(Overlay::None);
                    } else {
                        open(Overlay::Setup);
                    }
                },
            ));
            items.push(chrome::menu_button(
                shared::gk_instructions(),
                chrome::INDIGO,
                id!(ludo_help),
                move || open(Overlay::Help),
            ));
            items.push(chrome::menu_button(
                shared::gk_settings(),
                chrome::SLATE,
                id!(ludo_settings),
                move || open(Overlay::Settings),
            ));
            items.push(chrome::close_game_button(chrome::RED, id!(ludo_quit)));
        }
        Overlay::Help | Overlay::None => {}
    }
    multiplayer::dialog(column(items).align(HAlign::Center).spacing(8.0)).any()
}

pub fn ludo_preview() -> AnyPiece {
    let mut g = Game::new(4, 0, 1);
    g.pawns = [
        [0, 9, 39, -1],
        [-1, 7, 22, -1],
        [0, 17, -1, -1],
        [-1, 4, 51, -1],
    ];
    canvas(move |d, s| board::draw(d, s, &g))
        .background(SURFACE)
        .grow(Dimension::Both)
        .any()
}
