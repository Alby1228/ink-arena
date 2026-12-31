//! The server owns draws and all targeting. Never expose another player's hand
//! via a projected snapshot, even while the room is waiting for players.
use super::*;

const SECOND: u64 = 1000 / TICK_MS;
const OFFER: u64 = 30 * SECOND;
const DROP: u64 = 45 * SECOND;
const COOLDOWN: u64 = 10 * SECOND;
const HAND_LIMIT: usize = 3;
const TERRAIN_TIME: u64 = 20 * SECOND;
const VOLLEY_RADIUS: f64 = 140.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Card {
    Haste,
    Recruit,
    Levy,
    Scout,
    Volley,
    Fire,
    Blockade,
    Slow,
    Sacrifice,
    Demolish,
    Flood,
    Wildfire,
}
use Card::*;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Debug)]
#[serde(rename_all = "snake_case")]
enum Rarity {
    Common,
    Rare,
    Legendary,
}
use Rarity::*;

#[derive(Serialize)]
pub struct Entry {
    pub kind: Card,
    name: &'static str,
    rarity: Rarity,
    target: &'static str,
    description: &'static str,
}

const fn entry(
    kind: Card,
    name: &'static str,
    rarity: Rarity,
    target: &'static str,
    description: &'static str,
) -> Entry {
    Entry {
        kind,
        name,
        rarity,
        target,
        description,
    }
}
pub const CATALOG: &[Entry] = &[
    entry(
        Haste,
        "疾行令",
        Common,
        "march",
        "我方一支在途部队移速提高 80%，持续 8 秒。",
    ),
    entry(
        Recruit,
        "征兵令",
        Common,
        "camp",
        "己方一营立即增援 10 兵，可超过驻军上限。",
    ),
    entry(
        Levy,
        "强征令",
        Common,
        "camp",
        "己方一营产兵速度翻倍，持续 15 秒。",
    ),
    entry(
        Scout,
        "千里眼",
        Common,
        "point",
        "侦察半径 320 的区域 15 秒，无法识破伏兵。",
    ),
    entry(
        Volley,
        "万箭齐发",
        Rare,
        "point",
        "射杀半径 140 内最多 12 名可见敌兵，先打行军，再打驻军。",
    ),
    entry(
        Fire,
        "火烧连营",
        Rare,
        "camp",
        "可见敌营损失 10 血，最低留 1 血。",
    ),
    entry(
        Blockade,
        "断粮计",
        Rare,
        "camp",
        "可见敌营停产 15 秒，不影响皇城供粮。",
    ),
    entry(
        Slow,
        "缓兵之计",
        Rare,
        "point",
        "半径 200 内的敌军减速 60%，持续 10 秒。",
    ),
    entry(
        Sacrifice,
        "破釜沉舟",
        Rare,
        "camp",
        "己方一营消耗 10 血换取 15 兵，必须至少剩 1 血。",
    ),
    entry(
        Demolish,
        "炸毁桥梁",
        Legendary,
        "bridge",
        "封锁指定固定桥 20 秒，新出发的部队绕行。同时只能封一座。",
    ),
    entry(
        Flood,
        "水淹平原",
        Legendary,
        "point",
        "半径 200 内所有部队减速 60%，持续 20 秒。",
    ),
    entry(
        Wildfire,
        "纵火烧林",
        Legendary,
        "forest",
        "烧林 20 秒，双方伏兵撤回最近己营。期间无法设伏，轻骑可穿行。",
    ),
];

impl Card {
    fn info(self) -> &'static Entry {
        CATALOG.iter().find(|c| c.kind == self).unwrap()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Target {
    Camp { camp: String },
    March { march: u64 },
    Point { x: u16, y: u16 },
    Bridge { bridge: usize },
    Forest { forest: usize },
}

#[derive(Serialize)]
struct Hand {
    faction: &'static str,
    cards: Vec<Card>,
    choices: Vec<Card>,
    cooldown_until: u64,
}

#[derive(Serialize)]
struct Effect {
    kind: Card,
    faction: &'static str,
    expires_tick: u64,
    #[serde(flatten)]
    target: Target,
    #[serde(skip_serializing_if = "Option::is_none")]
    radius: Option<f64>,
    #[serde(skip)]
    affected: Option<&'static str>,
}

impl Effect {
    fn area(&self) -> Option<(Point, f64)> {
        let Target::Point { x, y } = self.target else {
            return None;
        };
        Some((
            Point {
                x: x.into(),
                y: y.into(),
            },
            self.radius?,
        ))
    }
    fn camp(&self) -> Option<&str> {
        if let Target::Camp { camp } = &self.target {
            Some(camp)
        } else {
            None
        }
    }
    fn public(&self) -> bool {
        matches!(self.kind, Slow | Flood | Demolish | Wildfire)
    }
}

#[derive(Serialize)]
struct Pickup {
    camp: &'static str,
    rarity: Rarity,
    expires_tick: u64,
    #[serde(skip)]
    kind: Card,
}

pub(super) struct Tactics {
    hands: Vec<Hand>,
    effects: Vec<Effect>,
    drops: Vec<Pickup>,
}

#[derive(Serialize)]
pub struct TacticView<'a> {
    catalog: &'static [Entry],
    hands: Vec<&'a Hand>,
    effects: Vec<&'a Effect>,
    drops: &'a [Pickup],
    next_offer_tick: u64,
    next_drop_tick: u64,
}

// Match IDs disclose the map seed. Draw independently so they cannot predict
// opening hands, future offers or the contents of a sealed pickup.
fn random_index(n: usize) -> usize {
    (getrandom::u64().expect("system entropy for card draw") % n as u64) as usize
}
fn draw(exclude: &[Card]) -> Card {
    let rarity = match random_index(100) {
        0..60 => Common,
        60..90 => Rare,
        _ => Legendary,
    };
    let mut available = CATALOG
        .iter()
        .filter(|v| v.rarity == rarity && !exclude.contains(&v.kind));
    let index = random_index(available.clone().count());
    available.nth(index).unwrap().kind
}

impl Tactics {
    pub(super) fn new(factions: &[Faction]) -> Self {
        Self {
            hands: factions
                .iter()
                .map(|f| Hand {
                    faction: f.id,
                    cards: vec![draw(&[])],
                    choices: Vec::new(),
                    cooldown_until: 0,
                })
                .collect(),
            drops: Vec::new(),
            effects: Vec::new(),
        }
    }

    pub(super) fn view(&self, viewer: Option<&str>, tick: u64) -> TacticView<'_> {
        TacticView {
            catalog: CATALOG,
            hands: self
                .hands
                .iter()
                .filter(|h| viewer.is_none() || viewer == Some(h.faction))
                .collect(),
            effects: self
                .effects
                .iter()
                .filter(|e| {
                    viewer.is_none()
                        || e.public()
                        || viewer == Some(e.faction)
                        || viewer == e.affected
                })
                .collect(),
            drops: &self.drops,
            next_offer_tick: tick + OFFER - tick % OFFER,
            next_drop_tick: tick + DROP - tick % DROP,
        }
    }

    pub(super) fn scouts(&self, viewer: &str) -> impl Iterator<Item = (Point, f64)> {
        self.effects
            .iter()
            .filter(move |e| e.faction == viewer && e.kind == Scout)
            .filter_map(Effect::area)
    }

    pub(super) fn recruitment_factor(&self, id: &str) -> u16 {
        let mut factor = 1;
        for effect in &self.effects {
            if effect.camp() != Some(id) {
                continue;
            }
            match effect.kind {
                Blockade => return 0,
                Levy => factor = 2,
                _ => {}
            }
        }
        factor
    }
    pub(super) fn end_camp_effects(&mut self, id: &str) {
        self.effects.retain(|e| e.camp() != Some(id));
    }
    pub(super) fn eliminate(&mut self, faction: &str) {
        self.hands.retain(|h| h.faction != faction);
        self.effects.retain(|e| e.faction != faction || e.public());
    }
    fn hand(&mut self, faction: &str) -> Result<&mut Hand, String> {
        self.hands
            .iter_mut()
            .find(|h| h.faction == faction)
            .ok_or_else(|| "该阵营已出局。".into())
    }
}

impl Game {
    pub(super) fn speed_multiplier(&self, m: &March, tick: u64, pos: Point) -> f64 {
        let (mut haste, mut slow, mut flood) = (1.0, 1.0_f64, 1.0);
        for effect in &self.tactics.effects {
            if effect.expires_tick < tick {
                continue;
            }
            if let Target::March { march } = effect.target
                && march == m.id
                && effect.kind == Haste
            {
                haste = 1.8;
            }
            if let Some((centre, r)) = effect.area()
                && centre.distance(pos) <= r
            {
                match effect.kind {
                    Slow if effect.faction != m.faction => slow = 0.4,
                    Flood => flood = 0.4,
                    _ => {}
                }
            }
        }
        (haste * slow * flood).max(0.2)
    }

    fn sync_terrain(&mut self) {
        let mut blocked = vec![];
        let mut burned = vec![];
        for e in &self.tactics.effects {
            match e.target {
                Target::Bridge { bridge } => blocked.push(bridge),
                Target::Forest { forest } => burned.push(forest),
                _ => {}
            }
        }
        self.terrain.set_changes(blocked, burned);
    }

    fn expire_effects(&mut self) {
        let mut restore = false;
        self.tactics.effects.retain(|e| {
            if e.expires_tick <= self.tick {
                restore |= matches!(e.kind, Demolish | Wildfire);
                return false;
            }
            match e.target {
                Target::March { march } => self.marches.iter().any(|m| m.id == march),
                _ => true,
            }
        });
        if restore {
            self.sync_terrain();
        }
    }

    pub(super) fn advance_cards(&mut self) {
        self.expire_effects();
        if self.is_finished() {
            return;
        }
        if self.tick.is_multiple_of(OFFER) {
            for hand in &mut self.tactics.hands {
                hand.choices.clear();
                for _ in 0..3 {
                    hand.choices.push(draw(&hand.choices));
                }
            }
        }
        if self.tick.is_multiple_of(DROP) {
            self.tactics.drops.clear();
            let mut sites: Vec<_> = self
                .camps
                .iter()
                .filter(|c| c.special != Some(Special::Capital))
                .collect();
            sites.sort_by_key(|c| c.faction.is_some());
            let mut neutral = sites.partition_point(|c| c.faction.is_none());
            for _ in 0..2.min(sites.len()) {
                let available = if neutral > 0 { neutral } else { sites.len() };
                let i = random_index(available);
                neutral = neutral.saturating_sub(1);
                let kind = draw(&[]);
                self.tactics.drops.push(Pickup {
                    camp: sites.remove(i).id,
                    kind,
                    rarity: kind.info().rarity,
                    expires_tick: self.tick + DROP,
                });
            }
        }
    }

    pub(super) fn collect_drop(&mut self, faction: &'static str, to: usize) {
        let camp = &self.camps[to];
        let Some(index) = self.tactics.drops.iter().position(|d| d.camp == camp.id) else {
            return;
        };
        let card = self.tactics.drops[index].kind;
        let Ok(hand) = self.tactics.hand(faction) else {
            return;
        };
        if hand.cards.len() >= HAND_LIMIT {
            return;
        }
        hand.cards.push(card);
        self.tactics.drops.swap_remove(index);
        self.log(
            "draw",
            Some(faction),
            Some(to),
            format!(
                "{}在{}拾得「{}」。",
                faction_name(faction),
                camp.name,
                card.info().name
            ),
        );
    }

    pub fn choose_card(
        &mut self,
        faction: &'static str,
        card: Card,
        replace: Option<Card>,
    ) -> Result<(), String> {
        let hand = self.tactics.hand(faction)?;
        if !hand.choices.contains(&card) {
            return Err("请从本轮三张候选锦囊中选择。".into());
        }
        if hand.cards.len() == HAND_LIMIT {
            let slot = hand
                .cards
                .iter()
                .position(|c| Some(*c) == replace)
                .ok_or("手牌已满，请用 replace 指定一张要替换的手牌。")?;
            hand.cards[slot] = card;
        } else {
            if replace.is_some() {
                return Err("手牌未满，replace 请传 null。".into());
            }
            hand.cards.push(card);
        }
        hand.choices.clear();
        self.log(
            "draw",
            Some(faction),
            None,
            format!("{}选取「{}」。", faction_name(faction), card.info().name),
        );
        Ok(())
    }

    pub fn play_card(
        &mut self,
        faction: &'static str,
        card: Card,
        target: Target,
    ) -> Result<(), String> {
        let hand = self.tactics.hand(faction)?;
        let slot = hand
            .cards
            .iter()
            .position(|c| *c == card)
            .ok_or("没有这张手牌。")?;
        if hand.cooldown_until > self.tick {
            return Err("锦囊还在冷却。".into());
        }
        // Validate before spending the card. Instant effects have no failure path after mutation.
        let (mut duration, mut radius, mut affected, mut site) = (0, None, None, None);
        let details = match (&target, card) {
            (Target::Camp { camp }, Recruit | Levy | Fire | Blockade | Sacrifice) => {
                let index = self.camp_index(camp)?;
                site = Some(index);
                let c = &self.camps[index];
                if matches!(card, Fire | Blockade) {
                    if c.faction.is_none()
                        || c.faction == Some(faction)
                        || !self
                            .vision(faction)
                            .iter()
                            .any(|s| s.contains(c.position()))
                    {
                        return Err("必须指定可见敌营。".into());
                    }
                } else if c.faction != Some(faction) {
                    return Err("必须指定己方营地。".into());
                }
                if self
                    .tactics
                    .effects
                    .iter()
                    .any(|e| e.camp() == Some(camp) && e.kind == card)
                {
                    return Err("目标已有同类效果。".into());
                }
                affected = c.faction;
                let c = &mut self.camps[index];
                match card {
                    Recruit => c.station(10),
                    Sacrifice => {
                        if c.hp <= 10 {
                            return Err("破釜沉舟需至少 11 血。".into());
                        }
                        c.hp -= 10;
                        c.station(15);
                    }
                    Levy | Blockade => duration = 15 * SECOND,
                    Fire => {
                        if c.hp == 1 {
                            return Err("敌营仅剩 1 血。".into());
                        }
                        c.hp = c.hp.saturating_sub(10).max(1);
                    }
                    _ => unreachable!(),
                }
                c.name.to_string()
            }
            (Target::March { march }, Haste) => {
                if !self
                    .marches
                    .iter()
                    .any(|m| m.id == *march && m.faction == faction)
                {
                    return Err("需指定己方在途行军。".into());
                }
                duration = 8 * SECOND;
                format!("第 {march} 队")
            }
            (Target::Point { x, y }, Volley | Flood | Slow | Scout) => {
                if *x > MAP.width || *y > MAP.height {
                    return Err("坐标超出战场。".into());
                }
                let centre = Point {
                    x: (*x).into(),
                    y: (*y).into(),
                };
                if card == Volley {
                    let killed = self.volley(faction, centre)?;
                    format!("射杀 {killed} 兵")
                } else {
                    let (time, r) = match card {
                        Scout => (15 * SECOND, 320.0),
                        Slow => (10 * SECOND, 200.0),
                        Flood => (TERRAIN_TIME, 200.0),
                        _ => unreachable!(),
                    };
                    duration = time;
                    radius = Some(r);
                    format!("坐标 {x}，{y}")
                }
            }
            (Target::Bridge { bridge }, Demolish) => {
                if *bridge >= self.terrain.bridges.len()
                    || self.terrain.bridges.len() < 2
                    || !self.terrain.blocked_bridges.is_empty()
                {
                    return Err("需指定有效固定桥，同时只能封一座。".into());
                }
                duration = TERRAIN_TIME;
                format!("封锁{}", if *bridge == 0 { "北桥" } else { "南桥" })
            }
            (Target::Forest { forest }, Wildfire) => {
                if *forest >= self.terrain.forests.len()
                    || self.terrain.burned_forests.contains(forest)
                {
                    return Err("需指定未起火的森林。".into());
                }
                duration = TERRAIN_TIME;
                format!("{forest} 号林起火")
            }
            _ => {
                return Err(format!(
                    "{}的目标类型应为 {}。",
                    card.info().name,
                    card.info().target
                ));
            }
        };
        let hand = self.tactics.hand(faction).unwrap();
        hand.cards.remove(slot);
        hand.cooldown_until = self.tick + COOLDOWN;
        if duration > 0 {
            self.tactics.effects.push(Effect {
                kind: card,
                faction,
                expires_tick: self.tick + duration,
                target: target.clone(),
                radius,
                affected,
            });
            if matches!(card, Demolish | Wildfire) {
                self.sync_terrain();
            }
            if let Target::Forest { forest } = target {
                self.evacuate_forest(forest);
            }
        }
        self.log_for(
            "card",
            [Some(faction), affected],
            site,
            format!(
                "{}施放「{}」，{details}。",
                faction_name(faction),
                card.info().name
            ),
        );
        Ok(())
    }

    fn volley(&mut self, faction: &'static str, centre: Point) -> Result<u32, String> {
        let vision = self.vision(faction);
        let in_range = |point| {
            centre.distance(point) <= VOLLEY_RADIUS && vision.iter().any(|s| s.contains(point))
        };
        let mut left = 12;
        let mut hits = Vec::new();
        for m in &mut self.marches {
            if left == 0 {
                break;
            }
            if m.faction != faction && m.count > 0 && in_range(m.position()) {
                let lost = left.min(m.count);
                m.count -= lost;
                left -= lost;
                hits.push((m.faction, None, lost));
            }
        }
        for (i, c) in self.camps.iter_mut().enumerate() {
            if left == 0 {
                break;
            }
            if let Some(owner) = c.faction
                && owner != faction
                && c.soldiers > 0
                && in_range(c.position())
            {
                let lost = left.min(c.soldiers);
                c.soldiers -= lost;
                left -= lost;
                hits.push((owner, Some(i), lost));
            }
        }
        if hits.is_empty() {
            return Err("范围内没有可见敌军。".into());
        }
        self.marches.retain(|m| m.count > 0);
        self.expire_effects();
        for (id, site, count) in hits {
            self.log(
                "card",
                Some(id),
                site,
                format!("{}遭遇箭雨，损失 {count} 兵。", faction_name(id)),
            );
        }
        Ok(12 - left)
    }
}

#[cfg(test)]
impl Tactics {
    pub(super) fn deal_for_test(&mut self, faction: &str, card: Card) {
        self.hand(faction).unwrap().cards = vec![card];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn advance(g: &mut Game, count: u64) {
        for _ in 0..count {
            g.tick();
        }
    }
    fn home(g: &Game, owner: &str) -> usize {
        g.camps
            .iter()
            .position(|c| c.faction == Some(owner))
            .unwrap()
    }
    fn camp(c: &Camp) -> Target {
        Target::Camp { camp: c.id.into() }
    }
    fn point(c: &Camp) -> Target {
        Target::Point { x: c.x, y: c.y }
    }

    #[test]
    fn card_tools_share_orders_sequence_and_retry_without_double_spending() {
        use crate::{match_state::Match, toolset::call};
        let mut game = Game::new(3, 11);
        let i = home(&game, "yue");
        let target = game.camps[i].id;
        game.tactics.deal_for_test("yue", Recruit);
        let mut arena = Match::new(game, 11);
        let args = json!({"sequence":1,"card":"recruit","target":{"camp":target}});
        assert_eq!(
            call(&mut arena, "yue", "play_card", args.clone())
                .unwrap_err()
                .code,
            "match_not_started"
        );
        for id in ["yue", "cang", "shuo"] {
            arena.ready(id);
        }
        let malformed = json!({"sequence":1,"card":"recruit","target":{"camp":target,"march":3}});
        assert_eq!(
            call(&mut arena, "yue", "play_card", malformed)
                .unwrap_err()
                .code,
            "invalid_arguments"
        );
        let wrong = json!({"sequence":1,"card":"recruit","target":{"camp":"missing"}});
        assert_eq!(
            call(&mut arena, "yue", "play_card", wrong)
                .unwrap_err()
                .code,
            "invalid_card"
        );
        assert_eq!(
            call(&mut arena, "yue", "play_card", args.clone()).unwrap()["next_sequence"],
            2
        );
        let revision = arena.revision();
        assert_eq!(
            call(&mut arena, "yue", "play_card", args).unwrap()["duplicate"],
            true
        );
        assert_eq!(arena.revision(), revision);
        assert_eq!(arena.agent_snapshot("yue")["camps"][i]["soldiers"], 22);
        let mut orders =
            json!({"sequence":1,"orders":[{"action":"invest","camp":target,"count":1}]});
        assert_eq!(
            call(&mut arena, "yue", "submit_orders", orders.clone())
                .unwrap_err()
                .code,
            "sequence_conflict"
        );
        orders["sequence"] = json!(2);
        call(&mut arena, "yue", "submit_orders", orders).unwrap();
        for _ in 0..OFFER {
            arena.tick();
        }
        let board = arena.agent_snapshot("yue");
        let pick =
            json!({"sequence":3,"card":board["tactics"]["hands"][0]["choices"][0],"replace":null});
        assert_eq!(
            call(&mut arena, "yue", "choose_card", pick.clone()).unwrap()["next_sequence"],
            4
        );
        assert_eq!(
            call(&mut arena, "yue", "choose_card", pick).unwrap()["duplicate"],
            true
        );
        assert_eq!(arena.agent_snapshot("cang")["you"]["next_sequence"], 1);
    }

    #[test]
    fn offers_refresh_without_accumulating_and_full_hands_need_an_explicit_swap() {
        let mut g = Game::new(4, 17);
        let faction = "yue";
        let full = json!(g.snapshot(None).tactics);
        assert_eq!(full["hands"].as_array().unwrap().len(), 4);
        assert!(
            full["hands"]
                .as_array()
                .unwrap()
                .iter()
                .all(|h| h["cards"].as_array().unwrap().len() == 1)
        );
        assert_eq!(
            json!(g.snapshot(Some("public")).tactics)["hands"],
            json!([])
        );
        advance(&mut g, OFFER - 1);
        assert!(g.tactics.hand(faction).unwrap().choices.is_empty());
        g.tick();
        let choices = g.tactics.hand(faction).unwrap().choices.clone();
        assert_eq!(choices.len(), 3);
        assert!(
            choices
                .iter()
                .enumerate()
                .all(|(i, c)| !choices[..i].contains(c))
        );
        g.choose_card(faction, choices[0], None).unwrap();
        assert!(g.choose_card(faction, choices[1], None).is_err());
        assert!(
            g.snapshot(Some("cang"))
                .events
                .iter()
                .all(|e| e.kind != "draw")
        );
        advance(&mut g, OFFER);
        let hand = g.tactics.hand(faction).unwrap();
        hand.cards.push(Haste);
        let choice = hand.choices[0];
        assert!(g.choose_card(faction, choice, None).is_err());
        g.choose_card(faction, choice, Some(Haste)).unwrap();
        assert_eq!(g.tactics.hand(faction).unwrap().cards.len(), 3);
        assert!(g.tactics.hand(faction).unwrap().cards.contains(&choice));
        assert_eq!(g.tactics.hand("cang").unwrap().choices.len(), 3);
    }

    #[test]
    fn sealed_pickups_are_public_and_go_to_the_first_arrival_with_room() {
        let mut g = Game::new(3, 22);
        advance(&mut g, DROP);
        let public = json!(g.snapshot(Some("public")).tactics);
        assert_eq!(public["drops"].as_array().unwrap().len(), 2);
        assert!(public["drops"][0].get("kind").is_none());
        let drop = &g.tactics.drops[0];
        let i = g.camp_index(drop.camp).unwrap();
        let prize = drop.kind;
        assert!(g.camps[i].faction.is_none());
        assert_ne!(drop.camp, g.tactics.drops[1].camp);
        g.tactics.hand("shuo").unwrap().cards = vec![Haste; 3];
        g.arrive("shuo", i, 1);
        assert_eq!(g.tactics.drops.len(), 2);
        g.arrive("cang", i, 1);
        g.arrive("yue", i, 1);
        assert_eq!(g.tactics.drops.len(), 1);
        assert_eq!(g.tactics.hand("cang").unwrap().cards[1], prize);
        assert_eq!(g.tactics.hand("yue").unwrap().cards.len(), 1);
        advance(&mut g, DROP);
        assert_eq!(g.tactics.drops.len(), 2);
        assert!(g.tactics.drops.iter().all(|d| d.expires_tick == 3 * DROP));
    }

    #[test]
    fn hidden_targets_reject_fire_and_volley_until_scouted() {
        let mut g = Game::new(3, 81);
        let i = home(&g, "cang");
        let id = camp(&g.camps[i]);
        let pos = point(&g.camps[i]);
        g.camps[i].hp = 7;
        g.tactics.hand("yue").unwrap().cards = vec![Fire, Scout, Volley];
        assert!(!g.snapshot(Some("yue")).camps[i].visible);
        assert!(g.play_card("yue", Fire, id.clone()).is_err());
        assert!(g.play_card("yue", Volley, pos.clone()).is_err());
        g.play_card("yue", Scout, pos).unwrap();
        assert!(g.snapshot(Some("yue")).camps[i].visible);
        assert!(g.snapshot(Some("cang")).tactics.effects.is_empty());
        assert!(g.play_card("yue", Fire, id.clone()).is_err());
        advance(&mut g, COOLDOWN);
        g.play_card("yue", Fire, id).unwrap();
        assert_eq!(g.camps[i].hp, 1);
        assert_eq!(g.camps[i].faction, Some("cang"));
        advance(&mut g, 5 * SECOND);
        assert!(!g.snapshot(Some("yue")).camps[i].visible);
    }

    #[test]
    fn volley_spends_one_budget_across_marches_and_garrisons() {
        let mut g = Game::new(3, 42);
        let a = home(&g, "cang");
        let b = home(&g, "shuo");
        let i = home(&g, "yue");
        let pos = point(&g.camps[a]);
        g.execute_orders(
            "cang",
            &[Order::Send {
                from: g.camps[a].id.into(),
                to: g.camps[b].id.into(),
                count: 4,
                unit: Unit::Infantry,
                ford: None,
            }],
        )
        .unwrap();
        g.camps[i].x = g.camps[a].x;
        g.camps[i].y = g.camps[a].y;
        g.camps[a].soldiers = 17;
        g.tactics.deal_for_test("yue", Volley);
        g.play_card("yue", Volley, pos).unwrap();
        assert_eq!(g.camps[a].soldiers, 9);
        assert_eq!(g.camps[i].soldiers, 12);
        assert!(g.marches.is_empty());
    }

    #[test]
    fn recruitment_boost_blockade_and_capture_use_actual_rates() {
        let mut g = Game::new(3, 80);
        let a = home(&g, "cang");
        let b = home(&g, "shuo");
        g.camps[b].x = g.camps[a].x;
        g.camps[b].y = g.camps[a].y;
        let id = camp(&g.camps[a]);
        g.tactics.deal_for_test("cang", Levy);
        g.play_card("cang", Levy, id.clone()).unwrap();
        assert_eq!(g.snapshot(None).camps[a].soldiers_per_second, 2.8);
        assert_eq!(g.snapshot(Some("public")).camps[a].soldiers_per_second, 1.4);
        advance(&mut g, 5 * SECOND);
        assert_eq!(g.camps[a].soldiers, 26);
        g.tactics.deal_for_test("shuo", Blockade);
        g.play_card("shuo", Blockade, id).unwrap();
        assert_eq!(g.snapshot(None).camps[a].soldiers_per_second, 0.);
        advance(&mut g, 5 * SECOND);
        assert_eq!(g.camps[a].soldiers, 26);
        g.arrive("yue", a, 100);
        assert!(g.tactics.effects.is_empty());
        assert_eq!(g.snapshot(None).camps[a].soldiers_per_second, 1.4);
        assert!(g.tactics.hand("cang").is_err());
    }

    #[test]
    fn sacrifice_and_recruit_overflow_the_auto_recruitment_cap_but_cannot_kill_a_camp() {
        let mut g = Game::new(3, 7);
        let i = home(&g, "shuo");
        let id = camp(&g.camps[i]);
        g.tactics.hand("shuo").unwrap().cards = vec![Sacrifice, Recruit];
        g.camps[i].hp = 10;
        assert!(g.play_card("shuo", Sacrifice, id.clone()).is_err());
        g.camps[i].hp = 11;
        g.play_card("shuo", Sacrifice, id.clone()).unwrap();
        advance(&mut g, COOLDOWN);
        g.play_card("shuo", Recruit, id).unwrap();
        assert_eq!((g.camps[i].soldiers, g.camps[i].hp), (40, 1));
        assert_eq!(g.camps[i].level, 3);
    }

    #[test]
    fn legendary_changes_are_public_reversible_and_cannot_seal_both_bridges() {
        let mut g = Game::new(3, 516);
        g.tactics.deal_for_test("yue", Demolish);
        g.tactics.deal_for_test("shuo", Demolish);
        g.tactics.deal_for_test("cang", Wildfire);
        assert!(
            g.play_card("cang", Wildfire, Target::Forest { forest: 500 })
                .is_err()
        );
        g.play_card("cang", Wildfire, Target::Forest { forest: 2 })
            .unwrap();
        g.play_card("yue", Demolish, Target::Bridge { bridge: 1 })
            .unwrap();
        assert!(
            g.play_card("shuo", Demolish, Target::Bridge { bridge: 0 })
                .is_err()
        );
        advance(&mut g, TERRAIN_TIME - 1);
        assert_eq!(g.terrain.blocked_bridges, [1]);
        assert_eq!(g.terrain.burned_forests, [2]);
        assert_eq!(g.snapshot(Some("public")).tactics.effects.len(), 2);
        g.tick();
        assert!(g.terrain.blocked_bridges.is_empty() && g.terrain.burned_forests.is_empty());
        assert!(g.tactics.effects.is_empty());
        g.play_card("shuo", Demolish, Target::Bridge { bridge: 0 })
            .unwrap();
    }

    #[test]
    fn area_slow_spares_allies_and_flood_slows_both_with_a_floor() {
        let mut g = Game::new(3, 3);
        let a = home(&g, "yue");
        let b = home(&g, "cang");
        let pos = point(&g.camps[a]);
        let p = g.camps[a].position();
        for (f, from, to) in [("yue", a, b), ("cang", b, a)] {
            g.execute_orders(
                f,
                &[Order::Send {
                    from: g.camps[from].id.into(),
                    to: g.camps[to].id.into(),
                    count: 3,
                    unit: Unit::Infantry,
                    ford: None,
                }],
            )
            .unwrap();
        }
        g.tactics.deal_for_test("yue", Slow);
        g.tactics.deal_for_test("cang", Flood);
        g.play_card("yue", Slow, pos.clone()).unwrap();
        assert_eq!(g.speed_multiplier(&g.marches[0], 1, p), 1.);
        assert_eq!(g.speed_multiplier(&g.marches[1], 1, p), 0.4);
        g.play_card("cang", Flood, pos).unwrap();
        assert_eq!(g.speed_multiplier(&g.marches[0], 1, p), 0.4);
        assert_eq!(g.speed_multiplier(&g.marches[1], 1, p), 0.2);
        assert_eq!(g.speed_multiplier(&g.marches[1], 10 * SECOND + 1, p), 0.4);
    }
}
