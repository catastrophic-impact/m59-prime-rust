// Who the arena's people are to look at, and what they're called and say (web client ambient/townsfolk.ts, names.ts, chatter.ts: the parts the arena uses).
use super::data::Dress;
pub struct Rand(pub u64);
impl Rand {
    pub fn f(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0; z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9); z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn between(&mut self, r: (f64, f64)) -> f64 { r.0 + self.f() * (r.1 - r.0) }
    /// Kod's Random: both ends included
    pub fn int(&mut self, lo: i32, hi: i32) -> i32 { lo + (self.f() * (hi - lo + 1) as f64).floor() as i32 }
    pub fn pick<T: Copy>(&mut self, l: &[T]) -> T { l[(self.f() * l.len() as f64) as usize % l.len()] }
    pub fn weighted<T: Copy>(&mut self, l: &[(T, f64)]) -> T {
        let mut r = self.f() * l.iter().map(|x| x.1).sum::<f64>();
        for &(v, w) in l { r -= w; if r < 0.0 { return v; } }
        l[l.len() - 1].0
    }
}
/// what a person is made of: art files and palette translations, "" for none
#[derive(Clone, Default)] pub struct Look {
    pub female: bool, pub body: &'static str, pub arms: [&'static str; 2], pub legs: &'static str,
    pub head: &'static str, pub eyes: &'static str, pub nose: &'static str, pub mouth: &'static str, pub hair: &'static str, pub beard: &'static str,
    pub body_x: i32, pub arms_x: i32, pub legs_x: i32, pub hair_x: i32, pub skin_x: i32,
    pub hat: &'static str, pub hides_hair: bool, pub weapon: &'static str, pub shield: &'static str, pub shield_x: i32, pub shield_emblem: &'static str,
    pub bow: bool, pub emblem: String, pub emblem_x: i32,
}
// blakston.khd XLAT_TO_*
const RED: i32 = 0; const SKIN1: i32 = 1; const SKIN2: i32 = 2; const SKIN4: i32 = 3; const ORANGE: i32 = 4; const GREEN: i32 = 5; const BLUE: i32 = 6; const PURPLE: i32 = 7; const YELLOW: i32 = 8; const GRAY: i32 = 9; const SKY: i32 = 10; const DGREEN: i32 = 11; const BLACK: i32 = 12;
fn two(cloth: i32, skin: i32) -> i32 { match cloth { DGREEN => 121 + skin, BLACK => 124 + skin, _ => 0x87 + 11 * cloth + skin } }
const SKINS: [(i32, i32); 4] = [(1, SKIN1), (2, SKIN1), (3, SKIN2), (4, SKIN4)];
const HAIR_X: [(i32, f64); 21] = [(0x2c, 4.0), (0x22, 4.0), (0x1d, 3.0), (0x1e, 3.0), (0x2f, 3.0), (0x30, 2.0), (0x2a, 2.0), (0x2b, 2.0), (0x1a, 1.0), (0x1b, 1.0), (0x1c, 1.0), (0x0a, 1.0), (0x12, 1.0), (0x2d, 3.0), (0x2e, 3.0), (0x19, 1.0), (0x10, 1.0), (0x28, 1.0), (0x11, 0.15), (0x0f, 0.15), (0x14, 0.15)];
const HAIR_M: [(&str, f64); 17] = [("ptad.bgf", 4.0), ("ptbb.bgf", 3.0), ("ptac.bgf", 2.0), ("ptba.bgf", 1.0), ("ptxa.bgf", 2.0), ("", 2.0), ("ptcd.bgf", 0.3), ("ptsa.bgf", 1.0), ("ptsb.bgf", 3.0), ("ptsc.bgf", 2.0), ("ptsd.bgf", 1.5), ("ptse.bgf", 2.0), ("ptsf.bgf", 0.6), ("ptsg.bgf", 1.0), ("ptsh.bgf", 0.4), ("ptsi.bgf", 0.4), ("ptsl.bgf", 1.0)];
const HAIR_F: [(&str, f64); 20] = [("ptca.bgf", 3.0), ("ptbc.bgf", 3.0), ("ptdc.bgf", 3.0), ("ptcb.bgf", 3.0), ("ptbd.bgf", 2.0), ("ptdb.bgf", 2.0), ("ptxb.bgf", 2.0), ("ptdr.bgf", 1.0), ("ptcd.bgf", 0.2), ("ptsa.bgf", 0.3), ("ptsb.bgf", 1.0), ("ptsc.bgf", 1.5), ("ptsd.bgf", 3.0), ("ptse.bgf", 1.0), ("ptsg.bgf", 2.0), ("ptsh.bgf", 2.0), ("ptsi.bgf", 3.0), ("ptsj.bgf", 2.5), ("ptsk.bgf", 2.5), ("ptsl.bgf", 1.5)];
const BEARDS: [(&str, f64); 7] = [("", 9.0), ("pbda.bgf", 2.0), ("pbdb.bgf", 1.0), ("pbdc.bgf", 1.2), ("pbdd.bgf", 1.2), ("pbde.bgf", 0.5), ("pbdf.bgf", 0.4)];
const SHIRT_ARMS: [[&str; 2]; 2] = [["bla.bgf", "bra.bgf"], ["blb.bgf", "brb.bgf"]];
const ROBE_ARMS: [[&str; 2]; 2] = [["blc.bgf", "brc.bgf"], ["bld.bgf", "brd.bgf"]];
const GAUNTLET_ARMS: [[&str; 2]; 2] = [["ble.bgf", "bre.bgf"], ["blf.bgf", "brf.bgf"]];
const SHIRT_BODY: [&str; 2] = ["bta.bgf", "btb.bgf"]; const ROBE_BODY: [&str; 2] = ["btc.bgf", "btd.bgf"];
const ROBE_LEGS: [&str; 2] = ["bfc.bgf", "bfd.bgf"]; const PANTS: [&str; 2] = ["bfe.bgf", "bff.bgf"]; const PLAIN_LEGS: [&str; 2] = ["bfa.bgf", "bfb.bgf"];
const SHIRT_COLORS: [(i32, f64); 10] = [(RED, 2.0), (ORANGE, 0.5), (GREEN, 2.0), (BLUE, 2.0), (PURPLE, 1.0), (YELLOW, 1.0), (GRAY, 2.0), (SKY, 1.0), (DGREEN, 2.0), (BLACK, 1.0)];
const ROYAL_COLORS: [(i32, f64); 7] = [(RED, 2.0), (GREEN, 1.0), (BLUE, 2.0), (PURPLE, 2.0), (YELLOW, 2.0), (GRAY, 1.0), (SKY, 1.0)];
const PANTS_COLORS: [(i32, f64); 7] = [(SKIN1, 3.0), (SKIN2, 3.0), (SKIN4, 2.0), (GRAY, 2.0), (BLACK, 2.0), (BLUE, 1.0), (DGREEN, 1.0)];
const ROBE_COLORS: [(i32, f64); 9] = [(BLUE, 2.0), (RED, 1.0), (PURPLE, 2.0), (DGREEN, 2.0), (GRAY, 2.0), (BLACK, 1.0), (SKIN1, 2.0), (SKY, 1.0), (YELLOW, 0.5)];
const MAGE_ROBES: [(i32, f64); 6] = [(BLUE, 2.0), (PURPLE, 2.0), (RED, 1.0), (BLACK, 1.5), (DGREEN, 1.0), (SKY, 0.5)];
const HELMS: [([&str; 2], f64); 6] = [(["helm.bgf", "helmb.bgf"], 1.5), (["warhelm.bgf", "warhelmb.bgf"], 1.0), (["khelm.bgf", "khelmb.bgf"], 1.0), (["ornhelma.bgf", "ornhelmb.bgf"], 0.5), (["dhelma.bgf", "dhelmb.bgf"], 0.5), (["legionhelm.bgf", "legionhelmb.bgf"], 0.5)];
const SHIELDS: [&str; 4] = ["metlshld.bgf", "mtlshld.bgf", "rshield.bgf", "nerushld.bgf"];
/// a face, hair and skin; also the body's skin colour
fn person(r: &mut Rand, female: bool) -> (Look, i32) {
    let (skin_x, skin) = r.pick(&SKINS);
    let l = if female {
        Look { female, head: "phkx.bgf", eyes: r.pick(&["pekx.bgf", "pelx.bgf", "pemx.bgf"]), nose: r.pick(&["pnkx.bgf", "pnlx.bgf", "pnmx.bgf"]), mouth: r.pick(&["pmkx.bgf", "pmlx.bgf", "pmmx.bgf"]), hair: r.weighted(&HAIR_F), ..Default::default() }
    } else {
        Look { female, head: "phax.bgf", eyes: r.pick(&["peax.bgf", "pebx.bgf", "pecx.bgf", "pedx.bgf"]), nose: r.pick(&["pnax.bgf", "pnbx.bgf", "pncx.bgf"]), mouth: r.pick(&["pmax.bgf", "pmbx.bgf", "pmcx.bgf"]), hair: r.weighted(&HAIR_M), beard: r.weighted(&BEARDS), ..Default::default() }
    };
    (Look { skin_x, hair_x: r.weighted(&HAIR_X), ..l }, skin)
}
pub fn random(r: &mut Rand) -> Look {
    let female = r.f() < 0.5; let s = female as usize;
    let (mut l, skin) = person(r, female);
    // body, arms, kind: 0 shirt, 1 bare, 2 royal, 3 robe
    let tops: [(([&str; 2], bool, i32), f64); 5] = [((SHIRT_BODY, false, 0), 5.0), ((SHIRT_BODY, false, 1), if female { 1.5 } else { 2.0 }), ((SHIRT_BODY, false, 2), 1.0), ((["btg.bgf", "bth.bgf"], false, 0), if female { 0.6 } else { 1.0 }), ((ROBE_BODY, true, 3), 3.0)];
    let (body, robe_arms, kind) = r.weighted(&tops);
    if kind == 2 {
        let c1 = r.weighted(&ROYAL_COLORS);
        let others: Vec<(i32, f64)> = ROYAL_COLORS.iter().filter(|c| c.0 != c1).cloned().collect();
        (l.body_x, l.arms_x) = (two(c1, r.weighted(&others)), two(c1, skin));
    } else {
        l.body_x = two(r.weighted(if kind == 3 { &ROBE_COLORS[..] } else { &SHIRT_COLORS[..] }), skin);
        l.arms_x = if kind == 1 { two(skin, skin) } else { l.body_x };
    }
    (l.body, l.arms) = (body[s], if robe_arms { ROBE_ARMS[s] } else { SHIRT_ARMS[s] });
    if kind == 3 { (l.legs, l.legs_x) = (ROBE_LEGS[s], l.body_x); } else {
        let w: [f64; 4] = if female { [3.0, 3.0, 1.2, 1.0] } else { [6.0, 0.2, 0.1, 1.5] };
        let (legs, skirt) = r.weighted(&[((PANTS, false), w[0]), ((ROBE_LEGS, true), w[1]), ((["bfg.bgf", "bfh.bgf"], true), w[2]), ((PLAIN_LEGS, false), w[3])]);
        let colour = if skirt && r.f() < 0.3 { r.pick(&[RED, PURPLE, GREEN, SKY]) } else { r.weighted(&PANTS_COLORS) };
        (l.legs, l.legs_x) = (legs[s], two(colour, skin));
    }
    l
}
fn fighter(r: &mut Rand, female: bool, armour: Option<usize>, weapon: &'static str, shield: f64, helm: f64) -> Look {
    let s = female as usize;
    let (mut l, skin) = person(r, female);
    l.body = armour.map_or(SHIRT_BODY, |a| super::data::ARMOUR[a].0)[s];
    l.body_x = two(r.weighted(&SHIRT_COLORS), skin); l.arms_x = l.body_x;
    l.arms = if r.f() < 0.5 { GAUNTLET_ARMS[s] } else { SHIRT_ARMS[s] };
    l.legs = (if r.f() < 0.65 { PANTS } else { PLAIN_LEGS })[s]; l.legs_x = two(r.weighted(&PANTS_COLORS), skin);
    if r.f() < helm { (l.hat, l.hides_hair) = (r.weighted(&HELMS)[s], true); }
    l.weapon = weapon;
    if r.f() < shield { l.shield = r.pick(&SHIELDS); }
    l
}
pub fn dressed(r: &mut Rand, dress: Dress, female: bool, armour: Option<usize>, weapon: Option<usize>, shield: f64, helm: f64) -> Look {
    let s = female as usize;
    let w = weapon.map(|w| &super::data::WEAPONS[w]);
    match dress {
        Dress::Fighter => fighter(r, female, armour, w.map_or("", |w| w.overlay), shield, helm),
        Dress::Gladiator => {
            let bow = w.map_or(false, |w| w.bow);
            let mut l = fighter(r, female, armour, if bow { "" } else { w.map_or("", |w| w.overlay) }, if bow { 0.0 } else { shield }, helm);
            l.bow = bow; l
        }
        Dress::Mage => {
            let (mut l, skin) = person(r, female);
            let robe = two(r.weighted(&MAGE_ROBES), skin);
            (l.body, l.arms, l.legs, l.body_x, l.arms_x, l.legs_x) = (ROBE_BODY[s], ROBE_ARMS[s], ROBE_LEGS[s], robe, robe, robe); l
        }
        school => {
            let (mut l, skin) = person(r, female);
            let (colour, emblem, hat) = match school { Dress::Qor => (BLACK, 'q', "thocirclov.bgf"), Dress::Faren => (RED, 'f', "circlet.bgf"), _ => (PURPLE, 'r', "circlet.bgf") };
            let robe = two(colour, skin);
            (l.body, l.arms, l.legs, l.body_x, l.arms_x, l.legs_x) = (ROBE_BODY[s], ROBE_ARMS[s], ROBE_LEGS[s], robe, robe, robe);
            (l.hat, l.emblem, l.emblem_x) = (hat, format!("emblm-{emblem}{}.bgf", if female { 'f' } else { 'm' }), robe);
            match school {
                Dress::Qor => l.shield = "osh.bgf",
                Dress::Riija => (l.shield, l.shield_x, l.shield_emblem) = (r.pick(&["gsha.bgf", "gshb.bgf", "gshc.bgf", "gshd.bgf"]), two(PURPLE, PURPLE), "gshriov.bgf"),
                _ => {}
            }
            l
        }
    }
}
const MALE: [&str; 40] = ["Aldric", "Bram", "Corwin", "Dorran", "Edmund", "Faril", "Garet", "Halden", "Ivor", "Jorin", "Kael", "Lucan", "Merrick", "Niall", "Orrin", "Perrin", "Quill", "Sedric", "Tobin", "Ulric", "Varn", "Wendel", "Yorick", "Anselm", "Berold", "Cadoc", "Doran", "Emric", "Fenwick", "Gilles", "Hobb", "Jarrow", "Leof", "Mattias", "Osric", "Piers", "Rufus", "Stellan", "Tamas", "Wat"];
const FEMALE: [&str; 40] = ["Aelis", "Brenna", "Cerise", "Dara", "Elsbeth", "Fenna", "Gwyn", "Hesta", "Ilsa", "Jessamy", "Kara", "Lissa", "Maren", "Nell", "Odile", "Petra", "Rosalind", "Sabine", "Tamsin", "Una", "Vesna", "Wren", "Ysolde", "Adela", "Beatrix", "Clemence", "Dilys", "Edda", "Fern", "Greer", "Hild", "Isolt", "Jocasta", "Linnet", "Mabyn", "Nessa", "Orla", "Rhosyn", "Sorcha", "Tilda"];
const SURNAMES: [&str; 35] = ["Ashdown", "Barrow", "Cobb", "Dunmore", "Fletcher", "Greaves", "Hale", "Kettle", "Marsh", "Penn", "Quarry", "Rook", "Thatcher", "Vane", "Wick", "Alder", "Brask", "Coldwell", "Dyer", "Elm", "Fairweather", "Gall", "Harrow", "Iver", "Lark", "Mossop", "Nettle", "Oakes", "Pike", "Reed", "Sallow", "Tanner", "Underhill", "Weaver", "Yarrow"];
/// role: 0 spectator, 1 fighter, 2 mage
pub fn name(r: &mut Rand, role: u8, female: bool) -> String {
    let first = r.pick(if female { &FEMALE[..] } else { &MALE[..] });
    let last = match role {
        1 => r.pick(&["the Bold", "the Quick", "Ironhand", "the Unbowed", "Stonefist", "the Red", "the Grim", "Swiftblade", "the Bear", "Two-Scars"]),
        2 => r.pick(&["the Grey", "of the Flame", "Stormcaller", "the Wise", "of Shal'ille", "the Learned", "Ashweaver", "the Pale", "Runehand", "of the Blue"]),
        _ => r.pick(&SURNAMES),
    };
    format!("{first} {last}")
}
pub enum Line<'a> { Plain, Won, Lost, Blinded, Webbed, Cheer(&'a str), FanWon(&'a str), FanLost(&'a str) }
pub fn line(r: &mut Rand, role: u8, l: Line) -> String {
    let named = |r: &mut Rand, l: &[&str], n: &str| r.pick(l).replace("{name}", n);
    match l {
        Line::Cheer(n) => named(r, &["Come on, {name}!", "{name}! {name}!", "Get up, {name}!", "That's it, {name}!", "Show them, {name}!", "My money's on {name}!", "Go on, {name}!", "Kraanan guide you, {name}!"], n),
        Line::FanWon(n) => named(r, &["{name} wins! I knew it!", "That's my {name}!", "Huzzah for {name}!", "{name}! Champion!", "Pay up, I said {name}!"], n),
        Line::FanLost(n) => named(r, &["Boo!", "Get up, {name}!", "Rubbish, {name}!", "Boo! Fixed, it was!", "There goes my wager.", "Pathetic!"], n),
        Line::Won => r.pick(&["Victory!", "Is there no one else?", "Kraanan smiles on me!", "Who's next?", "Too easy!", "Ha! Undefeated!"]).into(),
        Line::Lost => r.pick(&["Next time.", "I'll be back.", "Well fought.", "Ow.", "I slipped!", "Lucky blow."]).into(),
        Line::Blinded => r.pick(&["I can't see!", "My eyes!", "Where are you?", "Cheap trick!", "Curse you!"]).into(),
        Line::Webbed => r.pick(&["I'm stuck!", "Webs! Ugh!", "Get this off me!", "Can't move!"]).into(),
        Line::Plain => {
            let own: &[&str] = match role { 1 => &["Who's next?", "Come on, then!", "Not bad!", "Again!", "Yield?"], 2 => &["Feel the fire!", "Is that all?", "Shal'ille shield me!", "Faren's fury!", "Dodge this!"], _ => &["Hit him!", "Go on!", "Ooh!", "Kraanan's blessing!", "Did you see that?", "Again! Again!", "Huzzah!"] };
            if r.f() < 0.6 { r.pick(own).into() } else { r.pick(&["Kraanan guide your blade!", "Did you see that blow?", "My money's on the tall one.", "Another bout!", "What a fight!"]).into() }
        }
    }
}
