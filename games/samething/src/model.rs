// SPDX-License-Identifier: GPL-2.0-or-later
use serde::{Deserialize, Serialize};

pub const SLOTS: usize = 8;
pub const SYMBOLS: u8 = 32;
pub const GOAL: u8 = 10;
pub const REVEAL: f64 = 0.85;

#[derive(Clone, Serialize, Deserialize)]
pub struct Game {
    pub humans: usize,
    pub difficulty: usize,
    pub cards: [[u8; SLOTS]; 2],
    pub scores: [u8; 2],
    pub answer: u8,
    pub reveal: f64,
    pub last: usize,
    pub misses: [Option<usize>; 2],
    pub cooldown: [f64; 2],
    pub cpu_wait: f64,
    pub deal_age: f64,
    seed: u64,
}

#[derive(Debug, PartialEq)]
pub enum Pick {
    Correct,
    Wrong,
}

impl Game {
    pub fn new(humans: usize, seed: u64) -> Self {
        let mut g = Self {
            humans: humans.clamp(1, 2),
            seed,
            difficulty: 1,
            cards: [[0; SLOTS]; 2],
            scores: [0; 2],
            answer: 0,
            reveal: 0.,
            last: 0,
            misses: [None; 2],
            cooldown: [0.; 2],
            cpu_wait: 0.,
            deal_age: 0.,
        };
        g.deal();
        g
    }
    fn random(&mut self, limit: usize) -> usize {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.seed >> 32) as usize) % limit
    }
    fn shuffle(&mut self, deck: &mut [u8]) {
        for i in (1..deck.len()).rev() {
            deck.swap(i, self.random(i + 1));
        }
    }
    pub fn set_cpu_timer(&mut self) {
        self.cpu_wait = [5.6, 3.5, 1.8][self.difficulty] + self.random(250) as f64 / 100.;
    }
    fn deal(&mut self) {
        let mut deck = std::array::from_fn::<_, { SYMBOLS as usize }, _>(|i| i as u8);
        self.shuffle(&mut deck);
        self.answer = deck[SLOTS - 1];
        // Adjacent slices overlap in exactly one place before we shuffle each hand.
        for side in 0..2 {
            let start = side * (SLOTS - 1);
            let mut hand = [0; SLOTS];
            hand.copy_from_slice(&deck[start..start + SLOTS]);
            self.shuffle(&mut hand);
            self.cards[side] = hand;
        }
        self.deal_age = 0.;
        self.cooldown = [0.; 2];
        self.misses = [None; 2];
        self.set_cpu_timer();
    }
    pub fn finished(&self) -> bool {
        self.scores.contains(&GOAL)
    }
    pub fn pick(&mut self, side: usize, slot: usize) -> Option<Pick> {
        if self.finished() || self.reveal > 0. || self.cooldown[side] > 0. {
            return None;
        }
        let correct = self.cards[side][slot] == self.answer;
        let scorer = if correct { side } else { 1 - side };
        self.scores[scorer] += 1;
        self.last = scorer;
        if correct {
            self.reveal = REVEAL;
            Some(Pick::Correct)
        } else {
            self.misses[side] = Some(slot);
            self.cooldown[side] = 0.45;
            Some(Pick::Wrong)
        }
    }
    pub fn advance(&mut self, dt: f64) -> Option<Pick> {
        if self.finished() {
            return None;
        }
        self.deal_age = (self.deal_age + dt).min(1.);
        for cd in &mut self.cooldown {
            *cd = (*cd - dt).max(0.);
        }
        if self.reveal > 0. {
            self.reveal = (self.reveal - dt).max(0.);
            if self.reveal == 0. {
                self.deal();
            }
        } else if self.humans == 1 {
            self.cpu_wait -= dt;
            if self.cpu_wait <= 0. {
                let wrong = self.random(100) < [22, 10, 3][self.difficulty];
                let slot = self.cards[1]
                    .iter()
                    .position(|&id| id == self.answer)
                    .expect("dealt cards share their answer");
                let slot = if wrong {
                    (slot + 1 + self.random(SLOTS - 1)) % SLOTS
                } else {
                    slot
                };
                self.set_cpu_timer();
                return self.pick(1, slot);
            }
        }
        None
    }
    pub fn valid(&self) -> bool {
        (1..=2).contains(&self.humans)
            && self.difficulty < 3
            && self.last < 2
            && self.scores.iter().all(|&s| s <= GOAL)
            && self.scores != [GOAL; 2]
            && self.cards.iter().all(|c| {
                c.iter()
                    .enumerate()
                    .all(|(i, s)| *s < SYMBOLS && !c[..i].contains(s))
            })
            && self.cards[0].contains(&self.answer)
            && self.cards[1].contains(&self.answer)
            && self.cards[0]
                .iter()
                .filter(|s| self.cards[1].contains(s))
                .count()
                == 1
            && self.misses.iter().flatten().all(|&i| i < SLOTS)
            && self.cooldown.iter().all(|v| (0.0..=0.45).contains(v))
            && (0.0..=REVEAL).contains(&self.reveal)
            && (0.0..=1.).contains(&self.deal_age)
            && self.cpu_wait.is_finite()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_deal_has_one_pair_and_only_one_scoring_touch() {
        for seed in 0..128 {
            let mut g = Game::new(2, seed);
            for n in 1..=GOAL {
                assert!(g.valid());
                let slot = g.cards[0].iter().position(|&i| i == g.answer).unwrap();
                let other = g.cards[1].iter().position(|&i| i == g.answer).unwrap();
                assert_eq!(g.pick(0, slot), Some(Pick::Correct));
                assert_eq!(g.pick(1, other), None);
                assert_eq!(g.scores, [n, 0]);
                g.advance(REVEAL);
            }
            assert!(g.finished() && g.valid());
        }
    }
    #[test]
    fn misses_award_the_opponent_and_keep_the_deal() {
        let mut g = Game::new(2, 19);
        let cards = g.cards;
        let miss = cards[0].iter().position(|&i| i != g.answer).unwrap();
        for _ in 0..GOAL {
            assert_eq!(g.pick(0, miss), Some(Pick::Wrong));
            assert_eq!(g.pick(0, miss), None);
            g.advance(0.5);
        }
        assert_eq!(g.scores, [0, GOAL]);
        assert_eq!(g.cards, cards);
    }
    #[test]
    fn computer_can_finish_a_saved_match() {
        let g = Game::new(1, 9);
        let mut restored: Game = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        for _ in 0..4000 {
            restored.advance(0.1);
        }
        assert!(restored.finished() && restored.valid());
    }
}
