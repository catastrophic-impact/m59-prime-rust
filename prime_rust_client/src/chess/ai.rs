// The innkeepers' chess: picks a move for the side to move. A plain alpha-beta search a few moves deep, and a chance to just play any legal move; a level is those two numbers.
// Nobody is an expert. Only needs a Board, so the bots can use it later.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)] pub struct Level {
    /// moves looked ahead, both sides counted
    depth: u32,
    /// percent of moves picked without thinking
    careless: u64,
}
pub const DRUNK: Level = Level { depth: 1, careless: 40 };
pub const CASUAL: Level = Level { depth: 2, careless: 25 };
pub const REGULAR: Level = Level { depth: 3, careless: 12 };
pub const CLUB: Level = Level { depth: 4, careless: 4 };

/// how well each innkeeper plays, by name; None = not an innkeeper
pub fn innkeeper(name: &str) -> Option<Level> {
    Some(match name {
        "Paddock" | "Rycksher" => DRUNK,
        "Marcus" | "Morrigan" | "Bastiane d'Ile" => CASUAL,
        "Widow Qesino" | "Jorgan Yesjor" | "D'Franco" | "Moxal ix'Hanak" => REGULAR,
        "Pritchett" | "Madame Yaga" => CLUB,
        _ => return None,
    })
}

/// what the innkeeper says when a game with them is over; `status` is Board::status's line, `won` = the player won
pub fn remark(status: &str, won: bool, dice: &mut Dice) -> &'static str {
    let lines: &[&str] = match status {
        "Stalemate!" => &["A draw! We shall have to settle this another day.", "Neither of us the winner. I can live with that.", "Well fought. Shall we call it even?"],
        "White resigned." => &["No shame in it. Come back when you are rested.", "Better luck next time.", "Another day, perhaps. The board will be here."],
        _ if won => &["Well played!", "Good game. You have the better of me.", "Ha! I never saw that coming.", "Beaten in my own house. Well done."],
        _ => &["Better luck next time.", "Good game. Come and try me again.", "Checkmate, my friend. Another round?", "You had me worried for a moment."],
    };
    lines[dice.roll(lines.len() as u64) as usize]
}

pub struct Dice(u64);
impl Dice {
    pub fn new(seed: u64) -> Dice { Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1) }
    fn roll(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 16) % n }
}

fn moves(b: &Board) -> Vec<(Sq, Sq)> {
    let mut v = vec![];
    for i in 0..64 { let a = (i % 8, i / 8); if b.ours(a, b.turn) { for j in 0..64 { let c = (j % 8, j / 8); if b.legal(a, c) { v.push((a, c)); } } } }
    // takes first: the search cuts off far more
    v.sort_by_key(|m| b.piece(m.1) == NONE);
    v
}
/// material and a little for standing near the middle, for the side to move
fn worth(b: &Board) -> i32 {
    let mut s = 0;
    for i in 0..64 {
        let p = (i % 8, i / 8); let piece = b.piece(p);
        if piece == NONE { continue; }
        let middle = 7 - ((2 * p.0 - 7).abs() + (2 * p.1 - 7).abs()) / 2;
        let v = match piece {
            PAWN => 100 + 8 * if b.color(p) == WHITE { p.1 } else { 7 - p.1 },
            KNIGHT => 300 + 6 * middle, BISHOP => 315 + 4 * middle, ROOK => 500, QUEEN => 900 + 2 * middle, _ => 0,
        };
        s += if b.color(p) == b.turn { v } else { -v };
    }
    s
}
const MATE: i32 = 100_000;
fn search(b: &Board, depth: u32, mut alpha: i32, beta: i32) -> i32 {
    if depth == 0 { return worth(b); }
    let list = moves(b);
    // a nearer mate scores higher
    if list.is_empty() { return if b.in_check(b.turn) { -MATE - depth as i32 } else { 0 }; }
    for (a, c) in list {
        let mut next = b.clone(); next.play(a, c, QUEEN);
        alpha = alpha.max(-search(&next, depth - 1, -beta, -alpha));
        if alpha >= beta { break; }
    }
    alpha
}
/// None when there is no legal move
pub fn pick(b: &Board, level: Level, dice: &mut Dice) -> Option<(Sq, Sq)> {
    let list = moves(b);
    if list.is_empty() { return None; }
    if dice.roll(100) < level.careless { return Some(list[dice.roll(list.len() as u64) as usize]); }
    let mut best = i32::MIN; let mut found = vec![];
    for (a, c) in list {
        let mut next = b.clone(); next.play(a, c, QUEEN);
        // the window stays one point open, so moves as good as the best are known to be: one of them is picked
        let s = -search(&next, level.depth - 1, -3 * MATE, if best == i32::MIN { 3 * MATE } else { 1 - best });
        if s > best { best = s; found.clear(); }
        if s == best { found.push((a, c)); }
    }
    Some(found[dice.roll(found.len() as u64) as usize])
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn takes_the_mate() {
        let mut b = Board::new();
        for (a, c) in [((2, 1), (2, 2)), ((3, 6), (3, 4)), ((1, 1), (1, 3))] { b.play(a, c, QUEEN); }
        let (a, c) = pick(&b, Level { depth: 2, careless: 0 }, &mut Dice::new(1)).unwrap();
        b.play(a, c, QUEEN);
        assert_eq!(b.status(), ("Checkmate!", true));
    }
    #[test] fn club_beats_drunk() {
        let (mut score, mut slowest) = (0, std::time::Duration::ZERO);
        for game in 0..12u64 {
            let club = (game % 2) as u8; let mut b = Board::new(); let mut dice = Dice::new(game + 7);
            for _ in 0..120 {
                if b.status().1 { break; }
                let t = std::time::Instant::now();
                let (a, c) = pick(&b, if b.turn == club { CLUB } else { DRUNK }, &mut dice).unwrap();
                if b.turn == club { slowest = slowest.max(t.elapsed()); }
                assert!(b.legal(a, c)); b.play(a, c, QUEEN);
            }
            let ahead = if b.turn == club { worth(&b) } else { -worth(&b) };
            let won = if b.status().0 == "Checkmate!" { b.turn != club } else { ahead > 300 };
            score += won as u32;
        }
        println!("club won or was well ahead in {score}/12, slowest move {slowest:?}");
        assert!(score >= 9);
    }
}
