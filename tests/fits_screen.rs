// SPDX-License-Identifier: GPL-2.0-or-later
//! Every game fits the screen it is given: nothing drawn past the window's edges, and no page
//! that has to scroll to show its own controls. The narrowest iPhone layout is 320 points wide
//! (an iPhone 13 mini or SE with Display Zoom set to Larger Text), and a game that assumed the
//! 375 points of the default zoom clipped its board on both sides and scrolled its keypad.
//!
//! Each game opens fresh, so its first-run how-to-play card comes up by itself: the card is
//! checked first, then the page under it once the card is dismissed.
#![cfg(feature = "mock")]

use day::prelude::*;
use day::reactive::flush_sync;
use day_mock::{MockProbe, MockState, MockToolkit};
use day_spec::{Event, SizeClass};
use std::collections::HashMap;

/// What a pixel of rounding is allowed to stick out by.
const SLACK: f64 = 0.5;

/// Page-sized scrolls that are meant to scroll: a list longer than any screen, not a page that
/// failed to fit its controls.
const LISTS: &[&str] = &["ch_deck_list"];

/// Every key a game saves, so each opens as it would the first time, put back afterwards.
const KEYS: &[&str] = &[
    "chess.local.v1",
    "chess.settings",
    "chess.flip",
    "fruitduel.v2",
    "fruitduel.settings",
    "fruitmerge.best",
    "fruitmerge.v2",
    "fruitmerge.settings",
    "buttonsoccer.v2",
    "buttonsoccer.settings",
    "dotsboxes.v1",
    "dotsboxes.settings",
    "ludo.v1",
    "ludo.settings",
    "minigolf.v2",
    "minigolf.settings",
    "impostor.v2",
    "impostor.settings",
    "impostor.feedback",
    "snakes.v1",
    "snakes.settings",
    "basketball.v1",
    "basketball.settings",
    "basketball.difficulty",
    "paintfight.v1",
    "paintfight.settings",
    "pool.v1",
    "pool.settings",
    "tictactoe.v1",
    "tictactoe.settings",
    "memory.v1",
    "memory.settings",
    "samething.v1",
    "samething.settings",
    "moles.v1",
    "moles.settings",
    "blockblast.best",
    "blockblast.settings",
    "blockblast.v1",
    "breakout.best",
    "breakout.settings",
    "breakout.v2",
    "charades.records",
    "charades.rotation",
    "charades.settings",
    "flipside.settings",
    "flipside.v1",
    "matchthree.settings",
    "matchthree.v1",
    "mines.records",
    "mines.settings",
    "mines.v1",
    "pipes.records",
    "pipes.settings",
    "pipes.v1",
    "sirtet.best",
    "sirtet.settings",
    "sirtet.v1",
    "solitaire.settings",
    "solitaire.stats",
    "solitaire.v1",
    "sudoku.records",
    "sudoku.settings",
    "sudoku.v2",
    "twentyfortyeight.best",
    "twentyfortyeight.settings",
    "twentyfortyeight.v1",
];

/// The keys' values before the test, put back on drop even when an assertion fails. The prefs
/// store is the machine's own and other test binaries share it.
struct Saved {
    values: Vec<(String, Option<String>)>,
    selected: Signal<usize>,
}

impl Saved {
    fn take(selected: Signal<usize>, keys: &[&str]) -> Self {
        let values = keys
            .iter()
            .map(|k| {
                let key = format!("save.{k}");
                let previous = day::prefs::get(&key);
                day::prefs::remove(&key);
                (key, previous)
            })
            .collect();
        Saved { values, selected }
    }

    /// Forget what the last game saved, so the next one also opens as new.
    fn clear(&self) {
        for (key, _) in &self.values {
            day::prefs::remove(key);
        }
    }
}

impl Drop for Saved {
    fn drop(&mut self) {
        // Closing first runs the autosaves, so they land before the old values go back.
        self.selected.set(0);
        flush_sync();
        day_core::uninstall_tree();
        for (key, value) in &self.values {
            match value {
                Some(v) => {
                    day::prefs::set(key, v);
                }
                None => {
                    day::prefs::remove(key);
                }
            }
        }
    }
}

type Page = fn() -> AnyPiece;

/// Each game: its page, and the button that dismisses its first-run how-to-play card.
const GAMES: &[(&str, Page, &str)] = &[
    ("ludo", || ludo::ludo_page(Some(4)), "ludo_help_done"),
    (
        "fruitduel",
        || fruitduel::fruitduel_page(4),
        "fruitduel_help_done",
    ),
    (
        "dotsboxes",
        || dotsboxes::dotsboxes_page(4),
        "dotsboxes_help_done",
    ),
    (
        "buttonsoccer",
        || buttonsoccer::buttonsoccer_page(4),
        "buttonsoccer_help_done",
    ),
    (
        "minigolf",
        || minigolf::minigolf_page(4),
        "minigolf_help_done",
    ),
    (
        "fruitmerge",
        fruitmerge::fruitmerge_page,
        "fruitmerge_help_done",
    ),
    (
        "impostor",
        || impostor::impostor_page(4),
        "impostor_help_done",
    ),
    (
        "basketball",
        || basketball::basketball_page(4),
        "basketball_help_done",
    ),
    ("snakes", || snakes::snakes_page(2), "snakes_help_done"),
    (
        "paintfight",
        || paintfight::paintfight_page(2),
        "paintfight_help_done",
    ),
    ("chess", || fair_chess::page(Some(2)), "chess_rapid"),
    ("pool", || pool::pool_page(2), "pool_help_done"),
    (
        "tictactoe",
        || tictactoe::tictactoe_page(2),
        "tictactoe_help_done",
    ),
    ("memory", || memory::memory_page(2), "memory_help_done"),
    ("samething", || samething::page(2), "samething_help_done"),
    ("moles", || moles::moles_page(2), "moles_help_done"),
    ("blockblast", blockblast::blockblast_page, "bb_help_done"),
    ("breakout", breakout::breakout_page, "bk_help_done"),
    ("charades", charades::charades_page, "ch_help_done"),
    ("flipside", flipside::flipside_page, "fs_help_done"),
    ("matchthree", matchthree::matchthree_page, "mt_help_done"),
    ("mines", mines::mines_page, "mi_help_done"),
    ("pipes", pipes::pipes_page, "pp_help_done"),
    ("sirtet", sirtet::sirtet_page, "st_help_done"),
    ("solitaire", solitaire::solitaire_page, "sol_help_done"),
    ("sudoku", sudoku::sudoku_page, "su_help_done"),
    (
        "twentyfortyeight",
        twentyfortyeight::twentyfortyeight_page,
        "tf_help_done",
    ),
];

fn tap(id: &str) -> bool {
    let Some(node) = day_core::with_tree(|t| t.find_by_id(id)) else {
        return false;
    };
    let node = day_core::rnode_to_id(node);
    day_core::enqueue_event(node, Event::Pressed);
    day_core::enqueue_event(node, Event::Tap(Point::new(10.0, 10.0)));
    flush_sync();
    true
}

/// Each widget's frame in window coordinates, and whether a scroll holds it.
fn window_frames(s: &MockState) -> HashMap<u64, (Rect, bool)> {
    let mut parent: HashMap<u64, u64> = HashMap::new();
    for (&id, w) in &s.widgets {
        for &c in &w.children {
            parent.insert(c, id);
        }
    }
    s.widgets
        .iter()
        .map(|(&id, w)| {
            let mut origin = w.frame.origin;
            let mut scrolled = false;
            let mut at = id;
            while let Some(&p) = parent.get(&at) {
                let pw = &s.widgets[&p];
                if pw.kind == "day.scroll" {
                    scrolled = true;
                }
                origin.x += pw.frame.origin.x;
                origin.y += pw.frame.origin.y;
                at = p;
            }
            (
                id,
                (
                    Rect::new(origin.x, origin.y, w.frame.size.width, w.frame.size.height),
                    scrolled,
                ),
            )
        })
        .collect()
}

/// The window frame of the widget with accessibility identifier `ident`.
fn frame_of(s: &MockState, ident: &str) -> Rect {
    let frames = window_frames(s);
    s.widgets
        .iter()
        .find(|(_, w)| w.a11y.identifier.as_deref() == Some(ident))
        .map(|(id, _)| frames[id].0)
        .unwrap_or_else(|| panic!("no widget {ident}"))
}

/// Every widget that spills past a `window`-sized screen, and every scroll the size of the
/// screen whose content does not fit in it (a page that scrolls to reach its own controls).
/// Content inside a smaller scroll is that scroll's business: a long help text is meant to.
fn overflows(s: &MockState, window: Size) -> Vec<String> {
    let frames = window_frames(s);
    let mut found = Vec::new();
    for (&id, w) in &s.widgets {
        if w.frame.size.width <= 0.0 || w.frame.size.height <= 0.0 {
            continue;
        }
        let (f, scrolled) = frames[&id];
        let name = match &w.a11y.identifier {
            Some(ident) => format!("{} {ident}", w.kind),
            None => format!("{} #{id}", w.kind),
        };
        if !scrolled
            && (f.origin.x < -SLACK
                || f.origin.y < -SLACK
                || f.origin.x + f.size.width > window.width + SLACK
                || f.origin.y + f.size.height > window.height + SLACK)
        {
            found.push(format!(
                "{name} at ({:.0}, {:.0}) {:.0}×{:.0}",
                f.origin.x, f.origin.y, f.size.width, f.size.height
            ));
        }
        let page_sized =
            w.frame.size.width >= window.width * 0.9 && w.frame.size.height >= window.height * 0.6;
        let listed = w
            .a11y
            .identifier
            .as_deref()
            .is_some_and(|i| LISTS.contains(&i));
        if w.kind == "day.scroll"
            && page_sized
            && !listed
            && (w.scroll_content.height > w.frame.size.height + SLACK
                || w.scroll_content.width > w.frame.size.width + SLACK)
        {
            found.push(format!(
                "{name} scrolls: content {:.0}×{:.0} in {:.0}×{:.0}",
                w.scroll_content.width,
                w.scroll_content.height,
                w.frame.size.width,
                w.frame.size.height
            ));
        }
    }
    found.sort();
    found
}

/// Mount every game in a `width`×`height` window, reporting each window size class the way a
/// phone's backend would, and run `each` on every game with its help card up and then down.
fn with_games(width: f64, height: f64, mut each: impl FnMut(&str, &str, &MockProbe)) {
    let selected = Signal::new(0usize);
    let saved = Saved::take(selected, KEYS);
    let (mock, probe): (MockToolkit, MockProbe) = MockToolkit::new();
    gamekit::set_seed_override(15);
    day_core::launch_with(mock, dayapp::window().size(width, height), move || {
        let pages: Vec<AnyPiece> = GAMES
            .iter()
            .enumerate()
            .map(|(i, &(_, page, _))| when(move || selected.get() == i + 1, page).any())
            .collect();
        zstack(pages).any()
    });
    // The mock reports no size class of its own; a phone's backend reports this one.
    day_core::override_size_class(SizeClass::from_size(width, height));
    flush_sync();
    for (i, &(name, _, help)) in GAMES.iter().enumerate() {
        saved.clear();
        selected.set(i + 1);
        flush_sync();
        each(name, "help card", &probe);
        assert!(tap(help), "{name}: no first-run help card ({help})");
        each(name, "page", &probe);
        selected.set(0);
        flush_sync();
    }
    drop(saved);
}

/// Open every game in a `width`×`height` window and collect what does not fit.
fn check(width: f64, height: f64) -> Vec<String> {
    let window = Size::new(width, height);
    let mut problems = Vec::new();
    with_games(width, height, |name, stage, s| {
        for o in overflows(&s.state.borrow(), window) {
            problems.push(format!("{width}×{height} {name} ({stage}): {o}"));
        }
    });
    problems
}

/// An iPhone 13 mini with Display Zoom: 320×693 points, less the status bar and home indicator.
#[test]
fn every_game_fits_a_zoomed_mini() {
    let problems = check(320.0, 621.0);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// An iPhone SE with Display Zoom, the shortest portrait screen: 320×568, less the status bar.
#[test]
fn every_game_fits_a_zoomed_se() {
    let problems = check(320.0, 548.0);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// An iPhone 13 mini with Display Zoom held sideways: 693×320, less the notch and home
/// indicator insets. The size class says compact height, as the phone's backend reports.
#[test]
fn every_game_fits_a_sideways_zoomed_mini() {
    let problems = check(607.0, 299.0);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Check the visible cells, not just the space offered to the board. The keypad must stay
/// reachable on small phones, while the board fills the iPad mini in either orientation.
#[test]
fn sudoku_board_and_keypad_size_to_the_screen() {
    // Width, height, minimum cell-grid span in points, and whether the controls belong beside it.
    for (width, height, min_board, beside) in [
        (375.0, 734.0, 350.0, false),
        (320.0, 621.0, 295.0, false),
        (320.0, 548.0, 280.0, false),
        (607.0, 299.0, 275.0, true),
        (768.0, 1004.0, 735.0, false),
        (1024.0, 748.0, 724.0, true),
        (600.0, 1320.0, 576.0, false),
    ] {
        let mut seen = false;
        with_games(width, height, |name, stage, s| {
            if name != "sudoku" || stage != "page" {
                return;
            }
            seen = true;
            let state = s.state.borrow();
            let board = frame_of(&state, "su_board");
            let key = frame_of(&state, "su_key:1");
            let status = frame_of(&state, "su_time");
            let at = format!("{width}×{height}: board {board:?}, key {key:?}");
            assert!(board.size.width >= min_board - SLACK, "{at}");
            assert!((board.size.width - board.size.height).abs() < SLACK, "{at}");
            assert!(
                (44.0 - SLACK..=64.0 + SLACK).contains(&key.size.width),
                "{at}"
            );
            assert!((key.size.width - key.size.height).abs() < SLACK, "{at}");
            let center_y = board.origin.y + board.size.height / 2.0;
            if beside {
                assert!(key.origin.x >= board.origin.x + board.size.width, "{at}");
                assert!((center_y - height / 2.0).abs() < SLACK, "{at}");
            } else {
                assert!(
                    (board.origin.x + board.size.width / 2.0 - width / 2.0).abs() < SLACK,
                    "{at}"
                );
                assert!(
                    board.origin.y >= status.origin.y + status.size.height,
                    "{at}"
                );
                let spare = key.origin.y - (board.origin.y + board.size.height);
                assert!(spare >= 0.0, "{at}");
                // A board above center must already be against the keypad's 8pt gap and 4pt rim.
                assert!(
                    (center_y - height / 2.0).abs() < SLACK
                        || (center_y < height / 2.0 && spare <= 12.0 + SLACK),
                    "{at}"
                );
            }
        });
        assert!(seen, "Sudoku never opened");
    }
}

/// The text of the element with id `id`, as `assert_text` reads it.
fn text_of(id: &str) -> String {
    day_core::with_tree(|t| {
        let node = t.find_by_id(id).unwrap_or_else(|| panic!("missing {id}"));
        t.node_probe(node).map(|p| p.text).unwrap_or_default()
    })
}

/// The readouts are drawn, not labels, yet a script and a screen reader still follow them: the
/// value is the canvas's accessibility value, re-read as the game changes.
#[test]
fn a_drawn_readout_follows_the_game() {
    let mut checked = false;
    with_games(375.0, 734.0, |name, stage, _| {
        if name != "pipes" || stage != "page" {
            return;
        }
        checked = true;
        assert_eq!(text_of("pp_moves"), "0");
        let board = day_core::with_tree(|t| t.find_by_id("pp_board")).expect("pp_board");
        day_core::enqueue_event(
            day_core::rnode_to_id(board),
            Event::Key(day_spec::KeyEvent::new(
                day_spec::Key::Enter,
                day_spec::Modifiers::NONE,
            )),
        );
        flush_sync();
        assert_eq!(text_of("pp_moves"), "1");
    });
    assert!(checked, "pipes never opened");
}

/// Changing catalog player count must never resume a different-sized match or open setup again.
#[test]
fn selected_player_count_starts_each_game_without_setup() {
    type PartyPage = (
        &'static str,
        fn(usize) -> AnyPiece,
        usize,
        &'static str,
        &'static str,
    );
    let games: [PartyPage; 11] = [
        (
            "ludo.v1",
            |n| ludo::ludo_page(Some(n)),
            4,
            "ludo_help_done",
            "humans",
        ),
        (
            "dotsboxes.v1",
            dotsboxes::dotsboxes_page,
            4,
            "dotsboxes_help_done",
            "humans",
        ),
        (
            "buttonsoccer.v2",
            buttonsoccer::buttonsoccer_page,
            4,
            "buttonsoccer_help_done",
            "humans",
        ),
        (
            "minigolf.v2",
            minigolf::minigolf_page,
            4,
            "minigolf_help_done",
            "humans",
        ),
        (
            "tictactoe.v1",
            tictactoe::tictactoe_page,
            2,
            "tictactoe_help_done",
            "players",
        ),
        (
            "memory.v1",
            memory::memory_page,
            4,
            "memory_help_done",
            "players",
        ),
        (
            "moles.v1",
            moles::moles_page,
            4,
            "moles_help_done",
            "players",
        ),
        (
            "snakes.v1",
            snakes::snakes_page,
            4,
            "snakes_help_done",
            "humans",
        ),
        (
            "paintfight.v1",
            paintfight::paintfight_page,
            4,
            "paintfight_help_done",
            "humans",
        ),
        ("pool.v1", pool::pool_page, 2, "pool_help_done", "humans"),
        (
            "basketball.v1",
            basketball::basketball_page,
            4,
            "basketball_help_done",
            "humans",
        ),
    ];
    let selected = Signal::new(0usize);
    let players = Signal::new(1usize);
    let saved = Saved::take(selected, KEYS);
    let (mock, _) = MockToolkit::new();
    day_core::launch_with(mock, dayapp::window().size(390.0, 844.0), move || {
        zstack(
            games
                .iter()
                .enumerate()
                .map(|(i, &(_, page, _, _, _))| {
                    when(
                        move || selected.get() == i + 1,
                        move || page(players.get_untracked()),
                    )
                    .any()
                })
                .collect::<Vec<_>>(),
        )
        .any()
    });
    for (i, (key, _, max, help, field)) in games.iter().enumerate() {
        let (name, _) = key.split_once('.').expect("versioned game key");
        for n in 1..=*max {
            players.set(n);
            selected.set(i + 1);
            flush_sync();
            tap(help);
            for id in [format!("{name}_players"), format!("{name}_menu")] {
                assert!(
                    day_core::with_tree(|t| t.find_by_id(&id).is_none()),
                    "{name}/{n}: unexpected setup or stale save overlay {id}"
                );
            }
            selected.set(0);
            flush_sync();
            let state: serde_json::Value = gamekit::restore(key).expect("saved match");
            assert_eq!(state[field].as_u64(), Some(n as u64), "{name}");
        }
    }
    drop(saved);
}

#[test]
fn mines_holds_always_flag_and_the_toggle_sits_below_the_counters() {
    use day_spec::{Touch, TouchPhase};

    let selected = Signal::new(1usize);
    let _saved = Saved::take(selected, &["mines.v1", "mines.settings", "mines.records"]);
    let (mock, probe) = MockToolkit::new();
    day_core::launch_with(mock, dayapp::window().size(375.0, 734.0), move || {
        when(move || selected.get() == 1, mines::mines_page).any()
    });
    assert!(tap("mi_help_done"));
    let frame = |id| frame_of(&probe.state.borrow(), id);
    let toggle = frame("mi_flag_mode");
    let board = frame("mi_board");
    for counter in [frame("mi_mines_left"), frame("mi_time")] {
        assert!(counter.origin.y + counter.size.height <= toggle.origin.y + SLACK);
    }
    assert!(toggle.origin.y + toggle.size.height <= board.origin.y + SLACK);

    let center = Point::new(board.size.width / 2.0, board.size.height / 2.0);
    let node = day_core::with_tree(|t| t.find_by_id("mi_board")).unwrap();
    let send = |event| {
        probe.emit(day_core::rnode_to_id(node), event);
        flush_sync();
    };
    // A stationary hold flags before lift. Lifting must leave the flag in place.
    for flag_mode in [false, true] {
        if flag_mode {
            assert!(tap("mi_flag_mode"));
        }
        send(Event::Touches(vec![Touch::new(
            1,
            TouchPhase::Began,
            center,
        )]));
        send(Event::LongPress(center));
        assert_eq!(text_of("mi_mines_left"), "9");
        send(Event::Touches(vec![Touch::new(
            1,
            TouchPhase::Ended,
            center,
        )]));
        assert_eq!(text_of("mi_mines_left"), "9");
        send(Event::LongPress(center));
        assert_eq!(text_of("mi_mines_left"), "10");
    }
    send(Event::Tap(center));
    assert_eq!(text_of("mi_mines_left"), "9");
    send(Event::Tap(center));
    assert_eq!(text_of("mi_mines_left"), "10");
    assert!(tap("mi_flag_mode"));
    send(Event::Tap(center));
    send(Event::LongPress(center)); // A revealed square cannot be flagged.
    assert_eq!(text_of("mi_mines_left"), "10");
}

// The mock and AppKit both derive touch contacts from drags. A stationary mouse click
// reaches this board as Event::Tap, without any TouchPhase::Began or keyboard event.
#[test]
fn chess_moves_a_pawn_with_two_stationary_clicks() {
    let selected = Signal::new(1usize);
    let _saved = Saved::take(
        selected,
        &["chess.local.v1", "chess.settings", "chess.flip"],
    );
    let (mock, probe) = MockToolkit::new();
    day_core::launch_with(mock, dayapp::window().size(400.0, 740.0), move || {
        when(move || selected.get() == 1, || fair_chess::page(Some(2))).any()
    });
    assert!(tap("chess_untimed"));
    let size = frame_of(&probe.state.borrow(), "chess_board").size;
    // In this tall window the board spans the canvas width, centered vertically.
    let cell = size.width / 8.0;
    let board = day_core::with_tree(|t| t.find_by_id("chess_board")).unwrap();
    for rank in [2, 4] {
        let point = Point::new(
            4.5 * cell,
            size.height / 2.0 + (4.5 - f64::from(rank)) * cell,
        );
        probe.emit(day_core::rnode_to_id(board), Event::Tap(point));
    }
    selected.set(0);
    flush_sync();
    let game: serde_json::Value = gamekit::restore("chess.local.v1").expect("saved game");
    assert_eq!(game["moves"], serde_json::json!(["e2e4"]));
}
