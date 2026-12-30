//! A small platform game: the level and its fixed-step simulation.
//! `player.js` is the same simulation for exported games; change both together.

use serde::{Deserialize, Serialize};

/// Steps per second.
pub const RATE: f32 = 60.0;
/// Size of the player and of enemies, in tiles.
pub const BODY: (f32, f32) = (0.7, 0.9);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tile {
    #[default]
    Empty,
    Wall,
    Spike,
    Coin,
    Enemy,
    Start,
    Goal,
    /// Throws the player about twice as high as a jump.
    Spring,
}

impl Tile {
    pub const ALL: [(Tile, &'static str); 8] = [
        (Tile::Wall, "Wall"),
        (Tile::Spike, "Spikes"),
        (Tile::Coin, "Coin"),
        (Tile::Enemy, "Enemy"),
        (Tile::Start, "Start"),
        (Tile::Goal, "Goal"),
        (Tile::Spring, "Spring"),
        (Tile::Empty, "Eraser"),
    ];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Level {
    pub name: String,
    pub width: usize,
    pub height: usize,
    pub tiles: Vec<Tile>,
}

impl Level {
    pub fn empty(name: &str) -> Self {
        let (width, height) = (32, 16);
        let mut level = Self {
            name: name.into(),
            width,
            height,
            tiles: vec![Tile::Empty; width * height],
        };
        for x in 0..width {
            level.set(x, height - 1, Tile::Wall);
        }
        level.set(2, height - 2, Tile::Start);
        level.set(width - 3, height - 2, Tile::Goal);
        level
    }

    /// Whether the stored size matches the tiles, for files from outside.
    pub fn valid(&self) -> bool {
        (1..=256).contains(&self.width)
            && (1..=256).contains(&self.height)
            && self.tiles.len() == self.width * self.height
    }

    /// Outside the level: walls to the sides, nothing above or below.
    pub fn tile(&self, x: i32, y: i32) -> Tile {
        if x < 0 || x >= self.width as i32 {
            Tile::Wall
        } else if y < 0 || y >= self.height as i32 {
            Tile::Empty
        } else {
            self.tiles[y as usize * self.width + x as usize]
        }
    }

    pub fn set(&mut self, x: usize, y: usize, tile: Tile) {
        if x >= self.width || y >= self.height {
            return;
        }
        // There is one start: placing it moves it.
        if tile == Tile::Start {
            for t in &mut self.tiles {
                if *t == Tile::Start {
                    *t = Tile::Empty;
                }
            }
        }
        self.tiles[y * self.width + x] = tile;
    }

    fn start(&self) -> (f32, f32) {
        let i = self.tiles.iter().position(|&t| t == Tile::Start);
        let i = i.unwrap_or(0);
        (
            (i % self.width) as f32 + (1.0 - BODY.0) / 2.0,
            (i / self.width) as f32 + 1.0 - BODY.1,
        )
    }

    /// The first level: a little of everything.
    pub fn demo() -> Self {
        let mut level = Self::empty("Level 1");
        let floor = level.height - 1;
        for x in [9, 10] {
            level.set(x, floor, Tile::Spike);
        }
        // Low enough to jump onto: a jump rises about two and a half tiles.
        for x in 13..18 {
            level.set(x, floor - 2, Tile::Wall);
            level.set(x, floor - 3, Tile::Coin);
        }
        for x in [6, 9, 10] {
            level.set(x, floor - 3, Tile::Coin);
        }
        level.set(22, floor - 1, Tile::Enemy);
        for x in [19, 26] {
            level.set(x, floor - 1, Tile::Wall);
        }
        level
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Input {
    pub left: bool,
    pub right: bool,
    pub jump: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Enemy {
    pub x: f32,
    pub y: f32,
    pub direction: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub level: Level,
    pub x: f32,
    pub y: f32,
    pub vy: f32,
    pub grounded: bool,
    pub coins: usize,
    pub deaths: usize,
    pub won: bool,
    pub enemies: Vec<Enemy>,
    start: Level,
}

impl Game {
    pub fn new(level: &Level) -> Self {
        let mut playing = level.clone();
        let mut enemies = Vec::new();
        for (i, tile) in playing.tiles.iter_mut().enumerate() {
            if *tile == Tile::Enemy {
                *tile = Tile::Empty;
                enemies.push(Enemy {
                    x: (i % level.width) as f32 + (1.0 - BODY.0) / 2.0,
                    // Just above the floor, or it would count as inside it.
                    y: (i / level.width) as f32 + 1.0 - BODY.1 - 0.001,
                    direction: -1.0,
                });
            }
        }
        let (x, y) = level.start();
        Self {
            level: playing,
            x,
            y,
            vy: 0.0,
            grounded: false,
            coins: 0,
            deaths: 0,
            won: false,
            enemies,
            start: level.clone(),
        }
    }

    fn die(&mut self) {
        let deaths = self.deaths + 1;
        *self = Self::new(&self.start);
        self.deaths = deaths;
    }

    fn blocked(&self, x: f32, y: f32) -> bool {
        let (w, h) = BODY;
        [(x, y), (x + w, y), (x, y + h), (x + w, y + h)]
            .iter()
            .any(|&(px, py)| self.level.tile(px.floor() as i32, py.floor() as i32) == Tile::Wall)
    }

    /// Advances one step.
    pub fn step(&mut self, input: Input) {
        if self.won {
            return;
        }
        let dt = 1.0 / RATE;
        let run = 6.0 * (f32::from(input.right) - f32::from(input.left));
        if input.jump && self.grounded {
            self.vy = -13.0;
        }
        self.vy = (self.vy + 32.0 * dt).min(18.0);

        let nx = self.x + run * dt;
        if !self.blocked(nx, self.y) {
            self.x = nx;
        }
        let ny = self.y + self.vy * dt;
        self.grounded = false;
        if self.blocked(self.x, ny) {
            // Rest against the tile instead of hovering over it.
            if self.vy > 0.0 {
                self.y = (ny + BODY.1).floor() - BODY.1 - 0.001;
                self.grounded = true;
            } else {
                self.y = ny.floor() + 1.0;
            }
            self.vy = 0.0;
        } else {
            self.y = ny;
        }

        for i in 0..self.enemies.len() {
            let mut e = self.enemies[i];
            let next = e.x + 2.0 * e.direction * dt;
            // Turns at walls and at the edge of its platform.
            let ahead = if e.direction > 0.0 {
                next + BODY.0
            } else {
                next
            };
            let floor = self
                .level
                .tile(ahead.floor() as i32, (e.y + BODY.1 + 0.05).floor() as i32);
            if self.blocked(next, e.y) || floor != Tile::Wall {
                e.direction = -e.direction;
            } else {
                e.x = next;
            }
            self.enemies[i] = e;
        }

        // What the body touches, a little inside its edges.
        let (w, h) = BODY;
        for (px, py) in [
            (0.1, 0.1),
            (w - 0.1, 0.1),
            (0.1, h - 0.1),
            (w - 0.1, h - 0.1),
        ] {
            let (tx, ty) = ((self.x + px).floor() as i32, (self.y + py).floor() as i32);
            match self.level.tile(tx, ty) {
                Tile::Coin => {
                    self.level.set(tx as usize, ty as usize, Tile::Empty);
                    self.coins += 1;
                }
                Tile::Goal => self.won = true,
                Tile::Spring if self.vy >= 0.0 => {
                    self.vy = -18.0;
                    self.grounded = false;
                }
                Tile::Spike => return self.die(),
                _ => {}
            }
        }
        let hit = self
            .enemies
            .iter()
            .position(|e| (e.x - self.x).abs() < BODY.0 && (e.y - self.y).abs() < BODY.1);
        if let Some(i) = hit {
            // Falling onto an enemy removes it.
            if self.vy > 1.0 && self.y + BODY.1 - self.enemies[i].y < 0.5 {
                self.enemies.remove(i);
                self.vy = -9.0;
            } else {
                return self.die();
            }
        }
        if self.y > self.level.height as f32 + 1.0 {
            self.die();
        }
    }
}
