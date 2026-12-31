use self::movement::{Deployment, Destination, March};
use self::terrain::Terrain;
use std::collections::VecDeque;
use std::mem;

use serde::{Deserialize, Serialize};

pub mod cards;
mod map;
mod movement;
mod terrain;
mod visibility;

pub const TICK_MS: u64 = 200;
pub const CAPITAL_HOLD_SECONDS: u64 = 180;
pub const MIN_FACTIONS: usize = 3;
pub const MAX_FACTIONS: usize = 6;

const MARCH_DISTANCE_PER_TICK: f64 = 8.0;
const CLASH_DISTANCE: f64 = 16.0;
const EVENT_LIMIT: usize = 48;
const RECRUITMENT_UNITS_PER_SOLDIER: u16 = 5000;
const CAPITAL_HOLD_TICKS: u64 = CAPITAL_HOLD_SECONDS * 1000 / TICK_MS;
const REPAIR_TICKS: u64 = 3_000 / TICK_MS;
const WATCH_RADIUS: f64 = 600.0;
const CAMP_RADIUS: f64 = 440.0;
const SCOUT_RADIUS: f64 = 240.0;
const AMBUSH_RADIUS: f64 = 200.0;
const BRIDGE_BUILD_TICKS: u32 = (1_000 / TICK_MS) as u32;
const BRIDGE_LIFETIME: u64 = 20_000 / TICK_MS;

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    #[default]
    Infantry,
    Cavalry,
    Engineer,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Pontoon {
    pub ford: usize,
    pub faction: &'static str,
    pub expires_tick: u64,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Ambush {
    pub faction: &'static str,
    pub forest: usize,
    pub count: u32,
    #[serde(flatten)]
    pub position: Point,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Special {
    Granary,
    Stable,
    Fortress,
    Watchtower,
    Capital,
}

impl Special {
    fn name(self) -> &'static str {
        match self {
            Self::Granary => "粮仓",
            Self::Stable => "马场",
            Self::Fortress => "要塞",
            Self::Watchtower => "瞭望塔",
            Self::Capital => "皇城",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Order {
    Send {
        from: String,
        to: String,
        count: u32,
        #[serde(default)]
        unit: Unit,
        #[serde(default)]
        ford: Option<usize>,
    },
    Ambush {
        from: String,
        forest: usize,
        count: u32,
    },
    Redeploy {
        forest: usize,
        to: String,
        count: u32,
    },
    Invest {
        camp: String,
        count: u32,
    },
}

#[derive(Clone, Copy, Serialize)]
pub struct Level {
    pub level: u8,
    pub max_hp: u32,
    pub upgrade_at_hp: Option<u32>,
    pub recruitment_cap: u32,
    pub soldiers_per_second: f64,
    pub spawn_count: u32,
    pub spawn_ms: u64,
}

pub const LEVELS: [Level; 6] = [
    level_rules(1),
    level_rules(2),
    level_rules(3),
    level_rules(4),
    level_rules(5),
    level_rules(6),
];

const fn recruitment_rate(level: u8) -> u16 {
    level as u16 + 4
}

const fn level_rules(level: u8) -> Level {
    let max_hp = level as u32 * 10;
    let rate = recruitment_rate(level);
    Level {
        level,
        max_hp,
        upgrade_at_hp: if level == 6 { None } else { Some(max_hp + 10) },
        recruitment_cap: level as u32 * 10,
        soldiers_per_second: rate as f64 / 5.0,
        spawn_count: 1,
        spawn_ms: ((RECRUITMENT_UNITS_PER_SOLDIER + rate / 2) / rate) as u64,
    }
}

#[derive(Clone, Copy, Serialize)]
pub struct Map {
    pub name: &'static str,
    pub width: u16,
    pub height: u16,
}

pub const MAP: Map = Map {
    name: "墨峡",
    width: 1920,
    height: 1280,
};

#[derive(Clone, Copy, Serialize)]
pub struct Faction {
    pub id: &'static str,
    pub name: &'static str,
    pub mark: &'static str,
    pub color: &'static str,
}

const FACTIONS: [Faction; MAX_FACTIONS] = [
    Faction {
        id: "yue",
        name: "越军",
        mark: "越",
        color: "#ff8466",
    },
    Faction {
        id: "cang",
        name: "苍军",
        mark: "苍",
        color: "#2497ff",
    },
    Faction {
        id: "shuo",
        name: "朔军",
        mark: "朔",
        color: "#dcaa90",
    },
    Faction {
        id: "wei",
        name: "魏军",
        mark: "魏",
        color: "#a277ff",
    },
    Faction {
        id: "yan",
        name: "燕军",
        mark: "燕",
        color: "#50d6b0",
    },
    Faction {
        id: "wu",
        name: "吴军",
        mark: "吴",
        color: "#f5cd5d",
    },
];

#[derive(Clone, Serialize)]
pub struct Camp {
    pub id: &'static str,
    pub name: &'static str,
    pub faction: Option<&'static str>,
    pub special: Option<Special>,
    pub level: u8,
    #[serde(skip)]
    pub hp: u32,
    pub max_hp: u32,
    pub upgrade_at_hp: Option<u32>,
    pub recruitment_cap: u32,
    #[serde(skip)]
    pub soldiers: u32,
    pub x: u16,
    pub y: u16,
    #[serde(skip)]
    recruitment_progress: u16,
    #[serde(skip)]
    captured_at: u64,
}

impl Camp {
    fn neutral(id: &'static str, name: &'static str, x: u16, y: u16) -> Self {
        let level = LEVELS[0];
        Self {
            id,
            name,
            faction: None,
            special: None,
            level: level.level,
            hp: level.max_hp,
            max_hp: level.max_hp,
            upgrade_at_hp: level.upgrade_at_hp,
            recruitment_cap: level.recruitment_cap,
            soldiers: 0,
            x,
            y,
            recruitment_progress: 0,
            captured_at: 0,
        }
    }

    fn position(&self) -> Point {
        Point {
            x: f64::from(self.x),
            y: f64::from(self.y),
        }
    }

    // Use the same fixed-point rate for the simulation and API, even at the cap.
    fn recruitment_units(&self, granary: Option<&str>) -> u16 {
        let Some(owner) = self.faction else { return 0 };
        let base = TICK_MS as u16 * recruitment_rate(self.level);
        if granary == Some(owner) {
            base * 11 / 10
        } else {
            base
        }
    }

    #[cfg(test)]
    fn produce(&mut self, granary: Option<&str>) {
        self.recruit(granary, 1);
    }

    fn recruit(&mut self, granary: Option<&str>, factor: u16) {
        if self.faction.is_none() || self.soldiers >= self.recruitment_cap {
            self.recruitment_progress = 0;
            return;
        }

        self.recruitment_progress += self.recruitment_units(granary) * factor;
        if self.recruitment_progress >= RECRUITMENT_UNITS_PER_SOLDIER {
            self.recruitment_progress -= RECRUITMENT_UNITS_PER_SOLDIER;
            self.station(1);
        }
    }

    fn station(&mut self, count: u32) {
        self.soldiers = self.soldiers.saturating_add(count);
        if self.soldiers >= self.recruitment_cap {
            self.recruitment_progress = 0;
        }
    }

    fn invest(&mut self, count: u32) {
        self.soldiers -= count;
        self.hp += count;
        while self.upgrade_at_hp.is_some_and(|target| self.hp >= target) {
            self.set_level(LEVELS[usize::from(self.level)]);
        }
    }

    fn set_level(&mut self, level: Level) {
        self.level = level.level;
        self.max_hp = level.max_hp;
        self.upgrade_at_hp = level.upgrade_at_hp;
        self.recruitment_cap = level.recruitment_cap;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    fn distance(self, other: Self) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    fn subtract(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
        }
    }

    fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    fn interpolate(self, other: Self, fraction: f64) -> Self {
        Self {
            x: self.x + (other.x - self.x) * fraction,
            y: self.y + (other.y - self.y) * fraction,
        }
    }
}

#[derive(Serialize)]
pub struct MarchSnapshot {
    pub id: u64,
    pub faction: &'static str,
    pub from: Option<&'static str>,
    pub to: Option<&'static str>,
    pub forest: Option<usize>,
    pub count: u32,
    pub unit: Unit,
    pub ford: Option<usize>,
    pub building: bool,
    #[serde(flatten)]
    pub position: Point,
    pub path: Vec<Point>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eta_ticks: Option<u32>,
}

#[derive(Clone, Serialize)]
pub struct Event {
    pub id: u64,
    pub tick: u64,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faction: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camp: Option<&'static str>,
    pub message: String,
    #[serde(skip)]
    participants: [Option<&'static str>; 2],
}

#[derive(Serialize)]
pub struct FactionSnapshot {
    #[serde(flatten)]
    pub faction: Faction,
    pub alive: bool,
    pub specials: Vec<Special>,
}

#[derive(Serialize)]
pub struct CampSnapshot<'a> {
    #[serde(flatten)]
    pub camp: &'a Camp,
    pub visible: bool,
    pub hp: Option<u32>,
    pub soldiers: Option<u32>,
    pub supply: bool,
    pub soldiers_per_second: f64,
}

#[derive(Serialize)]
pub struct Capital {
    pub camp: &'static str,
    pub faction: Option<&'static str>,
    pub held_ticks: u64,
    pub required_ticks: u64,
    pub supply_camps: [&'static str; 2],
    pub supplied: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VictoryReason {
    Elimination,
    Capital,
}

#[derive(Serialize)]
pub struct Snapshot<'a> {
    pub tick: u64,
    pub map: Map,
    pub levels: [Level; 6],
    pub tactics: cards::TacticView<'a>,
    pub factions: Vec<FactionSnapshot>,
    pub camps: Vec<CampSnapshot<'a>>,
    pub marches: Vec<MarchSnapshot>,
    pub events: Vec<Event>,
    pub terrain: &'a Terrain,
    pub pontoons: &'a [Pontoon],
    pub ambushes: Vec<Ambush>,
    pub view: Option<&'a str>,
    pub vision: Vec<visibility::Sight>,
    pub capital: Capital,
    pub winner: Option<&'static str>,
    pub victory_reason: Option<VictoryReason>,
}

enum CommittedOrder {
    Deploy(Deployment),
    Invest { camp: usize, count: u32 },
}

pub struct Game {
    tick: u64,
    factions: &'static [Faction],
    camps: Vec<Camp>,
    terrain: Terrain,
    marches: Vec<March>,
    pontoons: Vec<Pontoon>,
    ambushes: Vec<Ambush>,
    held_ticks: u64,
    events: VecDeque<Event>,
    next_march_id: u64,
    tactics: cards::Tactics,
    next_event_id: u64,
}

impl Game {
    pub fn new(faction_count: usize, seed: u64) -> Self {
        assert!((MIN_FACTIONS..=MAX_FACTIONS).contains(&faction_count));
        let factions = &FACTIONS[..faction_count];
        let (camps, terrain) = map::build_world(factions, seed);
        Self {
            tick: 0,
            factions,
            camps,
            terrain,
            held_ticks: 0,
            pontoons: Vec::new(),
            ambushes: Vec::new(),
            marches: Vec::new(),
            events: VecDeque::new(),
            next_march_id: 1,
            tactics: cards::Tactics::new(factions),
            next_event_id: 1,
        }
    }

    fn special_camp(&self, kind: Special) -> &Camp {
        self.camps
            .iter()
            .find(|camp| camp.special == Some(kind))
            .expect("every layout has each special camp")
    }

    fn capital(&self) -> Capital {
        let camp = self.special_camp(Special::Capital);
        Capital {
            camp: camp.id,
            faction: camp.faction,
            held_ticks: self.held_ticks,
            supply_camps: self.terrain.supply_camps.map(|i| self.camps[i].id),
            supplied: camp.faction.is_some()
                && self
                    .terrain
                    .supply_camps
                    .iter()
                    .any(|&i| self.camps[i].faction == camp.faction),
            required_ticks: CAPITAL_HOLD_TICKS,
        }
    }

    pub fn factions(&self) -> &[Faction] {
        self.factions
    }

    pub fn faction_ids(&self) -> Vec<&'static str> {
        self.factions.iter().map(|faction| faction.id).collect()
    }

    pub fn is_alive(&self, faction: &str) -> bool {
        self.camps.iter().any(|camp| camp.faction == Some(faction))
    }

    fn victory(&self) -> Option<(&'static str, VictoryReason)> {
        let mut active = self
            .factions
            .iter()
            .filter(|faction| self.is_alive(faction.id));
        let first = active.next()?;
        if active.next().is_none() {
            return Some((first.id, VictoryReason::Elimination));
        }
        let capital = self.capital();
        let owner = capital.faction?;
        (capital.held_ticks >= capital.required_ticks).then_some((owner, VictoryReason::Capital))
    }

    pub fn is_finished(&self) -> bool {
        self.victory().is_some()
    }

    pub fn tick_count(&self) -> u64 {
        self.tick
    }

    fn camp_index(&self, id: &str) -> Result<usize, String> {
        self.camps
            .iter()
            .position(|camp| camp.id == id)
            .ok_or_else(|| format!("未知营地 {id}。"))
    }

    fn invest(&mut self, index: usize, count: u32) {
        let camp = &mut self.camps[index];
        let faction = camp.faction;
        let previous_level = camp.level;
        camp.invest(count);
        let message = if camp.level == previous_level {
            format!("{}投入 {count} 兵，当前 {} 血。", camp.name, camp.hp)
        } else {
            format!(
                "{}消耗 {count} 兵，升到 {} 级，当前 {} 血。",
                camp.name, camp.level, camp.hp
            )
        };
        self.log("invest", faction, Some(index), message);
    }

    pub fn tick(&mut self) {
        if self.is_finished() {
            return;
        }
        let before = self.capital();
        self.tick += 1;
        self.pontoons.retain(|p| p.expires_tick > self.tick);
        let granary = self.special_camp(Special::Granary).faction;
        for camp in &mut self.camps {
            camp.recruit(granary, self.tactics.recruitment_factor(camp.id));
            if camp.special == Some(Special::Fortress)
                && camp.faction.is_some()
                && camp.hp < camp.max_hp
                && (self.tick - camp.captured_at).is_multiple_of(REPAIR_TICKS)
            {
                camp.hp += 1;
            }
        }
        self.move_troops();
        self.advance_cards();
        let after = self.capital();
        if let Some(owner) = after.faction {
            let seat = self.special_camp(Special::Capital);
            // Only credit a full interval with continuous ownership and supply.
            if before.faction == after.faction && seat.captured_at != self.tick {
                if before.supplied && after.supplied {
                    self.held_ticks += 1;
                }
                if before.supplied != after.supplied {
                    let message = if after.supplied {
                        "粮道恢复，皇城继续计时。"
                    } else {
                        "两条粮道皆断，皇城暂停计时。"
                    };
                    self.log(
                        "supply",
                        Some(owner),
                        Some(self.camp_index(after.camp).unwrap()),
                        format!("{}{message}", faction_name(owner)),
                    );
                }
            }
        }
        // Resolve the final tick's attacks before declaring a successful hold.
        if let Some((winner, reason)) = self.victory() {
            let name = faction_name(winner);
            let (site, message) = match reason {
                VictoryReason::Elimination => (None, format!("{name}取得墨峡之战的胜利。")),
                VictoryReason::Capital => (
                    self.camps
                        .iter()
                        .position(|camp| camp.special == Some(Special::Capital)),
                    format!(
                        "{name}守住皇城，粮道畅通累计 {CAPITAL_HOLD_SECONDS} 秒，赢得墨峡之战。"
                    ),
                ),
            };
            self.log("win", Some(winner), site, message);
        }
    }

    fn arrive(&mut self, faction: &'static str, to: usize, count: u32) {
        if count > 0 {
            self.collect_drop(faction, to);
        }
        let camp = &mut self.camps[to];
        let defender = camp.faction;
        let name = camp.name;
        if defender == Some(faction) {
            camp.station(count);
            self.log(
                "reinforce",
                Some(faction),
                Some(to),
                format!("{count} 兵进驻{name}。"),
            );
            return;
        }

        let clashes = camp.soldiers.min(count);
        camp.soldiers -= clashes;
        let attackers = count - clashes;
        if attackers < camp.hp {
            camp.hp -= attackers;
            self.log_for(
                "attack",
                [Some(faction), defender],
                Some(to),
                format!(
                    "{}攻打{name}，营地减少 {attackers} 血，攻方与守军交战各损 {clashes} 兵。",
                    faction_name(faction)
                ),
            );
            return;
        }

        let survivors = attackers - camp.hp;
        let healed = survivors.min(camp.max_hp - 1);
        self.tactics.end_camp_effects(camp.id);
        camp.faction = Some(faction);
        camp.captured_at = self.tick;
        camp.hp = 1 + healed;
        camp.soldiers = survivors - healed;
        camp.recruitment_progress = 0;
        let stationed = camp.soldiers;
        let mut message = format!("{}占领{name}", faction_name(faction));
        if let Some(kind) = camp.special {
            message.push_str(&format!("（{}）", kind.name()));
        }
        if healed > 0 {
            message.push_str(&format!("，余兵恢复 {healed} 血"));
        }
        if stationed > 0 {
            message.push_str(&format!("，{stationed} 兵驻留"));
        }
        if camp.special == Some(Special::Capital) {
            self.held_ticks = 0;
            message.push_str(if self.capital().supplied {
                "，开始计时"
            } else {
                "，待打通粮道"
            });
        }
        message.push('。');
        self.log_for("capture", [Some(faction), defender], Some(to), message);
        if let Some(defender) = defender
            && !self.is_alive(defender)
        {
            self.tactics.eliminate(defender);
            let mut fallen = 0u64;
            for march in self
                .marches
                .iter_mut()
                .filter(|march| march.faction == defender)
            {
                fallen += u64::from(mem::take(&mut march.count));
            }
            self.ambushes.retain(|a| {
                if a.faction == defender {
                    fallen += u64::from(a.count);
                    false
                } else {
                    true
                }
            });
            self.log(
                "eliminated",
                Some(defender),
                Some(to),
                format!(
                    "{}失去最后一座营地，行军与伏兵共 {fallen} 人全部阵亡。",
                    faction_name(defender)
                ),
            );
        }
    }

    fn log(
        &mut self,
        kind: &'static str,
        faction: Option<&'static str>,
        camp: Option<usize>,
        message: String,
    ) {
        self.log_for(kind, [faction, None], camp, message);
    }

    fn log_for(
        &mut self,
        kind: &'static str,
        participants: [Option<&'static str>; 2],
        camp: Option<usize>,
        message: String,
    ) {
        if self.events.len() == EVENT_LIMIT {
            self.events.pop_front();
        }
        self.events.push_back(Event {
            id: self.next_event_id,
            tick: self.tick,
            kind,
            faction: if kind == "clash" {
                None
            } else {
                participants[0]
            },
            participants,
            camp: camp.map(|index| self.camps[index].id),
            message,
        });
        self.next_event_id += 1;
    }
}

fn faction_name(id: &str) -> &'static str {
    FACTIONS
        .iter()
        .find(|faction| faction.id == id)
        .expect("known faction")
        .name
}

// Solve for the first contact along both simultaneous movements in this tick.
fn contact_time(first: (Point, Point), second: (Point, Point), radius: f64) -> Option<f64> {
    let offset = first.0.subtract(second.0);
    let outside = offset.dot(offset) - radius * radius;
    if outside <= 0.0 {
        return Some(0.0);
    }

    let velocity = first
        .1
        .subtract(first.0)
        .subtract(second.1.subtract(second.0));
    let speed_squared = velocity.dot(velocity);
    let toward = offset.dot(velocity);
    let discriminant = toward * toward - speed_squared * outside;
    if toward >= 0.0 || discriminant < 0.0 {
        return None;
    }

    let time = (-toward - discriminant.sqrt()) / speed_squared;
    (0.0..=1.0).contains(&time).then_some(time)
}

#[cfg(test)]
mod tests;
