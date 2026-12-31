use crate::game::cards::{Card, Target};
use crate::game::{CAPITAL_HOLD_SECONDS, Game, Order, TICK_MS, Unit};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_ORDERS: usize = 50;

pub struct Match {
    game: Game,
    id: String,
    faction_count: usize,
    ready: BTreeSet<&'static str>,
    receipts: BTreeMap<&'static str, Receipt>,
    revision: u64,
}

#[derive(PartialEq, Eq)]
pub enum Action {
    Orders(Vec<Order>),
    Choose { card: Card, replace: Option<Card> },
    Play { card: Card, target: Target },
}

struct Receipt {
    sequence: u64,
    action: Action,
    tick: u64,
    revision: u64,
}

impl Receipt {
    fn response(&self, duplicate: bool) -> Value {
        json!({
            "accepted": true,
            "sequence": self.sequence,
            "duplicate": duplicate,
            "tick": self.tick,
            "revision": self.revision,
            "next_sequence": self.sequence + 1
        })
    }
}

#[derive(Clone, Copy)]
enum Phase {
    Waiting,
    Running,
    Finished,
}

impl Phase {
    fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Running => "running",
            Self::Finished => "finished",
        }
    }
}

#[derive(Debug)]
pub struct OrderError {
    pub code: &'static str,
    pub message: String,
}

impl Match {
    pub fn new(game: Game, id: u64) -> Self {
        Self {
            faction_count: game.faction_ids().len(),
            game,
            id: format!("{id:016x}"),
            ready: BTreeSet::new(),
            receipts: BTreeMap::new(),
            revision: 0,
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_ready(&self, faction: &str) -> bool {
        self.ready.contains(faction)
    }

    pub fn preview(
        &self,
        faction: &str,
        from: &str,
        to: &str,
        unit: Unit,
        ford: Option<usize>,
    ) -> Result<Value, String> {
        self.game
            .plan_route(faction, from, to, unit, ford)
            .map(|route| json!(route))
    }

    pub fn spectate(&self, faction: Option<&str>) -> Value {
        let phase = self.phase();
        let mut snapshot = serde_json::to_value(self.game.snapshot(faction))
            .expect("game snapshot must be JSON serializable");
        snapshot["match_id"] = json!(self.id);
        snapshot["phase"] = json!(phase.as_str());
        snapshot["revision"] = json!(self.revision);
        snapshot["tick_ms"] = json!(TICK_MS);
        if let Some(factions) = snapshot["factions"].as_array_mut() {
            for state in factions {
                let is_ready = state["id"].as_str().is_some_and(|id| self.is_ready(id));
                state["ready"] = json!(is_ready);
            }
        }
        snapshot
    }

    pub fn agent_snapshot(&self, faction: &'static str) -> Value {
        let mut snapshot = self.spectate(Some(faction));
        let phase = self.phase();
        let alive = self.game.is_alive(faction);
        snapshot["rules"] = json!([
            "Each faction starts with one randomly placed level-three camp. Neutral camps start at random levels 1-5 with full HP and no troops. Two nearby camps on your bank start at level one.",
            "Neutral camps do not recruit. Owned camps recruit continuously at soldiers_per_second, up to recruitment_cap stationed soldiers. Reinforcements and capture survivors can still join above that recruitment cap.",
            "Each special camp grants its effect to its current owner. The granary adds 10% to all recruitment (included in camps[].soldiers_per_second). The stable adds 20% to march speed at departure only. The fortress repairs itself by 1 HP every 3 seconds up to max_hp, without upgrading.",
            "Fog of war: camp banners and levels are public. Null hp, soldiers, from or to mean unknown, never zero. You see within 440 of your camps, 240 of your marches, 200 of your ambushes. The watchtower sees 600, exposes ambushes there and reports enemy ETA for destinations in range. Multiply ticks by tick_ms.",
            "Choose a unit per send. Infantry (default, 40 units/s) and engineers (35.2/s) can enter forests. Cavalry (64/s) avoids intact forests. Movement routes around mountains and crosses rivers on bridges. Compare paths and travel times with plan_route.",
            "For a new pontoon send at least 3 engineers between opposite banks with ford = zero-based terrain.fords index. They stop for 1s and spend 2 troops. All factions can use the crossing for 20s. Omit ford or use null for automatic routing. Departed routes stay fixed.",
            "Ambush sends infantry to hide in a forest (zero-based terrain.forests index). Hidden troops engage enemies entering the forest. Redeploy moves them from that forest to any camp as infantry.",
            "Opposing troops that meet, including camp defenders, consume one another one for one. Each surviving attacker deals one hit point of damage and dies.",
            "At zero camp HP, its owner changes to the attacker and its HP becomes one. The level stays the same. Surviving attackers automatically heal up to max_hp (normal full HP), and the rest become the garrison.",
            "Investing stationed troops gives one actual combat HP per soldier, including above normal full HP. The camp levels up when it reaches upgrade_at_hp (20, 30, 40, 50 or 60). Level six is capped at 60 HP. Taking damage does not lower the level.",
            format!(
                "When a faction loses its last camp, all its troops die immediately. Win as the last faction standing or by holding the capital for {CAPITAL_HOLD_SECONDS} supplied seconds. Own at least one camp in capital.supply_camps while holding the capital. Losing both pauses capital.held_ticks, restoring either resumes it. Losing the capital resets progress."
            ),
            "Check tactics.hands[0] and tactics.catalog. Start with one card, choose one of three new choices every 30s using choose_card. Unclaimed choices refresh, a full hand (3) requires replace. Every 45s two drops appear. First march arriving with hand space gets a card before combat.",
            "Use play_card with a held card and exactly one target object matching its catalog entry. Point targets use integer map units. Card cooldown is 10s per faction, cooldown_until and expires_tick are absolute ticks. Deployed routes survive terrain changes. Flood slows both sides, slow only enemies. Identical slows do not stack. Wildfire evacuates ambushes and opens cavalry passage.",
            "After the match starts, the battlefield keeps advancing. Each faction can issue orders at any time. Orders execute immediately against current ownership and available troops, using that faction's next_sequence. submit_orders, choose_card and play_card share the same sequence. A rejected action does not spend it."
        ]);
        snapshot["you"] = json!({
            "faction": faction,
            "alive": alive,
            "ready": self.ready.contains(faction),
            "can_submit": matches!(phase, Phase::Running) && alive,
            "next_sequence": self.next_sequence(faction),
            "max_orders_per_batch": MAX_ORDERS
        });
        snapshot
    }

    pub fn ready(&mut self, faction: &'static str) {
        if matches!(self.phase(), Phase::Waiting) && self.ready.insert(faction) {
            self.revision += 1;
        }
    }

    pub fn submit(
        &mut self,
        faction: &'static str,
        sequence: u64,
        orders: Vec<Order>,
    ) -> Result<Value, OrderError> {
        self.act(faction, sequence, Action::Orders(orders))
    }

    pub fn act(
        &mut self,
        faction: &'static str,
        sequence: u64,
        action: Action,
    ) -> Result<Value, OrderError> {
        if let Some(receipt) = self.receipts.get(faction)
            && receipt.sequence == sequence
            && receipt.action == action
        {
            return Ok(receipt.response(true));
        }
        let expected = self.next_sequence(faction);
        if sequence != expected {
            return Err(OrderError {
                code: "sequence_conflict",
                message: format!("Use sequence {expected} for the next new action."),
            });
        }
        match self.phase() {
            Phase::Waiting => {
                return Err(OrderError {
                    code: "match_not_started",
                    message: "The match starts once all factions are ready.".into(),
                });
            }
            Phase::Finished => {
                return Err(OrderError {
                    code: "match_finished",
                    message: "The match is finished.".into(),
                });
            }
            Phase::Running => {}
        }
        if !self.game.is_alive(faction) {
            return Err(OrderError {
                code: "eliminated",
                message: "This faction has lost all its camps.".into(),
            });
        }
        let result = match &action {
            Action::Orders(orders) if !(1..=MAX_ORDERS).contains(&orders.len()) => {
                Err(format!("Include 1 to {MAX_ORDERS} orders in a batch."))
            }
            Action::Orders(orders) => self.game.execute_orders(faction, orders),
            Action::Choose { card, replace } => self.game.choose_card(faction, *card, *replace),
            Action::Play { card, target } => self.game.play_card(faction, *card, target.clone()),
        };
        result.map_err(|message| OrderError {
            code: if matches!(action, Action::Orders(_)) {
                "invalid_orders"
            } else {
                "invalid_card"
            },
            message,
        })?;
        self.revision += 1;
        let receipt = Receipt {
            sequence,
            action,
            tick: self.game.tick_count(),
            revision: self.revision,
        };
        let response = receipt.response(false);
        self.receipts.insert(faction, receipt);
        Ok(response)
    }

    pub fn tick(&mut self) -> bool {
        if !matches!(self.phase(), Phase::Running) {
            return false;
        }
        self.game.tick();
        self.revision += 1;
        true
    }

    fn next_sequence(&self, faction: &str) -> u64 {
        self.receipts
            .get(faction)
            .map_or(1, |receipt| receipt.sequence + 1)
    }

    fn phase(&self) -> Phase {
        if self.ready.len() != self.faction_count {
            Phase::Waiting
        } else if self.game.is_finished() {
            Phase::Finished
        } else {
            Phase::Running
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live_match() -> Match {
        let mut arena = Match::new(Game::new(3, 7), 7);
        assert!(!arena.tick());
        for faction in ["yue", "cang", "shuo"] {
            arena.ready(faction);
        }
        arena
    }

    fn invest_one(arena: &Match, faction: &'static str) -> Order {
        let camp = arena
            .game
            .snapshot(Some(faction))
            .camps
            .into_iter()
            .map(|view| view.camp)
            .find(|camp| camp.faction == Some(faction))
            .expect("a starting camp");
        Order::Invest {
            camp: camp.id.into(),
            count: 1,
        }
    }

    #[test]
    fn a_faction_can_act_twice_without_waiting_or_advancing_the_tick() {
        let mut arena = live_match();
        let invest = invest_one(&arena, "yue");
        let first = arena.submit("yue", 1, vec![invest.clone()]).unwrap();
        let second = arena.submit("yue", 2, vec![invest]).unwrap();
        assert_eq!(first["tick"], second["tick"]);
        assert_eq!(second["revision"], first["revision"].as_u64().unwrap() + 1);
        assert_eq!(arena.agent_snapshot("cang")["you"]["next_sequence"], 1);

        assert!(arena.tick());
        assert_eq!(arena.spectate(None)["tick"], 1);
    }

    #[test]
    fn a_lost_confirmation_can_be_retried_without_spending_troops_twice() {
        let mut arena = live_match();
        let invest = invest_one(&arena, "shuo");
        let first = arena.submit("shuo", 1, vec![invest.clone()]).unwrap();
        arena.tick();
        let current = arena.revision();
        let replay = arena.submit("shuo", 1, vec![invest]).unwrap();
        assert_eq!(replay["duplicate"], true);
        assert_eq!(replay["revision"], first["revision"]);
        assert_eq!(arena.revision(), current);
        assert_eq!(
            arena.submit("shuo", 1, Vec::new()).unwrap_err().code,
            "sequence_conflict"
        );
    }
}
