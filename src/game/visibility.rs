//! Only the server decides what each observer can see. An obscured camp
//! still has a permanent location, level and banner, but no live troop data.
use super::*;

#[derive(Serialize)]
pub struct Sight {
    #[serde(flatten)]
    centre: Point,
    radius: f64,
}
impl Sight {
    pub(super) fn contains(&self, p: Point) -> bool {
        self.centre.distance(p) <= self.radius
    }
}

impl Game {
    pub(super) fn vision(&self, viewer: &str) -> Vec<Sight> {
        self.camps
            .iter()
            .filter(|c| c.faction == Some(viewer))
            .map(|c| Sight {
                centre: c.position(),
                radius: if c.special == Some(Special::Watchtower) {
                    WATCH_RADIUS
                } else {
                    CAMP_RADIUS
                },
            })
            .chain(
                self.marches
                    .iter()
                    .filter(|m| m.faction == viewer)
                    .map(|m| Sight {
                        centre: m.position(),
                        radius: SCOUT_RADIUS,
                    }),
            )
            .chain(
                self.ambushes
                    .iter()
                    .filter(|a| a.faction == viewer)
                    .map(|a| Sight {
                        centre: a.position,
                        radius: AMBUSH_RADIUS,
                    }),
            )
            .chain(
                self.tactics
                    .scouts(viewer)
                    .map(|(centre, radius)| Sight { centre, radius }),
            )
            .collect()
    }

    pub fn snapshot<'a>(&'a self, viewer: Option<&'a str>) -> Snapshot<'a> {
        let granary = self.special_camp(Special::Granary).faction;
        let tower = self.special_camp(Special::Watchtower);
        let victory = self.victory();
        let vision = viewer.map_or_else(Vec::new, |id| self.vision(id));
        let visible = |point| viewer.is_none() || vision.iter().any(|s| s.contains(point));
        let detected = |point: Point| {
            tower.faction.is_some()
                && (viewer.is_none() || tower.faction == viewer)
                && point.distance(tower.position()) <= WATCH_RADIUS
        };
        let factions = self
            .factions
            .iter()
            .map(|&faction| FactionSnapshot {
                faction,
                alive: self.is_alive(faction.id),
                specials: self
                    .camps
                    .iter()
                    .filter(|camp| camp.faction == Some(faction.id))
                    .filter_map(|c| c.special)
                    .collect(),
            })
            .collect();
        let camps = self
            .camps
            .iter()
            .enumerate()
            .map(|(i, camp)| {
                let seen = visible(camp.position());
                CampSnapshot {
                    camp,
                    visible: seen,
                    supply: self.terrain.supply_camps.contains(&i),
                    hp: seen.then_some(camp.hp),
                    soldiers: seen.then_some(camp.soldiers),
                    soldiers_per_second: f64::from(
                        camp.recruitment_units(granary)
                            * if seen {
                                self.tactics.recruitment_factor(camp.id)
                            } else {
                                1
                            },
                    ) * 1000.0
                        / (f64::from(RECRUITMENT_UNITS_PER_SOLDIER) * TICK_MS as f64),
                }
            })
            .collect();
        let marches = self
            .marches
            .iter()
            .filter_map(|m| {
                let position = m.position();
                let own = viewer == Some(m.faction);
                let unrestricted = viewer.is_none() || own;
                let destination = *m.route.path.last().unwrap();
                let alert = tower.faction != Some(m.faction) && detected(destination);
                if !unrestricted && !alert && !visible(position) {
                    return None;
                }
                let camp_name = |place| match place {
                    Destination::Camp(i) if unrestricted || visible(self.camps[i].position()) => {
                        Some(self.camps[i].id)
                    }
                    _ => None,
                };
                let forest = match m.to {
                    Destination::Forest(id) if unrestricted || alert => Some(id),
                    _ => None,
                };
                Some(MarchSnapshot {
                    id: m.id,
                    faction: m.faction,
                    from: camp_name(m.from),
                    to: camp_name(m.to),
                    count: m.count,
                    forest,
                    unit: m.unit,
                    position,
                    ford: if unrestricted || m.building() {
                        m.ford()
                    } else {
                        None
                    },
                    building: m.building(),
                    path: if unrestricted {
                        m.remaining()
                    } else {
                        vec![position]
                    },
                    eta_ticks: (alert || own).then(|| self.eta_ticks(m)),
                })
            })
            .collect();
        let ambushes = self
            .ambushes
            .iter()
            .copied()
            .filter(|a| {
                viewer.is_none()
                    || viewer == Some(a.faction)
                    || detected(a.position)
                    || self.marches.iter().any(|m| {
                        Some(m.faction) == viewer
                            && m.position().distance(a.position)
                                <= self.terrain.forests[a.forest].radius
                    })
            })
            .collect();
        let events = self
            .events
            .iter()
            .filter_map(|e| self.visible_event(e, viewer))
            .collect();
        Snapshot {
            tick: self.tick,
            map: MAP,
            levels: LEVELS,
            tactics: self.tactics.view(viewer, self.tick),
            factions,
            camps,
            events,
            marches,
            terrain: &self.terrain,
            pontoons: &self.pontoons,
            ambushes,
            view: viewer,
            vision,
            capital: self.capital(),
            winner: victory.map(|v| v.0),
            victory_reason: victory.map(|v| v.1),
        }
    }

    // Limit battle details to the participants at the time of the event.
    // Otherwise capturing a camp later could disclose past private orders.
    fn visible_event(&self, event: &Event, viewer: Option<&str>) -> Option<Event> {
        if viewer.is_none()
            || event.participants.contains(&viewer)
            || matches!(event.kind, "win" | "supply" | "bridge")
        {
            return Some(event.clone());
        }
        let name = faction_name(event.faction?);
        let message = match event.kind {
            "capture" => {
                let camp = self.camps.iter().find(|c| Some(c.id) == event.camp)?;
                format!("{name}占领{}。", camp.name)
            }
            "eliminated" => format!("{name}已出局。"),
            _ => return None,
        };
        Some(Event {
            message,
            ..event.clone()
        })
    }
}
