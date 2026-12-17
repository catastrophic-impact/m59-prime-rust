// The chess window (web client ChessWindow.tsx, original module/chess IDD_CHESS): the board with our side at the bottom, who plays, check and mate, Resign, New game and New players.
// It opens when the server loads chess.dll (using a chess board) and the game goes on around it. Rules and state are in chess.rs.
use super::*;
use crate::chess as C;
const GOLD: u32 = 0xffffd060;
const LIGHT: u32 = 0xffd9c7a0; const DARK: u32 = 0xff5d4630; const CHOSEN: u32 = 0xfffc9c00; const CAN: u32 = 0xa030c060;
const S: i32 = 48; const W: i32 = 8 * S + 24 + 210; const H: i32 = 8 * S + 56;
#[derive(Clone, PartialEq)] pub(super) enum Btn { Square(i32, i32), Resign, Answer(bool), NewGame, NewPlayers, Into(u8), Close }
/// a piece's picture: width, height, pixels (0 = see through)
type Picture = (i32, i32, Vec<u32>);
#[derive(Default)] pub(super) struct Panel { thinking: Option<(C::Board, std::sync::mpsc::Receiver<Option<(C::Sq, C::Sq)>>)>, from: Option<C::Sq>, promoting: Option<(C::Sq, C::Sq)>, resigning: bool, pictures: Option<Vec<Option<Picture>>> }
/// ui/wpawn.bmp and the like: 8 bits with a palette, bottom row first, cyan is see-through
fn picture(path: &str) -> Option<Picture> {
    let b = std::fs::read(path).ok()?;
    let int = |i: usize| Some(i32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let (start, w, h) = (int(10)? as usize, int(18)?, int(22)?);
    if !(1..=256).contains(&w) || !(1..=256).contains(&h) { return None; }
    let stride = (w as usize + 3) & !3; let mut px = vec![0; (w * h) as usize];
    for y in 0..h as usize { for x in 0..w as usize {
        let p = 54 + *b.get(start + (h as usize - 1 - y) * stride + x)? as usize * 4; let c = b.get(p..p + 3)?;
        if c != [255, 255, 0] { px[y * w as usize + x] = 0xff00_0000 | (c[2] as u32) << 16 | (c[1] as u32) << 8 | c[0] as u32; }
    } }
    Some((w, h, px))
}
impl Ui {
    fn chess_button(&mut self, fb: &mut Fb, b: [i32; 4], label: &str, hit: Btn, on: bool) {
        Self::frame(fb, b, SLOT); if on { self.hits.push((b, Hit::Chess(hit))); }
        let t = gfx::fit(label, b[2] - 4); fb.text(b[0] + (b[2] - gfx::width(t)) / 2, b[1] + (b[3] - 8) / 2, t, if on { TEXT } else { DIM });
    }
    /// once a frame, for a game against an innkeeper: their moves, and their word when it is over
    pub(super) fn chess_tick(&mut self, g: &mut Game) {
        let Some(vs) = g.chess.vs.as_ref() else { self.chess.thinking = None; return };
        let (npc, level, said) = (vs.npc, vs.level, vs.remark.is_some());
        if !g.things.contains_key(&npc) { g.chess.close(); return; }
        let Some(board) = g.chess.board.clone() else { return };
        let seed = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        let (status, over) = g.chess.status;
        if over {
            self.chess.thinking = None;
            if !said {
                let line = C::ai::remark(status, status == "Checkmate!" && board.turn == C::RED, &mut C::ai::Dice::new(seed()));
                if let Some(vs) = g.chess.vs.as_mut() { vs.remark = Some(line); }
                let name = g.chess.names[C::RED as usize].clone(); g.say_line(format!("{name} says, \"{line}\""));
            }
            return;
        }
        if board.turn != C::RED { self.chess.thinking = None; return; }
        match &self.chess.thinking {
            Some((of, answer)) if *of == board => {
                if let Ok(found) = answer.try_recv() {
                    self.chess.thinking = None;
                    if let Some((a, b)) = found { let mut next = board; next.play(a, b, C::QUEEN); g.chess.set(next); }
                }
            }
            _ => {
                let (send, answer) = std::sync::mpsc::channel(); let of = board.clone(); let seed = seed();
                std::thread::spawn(move || {
                    let t = std::time::Instant::now(); let found = C::ai::pick(&of, level, &mut C::ai::Dice::new(seed));
                    // an answer at once feels like a machine
                    std::thread::sleep(Duration::from_millis(900).saturating_sub(t.elapsed()));
                    let _ = send.send(found);
                });
                self.chess.thinking = Some((board, answer));
            }
        }
    }
    pub(super) fn chess_window(&mut self, fb: &mut Fb, g: &Game, sw: i32, sh: i32) {
        if !g.chess.open { self.chess.from = None; (self.chess.promoting, self.chess.resigning) = (None, false); return; }
        if self.chess.pictures.is_none() {
            let assets = self.assets.clone();
            self.chess.pictures = Some(["w", "r"].iter().flat_map(|c| ["pawn", "rook", "knight", "bishop", "queen", "king"].map(|p| picture(&format!("{assets}/ui/{c}{p}.bmp")))).collect());
        }
        let b = [(sw - W) / 2, ((sh - H) / 2).max(0), W, H]; let [x, y, w, h] = b;
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
        fb.title(x + 12, y + 10, "Chess", GOLD);
        fb.text(x + w - 16, y + 12, "x", DIM); self.hits.push(([x + w - 30, y, 30, 30], Hit::Chess(Btn::Close)));
        let (bx, by) = (x + 12, y + 42);
        let c = &g.chess;
        // white starts in the top rows of the state: turned round for white, so our own side is near us
        let flip = c.color != C::RED;
        let turned = |v: i32| if flip { 7 - v } else { v };
        let Some(board) = c.board.as_ref() else { fb.rect(bx, by, 8 * S, 8 * S, DARK); fb.text(bx + 12, by + 12, "Setting up the board...", TEXT); return };
        let playing = c.color != C::WATCHING; let over = c.status.1;
        let mine = playing && !over && board.turn == c.color;
        if !mine || self.chess.from.map_or(false, |f| board.piece(f) == C::NONE || board.color(f) != c.color) { self.chess.from = None; }
        let asking = self.chess.promoting.is_some() || self.chess.resigning;
        for row in 0..8 { for col in 0..8 {
            let p = (col, row); let (px, py) = (bx + turned(col) * S, by + turned(row) * S);
            fb.rect(px, py, S, S, if self.chess.from == Some(p) { CHOSEN } else if (col + row) % 2 == 0 { LIGHT } else { DARK });
            let piece = board.piece(p);
            if piece != C::NONE {
                if let Some(Some((iw, ih, img))) = self.chess.pictures.as_ref().and_then(|v| v.get(board.color(p) as usize * 6 + piece as usize - 1)) {
                    let (ox, oy) = (px + (S - iw) / 2, py + (S - ih) / 2);
                    for yy in 0..*ih { for xx in 0..*iw { let v = img[(yy * iw + xx) as usize]; if v != 0 { fb.dot(ox + xx, oy + yy, v); } } }
                }
            }
            if self.chess.from.map_or(false, |f| board.legal(f, p)) {
                for yy in -6i32..=6 { for xx in -6i32..=6 { if xx * xx + yy * yy <= 36 { fb.blend(px + S / 2 + xx, py + S / 2 + yy, CAN); } } }
            }
            if mine && !asking { self.hits.push(([px, py, S, S], Hit::Chess(Btn::Square(col, row)))); }
        } }
        let sx = bx + 8 * S + 18; let sw2 = x + w - 12 - sx;
        for (i, (label, color)) in [("White", C::WHITE), ("Red", C::RED)].into_iter().enumerate() {
            let yy = by + i as i32 * 58; let turn = !over && board.turn == color;
            fb.text(sx, yy, &format!("{label}{}", if turn { " (to move)" } else { "" }), if turn { GOLD } else { DIM });
            let name = &c.names[color as usize];
            fb.text(sx, yy + 20, gfx::fit(if name.is_empty() { "waiting for a player" } else { name }, sw2), if name.is_empty() { DIM } else { TEXT });
        }
        fb.text(sx, by + 130, c.status.0, 0xffff6050);
        if !playing { fb.text(sx, by + 150, "You are watching.", DIM); }
        if let Some(line) = c.vs.as_ref().and_then(|v| v.remark) {
            for (i, l) in gfx::wrap(&format!("\"{line}\""), sw2).iter().enumerate() { fb.text(sx, by + 160 + i as i32 * 16, l, TEXT); }
        }
        if self.chess.promoting.is_some() {
            fb.text(sx, by + 180, "Your pawn becomes:", TEXT);
            for (i, (label, piece)) in [("Queen", C::QUEEN), ("Knight", C::KNIGHT), ("Rook", C::ROOK), ("Bishop", C::BISHOP)].into_iter().enumerate() { self.chess_button(fb, [sx, by + 200 + i as i32 * 32, sw2, 28], label, Btn::Into(piece), true); }
        } else if self.chess.resigning {
            fb.text(sx, by + 180, "Resign this game?", TEXT);
            self.chess_button(fb, [sx, by + 200, sw2, 28], "Yes, resign", Btn::Answer(true), true);
            self.chess_button(fb, [sx, by + 232, sw2, 28], "No", Btn::Answer(false), true);
        } else {
            self.chess_button(fb, [sx, y + h - 140, sw2, 28], "Resign", Btn::Resign, playing && !over);
            self.chess_button(fb, [sx, y + h - 108, sw2, 28], "New game", Btn::NewGame, playing && over);
            if c.vs.is_none() { self.chess_button(fb, [sx, y + h - 76, sw2, 28], "New players", Btn::NewPlayers, playing && over); }
            self.chess_button(fb, [sx, y + h - 44, sw2, 28], "Close", Btn::Close, true);
        }
    }
    pub(super) fn chess_click(&mut self, b: Btn, g: &mut Game) -> Result<(), String> {
        let Some(mut board) = g.chess.board.clone().or_else(|| (b == Btn::Close).then(C::Board::new)) else { return Ok(()) };
        let board = match b {
            Btn::Close => { g.chess.close(); return Ok(()); }
            Btn::Resign => { (self.chess.resigning, self.chess.from) = (true, None); return Ok(()); }
            Btn::NewPlayers => return g.conn.send(&g.chess.reset_message()),
            Btn::Answer(yes) => { self.chess.resigning = false; if !yes || g.chess.color == C::WATCHING { return Ok(()); } board.resigned[g.chess.color as usize] = true; board }
            Btn::NewGame => { if let Some(vs) = g.chess.vs.as_mut() { vs.remark = None; } C::Board::new() }
            Btn::Into(piece) => { let Some((a, to)) = self.chess.promoting.take() else { return Ok(()) }; if !board.legal(a, to) { return Ok(()); } board.play(a, to, piece); board }
            Btn::Square(x, y) => {
                let to = (x, y);
                match self.chess.from.take() {
                    Some(a) if board.legal(a, to) => {
                        if board.promotes(a, to) { self.chess.promoting = Some((a, to)); return Ok(()); }
                        board.play(a, to, C::QUEEN); board
                    }
                    // a click on another of our pieces picks that one; on the same one puts it down
                    old => { if old != Some(to) && board.piece(to) != C::NONE && board.color(to) == g.chess.color { self.chess.from = Some(to); } return Ok(()); }
                }
            }
        };
        // the server does not send our own move back to us
        if g.chess.vs.is_none() { g.conn.send(&g.chess.state_message(&board))?; }
        g.chess.set(board); Ok(())
    }
    /// true = the key was for the chess window
    pub(super) fn chess_key(&mut self, k: K, g: &mut Game) -> bool {
        if !g.chess.open || k != K::Escape { return false; }
        if self.chess.resigning || self.chess.promoting.is_some() { (self.chess.resigning, self.chess.promoting) = (false, None); } else { g.chess.close(); }
        true
    }
}
