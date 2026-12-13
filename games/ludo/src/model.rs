// SPDX-License-Identifier: GPL-2.0-or-later
use serde::{Deserialize, Serialize};

pub const YARD: i8 = -1;
pub const HOME: i8 = 56;
const LAST_SHARED: i8 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Roll,
    Choose,
    Moving { pawn: usize, left: u8 },
    Pass,
    Won,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Game {
    pub humans: usize,
    pub seats: usize,
    pub turn: usize,
    pub pawns: [[i8; 4]; 4],
    pub phase: Phase,
    pub die: u8,
    rng: u64,
}

impl Game {
    pub fn new(humans: usize, opponents: usize, seed: u64) -> Self {
        let humans = humans.clamp(1, 4);
        Self {
            humans,
            seats: if humans == 1 {
                1 + opponents.clamp(1, 3)
            } else {
                humans
            },
            turn: 0,
            pawns: [[YARD; 4]; 4],
            phase: Phase::Roll,
            die: 0,
            rng: seed.max(1),
        }
    }

    pub fn valid(&self) -> bool {
        if !(1..=4).contains(&self.humans)
            || !(2..=4).contains(&self.seats)
            || (self.humans > 1 && self.seats != self.humans)
            || self.turn >= self.seats
            || self.rng == 0
            || self.die > 6
            || !self
                .pawns
                .iter()
                .flatten()
                .all(|p| (YARD..=HOME).contains(p))
            || self.pawns[self.seats..].iter().any(|row| row != &[YARD; 4])
        {
            return false;
        }
        let winner = self.pawns.iter().position(|row| row == &[HOME; 4]);
        if self.phase == Phase::Won {
            return winner == Some(self.turn) && self.die != 0;
        }
        if winner.is_some() || self.phase != Phase::Roll && self.die == 0 {
            return false;
        }
        match self.phase {
            Phase::Choose => (0..4).any(|p| self.can_move(p)),
            Phase::Pass => !(0..4).any(|p| self.can_move(p)),
            Phase::Moving { pawn, left } => {
                pawn < 4 && (1..=self.die).contains(&left) && {
                    let pos = self.pawns[self.turn][pawn];
                    if pos == YARD {
                        self.die == 6 && left == 1
                    } else {
                        pos + left as i8 <= HOME
                    }
                }
            }
            Phase::Roll | Phase::Won => true,
        }
    }

    pub fn quadrant(&self, player: usize) -> usize {
        if self.seats == 2 { player * 2 } else { player }
    }

    pub fn square(&self, player: usize, pos: i8) -> Option<u8> {
        (0..=LAST_SHARED)
            .contains(&pos)
            .then(|| (self.quadrant(player) as u8 * 13 + pos as u8) % 52)
    }

    pub fn safe(square: u8) -> bool {
        matches!(square % 13, 0 | 8)
    }

    fn destination(&self, pawn: usize) -> Option<i8> {
        let pos = *self.pawns[self.turn].get(pawn)?;
        if pos == YARD {
            return (self.die == 6).then_some(0);
        }
        let dest = pos + self.die as i8;
        (self.die > 0 && dest <= HOME).then_some(dest)
    }

    pub fn can_move(&self, pawn: usize) -> bool {
        self.destination(pawn).is_some()
    }

    pub fn roll(&mut self) {
        if self.phase != Phase::Roll {
            return;
        }
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.set_die((self.rng % 6 + 1) as u8);
    }

    fn set_die(&mut self, die: u8) {
        self.die = die;
        self.phase = if (0..4).any(|p| self.can_move(p)) {
            Phase::Choose
        } else {
            Phase::Pass
        };
    }

    pub fn choose(&mut self, pawn: usize) {
        if self.phase == Phase::Choose && self.can_move(pawn) {
            let left = if self.pawns[self.turn][pawn] == YARD {
                1
            } else {
                self.die
            };
            self.phase = Phase::Moving { pawn, left };
        }
    }

    fn end_turn(&mut self) {
        if self.die != 6 {
            self.turn = (self.turn + 1) % self.seats;
        }
        self.phase = Phase::Roll;
    }

    fn capturable(&self, square: Option<u8>, player: usize, pos: i8) -> bool {
        player != self.turn
            && square.is_some_and(|s| !Self::safe(s))
            && self.square(player, pos) == square
    }

    fn computer_choice(&self) -> Option<usize> {
        (0..4)
            .filter_map(|pawn| {
                let dest = self.destination(pawn)?;
                let square = self.square(self.turn, dest);
                let capture = self.pawns[..self.seats]
                    .iter()
                    .enumerate()
                    .any(|(p, row)| row.iter().any(|&pos| self.capturable(square, p, pos)));
                let priority = (
                    dest == HOME,
                    capture,
                    self.pawns[self.turn][pawn] == YARD,
                    dest > LAST_SHARED || square.is_some_and(Self::safe),
                    dest,
                );
                Some((priority, pawn))
            })
            .max()
            .map(|(_, pawn)| pawn)
    }

    pub fn automatic_delay(&self) -> Option<f64> {
        match self.phase {
            Phase::Moving { .. } => Some(0.12),
            Phase::Pass => Some(0.95),
            Phase::Roll | Phase::Choose if self.turn >= self.humans => Some(0.68),
            _ => None,
        }
    }

    /// Advance exactly one visible step. Report captures and arrivals for feedback.
    pub fn advance(&mut self) -> bool {
        match self.phase {
            Phase::Roll if self.turn >= self.humans => self.roll(),
            Phase::Choose if self.turn >= self.humans => {
                if let Some(pawn) = self.computer_choice() {
                    self.choose(pawn);
                }
            }
            Phase::Pass => self.end_turn(),
            Phase::Moving { pawn, left } => {
                self.pawns[self.turn][pawn] += 1;
                if left > 1 {
                    self.phase = Phase::Moving {
                        pawn,
                        left: left - 1,
                    };
                    return false;
                }
                let pos = self.pawns[self.turn][pawn];
                let square = self.square(self.turn, pos);
                let mut scored = pos == HOME;
                for p in 0..self.seats {
                    for i in 0..4 {
                        if self.capturable(square, p, self.pawns[p][i]) {
                            self.pawns[p][i] = YARD;
                            scored = true;
                        }
                    }
                }
                if self.pawns[self.turn] == [HOME; 4] {
                    self.phase = Phase::Won;
                } else {
                    self.end_turn();
                }
                return scored;
            }
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(g: &mut Game, die: u8, pawn: usize) {
        g.set_die(die);
        g.choose(pawn);
        while matches!(g.phase, Phase::Moving { .. } | Phase::Pass) {
            g.advance();
        }
    }

    #[test]
    fn entry_bonus_safe_squares_and_capture_after_passing() {
        let mut g = Game::new(2, 0, 31);
        play(&mut g, 3, 0);
        assert_eq!((g.turn, g.pawns[0]), (1, [YARD; 4]));
        play(&mut g, 6, 0);
        assert_eq!((g.turn, g.pawns[1][0]), (1, 0));
        g.pawns[0] = [27, 28, 28, 34];
        play(&mut g, 2, 0);
        assert_eq!(g.pawns[0], [27, YARD, YARD, 34]);
        g.turn = 1;
        play(&mut g, 6, 0);
        assert_eq!((g.turn, g.pawns[0][3]), (1, 34));
    }

    #[test]
    fn private_lane_exact_finish_and_victory() {
        let mut g = Game::new(4, 0, 5);
        g.pawns[0] = [HOME, HOME, HOME, 50];
        g.pawns[1][0] = 38;
        play(&mut g, 5, 3);
        assert_eq!(g.pawns[1][0], 38);
        g.turn = 0;
        g.set_die(2);
        assert_eq!(g.phase, Phase::Pass);
        assert!(!g.can_move(3));
        play(&mut g, 1, 3);
        assert_eq!((g.turn, g.phase), (0, Phase::Won));
        assert!(g.valid());
        let won = g.clone();
        g.roll();
        g.choose(0);
        g.advance();
        assert_eq!(g, won);
    }

    #[test]
    fn every_seat_count_finishes_and_midturn_saves_replay() {
        for (humans, bots) in [(1, 1), (1, 2), (1, 3), (2, 0), (3, 0), (4, 0)] {
            let mut g = Game::new(humans, bots, 37);
            for _ in 0..25000 {
                assert!(g.valid());
                if g.phase == Phase::Won {
                    break;
                }
                if g.phase == Phase::Roll && g.turn < g.humans {
                    g.roll();
                } else if g.phase == Phase::Choose && g.turn < g.humans {
                    g.choose(g.computer_choice().expect("legal move"));
                } else {
                    let mut restored: Game =
                        serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
                    assert!(restored.valid());
                    restored.advance();
                    g.advance();
                    assert_eq!(g, restored);
                }
            }
            assert_eq!(g.phase, Phase::Won);
        }
    }
}
