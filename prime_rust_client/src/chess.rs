// Chess (web client chess.ts, original module/chess). The server only keeps a chess board's state string and passes it between the players (minigame.kod), so the rules are here.
// The state string: 64 bytes, one per square, top row first, piece in the low bits and colour in bit 7 (0 white, 1 red); then turn + castling, en passant, resignations, each with
// bit 0 set. White starts at the top. Against the web port: castling also needs our rook still in its corner, and a pawn attacks its empty diagonals.
use crate::{proto_gen as P, wire::R};
pub mod ai;

pub const WHITE: u8 = 0; pub const RED: u8 = 1; pub const WATCHING: u8 = 2;
pub const PAWN: u8 = 1; pub const ROOK: u8 = 2; pub const KNIGHT: u8 = 3; pub const BISHOP: u8 = 4; pub const QUEEN: u8 = 5; pub const KING: u8 = 6; pub const NONE: u8 = 7;
pub type Sq = (i32, i32);   // column, row

#[derive(Clone, PartialEq, Debug)] pub struct Board {
    cells: [u8; 64], pub turn: u8,
    /// [colour][0 = towards column 0, 1 = towards column 7]
    castle: [[bool; 2]; 2],
    /// the square a pawn just skipped over
    passant: Option<Sq>, pub resigned: [bool; 2],
}
impl Board {
    pub fn new() -> Board {
        let mut cells = [NONE; 64];
        for (x, p) in [ROOK, KNIGHT, BISHOP, KING, QUEEN, BISHOP, KNIGHT, ROOK].into_iter().enumerate() { cells[x] = p; cells[8 + x] = PAWN; cells[48 + x] = PAWN | 0x80; cells[56 + x] = p | 0x80; }
        Board { cells, turn: WHITE, castle: [[true; 2]; 2], passant: None, resigned: [false; 2] }
    }
    /// an empty state (no move yet) is the starting position
    pub fn decode(s: &[u8]) -> Board {
        if s.len() < 67 { return Board::new(); }
        let mut cells = [NONE; 64];
        for (c, b) in cells.iter_mut().zip(s) { *c = b & 0x87; if *c & 7 == 0 { *c = NONE; } }
        let (f, e, r) = (s[64], s[65], s[66]);
        Board { cells, turn: (f >> 1) & 1, castle: [[f & 4 != 0, f & 8 != 0], [f & 16 != 0, f & 32 != 0]], passant: (e & 2 != 0).then(|| ((e >> 5) as i32, ((e >> 2) & 7) as i32)), resigned: [r & 2 != 0, r & 4 != 0] }
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut s = self.cells.to_vec();
        let c = self.castle;
        s.push(1 | self.turn << 1 | (c[0][0] as u8) << 2 | (c[0][1] as u8) << 3 | (c[1][0] as u8) << 4 | (c[1][1] as u8) << 5);
        s.push(self.passant.map_or(1, |(x, y)| 3 | (y as u8) << 2 | (x as u8) << 5));
        s.push(1 | (self.resigned[0] as u8) << 1 | (self.resigned[1] as u8) << 2);
        s
    }
    pub fn piece(&self, (x, y): Sq) -> u8 { self.cells[(y * 8 + x) as usize] & 7 }
    pub fn color(&self, (x, y): Sq) -> u8 { self.cells[(y * 8 + x) as usize] >> 7 }
    fn ours(&self, p: Sq, color: u8) -> bool { self.piece(p) != NONE && self.color(p) == color }
    fn clear(&self, a: Sq, b: Sq) -> bool {
        let (dx, dy) = ((b.0 - a.0).signum(), (b.1 - a.1).signum()); let mut p = (a.0 + dx, a.1 + dy);
        while p != b { if self.piece(p) != NONE { return false; } p = (p.0 + dx, p.1 + dy); }
        true
    }
    /// the piece at a could take on b
    fn attacks(&self, a: Sq, b: Sq) -> bool {
        let (dx, dy) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
        if dx + dy == 0 { return false; }
        match self.piece(a) {
            PAWN => dx == 1 && b.1 - a.1 == if self.color(a) == WHITE { 1 } else { -1 },
            KNIGHT => dx * dy == 2,
            KING => dx <= 1 && dy <= 1,
            ROOK => (dx == 0 || dy == 0) && self.clear(a, b),
            BISHOP => dx == dy && self.clear(a, b),
            QUEEN => (dx == 0 || dy == 0 || dx == dy) && self.clear(a, b),
            _ => false,
        }
    }
    fn attacked(&self, p: Sq, by: u8) -> bool { (0..64).any(|i| { let a = (i % 8, i / 8); self.ours(a, by) && self.attacks(a, p) }) }
    pub fn in_check(&self, color: u8) -> bool { (0..64).map(|i| (i % 8, i / 8)).find(|p| self.ours(*p, color) && self.piece(*p) == KING).map_or(false, |k| self.attacked(k, 1 - color)) }
    fn can_castle(&self, a: Sq, b: Sq, color: u8) -> bool {
        let home = if color == WHITE { 0 } else { 7 };
        if a != (3, home) || b.1 != home || (b.0 != 1 && b.0 != 5) { return false; }
        let side = (b.0 == 5) as usize; let corner = (side as i32 * 7, home);
        if !self.castle[color as usize][side] || !self.ours(corner, color) || self.piece(corner) != ROOK || !self.clear(a, corner) { return false; }
        let d = (b.0 - a.0).signum();
        (0..=2).all(|i| !self.attacked((3 + i * d, home), 1 - color))
    }
    fn reaches(&self, a: Sq, b: Sq, color: u8) -> bool {
        if a == b || !self.ours(a, color) || self.ours(b, color) { return false; }
        match self.piece(a) {
            PAWN => {
                let d = if color == WHITE { 1 } else { -1 }; let (dx, dy) = ((b.0 - a.0).abs(), b.1 - a.1);
                match (dx, dy * d) {
                    (0, 1) => self.piece(b) == NONE,
                    (0, 2) => a.1 == (if color == WHITE { 1 } else { 6 }) && self.piece(b) == NONE && self.clear(a, b),
                    (1, 1) => self.piece(b) != NONE || (self.passant == Some(b) && self.ours((b.0, a.1), 1 - color) && self.piece((b.0, a.1)) == PAWN),
                    _ => false,
                }
            }
            KING => self.attacks(a, b) || self.can_castle(a, b, color),
            _ => self.attacks(a, b),
        }
    }
    pub fn legal(&self, a: Sq, b: Sq) -> bool {
        if !self.reaches(a, b, self.turn) { return false; }
        let mut after = self.clone(); after.play(a, b, QUEEN); !after.in_check(self.turn)
    }
    pub fn promotes(&self, a: Sq, b: Sq) -> bool { self.piece(a) == PAWN && b.1 == if self.turn == WHITE { 7 } else { 0 } }
    fn shift(&mut self, a: Sq, b: Sq) { let c = self.cells[(a.1 * 8 + a.0) as usize]; self.cells[(b.1 * 8 + b.0) as usize] = c; self.cells[(a.1 * 8 + a.0) as usize] = NONE; }
    /// makes a move that is legal, and passes the turn; `into` is what a pawn on the far row becomes
    pub fn play(&mut self, a: Sq, b: Sq, into: u8) {
        let (piece, color) = (self.piece(a), self.turn);
        if piece == PAWN && self.passant == Some(b) { self.cells[(a.1 * 8 + b.0) as usize] = NONE; }
        let promoted = self.promotes(a, b);
        self.shift(a, b);
        if promoted { self.cells[(b.1 * 8 + b.0) as usize] = into | color << 7; }
        if piece == KING && (b.0 - a.0).abs() > 1 { if b.0 == 1 { self.shift((0, b.1), (2, b.1)); } else { self.shift((7, b.1), (4, b.1)); } }
        if piece == KING { self.castle[color as usize] = [false; 2]; }
        else if piece == ROOK && a.1 == (if color == WHITE { 0 } else { 7 }) { if a.0 == 0 { self.castle[color as usize][0] = false; } else if a.0 == 7 { self.castle[color as usize][1] = false; } }
        self.passant = (piece == PAWN && (b.1 - a.1).abs() == 2).then(|| (a.0, (a.1 + b.1) / 2));
        self.turn = 1 - color;
    }
    fn stuck(&self) -> bool { !(0..64).any(|i| { let a = (i % 8, i / 8); self.ours(a, self.turn) && (0..64).any(|j| self.legal(a, (j % 8, j / 8))) }) }
    /// the status line, and whether the game is over
    pub fn status(&self) -> (&'static str, bool) {
        if self.resigned[0] { return ("White resigned.", true); }
        if self.resigned[1] { return ("Red resigned.", true); }
        match (self.stuck(), self.in_check(self.turn)) { (true, true) => ("Checkmate!", true), (true, false) => ("Stalemate!", true), (false, true) => ("Check!", false), _ => ("", false) }
    }
}

/// UC_MINIGAME_START, MOVE, PLAYER from the server; STATE and RESET_PLAYERS to it
const START: u32 = 45; const STATE: u8 = 46; const MOVE: u32 = 47; const PLAYER: u32 = 48; const RESET: u8 = 49;
/// a friendly game against an innkeeper: all of it is here, the server is not told. We are white.
pub struct Match { pub npc: u32, pub level: ai::Level, pub remark: Option<&'static str> }
#[derive(Default)] pub struct Chess {
    pub vs: Option<Match>,
    /// the server has the chess module loaded for us: the window is open
    pub open: bool,
    pub game: u32, pub color: u8, pub board: Option<Board>, pub names: [String; 2],
    /// status() of `board`, worked out once per board
    pub status: (&'static str, bool),
}
impl Chess {
    /// BP_LOAD_MODULE / BP_UNLOAD_MODULE of chess.dll
    pub fn module(&mut self, loaded: bool) { if loaded { if !self.open || self.vs.is_some() { *self = Chess { open: true, color: WATCHING, ..Default::default() }; } } else if self.vs.is_none() { *self = Chess::default(); } }
    pub fn close(&mut self) { *self = Chess::default(); }
    pub fn against(&mut self, npc: u32, level: ai::Level, me: &str, them: &str) {
        *self = Chess { open: true, color: WHITE, names: [me.into(), them.into()], vs: Some(Match { npc, level, remark: None }), ..Default::default() };
        self.set(Board::new());
    }
    pub fn set(&mut self, b: Board) { self.status = b.status(); self.board = Some(b); }
    pub fn read(&mut self, uc: u32, r: &mut R, me: &str) -> Result<(), String> {
        match uc {
            START => {
                let (game, player) = (r.u32()? & 0x0fff_ffff, r.u8()?);
                if !self.open || self.game != 0 { return Ok(()); }
                (self.game, self.color) = (game, match player { 1 => WHITE, 2 => RED, _ => WATCHING });
                if self.color != WATCHING { self.names[self.color as usize] = me.into(); }
            }
            MOVE => {
                let game = r.u32()? & 0x0fff_ffff; let n = r.u16()? as usize;
                let s = (0..n).map(|_| Ok(r.u8()? as u8)).collect::<Result<Vec<_>, String>>()?;
                if self.open && game == self.game { self.set(Board::decode(&s)); }
            }
            PLAYER => {
                let (player, name) = (r.u8()?, r.string()?);
                if self.game != 0 && (player == 1 || player == 2) { self.names[player as usize - 1] = name; }
            }
            _ => {}
        }
        Ok(())
    }
    pub fn state_message(&self, b: &Board) -> Vec<u8> {
        let s = b.encode(); let mut m = vec![P::BP_USERCOMMAND as u8, STATE];
        m.extend_from_slice(&self.game.to_le_bytes()); m.extend_from_slice(&(s.len() as u16).to_le_bytes()); m.extend(s); m
    }
    pub fn reset_message(&self) -> Vec<u8> { let mut m = vec![P::BP_USERCOMMAND as u8, RESET]; m.extend_from_slice(&self.game.to_le_bytes()); m }
}

#[cfg(test)] mod tests {
    use super::*;
    fn count(b: &Board, depth: u32) -> u64 {
        if depth == 0 { return 1; }
        let mut n = 0;
        for i in 0..64 { for j in 0..64 { let (a, c) = ((i % 8, i / 8), (j % 8, j / 8)); if b.legal(a, c) { let mut x = b.clone(); x.play(a, c, QUEEN); n += count(&x, depth - 1); } } }
        n
    }
    fn set(pieces: &[(Sq, u8, u8)]) -> Board {
        let mut b = Board::new(); b.cells = [NONE; 64];
        for ((x, y), p, c) in pieces { b.cells[(y * 8 + x) as usize] = p | c << 7; }
        b
    }
    #[test] fn move_counts() { let b = Board::new(); assert_eq!([count(&b, 1), count(&b, 2), count(&b, 3)], [20, 400, 8902]); }
    #[test] fn state_string() { let mut b = Board::new(); b.play((3, 1), (3, 3), QUEEN); assert_eq!(Board::decode(&b.encode()), b); }
    #[test] fn castling() {
        let base = [((3, 0), KING, WHITE), ((0, 0), ROOK, WHITE), ((3, 7), KING, RED)];
        assert!(set(&base).legal((3, 0), (1, 0)));
        assert!(!set(&[base[0], base[2]]).legal((3, 0), (1, 0)), "rook was captured");
        let mut with = base.to_vec(); with.push(((3, 1), PAWN, RED));
        assert!(!set(&with).legal((3, 0), (1, 0)), "in check from a pawn-side square");
        let mut through = base.to_vec(); through.push(((0, 1), PAWN, RED));
        assert!(!set(&through).legal((3, 0), (1, 0)), "a pawn attacks the square the king lands on");
    }
    #[test] fn mate() {
        let mut b = Board::new();
        for (a, c) in [((2, 1), (2, 2)), ((3, 6), (3, 4)), ((1, 1), (1, 3)), ((4, 7), (0, 3))] { assert!(b.legal(a, c)); b.play(a, c, QUEEN); }
        assert_eq!(b.status(), ("Checkmate!", true));
    }
}
