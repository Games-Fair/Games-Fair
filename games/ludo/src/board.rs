// SPDX-License-Identifier: GPL-2.0-or-later
//! Original Ludo board and playing-piece artwork © Games Fair contributors, CC-BY-SA-4.0.
use crate::model::{Game, HOME, Phase, YARD};
use day_pieces::prelude::*;
use gamekit::{
    art::COLORS,
    board_game::{circle, line, text},
};

pub const SURFACE: Color = Color::hex(0x192C32);
const PAPER: Color = Color::hex(0xFFF4D9);
const INK: Color = Color::hex(0x203738);
const CELL: f64 = 32.0;
const SIDE: f64 = CELL * 15.0;
// A quarter of the clockwise outer track, beginning just outside the upper-left yard.
const QUARTER: [(u8, u8); 13] = [
    (1, 6),
    (2, 6),
    (3, 6),
    (4, 6),
    (5, 6),
    (6, 5),
    (6, 4),
    (6, 3),
    (6, 2),
    (6, 1),
    (6, 0),
    (7, 0),
    (8, 0),
];

fn rotate(mut p: Point, q: usize) -> Point {
    for _ in 0..q {
        p = Point::new(SIDE - p.y, p.x);
    }
    p
}

fn center(x: u8, y: u8) -> Point {
    Point::new((f64::from(x) + 0.5) * CELL, (f64::from(y) + 0.5) * CELL)
}

fn track(index: u8) -> Point {
    let (x, y) = QUARTER[usize::from(index % 13)];
    rotate(center(x, y), usize::from(index / 13))
}

fn spot(g: &Game, p: usize, pawn: usize) -> Point {
    let pos = g.pawns[p][pawn];
    if let Some(square) = g.square(p, pos) {
        return track(square);
    }
    let point = if pos == YARD {
        Point::new(
            (2.0 + (pawn % 2) as f64 * 2.0) * CELL,
            (2.0 + (pawn / 2) as f64 * 2.0) * CELL,
        )
    } else {
        center((pos - 50) as u8, 7)
    };
    rotate(point, g.quadrant(p))
}

fn pawn_location(g: &Game, p: usize, pawn: usize) -> (Point, f64) {
    let pos = spot(g, p, pawn);
    let mut index = 0;
    let mut total = 0;
    for seat in 0..g.seats {
        for i in 0..4 {
            if spot(g, seat, i) == pos {
                if (seat, i) == (p, pawn) {
                    index = total;
                }
                total += 1;
            }
        }
    }
    if total == 1 {
        return (pos, if g.pawns[p][pawn] == YARD { 17.0 } else { 12.2 });
    }
    let cols = (total as f64).sqrt().ceil();
    let rows = (total as f64 / cols).ceil();
    let pitch = 28.0 / cols;
    let x = (index as f64 % cols - (cols - 1.0) * 0.5) * pitch;
    let y = ((index as f64 / cols).floor() - (rows - 1.0) * 0.5) * pitch;
    (Point::new(pos.x + x, pos.y + y), pitch * 0.48)
}

fn geometry(size: Size) -> (Point, f64) {
    let scale = ((size.width.min(size.height) - 12.0) / SIDE).max(0.0);
    (
        Point::new(
            (size.width - SIDE * scale) * 0.5,
            (size.height - SIDE * scale) * 0.5,
        ),
        scale,
    )
}

pub fn hit(g: &Game, size: Size, point: Point) -> Option<usize> {
    if g.phase != Phase::Choose || g.turn >= g.humans {
        return None;
    }
    let (origin, scale) = geometry(size);
    if scale <= 0.0 {
        return None;
    }
    let p = Point::new((point.x - origin.x) / scale, (point.y - origin.y) / scale);
    (0..4)
        .filter(|&i| g.can_move(i))
        .filter_map(|i| {
            let (c, r) = pawn_location(g, g.turn, i);
            let dist = (c.x - p.x).hypot(c.y - p.y);
            (dist <= r.max(16.0) + 5.0).then_some((i, dist))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

fn tile(d: &mut Draw, p: Point, color: Color) {
    d.fill(
        Shape::RoundedRect(Rect::new(p.x - 15.3, p.y - 15.3, 30.6, 30.6), 3.0),
        color,
    );
}

fn star(d: &mut Draw, p: Point) {
    let mut path = PathBuilder::new();
    for i in 0..10 {
        let a = std::f64::consts::PI * (i as f64 / 5.0 - 0.5);
        let r = if i % 2 == 0 { 9.5 } else { 4.3 };
        let pt = Point::new(p.x + r * a.cos(), p.y + r * a.sin());
        path = if i == 0 {
            path.move_to(pt)
        } else {
            path.line_to(pt)
        };
    }
    d.fill(path.close().build(), INK);
}

fn board(d: &mut Draw, g: &Game) {
    d.fill(
        Shape::RoundedRect(Rect::new(-3.0, -3.0, SIDE + 6.0, SIDE + 6.0), 10.0),
        INK,
    );
    for q in 0..4 {
        let seat = (0..g.seats).find(|&p| g.quadrant(p) == q);
        let color = seat.map_or(Color::hex(0x8D9D92), |p| COLORS[p]);
        let yard = rotate(Point::new(3.0 * CELL, 3.0 * CELL), q);
        let box_at = |half, radius| {
            Shape::RoundedRect(
                Rect::new(yard.x - half, yard.y - half, half * 2.0, half * 2.0),
                radius,
            )
        };
        d.fill(box_at(95.0, 9.0), color);
        d.fill(box_at(70.0, 22.0), PAPER);
        for i in 0..4 {
            let offset = Point::new(
                (2.0 + (i % 2) as f64 * 2.0) * CELL,
                (2.0 + (i / 2) as f64 * 2.0) * CELL,
            );
            let c = rotate(offset, q);
            circle(d, c, 21.0, color);
            circle(d, c, 17.5, INK);
        }
        for i in 0..13u8 {
            let index = q as u8 * 13 + i;
            let p = track(index);
            tile(d, p, if i == 0 { color } else { PAPER });
            if Game::safe(index) {
                star(d, p);
            }
        }
        for i in 1..=5 {
            tile(d, rotate(center(i, 7), q), color);
        }
        let tip = Point::new(7.5 * CELL, 7.5 * CELL);
        let corner = |y| rotate(Point::new(6.0 * CELL, y * CELL), q);
        d.fill(
            PathBuilder::new()
                .move_to(corner(6.0))
                .line_to(tip)
                .line_to(corner(9.0))
                .close()
                .build(),
            color,
        );
        // The chevron at the lane entrance points toward that player's finish.
        let p = |x, y| rotate(Point::new(x * CELL, y * CELL), q);
        line(d, p(1.3, 7.24), p(1.65, 7.50), 4.0, INK);
        line(d, p(1.65, 7.50), p(1.3, 7.76), 4.0, INK);
    }
    for (p, &color) in COLORS.iter().enumerate().take(g.seats) {
        for i in 0..4 {
            let (c, r) = pawn_location(g, p, i);
            let playable = p == g.turn && p < g.humans && g.phase == Phase::Choose && g.can_move(i);
            if playable {
                circle(d, c, r + 3.2, Color::WHITE);
            }
            circle(d, Point::new(c.x, c.y + 1.1), r + 0.8, INK);
            circle(d, c, r - 0.8, color);
            if g.pawns[p][i] == HOME {
                circle(d, c, r * 0.33, INK);
            } else {
                text(
                    d,
                    &gamekit::res::str::party_count((i + 1) as f64).format(),
                    c,
                    r * 1.25,
                    INK,
                );
            }
        }
    }
}

pub fn draw(d: &mut Draw, s: Size, g: &Game) {
    let (origin, scale) = geometry(s);
    if scale > 0.0 {
        d.transformed(
            Affine::scale(scale, scale).then(Affine::translate(origin.x, origin.y)),
            |d| board(d, g),
        );
    }
}

pub fn die(d: &mut Draw, s: Size, value: u8, color: Color) {
    let side = s.width.min(s.height);
    let x = (s.width - side) / 2.0;
    let y = (s.height - side) / 2.0;
    d.fill(
        Shape::RoundedRect(
            Rect::new(x + 1.0, y + 1.0, side - 2.0, side - 2.0),
            side * 0.22,
        ),
        color,
    );
    let pip = |d: &mut Draw, col: f64, row: f64| {
        circle(
            d,
            Point::new(x + col * side, y + row * side),
            side * 0.078,
            INK,
        )
    };
    if value % 2 == 1 {
        pip(d, 0.5, 0.5);
    }
    if value >= 2 {
        pip(d, 0.29, 0.29);
        pip(d, 0.71, 0.71);
    }
    if value >= 4 {
        pip(d, 0.71, 0.29);
        pip(d, 0.29, 0.71);
    }
    if value == 6 {
        pip(d, 0.29, 0.5);
        pip(d, 0.71, 0.5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_track_square_is_distinct_and_each_lane_leaves_at_its_own_gate() {
        let mut cells = std::collections::HashSet::new();
        for i in 0..52 {
            let p = track(i);
            assert!(cells.insert((p.x as i32, p.y as i32)));
        }
        for seats in 2..=4 {
            let mut g = Game::new(seats, 0, 1);
            for player in 0..seats {
                g.pawns[player][0] = 50;
                let gate = spot(&g, player, 0);
                g.pawns[player][0] = 51;
                let lane = spot(&g, player, 0);
                assert_eq!((gate.x - lane.x).hypot(gate.y - lane.y), CELL);
            }
        }
    }
}
