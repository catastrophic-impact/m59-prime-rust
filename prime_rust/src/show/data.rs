// The arena show's numbers (web client arena/arenaData.ts, arenaConfig.ts defaults): spells, weapons, armour and the kinds of fighter, with the figures the game's Kod gives them.
#[derive(Clone, Copy, PartialEq)] pub enum Field { Fire, Fog, Web, Bramble }
#[derive(Clone, Copy, PartialEq)] pub enum Curse { Blind, Dazzle, Hold }
pub enum Kind {
    /// damage from, to
    Bolt(i32, i32),
    /// base ms, ms per spell power, extra ms from-to, deviation %, least, most
    Curse(Curse, f64, f64, (i32, i32), i32, f64, f64),
    /// elements, a line (else a square), squares ahead, spacing
    Wall(Field, usize, bool, f64, f64),
}
pub struct Spell { pub label: &'static str, pub mana: f64, pub post_cast: f64, pub range: f64, pub kind: Kind,
    /// the projectile's squares a second; 0 = it lands at once
    pub speed: f64 }
// the order is the wire's: the client keeps sounds and projectile art by the same numbers
pub const FIREBALL: usize = 0; pub const LIGHTNING: usize = 1; pub const FIREWALL: usize = 2; pub const BRAMBLE: usize = 3; pub const FOG: usize = 4;
pub const WEB: usize = 5; pub const BLIND: usize = 6; pub const DAZZLE: usize = 7; pub const HOLD: usize = 8; pub const ARROW: usize = 9;
pub const SPELLS: [Spell; 10] = [
    Spell { label: "Fireball", mana: 7.0, post_cast: 2.0, range: 9.0, speed: 10.0, kind: Kind::Bolt(9, 15) },
    Spell { label: "Lightning Bolt", mana: 10.0, post_cast: 2.0, range: 9.0, speed: 12.0, kind: Kind::Bolt(13, 18) },
    Spell { label: "Wall of Fire", mana: 15.0, post_cast: 3.0, range: 7.0, speed: 0.0, kind: Kind::Wall(Field::Fire, 9, true, 1.0, 0.5) },
    Spell { label: "Bramble Wall", mana: 10.0, post_cast: 3.0, range: 6.0, speed: 0.0, kind: Kind::Wall(Field::Bramble, 5, true, 1.0, 1.0) },
    Spell { label: "Poison Fog", mana: 20.0, post_cast: 3.0, range: 6.0, speed: 0.0, kind: Kind::Wall(Field::Fog, 9, false, 2.0, 1.0) },
    Spell { label: "Spider Web", mana: 15.0, post_cast: 3.0, range: 6.0, speed: 0.0, kind: Kind::Wall(Field::Web, 9, false, 2.0, 1.0) },
    Spell { label: "Blind", mana: 15.0, post_cast: 2.0, range: 8.0, speed: 10.0, kind: Kind::Curse(Curse::Blind, 4000.0, 60.0, (0, 0), 10, 4000.0, 18000.0) },
    Spell { label: "Dazzle", mana: 12.0, post_cast: 2.0, range: 8.0, speed: 10.0, kind: Kind::Curse(Curse::Dazzle, 3000.0, 40.0, (1000, 10000), 10, 4000.0, 18000.0) },
    Spell { label: "Hold", mana: 15.0, post_cast: 1.0, range: 7.0, speed: 0.0, kind: Kind::Curse(Curse::Hold, 2000.0, 30.0, (0, 0), 10, 500.0, 10000.0) },
    Spell { label: "arrow", mana: 0.0, post_cast: 0.0, range: 9.0, speed: 8.0, kind: Kind::Bolt(5, 11) },
];
pub struct Weapon { pub label: &'static str, pub overlay: &'static str, pub damage: (i32, i32), pub quality: i32, pub swing_ms: f64, pub bow: bool }
const fn weapon(label: &'static str, overlay: &'static str, damage: (i32, i32), quality: i32, swing_ms: f64, bow: bool) -> Weapon { Weapon { label, overlay, damage, quality, swing_ms, bow } }
const THRUST: (i32, i32) = (3, 8); const BLUDGEON: (i32, i32) = (4, 8); const SLASH: (i32, i32) = (7, 13);
pub const WEAPONS: [Weapon; 9] = [
    weapon("short sword", "shswdov.bgf", THRUST, -1, 900.0, false), weapon("long sword", "swordov.bgf", THRUST, 0, 1000.0, false),
    weapon("scimitar", "scimov.bgf", SLASH, 1, 1100.0, false), weapon("axe", "axeov.bgf", SLASH, 0, 1200.0, false),
    weapon("mace", "maceov.bgf", BLUDGEON, -1, 1000.0, false), weapon("hammer", "hamrov.bgf", BLUDGEON, 0, 1200.0, false),
    weapon("nerudite sword", "nerswdov.bgf", THRUST, 1, 1000.0, false),
    weapon("longbow", "bowbov.bgf", THRUST, 0, 1900.0, true), weapon("battle bow", "bowbov.bgf", THRUST, 1, 1600.0, true),
];
const SHORT: usize = 0; const LONG: usize = 1; const SCIMITAR: usize = 2; const AXE: usize = 3; const MACE: usize = 4; const HAMMER: usize = 5; const NERUDITE: usize = 6; const LONGBOW: usize = 7; const BATTLEBOW: usize = 8;
pub const BOW_RANGE: f64 = 8.0;
/// armour: [male, female] art, how much it takes off a blow, how much harder to hit
pub const ARMOUR: [([&str; 2], i32, f64); 5] = [(["btg.bgf", "bth.bgf"], 1, 0.03), (["btk.bgf", "btl.bgf"], 2, 0.05), (["bti.bgf", "btj.bgf"], 2, 0.08), (["bte.bgf", "btf.bgf"], 3, 0.1), (["btm.bgf", "btn.bgf"], 4, 0.1)];
const LEATHER: usize = 0; const CHAIN: usize = 1; const SCALE: usize = 2; const PLATE: usize = 3; const NERU: usize = 4;
#[derive(Clone, Copy, PartialEq)] pub enum Dress { Fighter, Mage, Gladiator, Qor, Faren, Riija }
pub struct Arch { pub label: &'static str, pub mage: bool, pub hp: (f64, f64), pub mana: f64, pub regen: f64, pub might: (f64, f64), pub power: i32, pub hit: f64,
    pub weapons: &'static [usize], pub spells: &'static [(usize, f64)], pub armour: &'static [(usize, f64)], pub shield: f64, pub helm: f64,
    pub keep_away: f64, pub cast_range: f64, pub cast_every: (f64, f64), pub step_every: (f64, f64), pub dress: Dress }
const FIGHTER: Arch = Arch { label: "", mage: false, hp: (95.0, 120.0), mana: 0.0, regen: 0.0, might: (0.0, 2.0), power: 0, hit: 0.65, weapons: &[], spells: &[], armour: &[], shield: 0.0, helm: 0.0,
    keep_away: 0.0, cast_range: 7.0, cast_every: (6000.0, 12000.0), step_every: (2500.0, 5000.0), dress: Dress::Fighter };
const MAGE: Arch = Arch { mage: true, hp: (65.0, 80.0), mana: 90.0, regen: 2.0, might: (0.0, 0.0), power: 70, hit: 0.4, keep_away: 4.0, cast_range: 8.0, cast_every: (3500.0, 7000.0), dress: Dress::Mage, ..FIGHTER };
const BATTLE: Arch = Arch { hp: (120.0, 150.0), mana: 130.0, regen: 2.5, might: (1.0, 2.0), power: 85, hit: 0.5, keep_away: 2.0, cast_range: 7.0, cast_every: (3000.0, 6000.0), step_every: (5000.0, 9000.0), ..MAGE };
pub const ARCHS: [Arch; 12] = [
    Arch { label: "Warrior", might: (1.0, 3.0), weapons: &[LONG, AXE, HAMMER, MACE], armour: &[(CHAIN, 3.0), (SCALE, 2.0), (LEATHER, 1.0)], shield: 0.6, helm: 0.6, ..FIGHTER },
    Arch { label: "Knight", hp: (105.0, 130.0), hit: 0.6, weapons: &[LONG, MACE, NERUDITE], armour: &[(PLATE, 3.0), (NERU, 1.0)], shield: 0.9, helm: 0.9, ..FIGHTER },
    Arch { label: "Duelist", hp: (80.0, 100.0), hit: 0.75, weapons: &[SCIMITAR, SHORT], armour: &[(LEATHER, 3.0), (CHAIN, 1.0)], shield: 0.1, helm: 0.3, ..FIGHTER },
    Arch { label: "Kraanan war-mage", hp: (85.0, 105.0), mana: 50.0, regen: 1.2, power: 50, hit: 0.62, weapons: &[LONG, HAMMER, AXE], spells: &[(DAZZLE, 2.0), (FIREBALL, 1.0)], armour: &[(CHAIN, 2.0), (LEATHER, 2.0)], shield: 0.3, helm: 0.5, ..FIGHTER },
    Arch { label: "Faren battle mage", spells: &[(FIREBALL, 3.0), (LIGHTNING, 2.0), (FIREWALL, 1.5), (BRAMBLE, 1.5), (WEB, 1.5)], ..MAGE },
    Arch { label: "Qor shadowcaster", spells: &[(BLIND, 2.5), (FOG, 2.0), (LIGHTNING, 2.0), (WEB, 1.0)], ..MAGE },
    Arch { label: "Shal'ille mystic", hp: (70.0, 85.0), mana: 80.0, power: 60, spells: &[(DAZZLE, 3.0), (LIGHTNING, 2.0), (BRAMBLE, 1.5)], ..MAGE },
    Arch { label: "Riija trickster", mana: 85.0, power: 65, spells: &[(WEB, 2.5), (DAZZLE, 2.0), (BLIND, 1.5), (FIREBALL, 1.5)], ..MAGE },
    Arch { label: "Gladiator", hp: (150.0, 190.0), might: (2.0, 4.0), hit: 0.72, weapons: &[SCIMITAR, AXE, HAMMER, NERUDITE, NERUDITE, LONGBOW, BATTLEBOW], armour: &[(PLATE, 3.0), (SCALE, 2.0), (NERU, 2.0)], shield: 0.45, helm: 0.7, dress: Dress::Gladiator, ..FIGHTER },
    Arch { label: "Battle mage of Qor", spells: &[(HOLD, 2.0), (BLIND, 2.0), (LIGHTNING, 2.0), (FOG, 1.0)], dress: Dress::Qor, ..BATTLE },
    Arch { label: "Battle mage of Faren", spells: &[(WEB, 2.5), (FIREBALL, 3.0), (LIGHTNING, 2.0), (FIREWALL, 1.0)], dress: Dress::Faren, ..BATTLE },
    Arch { label: "Battle mage of Riija", spells: &[(HOLD, 2.0), (DAZZLE, 2.5), (WEB, 1.0), (FIREBALL, 2.0)], dress: Dress::Riija, ..BATTLE },
];
/// what makes each arena its own (arenaRooms.ts, arenaConfig.ts)
pub struct Room { pub file: &'static str, pub floor_at: (f64, f64), pub floor: (usize, usize), pub min_casters: usize, pub spectators: usize, pub roster: usize,
    pub mix: &'static [(usize, f64)], pub open: (i32, i32), pub round_max_ms: f64 }
pub const ROOMS: [Room; 2] = [
    Room { file: "tosarena.roo", floor_at: (13.0, 13.0), floor: (4, 8), min_casters: 2, spectators: 14, roster: 24, mix: &[(0, 3.0), (1, 2.0), (2, 2.0), (3, 2.0), (4, 2.0), (5, 1.5), (6, 1.5), (7, 1.5)], open: (6, 22), round_max_ms: 240_000.0 },
    Room { file: "tosarena_death.roo", floor_at: (10.0, 12.0), floor: (2, 2), min_casters: 0, spectators: 10, roster: 16, mix: &[(8, 4.0), (9, 2.0), (10, 2.0), (11, 2.0)], open: (22, 6), round_max_ms: 180_000.0 },
];
pub const VICTORY_MS: (f64, f64) = (5000.0, 7000.0);
pub const REST_MS: (f64, f64) = (2000.0, 4000.0);
pub const BEATEN_WATCH_MS: (f64, f64) = (60_000.0, 120_000.0);
/// the walls last their Kod duration times this
pub const FIELD_LIFE: f64 = 0.15;
pub fn open_at(open: (i32, i32), hour: i32) -> bool { if open.0 <= open.1 { hour >= open.0 && hour < open.1 } else { hour >= open.0 || hour < open.1 } }
