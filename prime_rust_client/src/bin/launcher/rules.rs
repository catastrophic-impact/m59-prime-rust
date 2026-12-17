// The Prime rules (kod/object/prime/primerules.kod) as the launcher shows them: property, label, true = an on/off switch.
pub type Rule = (&'static str, &'static str, bool);
pub const GROUPS: &[(&str, &[Rule])] = &[
    ("Game modes", &[
        ("pbClassSystem", "Characters have a class", true),
        ("pbMurderNotPermanent", "Dying clears murderer status, one step per death", true),
        ("pbFactionCompanions", "Old faction companion", true),
        ("piBraxAutoSolveSec", "Brax arena solves itself every N seconds (0 = off)", false),
    ]),
    ("Death", &[
        ("piDeathItemDrop", "Drop items on death: 0 never, 1 PvP, 2 monsters, 3 always", false),
        ("piDeathStatLoss", "Lose health/skill on death: 0 never, 1 PvP, 2 monsters, 3 always", false),
    ]),
    ("Magic, weapons and food", &[
        ("piReagentMode", "Reagents: 0 needed, 1 not needed, 2 optional", false),
        ("piNoReagentPercent", "Spell power % without reagents (mode 2)", false),
        ("piSpiritManaPerHit", "Paladin mana back per spirit weapon hit", false),
        ("pbSpiritNeutral", "Spirit weapons ignore holy resistance", true),
        ("pbUnlimitedEating", "You can always eat", true),
        ("pbBowNoAmmo", "Bows shoot without arrows", true),
        ("piBowNoAmmoPercent", "Damage % of a shot without arrows", false),
        ("piDaggerDoublePercent", "Chance % that a dagger strikes twice", false),
    ]),
    ("Monsters", &[
        ("piMobSpeedCap", "Top speed, squares per 10 seconds (player walks 25, 0 = no cap)", false),
        ("pbMobNoWallWalk", "Monsters cannot walk through walls", true),
        ("pbMobNoResists", "Monsters have no resistances", true),
        ("piMobCastMinSecs", "Least seconds between a monster's spells", false),
        ("piMobLeashSecs", "Give up a chase after N seconds stuck (0 = never)", false),
        ("pbMobLeashHeal", "A monster that gave up heals to full", true),
        ("pbMobAggroScan", "Monsters notice players who stand still", true),
        ("pbMobAggroPath", "Monsters ignore players they cannot walk to", true),
        ("pbMobAggroLOS", "Monsters need to see you to notice you", true),
    ]),
    ("Companions", &[
        ("pbCompanionBots", "Companion bots can be summoned", true),
        ("piMaxBots", "Most companions at once", false),
        ("piBotResummonSec", "Seconds before summoning again after one fell", false),
        ("pbBotSplitXP", "Companions take a share of the XP", true),
    ]),
    ("Bots in the world", &[
        ("piTownLife", "Town life: 0 townsfolk, 1 bots, 2 both", false),
        ("piPlayerBotCount", "How many bots are in the game", false),
        ("piBotNameType", "Bot names: 0 gamer names, 1 human names", false),
        ("piBotShowDoing", "A bot's info window says what it is doing", true),
    ]),
    ("Bot hunting", &[
        ("piBotHuntMargin", "How safe a fight must look before hunting it (%)", false),
        ("piBotFightMargin", "How safe a fight must look to fight through (%)", false),
        ("piBotFleePct", "Flee below this % of health", false),
        ("piBotHuntBandLow", "Weakest hunting grounds, % of the bot's health", false),
        ("piBotHuntBandHigh", "Strongest hunting grounds, % of the bot's health", false),
        ("piBotHuntPauseSecs", "Seconds a bot rests after a kill", false),
        ("piBotHuntFailLimit", "Failed tries before doing something else", false),
    ]),
    ("Chat", &[
        ("pbBotSocialSay", "Bots talk in towns", true),
        ("pbBotSocialGreet", "Bots greet players", true),
        ("pbBotSocialBroadcast", "Bots chat on broadcast", true),
        ("pbBotSocialReply", "Bots answer hello and goodbye", true),
        ("piBroadcastCooldownSecs", "Seconds between two broadcasts (0 = no wait)", false),
    ]),
    ("Testing", &[
        ("piBotTimeScale", "Bot timers in % of real time (100 = normal)", false),
        ("pbBotMoveLog", "Log companion movement", true),
    ]),
];
