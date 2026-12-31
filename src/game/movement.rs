//! Routes are fixed when an order is accepted. Time along each leg is continuous,
//! so even a fast troop crossing a corner fights only on its actual path.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) enum Destination {
    Camp(usize),
    Forest(usize),
}

pub(super) struct Deployment {
    from: Destination,
    to: Destination,
    count: u32,
    unit: Unit,
    route: Route,
}

pub(super) struct March {
    pub id: u64,
    pub faction: &'static str,
    pub from: Destination,
    pub to: Destination,
    pub unit: Unit,
    pub count: u32,
    // Nominal route ticks travelled. This can advance by a fraction of a tick.
    progress: f64,
    pub route: Route,
}

#[derive(Clone, Copy, Serialize)]
struct Build {
    ford: usize,
    start_tick: u32,
    end_tick: u32,
    #[serde(skip)]
    bank_time: f64,
}

// A unit may reach a bank or camp partway through a tick. Use its continuous
// end time for contact tests, then commit the arrival at the tick boundary.
struct Step {
    sweep_end: f64,
    progress: f64,
}

#[derive(Serialize)]
pub struct Route {
    pub unit: Unit,
    pub path: Vec<Point>,
    pub duration_ticks: u32,
    pub bridge_cost: u32,
    construction: Option<Build>,
    #[serde(skip)]
    times: Vec<f64>,
}

impl Route {
    fn new(unit: Unit, start: Point) -> Self {
        Self {
            unit,
            path: vec![start],
            duration_ticks: 0,
            bridge_cost: 0,
            construction: None,
            times: vec![0.],
        }
    }

    fn append(&mut self, points: &[Point], speed: f64) {
        let length: f64 = points.windows(2).map(|p| p[0].distance(p[1])).sum();
        if length == 0. {
            return;
        }
        let ticks = ((length / speed - 1e-9).ceil() as u32).max(1);
        let mut walked = 0.;
        for leg in points.windows(2) {
            if leg[0] == leg[1] {
                continue;
            }
            walked += leg[0].distance(leg[1]);
            self.path.push(leg[1]);
            self.times.push(self.duration_ticks as f64 + walked / speed);
        }
        self.duration_ticks += ticks;
    }

    fn at(&self, t: f64) -> Point {
        let i = self.times.partition_point(|&time| time <= t);
        if i == 0 {
            return self.path[0];
        }
        if i == self.path.len() {
            return self.path[i - 1];
        }
        let fraction = (t - self.times[i - 1]) / (self.times[i] - self.times[i - 1]);
        self.path[i - 1].interpolate(self.path[i], fraction)
    }

    fn build(&mut self, ford: usize) {
        let start_tick = self.duration_ticks;
        let bank_time = *self.times.last().unwrap();
        self.duration_ticks += BRIDGE_BUILD_TICKS;
        self.path.push(*self.path.last().unwrap());
        self.times.push(self.duration_ticks as f64);
        self.bridge_cost = 2;
        self.construction = Some(Build {
            ford,
            start_tick,
            end_tick: self.duration_ticks,
            bank_time,
        });
    }

    // Both the simulation and route preview stop at the bank. Construction
    // always takes five complete ticks, regardless of bonuses or slow zones.
    fn advance(&self, progress: f64, speed: f64) -> Step {
        let (arrival_time, arrival_tick) = match self.construction {
            Some(b) if progress < f64::from(b.start_tick) => (b.bank_time, b.start_tick),
            Some(b) if progress < f64::from(b.end_tick) => {
                return Step {
                    sweep_end: progress + 1.,
                    progress: progress + 1.,
                };
            }
            _ => (*self.times.last().unwrap(), self.duration_ticks),
        };
        let sweep_end = progress + speed;
        let progress = if sweep_end >= arrival_time - 1e-9 {
            f64::from(arrival_tick)
        } else {
            sweep_end
        };
        Step {
            sweep_end,
            progress,
        }
    }
}

struct Piece {
    start: Point,
    end: Point,
    t0: f64,
    t1: f64,
}
impl Piece {
    fn cut(&self, lo: f64, hi: f64) -> (Point, Point) {
        let point = |t| {
            self.start
                .interpolate(self.end, (t - self.t0) / (self.t1 - self.t0))
        };
        (point(lo), point(hi))
    }
}

impl March {
    pub(super) fn position(&self) -> Point {
        self.route.at(self.progress)
    }
    pub(super) fn remaining(&self) -> Vec<Point> {
        let first = self.route.times.partition_point(|&t| t <= self.progress);
        let mut path = vec![self.position()];
        path.extend_from_slice(&self.route.path[first..]);
        path.dedup();
        path
    }
    pub(super) fn ford(&self) -> Option<usize> {
        self.route.construction.map(|b| b.ford)
    }
    pub(super) fn building(&self) -> bool {
        self.route.construction.is_some_and(|b| {
            self.progress >= f64::from(b.start_tick) && self.progress < f64::from(b.end_tick)
        })
    }
    fn sweep(&self, end: f64) -> Vec<Piece> {
        let start = self.progress;
        let mut at = 0.;
        let mut p = self.position();
        let mut parts = Vec::new();
        for &t in self
            .route
            .times
            .iter()
            .filter(|&&t| start < t && t < end)
            .chain(std::iter::once(&end))
        {
            let next = self.route.at(t);
            // Piece times must be comparable across troops with different speeds.
            let fraction = (t - start) / (end - start);
            parts.push(Piece {
                start: p,
                end: next,
                t0: at,
                t1: fraction,
            });
            p = next;
            at = fraction;
        }
        parts
    }
}

impl Game {
    pub(super) fn forest(&self, id: usize) -> Result<Point, String> {
        self.terrain
            .forests
            .get(id)
            .map(|z| Point { x: z.x, y: z.y })
            .ok_or_else(|| format!("没有编号为 {id} 的森林。"))
    }

    fn travel(
        &self,
        owner: &str,
        start: Point,
        end: Point,
        unit: Unit,
        ford: Option<usize>,
    ) -> Result<Route, String> {
        let speed = MARCH_DISTANCE_PER_TICK
            * match unit {
                Unit::Infantry => 1.,
                Unit::Cavalry => 1.6,
                Unit::Engineer => 0.88,
            }
            * if self.special_camp(Special::Stable).faction == Some(owner) {
                1.2
            } else {
                1.
            };
        let open = self.pontoons.iter().map(|p| p.ford).collect::<Vec<_>>();
        let mut route = Route::new(unit, start);
        if let Some(id) = ford {
            if unit != Unit::Engineer {
                return Err("只有工兵可以指定浅滩架桥。".into());
            }
            let crossing = self
                .terrain
                .fords
                .get(id)
                .ok_or_else(|| format!("没有编号为 {id} 的浅滩。"))?;
            // Both approaches must stay on their own bank. A deliberate crossing
            // may be longer than the normal route, e.g. to bypass a contested bridge.
            let bank_path = |a, b| self.terrain.bank_route(a, b, unit);
            let (first, second) = [(crossing.a, crossing.b), (crossing.b, crossing.a)]
                .into_iter()
                .find_map(|(near, far)| Some((bank_path(start, near)?, bank_path(far, end)?)))
                .ok_or("请在河岸两侧选择起点和目标，或省略浅滩自动寻路。")?;
            route.append(&first, speed);
            if !open.contains(&id) {
                route.build(id);
            }
            let mut tail = vec![*first.last().unwrap()];
            tail.extend(second);
            route.append(&tail, speed);
        } else {
            let path = self
                .terrain
                .route(start, end, unit, &open)
                .ok_or("找不到该兵种可通过的路线。")?;
            route.append(&path, speed);
        }
        if route.duration_ticks == 0 {
            return Err("起终点重叠，无法派兵。".into());
        }
        Ok(route)
    }

    pub fn plan_route(
        &self,
        owner: &str,
        from: &str,
        to: &str,
        unit: Unit,
        ford: Option<usize>,
    ) -> Result<Route, String> {
        let a = self.owned_camp(owner, from)?;
        let b = self.camp_index(to)?;
        // Prospective orders have no march-specific haste, but pass through
        // the same public terrain effects as troops that have already left.
        let preview = March {
            id: 0,
            faction: self.camps[a].faction.unwrap(),
            from: Destination::Camp(a),
            to: Destination::Camp(b),
            count: 1,
            unit,
            progress: 0.,
            route: self.send_route(owner, a, b, unit, ford)?,
        };
        let (duration, construction_start) = self.estimate(&preview);
        let mut route = preview.route;
        route.duration_ticks = duration;
        if let Some(build) = &mut route.construction {
            build.start_tick = construction_start;
            build.end_tick = construction_start + BRIDGE_BUILD_TICKS;
        }
        Ok(route)
    }

    fn send_route(
        &self,
        owner: &str,
        a: usize,
        b: usize,
        unit: Unit,
        ford: Option<usize>,
    ) -> Result<Route, String> {
        if a == b {
            return Err("营地不能向自身派兵。".into());
        }
        self.travel(
            owner,
            self.camps[a].position(),
            self.camps[b].position(),
            unit,
            ford,
        )
    }

    fn next_step(&self, m: &March, progress: f64, tick: u64) -> Step {
        let speed = self.speed_multiplier(m, tick, m.route.at(progress));
        m.route.advance(progress, speed)
    }

    // Simulate only the effects already known to the observer. Combat, new
    // cards and any subsequent rerouting can still change this estimate.
    fn estimate(&self, m: &March) -> (u32, u32) {
        let mut remaining = 0;
        let mut construction_start = 0;
        let mut progress = m.progress;
        while progress < f64::from(m.route.duration_ticks) {
            remaining += 1;
            progress = self
                .next_step(m, progress, self.tick + u64::from(remaining))
                .progress;
            if m.route
                .construction
                .is_some_and(|build| progress == f64::from(build.start_tick))
            {
                construction_start = remaining;
            }
        }
        (remaining, construction_start)
    }

    pub(super) fn eta_ticks(&self, m: &March) -> u32 {
        self.estimate(m).0
    }

    fn owned_camp(&self, owner: &str, id: &str) -> Result<usize, String> {
        let n = self.camp_index(id)?;
        if self.camps[n].faction != Some(owner) {
            return Err(format!("营地 {id} 不受当前阵营控制。"));
        }
        Ok(n)
    }

    pub fn execute_orders(&mut self, faction: &str, orders: &[Order]) -> Result<(), String> {
        let planned = self.plan(faction, orders)?;
        for order in planned {
            match order {
                CommittedOrder::Deploy(deployment) => self.launch(deployment),
                CommittedOrder::Invest { camp, count } => self.invest(camp, count),
            }
        }
        self.ambushes.retain(|a| a.count > 0);
        Ok(())
    }

    fn plan(&self, owner: &str, orders: &[Order]) -> Result<Vec<CommittedOrder>, String> {
        if self.is_finished() || !self.is_alive(owner) {
            return Err("这个阵营已无法行动。".into());
        }
        let mut soldiers: Vec<_> = self.camps.iter().map(|c| c.soldiers).collect();
        let mut hp: Vec<_> = self.camps.iter().map(|c| c.hp).collect();
        let mut hidden = vec![0; self.terrain.forests.len()];
        for a in &self.ambushes {
            if a.faction == owner {
                hidden[a.forest] = a.count;
            }
        }
        let mut planned = Vec::with_capacity(orders.len());
        for order in orders {
            let deployment = match order {
                Order::Invest { camp, count } => {
                    let i = self.owned_camp(owner, camp)?;
                    check_count(*count, soldiers[i])?;
                    let count = (*count).min(LEVELS.last().unwrap().max_hp - hp[i]);
                    if count > 0 {
                        hp[i] += count;
                        soldiers[i] -= count;
                        planned.push(CommittedOrder::Invest { camp: i, count });
                    }
                    continue;
                }
                Order::Send {
                    from,
                    to,
                    count,
                    unit,
                    ford,
                } => {
                    let i = self.owned_camp(owner, from)?;
                    check_count(*count, soldiers[i])?;
                    let dest = self.camp_index(to)?;
                    let route = self.send_route(owner, i, dest, *unit, *ford)?;
                    if *count <= route.bridge_cost {
                        return Err("新架浮桥至少需要 3 人，2 人用于架桥。".into());
                    }
                    soldiers[i] -= count;
                    Deployment {
                        from: Destination::Camp(i),
                        to: Destination::Camp(dest),
                        count: *count,
                        unit: *unit,
                        route,
                    }
                }
                Order::Ambush {
                    from,
                    forest,
                    count,
                } => {
                    let i = self.owned_camp(owner, from)?;
                    check_count(*count, soldiers[i])?;
                    if self.terrain.burned_forests.contains(forest) {
                        return Err(format!("{forest}号林尚未恢复，无法设伏。"));
                    }
                    let route = self.travel(
                        owner,
                        self.camps[i].position(),
                        self.forest(*forest)?,
                        Unit::Infantry,
                        None,
                    )?;
                    soldiers[i] -= count;
                    Deployment {
                        from: Destination::Camp(i),
                        to: Destination::Forest(*forest),
                        count: *count,
                        unit: Unit::Infantry,
                        route,
                    }
                }
                Order::Redeploy { forest, to, count } => {
                    let pos = self.forest(*forest)?;
                    check_count(*count, hidden[*forest])?;
                    let dest = self.camp_index(to)?;
                    let route = self.travel(
                        owner,
                        pos,
                        self.camps[dest].position(),
                        Unit::Infantry,
                        None,
                    )?;
                    hidden[*forest] -= count;
                    Deployment {
                        from: Destination::Forest(*forest),
                        to: Destination::Camp(dest),
                        count: *count,
                        unit: Unit::Infantry,
                        route,
                    }
                }
            };
            planned.push(CommittedOrder::Deploy(deployment));
        }
        Ok(planned)
    }

    fn launch(&mut self, d: Deployment) {
        let (owner, source) = match d.from {
            Destination::Camp(i) => {
                let c = &mut self.camps[i];
                c.soldiers -= d.count;
                (c.faction.unwrap(), c.name.to_string())
            }
            Destination::Forest(forest) => {
                let a = self
                    .ambushes
                    .iter_mut()
                    .find(|a| a.forest == forest)
                    .unwrap();
                a.count -= d.count;
                (a.faction, format!("{}号林", forest))
            }
        };
        let (target, site) = match d.to {
            Destination::Camp(i) => (self.camps[i].name.to_string(), Some(i)),
            Destination::Forest(i) => (format!("{}号林设伏", i), None),
        };
        let name = match d.unit {
            Unit::Infantry => "步兵",
            Unit::Cavalry => "轻骑",
            Unit::Engineer => "工兵",
        };
        self.log(
            "send",
            Some(owner),
            site,
            format!("{source}派出 {} 名{name}前往{target}。", d.count),
        );
        self.start_march(owner, d);
    }

    fn start_march(&mut self, owner: &'static str, d: Deployment) {
        self.marches.push(March {
            id: self.next_march_id,
            faction: owner,
            from: d.from,
            to: d.to,
            count: d.count,
            unit: d.unit,
            progress: 0.,
            route: d.route,
        });
        self.next_march_id += 1;
    }
}

fn check_count(count: u32, available: u32) -> Result<(), String> {
    if count == 0 || count > available {
        Err(format!("请求使用 {count} 兵，当前可用 {available} 兵。"))
    } else {
        Ok(())
    }
}

fn intersection(a: &[Piece], b: &[Piece]) -> Option<f64> {
    for first in a {
        for other in b {
            let lo = first.t0.max(other.t0);
            let hi = first.t1.min(other.t1);
            if hi <= lo {
                continue;
            }
            if let Some(t) = contact_time(first.cut(lo, hi), other.cut(lo, hi), CLASH_DISTANCE) {
                return Some(lo + t * (hi - lo));
            }
        }
    }
    None
}

#[derive(Clone, Copy, PartialOrd, Ord, PartialEq, Eq)]
enum Contact {
    Ambush(usize),
    March(usize),
}

impl Game {
    fn resolve_clashes(&mut self, steps: &[Step]) {
        let sweeps: Vec<_> = self
            .marches
            .iter()
            .zip(steps)
            .map(|(m, step)| m.sweep(step.sweep_end))
            .collect();
        let mut contacts = vec![];
        for (i, first) in self.marches.iter().enumerate() {
            for (j, other) in self.marches.iter().enumerate().skip(i + 1) {
                if first.faction != other.faction
                    && let Some(t) = intersection(&sweeps[i], &sweeps[j])
                {
                    contacts.push((t, i, Contact::March(j)));
                }
            }
            for (j, a) in self.ambushes.iter().enumerate() {
                if first.faction == a.faction {
                    continue;
                }
                let radius = self.terrain.forests[a.forest].radius;
                for part in &sweeps[i] {
                    if let Some(t) =
                        contact_time((part.start, part.end), (a.position, a.position), radius)
                    {
                        contacts.push((part.t0 + t * (part.t1 - part.t0), i, Contact::Ambush(j)));
                        break;
                    }
                }
            }
        }
        contacts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        for (_, i, hit) in contacts {
            let first = self.marches[i].faction;
            let count = self.marches[i].count;
            let (other, losses, kind) = match hit {
                Contact::Ambush(j) => {
                    let enemy = &mut self.ambushes[j];
                    let losses = count.min(enemy.count);
                    enemy.count -= losses;
                    (enemy.faction, losses, "ambush")
                }
                Contact::March(j) => {
                    let enemy = &mut self.marches[j];
                    let losses = count.min(enemy.count);
                    enemy.count -= losses;
                    (enemy.faction, losses, "clash")
                }
            };
            if losses == 0 {
                continue;
            }
            self.marches[i].count -= losses;
            let (a, b) = (faction_name(first), faction_name(other));
            let message = match hit {
                Contact::Ambush(j) => format!(
                    "{a}在{}号林遭{b}伏击，各损 {losses} 兵。",
                    self.ambushes[j].forest
                ),
                _ => format!("{a}与{b}途中交战，各损失 {losses} 兵。"),
            };
            self.log_for(kind, [Some(first), Some(other)], None, message);
        }
        self.ambushes.retain(|a| a.count != 0);
    }

    fn hide(&mut self, owner: &'static str, forest: usize, count: u32) {
        let position = self.forest(forest).unwrap();
        if let Some(a) = self.ambushes.iter_mut().find(|a| a.forest == forest) {
            // Opposing arrivals at the centre have already met during their sweep.
            debug_assert_eq!(a.faction, owner);
            a.count = a.count.saturating_add(count);
        } else {
            self.ambushes.push(Ambush {
                faction: owner,
                forest,
                count,
                position,
            });
        }
        self.log(
            "ambush",
            Some(owner),
            None,
            format!("{count} 名步兵潜入{forest}号林。"),
        );
    }

    // Compare reachable routes, not straight-line distance across the river.
    fn forest_retreat(&mut self, owner: &'static str, forest: usize, count: u32) -> Deployment {
        let start = self.forest(forest).unwrap();
        let (camp, route) = self
            .camps
            .iter()
            .enumerate()
            .filter(|(_, c)| c.faction == Some(owner))
            .filter_map(|(i, c)| {
                let route = self
                    .travel(owner, start, c.position(), Unit::Infantry, None)
                    .ok()?;
                Some((i, route))
            })
            .min_by_key(|(_, route)| route.duration_ticks)
            .expect("a living faction has a reachable camp even with one bridge lost");
        self.log(
            "reroute",
            Some(owner),
            Some(camp),
            format!(
                "{forest}号林起火，{count} 名步兵撤向{}。",
                self.camps[camp].name
            ),
        );
        Deployment {
            from: Destination::Forest(forest),
            to: Destination::Camp(camp),
            count,
            unit: Unit::Infantry,
            route,
        }
    }

    pub(super) fn evacuate_forest(&mut self, forest: usize) {
        if let Some(index) = self.ambushes.iter().position(|a| a.forest == forest) {
            let ambush = self.ambushes.remove(index);
            let retreat = self.forest_retreat(ambush.faction, forest, ambush.count);
            self.start_march(ambush.faction, retreat);
        }
    }

    fn finish_bridge(&mut self, i: usize, ford: usize) {
        if self.pontoons.iter().any(|p| p.ford == ford) {
            return;
        }
        let m = &self.marches[i];
        let owner = m.faction;
        if m.count < 2 {
            // A lone survivor cannot build. Continue over a real crossing.
            let end = *m.route.path.last().unwrap();
            let route = self
                .travel(owner, m.position(), end, Unit::Engineer, None)
                .expect("both banks are connected by permanent bridges");
            let m = &mut self.marches[i];
            m.route = route;
            m.progress = 0.;
            self.log(
                "reroute",
                Some(owner),
                None,
                "工兵损失过多，改道过河。".into(),
            );
            return;
        }
        self.marches[i].count -= 2;
        self.pontoons.push(Pontoon {
            ford,
            faction: owner,
            expires_tick: self.tick + BRIDGE_LIFETIME,
        });
        self.log(
            "bridge",
            Some(owner),
            None,
            format!(
                "{}在{ford}号浅滩架起浮桥，开放 20 秒。",
                faction_name(owner)
            ),
        );
    }

    pub(super) fn move_troops(&mut self) {
        let steps: Vec<_> = self
            .marches
            .iter()
            .map(|m| self.next_step(m, m.progress, self.tick))
            .collect();
        self.resolve_clashes(&steps);
        for (i, step) in steps.into_iter().enumerate() {
            let m = &mut self.marches[i];
            if m.count == 0 {
                continue;
            }
            m.progress = step.progress;
            if let Some(b) = m.route.construction
                && m.progress == f64::from(b.end_tick)
            {
                self.finish_bridge(i, b.ford);
                continue;
            }
            if m.progress >= f64::from(m.route.duration_ticks) {
                let owner = m.faction;
                if let Destination::Forest(forest) = m.to
                    && self.terrain.burned_forests.contains(&forest)
                {
                    let count = m.count;
                    let retreat = self.forest_retreat(owner, forest, count);
                    let m = &mut self.marches[i];
                    m.from = retreat.from;
                    m.to = retreat.to;
                    m.route = retreat.route;
                    m.progress = 0.;
                    continue;
                }
                let count = mem::take(&mut m.count);
                match m.to {
                    Destination::Camp(camp) => self.arrive(owner, camp, count),
                    Destination::Forest(forest) => self.hide(owner, forest, count),
                }
            }
        }
        self.marches.retain(|m| m.count > 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_changes_do_not_skip_or_stretch_construction() {
        let a = Point { x: 0., y: 0. };
        let bank = Point { x: 16., y: 0. };
        let b = Point { x: 24., y: 0. };
        let mut route = Route::new(Unit::Engineer, a);
        route.append(&[a, bank], 8.);
        route.build(0);
        route.append(&[bank, b], 8.);
        let mut progress = route.advance(0., 1.8).progress;
        progress = route.advance(progress, 1.8).progress;
        assert_eq!(progress, 2.);
        for (tick, speed) in [1.8, 0.2, 0.4, 0.72, 1.8].into_iter().enumerate() {
            progress = route.advance(progress, speed).progress;
            assert_eq!(progress, 3. + tick as f64);
            assert_eq!(route.at(progress), bank);
        }
        for _ in 0..5 {
            progress = route.advance(progress, 0.2).progress;
        }
        assert_eq!(progress, 8.);
        assert_eq!(route.at(progress), b);
    }

    #[test]
    fn collision_uses_the_same_clock_for_fast_and_slow_marches() {
        let march = |x| {
            let start = Point { x, y: 0. };
            let mut route = Route::new(Unit::Infantry, start);
            route.append(
                &[
                    start,
                    Point { x: x + 10., y: 0. },
                    Point { x: x + 80., y: 0. },
                ],
                8.,
            );
            March {
                id: 1,
                faction: "shuo",
                from: Destination::Camp(0),
                to: Destination::Camp(1),
                count: 1,
                unit: Unit::Infantry,
                progress: 0.,
                route,
            }
        };
        let chaser = march(0.).sweep(1.8);
        let target = march(26.).sweep(0.4);
        assert_eq!(chaser.len(), 2);
        let contact = intersection(&chaser, &target).unwrap();
        let expected = (26. - CLASH_DISTANCE) / (8. * (1.8 - 0.4));
        assert!((contact - expected).abs() < 1e-9);
        assert!(intersection(&march(0.).sweep(1.), &target).is_none());
    }
}
