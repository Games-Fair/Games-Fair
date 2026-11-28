// SPDX-License-Identifier: GPL-2.0-or-later
//! Mount real game pages and deliver manual native frames: idle means no requested callbacks,
//! not merely no repaint. Input goes through the same event handlers as native/Dayscript input.
#![cfg(feature = "mock")]

use day::prelude::*;
use day::reactive::flush_sync;
use day_mock::MockToolkit;
use day_spec::{Event, FrameCallback, FrameStamp, KeyEvent, Modifiers, Touch, TouchPhase};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
};

/// The frame callbacks the toolkit has been asked for, each with its cancellation flag.
type FrameQueue = Rc<RefCell<VecDeque<(Rc<Cell<bool>>, FrameCallback)>>>;

struct Frames {
    pending: FrameQueue,
    time: Cell<f64>,
}
impl Frames {
    fn new() -> Self {
        let pending = Rc::new(RefCell::new(VecDeque::new()));
        let queue = pending.clone();
        day_core::install_frame_requester(move |_, cb| {
            let cancelled = Rc::new(Cell::new(false));
            queue.borrow_mut().push_back((cancelled.clone(), cb));
            Box::new(move || cancelled.set(true))
        });
        Self {
            pending,
            time: Cell::new(0.0),
        }
    }
    fn advance(&self, seconds: f64) {
        let frames = (seconds * 60.0).ceil() as usize;
        for _ in 0..frames {
            self.time.set(self.time.get() + 1.0 / 60.0);
            let pending = std::mem::take(&mut *self.pending.borrow_mut());
            for (cancelled, cb) in pending {
                if !cancelled.get() {
                    cb(FrameStamp::new(self.time.get()));
                }
            }
            flush_sync();
        }
    }
    fn idle(&self) {
        assert_eq!(day_core::frame_consumer_count(), 0);
        assert!(
            self.pending
                .borrow()
                .iter()
                .all(|(cancelled, _)| cancelled.get()),
            "idle game left a native frame request outstanding"
        );
    }
    fn awake(&self) {
        assert!(
            day_core::frame_consumer_count() > 0,
            "input did not wake the game"
        );
    }
}
fn emit(id: &str, event: Event) {
    let node = day_core::with_tree(|t| t.find_by_id(id)).unwrap_or_else(|| panic!("missing {id}"));
    day_core::enqueue_event(day_core::rnode_to_id(node), event);
    flush_sync();
}
fn tap(id: &str) {
    let node = day_core::with_tree(|t| t.find_by_id(id)).unwrap_or_else(|| panic!("missing {id}"));
    let node = day_core::rnode_to_id(node);
    day_core::enqueue_event(node, Event::Pressed);
    day_core::enqueue_event(node, Event::Tap(Point::new(10.0, 10.0)));
    flush_sync();
}
fn key(id: &str, key: &str) {
    emit(id, Event::Key(KeyEvent::named(key, Modifiers::NONE)));
}

struct SavedPreferences {
    values: Vec<(String, Option<String>)>,
    selected: Signal<usize>,
}
impl SavedPreferences {
    fn new(selected: Signal<usize>) -> Self {
        let keys = [
            "buttonsoccer.v2",
            "buttonsoccer.settings",
            "minigolf.v2",
            "minigolf.settings",
            "fruitmerge.v2",
            "fruitmerge.settings",
            "fruitmerge.best",
            "fruitduel.v2",
            "fruitduel.settings",
            "samething.v1",
            "samething.settings",
            "dotsboxes.v1",
            "dotsboxes.settings",
            "pipes.v1",
            "pipes.settings",
            "pipes.records",
            "flipside.v1",
            "flipside.settings",
            "twentyfortyeight.v1",
            "twentyfortyeight.settings",
            "twentyfortyeight.best",
            "matchthree.v1",
            "matchthree.settings",
            "blockblast.v1",
            "blockblast.settings",
            "blockblast.best",
            "solitaire.v1",
            "solitaire.settings",
            "solitaire.stats",
        ];
        let values = keys
            .into_iter()
            .map(|key| {
                let key = format!("save.{key}");
                let previous = day::prefs::get(&key);
                day::prefs::remove(&key);
                (key, previous)
            })
            .collect();
        Self { values, selected }
    }
}
impl Drop for SavedPreferences {
    fn drop(&mut self) {
        // Closing first runs autosaves before restoring the pre-test preferences, even on a
        // failed assertion. File-backed preference stores can be shared with other binaries.
        self.selected.set(0);
        flush_sync();
        day_core::uninstall_tree();
        for (key, value) in &self.values {
            if let Some(value) = value {
                day::prefs::set(key, value);
            } else {
                day::prefs::remove(key);
            }
        }
    }
}

#[test]
fn real_boards_sleep_wake_and_cancel_on_cover_disposal() {
    let selected = Signal::new(0usize);
    let _preferences = SavedPreferences::new(selected);
    let (mock, _) = MockToolkit::new();
    gamekit::set_seed_override(15);
    day_core::launch_with(mock, dayapp::window(), move || {
        zstack((
            when(move || selected.get() == 1, pipes::pipes_page),
            when(move || selected.get() == 2, flipside::flipside_page),
            when(
                move || selected.get() == 3,
                twentyfortyeight::twentyfortyeight_page,
            ),
            when(move || selected.get() == 4, matchthree::matchthree_page),
            when(move || selected.get() == 5, blockblast::blockblast_page),
            when(move || selected.get() == 6, solitaire::solitaire_page),
            when(move || selected.get() == 7, || dotsboxes::dotsboxes_page(2)),
            when(move || selected.get() == 8, || dotsboxes::dotsboxes_page(1)),
            when(
                move || selected.get() == 9,
                || buttonsoccer::buttonsoccer_page(2),
            ),
            when(move || selected.get() == 10, || minigolf::minigolf_page(2)),
            when(move || selected.get() == 11, fruitmerge::fruitmerge_page),
            when(
                move || selected.get() == 12,
                || fruitduel::fruitduel_page(2),
            ),
            when(move || selected.get() == 13, || samething::page(2)),
        ))
        .any()
    });
    let frames = Frames::new();
    let open = |game, help| {
        eprintln!("opening {help}");
        selected.set(game);
        flush_sync();
        tap(help);
        frames.advance(4.0);
        frames.idle();
    };
    let close = || {
        selected.set(0);
        flush_sync();
        frames.idle();
    };

    // Exercise the actual canvas touch handler with the mock window's board dimensions.
    let place_edge = |horizontal: bool, x: usize, y: usize| {
        let size = day_core::with_tree(|t| {
            let board = t.find_by_id("dotsboxes_board").unwrap();
            t.node_frame(board).unwrap().size
        });
        let side = (size.width * 0.9).min(size.height - 120.0);
        assert!(side > 0.0);
        let p = Point::new(
            (size.width - side) / 2.0
                + (x as f64 + if horizontal { 0.5 } else { 0.0 }) * side / 5.0,
            (size.height - side) / 2.0
                + (y as f64 + if horizontal { 0.0 } else { 0.5 }) * side / 5.0,
        );
        let contact = |phase| Touch::new(1, phase, p);
        emit(
            "dotsboxes_board",
            Event::Touches(vec![contact(TouchPhase::Began), contact(TouchPhase::Ended)]),
        );
    };
    open(7, "dotsboxes_help_done");
    for e in 0..60 {
        if e < 30 {
            place_edge(true, e % 5, e / 5);
        } else {
            place_edge(false, (e - 30) % 6, (e - 30) / 6);
        }
        frames.awake();
        if e == 0 {
            tap("dotsboxes_pause");
            frames.idle();
            tap("board_resume");
            frames.awake();
        }
        frames.advance(0.8);
        if e == 59 {
            frames.awake(); // The winning move still owes the players their result sheet.
            frames.advance(1.0);
            assert!(day_core::with_tree(|t| t
                .find_by_id("board_new_game")
                .is_some()));
        }
        frames.idle();
    }
    close();

    selected.set(8); // A different player count starts a fresh board.
    flush_sync();
    frames.advance(1.0);
    frames.idle();
    place_edge(true, 0, 0);
    frames.advance(0.8);
    frames.awake(); // The computer replied after its delay and its edge is still animating.
    frames.advance(1.0);
    frames.idle();
    place_edge(false, 5, 4);
    frames.awake();
    close(); // An in-flight board and pending AI reply release their native request.

    for (game, help) in [
        (9, "buttonsoccer_help_done"),
        (10, "minigolf_help_done"),
        (11, "fruitmerge_help_done"),
        (13, "samething_help_done"),
    ] {
        open(game, help);
        close();
    }
    selected.set(12);
    flush_sync();
    tap("fruitduel_help_done");
    frames.advance(4.0);
    frames.awake(); // Fruit Duel replaces its targets even if no player swings.
    tap("fruitduel_pause");
    frames.idle();
    tap("board_resume");
    frames.awake();
    close();

    open(1, "pp_help_done");
    for _ in 0..2 {
        key("pp_board", "Enter");
        frames.awake();
        frames.advance(1.0);
        frames.idle();
    }
    close();

    open(2, "fs_help_done");
    key("fs_board", "Enter"); // D3, followed by the computer's reply.
    frames.awake();
    frames.advance(3.0);
    frames.idle();
    close();

    open(3, "tf_help_done");
    for direction in ["ArrowRight", "ArrowLeft"] {
        key("tf_canvas", direction);
        frames.awake();
        frames.advance(1.0);
        frames.idle();
    }
    close();

    // Match Three's resting board keeps its ambience (starlight or tide) moving by design, so
    // it stays awake at rest; closing the game still cancels every frame it asked for.
    selected.set(4);
    flush_sync();
    tap("mt_help_done");
    frames.advance(4.0);
    frames.awake();
    close();
    // With reduced motion there is no ambience: it sleeps and wakes like every other board.
    day::prefs::set(
        "save.matchthree.settings",
        r#"{"shell":{"sounds":true,"vibrations":true,"instructions_shown":false},"reduced":true}"#,
    );
    open(4, "mt_help_done");
    for _ in 0..2 {
        for k in ["Home", "Enter", "ArrowRight", "Enter"] {
            key("mt_board", k);
        }
        frames.awake();
        frames.advance(1.0); // Invalid swap returns to its original layout.
        frames.idle();
    }
    tap("mt_hint");
    frames.awake();
    key("mt_board", "Enter");
    close(); // Cancel while a cascade owns pending frames.

    open(5, "bb_help_done");
    key("bb_canvas", "1");
    frames.advance(1.0);
    frames.awake(); // A held piece's clear preview continues pulsing after pickup settles.
    tap("bb_pause");
    frames.idle();
    tap("bb_resume");
    frames.advance(1.0);
    frames.idle();
    close();

    open(6, "sol_help_done");
    tap("sol_hint"); // Before the first move, there is no elapsed clock to keep frames alive.
    frames.awake();
    frames.advance(5.0);
    frames.idle();
    close();
}
