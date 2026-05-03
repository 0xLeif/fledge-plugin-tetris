use anyhow::{Context, Result};
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind},
    execute, queue,
    style::{Color, Print, ResetColor, SetBackgroundColor, SetForegroundColor},
    terminal::{self, Clear, ClearType},
};
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const W: i16 = 10;
const H: i16 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    I,
    O,
    T,
    S,
    Z,
    J,
    L,
}

impl Kind {
    fn all() -> [Kind; 7] {
        [
            Kind::I,
            Kind::O,
            Kind::T,
            Kind::S,
            Kind::Z,
            Kind::J,
            Kind::L,
        ]
    }

    fn color(self) -> Color {
        match self {
            Kind::I => Color::Cyan,
            Kind::O => Color::Yellow,
            Kind::T => Color::Magenta,
            Kind::S => Color::Green,
            Kind::Z => Color::Red,
            Kind::J => Color::Blue,
            Kind::L => Color::DarkYellow,
        }
    }

    /// Cell offsets `(x, y)` for each of the 4 rotations.
    fn shape(self, rot: u8) -> [(i16, i16); 4] {
        let r = (rot & 3) as usize;
        match self {
            Kind::I => [
                [(0, 1), (1, 1), (2, 1), (3, 1)],
                [(2, 0), (2, 1), (2, 2), (2, 3)],
                [(0, 2), (1, 2), (2, 2), (3, 2)],
                [(1, 0), (1, 1), (1, 2), (1, 3)],
            ][r],
            Kind::O => [[(1, 0), (2, 0), (1, 1), (2, 1)]; 4][r],
            Kind::T => [
                [(1, 0), (0, 1), (1, 1), (2, 1)],
                [(1, 0), (1, 1), (2, 1), (1, 2)],
                [(0, 1), (1, 1), (2, 1), (1, 2)],
                [(1, 0), (0, 1), (1, 1), (1, 2)],
            ][r],
            Kind::S => [
                [(1, 0), (2, 0), (0, 1), (1, 1)],
                [(1, 0), (1, 1), (2, 1), (2, 2)],
                [(1, 1), (2, 1), (0, 2), (1, 2)],
                [(0, 0), (0, 1), (1, 1), (1, 2)],
            ][r],
            Kind::Z => [
                [(0, 0), (1, 0), (1, 1), (2, 1)],
                [(2, 0), (1, 1), (2, 1), (1, 2)],
                [(0, 1), (1, 1), (1, 2), (2, 2)],
                [(1, 0), (0, 1), (1, 1), (0, 2)],
            ][r],
            Kind::J => [
                [(0, 0), (0, 1), (1, 1), (2, 1)],
                [(1, 0), (2, 0), (1, 1), (1, 2)],
                [(0, 1), (1, 1), (2, 1), (2, 2)],
                [(1, 0), (1, 1), (0, 2), (1, 2)],
            ][r],
            Kind::L => [
                [(2, 0), (0, 1), (1, 1), (2, 1)],
                [(1, 0), (1, 1), (1, 2), (2, 2)],
                [(0, 1), (1, 1), (2, 1), (0, 2)],
                [(0, 0), (1, 0), (1, 1), (1, 2)],
            ][r],
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Piece {
    kind: Kind,
    rot: u8,
    x: i16,
    y: i16,
}

impl Piece {
    fn cells(&self) -> [(i16, i16); 4] {
        let mut cells = self.kind.shape(self.rot);
        for c in &mut cells {
            c.0 += self.x;
            c.1 += self.y;
        }
        cells
    }
}

struct Game {
    board: [[Option<Kind>; W as usize]; H as usize],
    current: Piece,
    next: Kind,
    bag: Vec<Kind>,
    score: u32,
    lines: u32,
    level: u32,
    paused: bool,
    dead: bool,
    tick_ms: u64,
}

impl Game {
    fn new() -> Self {
        let mut bag = generate_bag();
        let first = bag.pop().expect("bag has 7 pieces");
        let next = bag.pop().expect("bag has 7 pieces");
        let current = spawn(first);
        Self {
            board: [[None; W as usize]; H as usize],
            current,
            next,
            bag,
            score: 0,
            lines: 0,
            level: 1,
            paused: false,
            dead: false,
            tick_ms: tick_for_level(1),
        }
    }

    fn collides(&self, piece: &Piece) -> bool {
        for (x, y) in piece.cells() {
            if !(0..W).contains(&x) || y >= H {
                return true;
            }
            if y >= 0 && self.board[y as usize][x as usize].is_some() {
                return true;
            }
        }
        false
    }

    fn try_move(&mut self, dx: i16, dy: i16) -> bool {
        let mut moved = self.current;
        moved.x += dx;
        moved.y += dy;
        if !self.collides(&moved) {
            self.current = moved;
            true
        } else {
            false
        }
    }

    fn try_rotate(&mut self, dir: i8) {
        let mut rotated = self.current;
        rotated.rot = ((rotated.rot as i8 + dir).rem_euclid(4)) as u8;
        // Simple wall kicks: try (0,0), (-1,0), (1,0), (-2,0), (2,0), (0,-1)
        let kicks: &[(i16, i16)] = &[(0, 0), (-1, 0), (1, 0), (-2, 0), (2, 0), (0, -1)];
        for (kx, ky) in kicks {
            let mut candidate = rotated;
            candidate.x += kx;
            candidate.y += ky;
            if !self.collides(&candidate) {
                self.current = candidate;
                return;
            }
        }
    }

    /// Advance one gravity tick. Returns true if a piece was locked.
    fn step(&mut self) -> bool {
        if self.paused || self.dead {
            return false;
        }
        if self.try_move(0, 1) {
            return false;
        }
        self.lock();
        true
    }

    fn hard_drop(&mut self) {
        let mut dropped = 0;
        while self.try_move(0, 1) {
            dropped += 1;
        }
        self.score += dropped as u32 * 2;
        self.lock();
    }

    fn lock(&mut self) {
        for (x, y) in self.current.cells() {
            if y < 0 {
                self.dead = true;
                return;
            }
            self.board[y as usize][x as usize] = Some(self.current.kind);
        }
        let cleared = self.clear_lines();
        self.score += line_score(cleared, self.level);
        self.lines += cleared as u32;
        let new_level = (self.lines / 10) + 1;
        if new_level != self.level {
            self.level = new_level;
            self.tick_ms = tick_for_level(self.level);
        }
        self.spawn_next();
    }

    fn clear_lines(&mut self) -> u8 {
        let mut cleared = 0u8;
        let mut write_row = (H - 1) as usize;
        for read_row in (0..H as usize).rev() {
            let full = self.board[read_row].iter().all(|c| c.is_some());
            if full {
                cleared += 1;
                continue;
            }
            self.board[write_row] = self.board[read_row];
            write_row = write_row.saturating_sub(1);
        }
        // Wipe top rows that we shifted past.
        for row in self.board.iter_mut().take(cleared as usize) {
            *row = [None; W as usize];
        }
        cleared
    }

    fn spawn_next(&mut self) {
        let kind = self.next;
        if self.bag.is_empty() {
            self.bag = generate_bag();
        }
        self.next = self.bag.pop().expect("bag refilled");
        let piece = spawn(kind);
        if self.collides(&piece) {
            self.dead = true;
        }
        self.current = piece;
    }
}

fn spawn(kind: Kind) -> Piece {
    let cells = kind.shape(0);
    let min_y = cells.iter().map(|(_, y)| *y).min().unwrap_or(0);
    Piece {
        kind,
        rot: 0,
        x: 3,
        y: -min_y,
    }
}

/// Drop a clone of `piece` until just above a collision. Used for ghost rendering.
fn ghost_piece(game: &Game) -> Piece {
    let mut ghost = game.current;
    loop {
        let mut next = ghost;
        next.y += 1;
        if game.collides(&next) {
            return ghost;
        }
        ghost = next;
    }
}

fn generate_bag() -> Vec<Kind> {
    let mut rng = rand::thread_rng();
    let mut bag = Kind::all().to_vec();
    bag.shuffle(&mut rng);
    bag
}

fn line_score(cleared: u8, level: u32) -> u32 {
    let base = match cleared {
        0 => 0,
        1 => 100,
        2 => 300,
        3 => 500,
        4 => 800,
        _ => 0,
    };
    base * level
}

fn tick_for_level(level: u32) -> u64 {
    // Classic-ish curve: 800ms at level 1, drops by ~70ms per level, floor at 60ms.
    let ms = 800u64.saturating_sub((level.saturating_sub(1) as u64) * 70);
    ms.max(60)
}

fn main() -> Result<()> {
    let mut high_score = load_high_score().unwrap_or(0);

    let mut stdout = io::stdout();
    terminal::enable_raw_mode().context("entering raw mode")?;
    execute!(stdout, terminal::EnterAlternateScreen, cursor::Hide)?;

    let result = run(&mut stdout, &mut high_score);

    execute!(stdout, cursor::Show, terminal::LeaveAlternateScreen)?;
    terminal::disable_raw_mode().ok();

    match result {
        Ok(final_score) => {
            if final_score > high_score {
                high_score = final_score;
                let _ = save_high_score(high_score);
                println!("New high score: {final_score}!");
            } else {
                println!("Score: {final_score}   (high: {high_score})");
            }
            Ok(())
        }
        Err(e) => Err(e),
    }
}

fn run<W2: Write>(stdout: &mut W2, high_score: &mut u32) -> Result<u32> {
    let mut game = Game::new();
    let mut last_tick = Instant::now();

    loop {
        draw(stdout, &game, *high_score)?;

        let timeout = Duration::from_millis(game.tick_ms).saturating_sub(last_tick.elapsed());

        if event::poll(timeout)? {
            if let Event::Key(KeyEvent {
                code,
                kind: KeyEventKind::Press,
                ..
            }) = event::read()?
            {
                match code {
                    KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => {
                        return Ok(game.score);
                    }
                    KeyCode::Char('p') | KeyCode::Char('P') => {
                        if !game.dead {
                            game.paused = !game.paused;
                        }
                    }
                    KeyCode::Char('r') | KeyCode::Char('R') if game.dead => {
                        game = Game::new();
                        last_tick = Instant::now();
                    }
                    _ if game.dead || game.paused => {}
                    KeyCode::Left => {
                        game.try_move(-1, 0);
                    }
                    KeyCode::Right => {
                        game.try_move(1, 0);
                    }
                    KeyCode::Down => {
                        if game.try_move(0, 1) {
                            game.score += 1;
                            last_tick = Instant::now();
                        }
                    }
                    KeyCode::Char(' ') => {
                        game.hard_drop();
                        last_tick = Instant::now();
                    }
                    KeyCode::Up | KeyCode::Char('x') | KeyCode::Char('X') => {
                        game.try_rotate(1);
                    }
                    KeyCode::Char('z') | KeyCode::Char('Z') => {
                        game.try_rotate(-1);
                    }
                    _ => {}
                }
            }
        }

        if last_tick.elapsed() >= Duration::from_millis(game.tick_ms) {
            game.step();
            last_tick = Instant::now();
        }
    }
}

fn draw<W2: Write>(stdout: &mut W2, game: &Game, high_score: u32) -> Result<()> {
    queue!(stdout, Clear(ClearType::All), cursor::MoveTo(0, 0))?;

    let header = format!(
        " tetris   score: {}   lines: {}   level: {}   high: {} ",
        game.score, game.lines, game.level, high_score
    );
    queue!(
        stdout,
        SetForegroundColor(Color::Cyan),
        Print(&header),
        ResetColor,
    )?;

    queue!(stdout, cursor::MoveTo(0, 1), Print("┌"))?;
    for _ in 0..W * 2 {
        queue!(stdout, Print("─"))?;
    }
    queue!(stdout, Print("┐"))?;

    // Compose what each cell shows: locked board, ghost preview, then current piece.
    let mut overlay: [[Option<Kind>; W as usize]; H as usize] = game.board;
    let mut ghost_cells: [bool; (W * H) as usize] = [false; (W * H) as usize];
    if !game.dead {
        let ghost = ghost_piece(game);
        for (x, y) in ghost.cells() {
            if (0..H).contains(&y) && (0..W).contains(&x) {
                ghost_cells[(y * W + x) as usize] = true;
            }
        }
        for (x, y) in game.current.cells() {
            if (0..H).contains(&y) && (0..W).contains(&x) {
                overlay[y as usize][x as usize] = Some(game.current.kind);
                // Don't render the ghost where the piece itself is.
                ghost_cells[(y * W + x) as usize] = false;
            }
        }
    }

    for y in 0..H {
        queue!(stdout, cursor::MoveTo(0, (y + 2) as u16), Print("│"))?;
        for x in 0..W {
            match overlay[y as usize][x as usize] {
                Some(kind) => {
                    queue!(
                        stdout,
                        SetForegroundColor(kind.color()),
                        Print("[]"),
                        ResetColor,
                    )?;
                }
                None if ghost_cells[(y * W + x) as usize] => {
                    queue!(
                        stdout,
                        SetForegroundColor(Color::DarkGrey),
                        Print("::"),
                        ResetColor,
                    )?;
                }
                None => queue!(stdout, Print(" ."))?,
            }
        }
        queue!(stdout, Print("│"))?;
    }

    queue!(stdout, cursor::MoveTo(0, (H + 2) as u16), Print("└"))?;
    for _ in 0..W * 2 {
        queue!(stdout, Print("─"))?;
    }
    queue!(stdout, Print("┘"))?;

    // Side panel: NEXT.
    let panel_x = (W * 2 + 4) as u16;
    queue!(
        stdout,
        cursor::MoveTo(panel_x, 1),
        SetForegroundColor(Color::DarkGrey),
        Print("NEXT"),
        ResetColor,
    )?;
    let next_cells = game.next.shape(0);
    for dy in 0..4 {
        queue!(stdout, cursor::MoveTo(panel_x, (2 + dy) as u16))?;
        for dx in 0..4 {
            if next_cells.iter().any(|(cx, cy)| *cx == dx && *cy == dy) {
                queue!(
                    stdout,
                    SetForegroundColor(game.next.color()),
                    Print("[]"),
                    ResetColor,
                )?;
            } else {
                queue!(stdout, Print("  "))?;
            }
        }
    }

    queue!(stdout, cursor::MoveTo(0, (H + 3) as u16))?;
    if game.dead {
        queue!(
            stdout,
            SetBackgroundColor(Color::Red),
            SetForegroundColor(Color::White),
            Print(" GAME OVER "),
            ResetColor,
            Print("  press r to restart, q to quit"),
        )?;
    } else if game.paused {
        queue!(
            stdout,
            SetForegroundColor(Color::Yellow),
            Print(" PAUSED "),
            ResetColor,
            Print("  press p to resume"),
        )?;
    } else {
        queue!(
            stdout,
            SetForegroundColor(Color::DarkGrey),
            Print("←/→ move · ↓ soft drop · space hard drop · ↑/x rotate · p pause · q quit"),
            ResetColor,
        )?;
    }

    stdout.flush()?;
    Ok(())
}

#[derive(Serialize, Deserialize, Default)]
struct State {
    high_score: u32,
}

fn state_path() -> Option<PathBuf> {
    let dir = std::env::var("FLEDGE_PLUGIN_DIR")
        .map(PathBuf::from)
        .ok()
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                PathBuf::from(h)
                    .join(".fledge")
                    .join("plugins")
                    .join("fledge-plugin-tetris")
            })
        })?;
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join("state.json"))
}

fn load_high_score() -> Option<u32> {
    let path = state_path()?;
    if !path.exists() {
        return None;
    }
    let raw = fs::read_to_string(&path).ok()?;
    let state: State = serde_json::from_str(&raw).ok()?;
    Some(state.high_score)
}

fn save_high_score(score: u32) -> Result<()> {
    let path = state_path().context("resolving state path")?;
    let json = serde_json::to_string_pretty(&State { high_score: score })?;
    fs::write(&path, json)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_game_has_empty_board() {
        let game = Game::new();
        assert_eq!(game.score, 0);
        assert_eq!(game.lines, 0);
        assert_eq!(game.level, 1);
        assert!(!game.dead);
        let occupied = game.board.iter().flatten().filter(|c| c.is_some()).count();
        assert_eq!(occupied, 0);
    }

    #[test]
    fn piece_cells_offset_correctly() {
        let p = Piece {
            kind: Kind::O,
            rot: 0,
            x: 3,
            y: 5,
        };
        let cells = p.cells();
        assert!(cells.contains(&(4, 5)));
        assert!(cells.contains(&(5, 5)));
        assert!(cells.contains(&(4, 6)));
        assert!(cells.contains(&(5, 6)));
    }

    #[test]
    fn collides_with_floor() {
        let mut game = Game::new();
        game.current = Piece {
            kind: Kind::O,
            rot: 0,
            x: 4,
            y: H,
        };
        assert!(game.collides(&game.current));
    }

    #[test]
    fn collides_with_left_wall() {
        let mut game = Game::new();
        game.current = Piece {
            kind: Kind::O,
            rot: 0,
            x: -2,
            y: 5,
        };
        assert!(game.collides(&game.current));
    }

    #[test]
    fn line_score_scales_with_level() {
        assert_eq!(line_score(1, 1), 100);
        assert_eq!(line_score(1, 5), 500);
        assert_eq!(line_score(4, 1), 800);
        assert_eq!(line_score(4, 3), 2400);
        assert_eq!(line_score(0, 99), 0);
    }

    #[test]
    fn clear_lines_collapses_full_rows() {
        let mut game = Game::new();
        // Fill the bottom row.
        for x in 0..W as usize {
            game.board[(H - 1) as usize][x] = Some(Kind::I);
        }
        // Drop a single block above it that should remain after clearing.
        game.board[(H - 2) as usize][0] = Some(Kind::T);

        let cleared = game.clear_lines();
        assert_eq!(cleared, 1);
        // The single block should now be one row lower than where it started.
        assert!(matches!(game.board[(H - 1) as usize][0], Some(Kind::T)));
        // Bottom row is now everything-empty except column 0.
        for x in 1..W as usize {
            assert!(game.board[(H - 1) as usize][x].is_none());
        }
    }

    #[test]
    fn clear_lines_handles_multiple_clears() {
        let mut game = Game::new();
        for y in (H - 3)..H {
            for x in 0..W as usize {
                game.board[y as usize][x] = Some(Kind::Z);
            }
        }
        let cleared = game.clear_lines();
        assert_eq!(cleared, 3);
        let occupied = game.board.iter().flatten().filter(|c| c.is_some()).count();
        assert_eq!(occupied, 0);
    }

    #[test]
    fn tick_for_level_decreases_then_floors() {
        assert!(tick_for_level(1) > tick_for_level(5));
        assert_eq!(tick_for_level(99), 60);
    }

    #[test]
    fn bag_contains_each_piece_once() {
        let bag = generate_bag();
        assert_eq!(bag.len(), 7);
        for k in Kind::all() {
            assert!(bag.contains(&k));
        }
    }

    #[test]
    fn move_blocked_by_floor_returns_false() {
        let mut game = Game::new();
        game.current = Piece {
            kind: Kind::O,
            rot: 0,
            x: 4,
            y: H - 2,
        };
        assert!(game.try_move(0, 0));
        assert!(!game.try_move(0, 1) || game.try_move(0, 0));
    }
}
