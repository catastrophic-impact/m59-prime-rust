// Tailors, barbers, smiths and the elders who reveal magic items: a port of the web client's TailorDialog, BarberDialog and ItemServiceDialog. A double click on them opens the window the server describes.
use super::*;
use crate::{render::xlat::DYE_BASE, wire::{Look, Overlay, Service, Work}};
#[derive(Clone, PartialEq)] pub(super) enum Btn { Row(usize), Dye(u32), Step(usize, i32), Do, Undye, Shop, Close }
pub(super) struct Open { s: Service, sel: usize, dye: Option<u32>, scroll: i32,
    /// the barber's chair: hair, facial hair (0 = none), hair colour, as places in the creator's lists
    face: [i32; 3] }
/// SERVICE in markers.ts: someone whose double click is their work, not their shop
pub(super) const MM_SERVICE: u32 = 0x0080_0000;
const W: i32 = 470; const ROW: i32 = 36; const GOLD: u32 = 0xffffd060;
impl Ui {
    pub(super) fn service_tick(&mut self, g: &mut Game) -> Result<(), String> {
        if let Some(s) = g.service.take() {
            if matches!(s.work, Work::Barber { .. }) && g.charinfo.is_none() { g.request_charinfo()?; }
            // after a dye or a repair the same window comes back with the new state
            let (sel, scroll) = self.service.as_ref().filter(|o| o.s.npc == s.npc).map_or((0, 0), |o| (o.sel, o.scroll));
            let face = match &s.work { Work::Barber { look, .. } => [look[1] as i32, look[2] as i32, look[3] as i32], _ => [0; 3] };
            self.service = Some(Open { s, sel, dye: None, scroll, face });
        }
        if self.service.as_ref().map_or(false, |o| !g.things.contains_key(&o.s.npc)) { self.service = None; }
        Ok(())
    }
    pub(super) fn service_npc(&self) -> Option<u32> { self.service.as_ref().map(|o| o.s.npc) }
    pub(super) fn service_wheel(&mut self, y: f32) -> bool {
        let Some(o) = self.service.as_mut() else { return false };
        o.scroll = (o.scroll - y.signum() as i32).max(0); true
    }
    pub(super) fn service_click(&mut self, b: Btn, g: &mut Game) -> Result<(), String> {
        let Some(o) = self.service.as_mut() else { return Ok(()) };
        let line = match (b, &o.s.work) {
            (Btn::Row(i), _) => { (o.sel, o.dye) = (i, None); return Ok(()) }
            (Btn::Dye(f), _) => { o.dye = Some(f); return Ok(()) }
            (Btn::Step(i, d), _) => {
                let Work::Barber { look, .. } = &o.s.work else { return Ok(()) };
                let Some(c) = &g.charinfo else { return Ok(()) };
                let p = &c.parts[(look[0] as usize).min(1)];
                let n = [p.hair.len(), p.beards.len() + 1, c.hair_colours.len()][i] as i32;
                if n > 0 { o.face[i] = (o.face[i] + d).rem_euclid(n); }
                return Ok(())
            }
            (Btn::Close, _) => { self.service = None; return Ok(()) }
            (Btn::Shop, _) => { let npc = o.s.npc; self.service = None; return g.buy_list(npc); }
            (Btn::Do, Work::Tailor { .. }) => match o.dye { Some(f) => format!("tailor dye {} {f}", o.sel + 1), None => return Ok(()) },
            (Btn::Undye, _) => format!("tailor undye {}", o.sel + 1),
            (Btn::Do, Work::Barber { .. }) => { let f = o.face; self.service = None; format!("barber {} {} {}", f[0], f[1], f[2]) }
            (Btn::Do, Work::Items { reveal, .. }) => format!("{} {}", if *reveal { "reveal" } else { "repair" }, o.sel + 1),
        };
        crate::friends::command(&mut g.conn, &line)
    }
    fn service_button(&mut self, fb: &mut Fb, x: i32, y: i32, label: &str, b: Btn, on: bool) -> i32 {
        let r = [x, y, gfx::width(label) + 24, 26];
        Self::frame(fb, r, if on { EDGE } else { SLOT }); fb.text(x + 12, y + 9, label, if on { TEXT } else { DIM });
        if on { self.hits.push((r, Hit::Service(b))); }
        x + r[2] + 8
    }
    pub(super) fn service_draw(&mut self, fb: &mut Fb, g: &Game, sw: i32, sh: i32) {
        let Some(o) = self.service.as_ref() else { return };
        let (work, npc, dye, face) = (o.s.work.clone(), o.s.npc, o.dye, o.face);
        let name = Self::service_name(g, npc);
        // the things to work on, as rows: object, note after the name, price
        let worn = |id: u32| if g.in_use.contains(&id) { " (worn)" } else { "" };
        let (title, rows, about): (String, Vec<(u32, String, Option<u32>)>, String) = match &work {
            Work::Tailor { dye_price, undye_price, dyes, items } => (format!("{name}, tailor"),
                items.iter().map(|i| (i.id, format!("{}{}", worn(i.id), dyes.iter().find(|d| d.0 == i.field).map_or(String::new(), |d| format!(", {}", g.name(d.1)))), None)).collect(),
                if items.is_empty() { format!("You have nothing {name} can dye. Clothes, armour, helmets, shields and weapons can be dyed; wands, bows and disciple robes can't.") } else { format!("A dye is {dye_price} shillings; taking one off is {undye_price}.") }),
            Work::Barber { price, .. } => (name.clone(), vec![], format!("A new cut or colour: {price} shillings.")),
            Work::Items { reveal: true, items } => (format!("{name}, elder"), items.iter().map(|i| (i.id, worn(i.id).to_string(), Some(i.price))).collect(),
                if items.is_empty() { format!("You carry nothing with hidden magic for {name} to reveal.") } else { format!("{name} reveals every hidden property of a magic item.") }),
            Work::Items { reveal: false, items } => (format!("{name}, smith"), items.iter().map(|i| (i.id, format!("{}, {}", worn(i.id), if i.hits == 0 { "broken".into() } else { format!("{}/{}", i.hits, i.max_hits) }), Some(i.price))).collect(),
                if items.is_empty() { format!("Nothing you carry or wear needs {name}'s hammer. Weapons and armour wear down in battle; bring them here when they do.") } else { format!("{name} makes a weapon or piece of armour as good as new, broken or not. The more worn it is, the more it costs.") }),
        };
        let about = gfx::wrap(&about, W - 28);
        let tailor = matches!(work, Work::Tailor { .. }) && !rows.is_empty();
        let swatches = match &work { Work::Tailor { dyes, .. } if tailor => dyes.clone(), _ => vec![] };
        let per = (W - 28) / 26; let swatch_h = if tailor { 26 * ((swatches.len() as i32 + per - 1) / per) + 66 } else { 0 };
        let fit = ((sh - 140 - swatch_h - about.len() as i32 * 15) / ROW).clamp(1, 6);
        let body = if matches!(work, Work::Barber { .. }) { 176 } else { (rows.len() as i32).min(fit) * ROW };
        let h = 34 + body + swatch_h + about.len() as i32 * 15 + 56;
        let b = [(sw - W) / 2, (sh - h) / 2, W, h];
        Self::frame(fb, b, PANEL); self.hits.push((b, Hit::Panel));
        fb.title(b[0] + 12, b[1] + 12, gfx::fit_title(&title, W - 24), GOLD);
        let o = self.service.as_mut().unwrap();
        o.sel = o.sel.min(rows.len().saturating_sub(1)); o.scroll = o.scroll.min((rows.len() as i32 - fit).max(0));
        let (sel, scroll) = (o.sel, o.scroll as usize);
        let carried = |id: u32| g.inventory.iter().find(|x| x.id == id).cloned();
        for (n, (i, (id, note, price))) in rows.iter().enumerate().skip(scroll).take(fit as usize).enumerate() {
            let r = [b[0] + 10, b[1] + 34 + n as i32 * ROW, W - 20, ROW - 2];
            Self::frame(fb, r, if i == sel { PICKED } else { SLOT }); self.hits.push((r, Hit::Service(Btn::Row(i))));
            let item = carried(*id);
            if let Some(x) = &item { self.picture(fb, g, x.icon, Some(x), [r[0] + 3, r[1] + 2, 28, 28]); }
            let label = format!("{}{note}", item.map_or("?".into(), |x| g.name(x.name)));
            let mut right = 6;
            if let Some(p) = price { let s = format!("{p} shillings"); right += gfx::width(&s) + 10; fb.text(r[0] + r[2] - gfx::width(&s) - 8, r[1] + 13, &s, GOLD); }
            fb.text(r[0] + 38, r[1] + 13, gfx::fit(&label, r[2] - 38 - right), TEXT);
        }
        let mut y = b[1] + 34 + body;
        let mut dyed = None;
        if let Work::Tailor { items, dyes, .. } = &work {
            dyed = items.get(sel).map(|i| i.field);
            if let Some(i) = items.get(sel) {
                let p = [b[0] + 14, y + 6, 52, 52];
                Self::frame(fb, p, SLOT);
                if let Some(mut x) = carried(i.id) {
                    if let Some(f) = dye { x.look.translation = DYE_BASE | if i.ramp == 2 { (f & 0x3f) << 6 } else { f & 0x3f }; }
                    self.picture(fb, g, x.icon, Some(&x), [p[0] + 3, p[1] + 3, 46, 46]);
                }
                let shown = dyes.iter().find(|d| d.0 == dye.unwrap_or(i.field)).map_or("Undyed".to_string(), |d| g.name(d.1));
                fb.text(b[0] + 78, y + 28, &shown, TEXT);
                for (n, d) in swatches.iter().enumerate() {
                    let r = [b[0] + 14 + n as i32 % per * 26, y + 66 + n as i32 / per * 26, 22, 22];
                    if Some(d.0) == dye { fb.rect(r[0] - 2, r[1] - 2, 26, 26, TEXT); }
                    let k = ((((d.0 >> 2) & 0xf) << 4) | match d.0 & 3 { 1 => 3, 3 => 11, _ => 7 }) as usize * 3;
                    fb.rect(r[0], r[1], 22, 22, 0xff00_0000 | (self.pal.rgb[k] as u32) << 16 | (self.pal.rgb[k + 1] as u32) << 8 | self.pal.rgb[k + 2] as u32);
                    self.hits.push((r, Hit::Service(Btn::Dye(d.0))));
                }
            }
            y += swatch_h;
        }
        let mut changed = false;
        if let Work::Barber { look, .. } = &work {
            let p = [b[0] + 14, b[1] + 38, 160, 160];
            Self::frame(fb, p, SLOT);
            match &g.charinfo {
                None => fb.text(b[0] + 190, b[1] + 100, "Asking for the styles...", DIM),
                Some(c) => {
                    let parts = &c.parts[(look[0] as usize).min(1)];
                    let at = |l: &Vec<u32>, i: i32| l.get(i as usize).copied();
                    let skin = at(&c.skins, look[8] as i32).unwrap_or(0); let hair = at(&c.hair_colours, face[2]).unwrap_or(0);
                    let part = |icon: Option<u32>, hotspot: u32, translation: u32| icon.map(|icon| Overlay { icon, hotspot, translation, anim: Default::default() });
                    let beard = if face[1] > 0 { at(&parts.beards, face[1] - 1) } else { None };
                    // charface.c hotspots: eyes 11, mouth 12 (facial hair too), hair 13, nose 14
                    let overlays = [part(at(&parts.mouths, look[7] as i32), 12, skin), part(at(&parts.eyes, look[5] as i32), 11, skin), part(at(&parts.noses, look[6] as i32), 14, skin), part(beard, 12, hair), part(at(&parts.hair, face[0]), 13, hair)].into_iter().flatten().collect();
                    if let Some(mut x) = g.me_info.clone() {
                        (x.icon, x.look) = (parts.head, Look { translation: skin, anim: Default::default(), overlays });
                        self.picture_of(fb, &g.rsc, x.icon, Some(&x), true, [p[0] + 6, p[1] + 6, 148, 148]);
                    }
                    changed = face != [look[1] as i32, look[2] as i32, look[3] as i32];
                    let labels = ["Hair", "Beard", "Hair colour"];
                    for (n, i) in (0..3).filter(|i| *i != 1 || !parts.beards.is_empty()).enumerate() {
                        let ry = b[1] + 66 + n as i32 * 40;
                        fb.text(b[0] + 190, ry + 9, labels[i], TEXT);
                        let x = self.service_button(fb, b[0] + W - 92, ry, "<", Btn::Step(i, -1), true);
                        self.service_button(fb, x, ry, ">", Btn::Step(i, 1), true);
                    }
                }
            }
        }
        for (n, l) in about.iter().enumerate() { fb.text(b[0] + 14, y + 10 + n as i32 * 15, l, DIM); }
        let y = b[1] + h - 38; let mut x = b[0] + 12;
        let shop = match &work {
            Work::Tailor { .. } => {
                x = self.service_button(fb, x, y, "Dye", Btn::Do, !rows.is_empty() && dye.is_some() && dye != dyed);
                x = self.service_button(fb, x, y, "Remove dye", Btn::Undye, dyed.unwrap_or(0) != 0); true
            }
            Work::Barber { price, .. } => { x = self.service_button(fb, x, y, &format!("Cut ({price})"), Btn::Do, changed); false }
            Work::Items { reveal, .. } => { x = self.service_button(fb, x, y, if *reveal { "Reveal" } else { "Repair" }, Btn::Do, !rows.is_empty()); !reveal }
        };
        if shop { x = self.service_button(fb, x, y, "Shop", Btn::Shop, true); }
        self.service_button(fb, x, y, "Close", Btn::Close, true);
    }
    fn service_name(g: &Game, npc: u32) -> String { g.things.get(&npc).map_or(String::new(), |t| g.name(t.info.name)) }
}
