//! Visibility graphs over the same terrain geometry sent to the map renderer.
//! The two banks are disconnected except for explicit bridge/ford edges.
use super::{Point, Unit};
use serde::Serialize;
use std::f64::consts::TAU;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Zone {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
}

impl Zone {
    fn blocks(self, a: Point, b: Point) -> bool {
        let centre = Point {
            x: self.x,
            y: self.y,
        };
        let edge = b.subtract(a);
        let offset = centre.subtract(a);
        let len_sq = edge.dot(edge);
        let t = if len_sq > 0.0 {
            (offset.dot(edge) / len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dx = offset.x - t * edge.x;
        let dy = offset.y - t * edge.y;
        dx * dx + dy * dy <= self.radius * self.radius
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Crossing {
    pub a: Point,
    pub b: Point,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Terrain {
    pub mountains: Vec<Zone>,
    pub forests: Vec<Zone>,
    pub river: Vec<Point>,
    pub river_width: f64,
    pub bridges: Vec<Crossing>,
    pub fords: Vec<Crossing>,
    pub blocked_bridges: Vec<usize>,
    pub burned_forests: Vec<usize>,
    #[serde(skip)]
    pub supply_camps: [usize; 2],
    // Crossing availability is checked at query time. Forest changes also
    // affect the land edges available to cavalry, invalidating the cache.
    #[serde(skip)]
    graph: OnceLock<Graph>,
}

impl Terrain {
    pub(super) fn set_changes(&mut self, blocked: Vec<usize>, burned: Vec<usize>) {
        debug_assert!(blocked.len() <= 1);
        self.blocked_bridges = blocked;
        if self.burned_forests != burned {
            self.burned_forests = burned;
            self.graph.take();
        }
    }

    #[cfg(test)]
    pub fn empty() -> Self {
        Self {
            supply_camps: [0, 1],
            ..Self::default()
        }
    }

    // A y-monotone river. Between two bends x(y) is affine. Comparing
    // horizontal clearance at endpoints and enclosed bends is sufficient.
    pub(super) fn shore_offset(&self, p: Point) -> f64 {
        let i = self
            .river
            .partition_point(|bend| bend.y < p.y)
            .clamp(1, self.river.len() - 1);
        let (a, b) = (self.river[i - 1], self.river[i]);
        p.x - (a.x + (b.x - a.x) * ((p.y - a.y) / (b.y - a.y)))
    }

    fn hits_water(&self, a: Point, b: Point) -> bool {
        if self.river.is_empty() {
            return false;
        }
        // River segments are generated with |dx / dy| <= 3/4. Projecting
        // a radius horizontally needs at most sqrt(1+(3/4)^2) = 5/4.
        let bank = self.river_width * 0.625;
        let offset = self.shore_offset(a);
        let side = offset.signum();
        if offset.abs() <= bank || self.shore_offset(b) * side <= bank {
            return true;
        }
        let (a, b) = if a.y <= b.y { (a, b) } else { (b, a) };
        self.river.iter().any(|bend| {
            if bend.y <= a.y || bend.y >= b.y {
                return false;
            }
            let x = a.x + (b.x - a.x) * ((bend.y - a.y) / (b.y - a.y));
            (x - bend.x) * side <= bank
        })
    }

    fn hits_forest(&self, a: Point, b: Point) -> bool {
        self.forests
            .iter()
            .enumerate()
            .any(|(id, zone)| !self.burned_forests.contains(&id) && zone.blocks(a, b))
    }

    pub(super) fn clear(&self, a: Point, b: Point, unit: Unit) -> bool {
        !self.hits_water(a, b)
            && !self.mountains.iter().any(|zone| zone.blocks(a, b))
            && (unit != Unit::Cavalry || !self.hits_forest(a, b))
    }

    pub fn route(
        &self,
        start: Point,
        end: Point,
        unit: Unit,
        open_fords: &[usize],
    ) -> Option<Vec<Point>> {
        self.find_route(start, end, unit, Some(open_fords))
    }

    pub(super) fn bank_route(&self, start: Point, end: Point, unit: Unit) -> Option<Vec<Point>> {
        if !self.river.is_empty() && self.shore_offset(start) * self.shore_offset(end) <= 0. {
            return None;
        }
        self.find_route(start, end, unit, None)
    }

    // None forbids crossing the river at all. Some(&[]) allows permanent
    // bridges only. This restriction applies throughout the search.
    fn find_route(
        &self,
        start: Point,
        end: Point,
        unit: Unit,
        open_fords: Option<&[usize]>,
    ) -> Option<Vec<Point>> {
        if self.clear(start, end, unit) {
            return Some(vec![start, end]);
        }
        let graph = self.graph.get_or_init(|| Graph::build(self));
        graph.search(
            start,
            end,
            |a, b| self.clear(a, b, unit),
            |kind| match kind {
                Passage::Land => true,
                Passage::Forest => unit != Unit::Cavalry,
                Passage::Bridge(i) => open_fords.is_some() && !self.blocked_bridges.contains(&i),
                Passage::Ford(i) => open_fords.is_some_and(|ids| ids.contains(&i)),
            },
        )
    }
}

#[derive(Clone, Debug, Default)]
struct Graph {
    nodes: Vec<Point>,
    edges: Vec<Vec<Link>>,
}

#[derive(Clone, Debug)]
struct Link {
    to: usize,
    length: f64,
    kind: Passage,
}

#[derive(Clone, Copy, Debug)]
enum Passage {
    Land,
    Forest,
    Bridge(usize),
    Ford(usize),
}

impl Graph {
    fn link(&mut self, i: usize, j: usize, kind: Passage) {
        let length = self.nodes[i].distance(self.nodes[j]);
        self.edges[i].push(Link {
            to: j,
            length,
            kind,
        });
        self.edges[j].push(Link {
            to: i,
            length,
            kind,
        });
    }

    fn build(terrain: &Terrain) -> Self {
        let mut graph = Self::default();
        for crossing in terrain.bridges.iter().chain(&terrain.fords) {
            graph.nodes.extend([crossing.a, crossing.b]);
        }
        // Navigation follows the outer banks and the circumscribed polygons
        // of solid zones. Adjacent chords always remain outside each circle.
        for bend in &terrain.river {
            for side in [-1., 1.] {
                graph.nodes.push(Point {
                    x: bend.x + side * (terrain.river_width * 0.625 + 4.),
                    y: bend.y,
                });
            }
        }
        const SIDES: usize = 10;
        let angle = TAU / SIDES as f64;
        for zone in terrain.mountains.iter().chain(&terrain.forests) {
            let r = zone.radius / (angle * 0.5).cos() + 2.;
            for i in 0..SIDES {
                let (s, c) = (angle * i as f64).sin_cos();
                graph.nodes.push(Point {
                    x: zone.x + r * c,
                    y: zone.y + r * s,
                });
            }
        }
        graph.edges.resize_with(graph.nodes.len(), Vec::new);
        for i in 0..graph.nodes.len() {
            for j in 0..i {
                let (a, b) = (graph.nodes[i], graph.nodes[j]);
                if terrain.clear(a, b, Unit::Infantry) {
                    // The same waypoints are available to all troops. Cavalry
                    // may take a subset of the edges, never a shorter detour.
                    let forest = terrain.hits_forest(a, b);
                    graph.link(
                        i,
                        j,
                        if forest {
                            Passage::Forest
                        } else {
                            Passage::Land
                        },
                    );
                }
            }
        }
        let bridges = terrain.bridges.len();
        for i in 0..bridges + terrain.fords.len() {
            let kind = i
                .checked_sub(bridges)
                .map_or(Passage::Bridge(i), Passage::Ford);
            graph.link(2 * i, 2 * i + 1, kind);
        }
        graph
    }

    fn search(
        &self,
        start: Point,
        end: Point,
        clear: impl Fn(Point, Point) -> bool,
        allowed: impl Fn(Passage) -> bool,
    ) -> Option<Vec<Point>> {
        // A* on a small dense graph. The straight-line heuristic is exact
        // as soon as the destination is visible from the cheapest node.
        let n = self.nodes.len();
        let mut previous = vec![n; n];
        let mut visited = vec![false; n];
        let mut travelled: Vec<_> = self
            .nodes
            .iter()
            .map(|&p| {
                if clear(start, p) {
                    start.distance(p)
                } else {
                    f64::INFINITY
                }
            })
            .collect();
        let mut estimate: Vec<_> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, &p)| travelled[i] + p.distance(end))
            .collect();
        loop {
            let current = (0..n)
                .filter(|&i| !visited[i] && estimate[i].is_finite())
                .min_by(|&a, &b| estimate[a].total_cmp(&estimate[b]))?;
            if clear(self.nodes[current], end) {
                let mut route = vec![end];
                let mut i = current;
                while i < n {
                    route.push(self.nodes[i]);
                    i = previous[i];
                }
                route.push(start);
                route.reverse();
                route.dedup();
                return Some(route);
            }
            visited[current] = true;
            for edge in &self.edges[current] {
                let next = edge.to;
                if visited[next] || !allowed(edge.kind) {
                    continue;
                }
                let d = travelled[current] + edge.length;
                if d < travelled[next] {
                    travelled[next] = d;
                    previous[next] = current;
                    estimate[next] = d + self.nodes[next].distance(end);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::map::build_world;
    use super::*;
    use crate::game::FACTIONS;

    fn length(path: &[Point]) -> f64 {
        path.windows(2).map(|s| s[0].distance(s[1])).sum()
    }

    fn uses(segment: &[Point], crossing: &Crossing) -> bool {
        segment == [crossing.a, crossing.b] || segment == [crossing.b, crossing.a]
    }

    #[test]
    fn engineers_can_stay_on_one_bank_even_when_two_bridges_are_faster() {
        let crossing = |y| Crossing {
            a: Point { x: 457., y },
            b: Point { x: 503., y },
        };
        let north = crossing(240.);
        let south = crossing(400.);
        let terrain = Terrain {
            river: vec![Point { x: 480., y: 0. }, Point { x: 480., y: 640. }],
            river_width: 24.,
            mountains: vec![Zone {
                x: 365.,
                y: 320.,
                radius: 100.,
            }],
            bridges: vec![north, south],
            ..Terrain::empty()
        };
        let fast = terrain
            .route(north.a, south.a, Unit::Engineer, &[])
            .unwrap();
        assert_eq!(fast, [north.a, north.b, south.b, south.a]);
        let bank = terrain
            .bank_route(north.a, south.a, Unit::Engineer)
            .unwrap();
        assert!(length(&bank) > length(&fast));
        assert!(
            bank.windows(2)
                .all(|leg| terrain.clear(leg[0], leg[1], Unit::Engineer))
        );
        assert!(
            terrain
                .bank_route(north.a, south.b, Unit::Engineer)
                .is_none()
        );
    }

    #[test]
    fn all_camps_reachable_without_pontoons() {
        let (camps, terrain) = build_world(&FACTIONS[..4], 3);
        for (i, camp) in camps.iter().enumerate() {
            for other in &camps[..i] {
                let (a, b) = (camp.position(), other.position());
                let foot = terrain.route(a, b, Unit::Infantry, &[]).unwrap();
                let horse = terrain.route(a, b, Unit::Cavalry, &[]).unwrap();
                assert_eq!(terrain.route(a, b, Unit::Engineer, &[]).unwrap(), foot);
                assert!(length(&horse) + 1e-8 >= length(&foot));
                for (unit, path) in [(Unit::Infantry, foot), (Unit::Cavalry, horse)] {
                    assert_eq!(path.first(), Some(&a));
                    assert_eq!(path.last(), Some(&b));
                    for leg in path.windows(2) {
                        assert_ne!(leg[0], leg[1]);
                        assert!(!terrain.mountains.iter().any(|z| z.blocks(leg[0], leg[1])));
                        if unit == Unit::Cavalry {
                            assert!(!terrain.forests.iter().any(|z| z.blocks(leg[0], leg[1])));
                        }
                        if terrain.hits_water(leg[0], leg[1]) {
                            assert!(terrain.bridges.iter().any(|br| uses(leg, br)));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn ford_access_changes_without_rebuilding_the_map() {
        let (_, terrain) = build_world(&FACTIONS, 0);
        for (id, &Crossing { a, b }) in terrain.fords.iter().enumerate() {
            for unit in [Unit::Infantry, Unit::Cavalry] {
                let detour = terrain.route(a, b, unit, &[]).unwrap();
                assert!(length(&detour) > a.distance(b));
                assert!(
                    detour
                        .windows(2)
                        .any(|leg| terrain.bridges.iter().any(|br| uses(leg, br)))
                );
                assert_eq!(terrain.route(a, b, unit, &[id]), Some(vec![a, b]));
                assert_eq!(terrain.route(b, a, unit, &[id]), Some(vec![b, a]));
                assert_eq!(terrain.route(a, b, unit, &[]), Some(detour));
            }
        }
    }

    #[test]
    fn closing_a_permanent_bridge_leaves_the_other_bridge_and_pontoons_usable() {
        let (_, mut terrain) = build_world(&FACTIONS, 27);
        for id in 0..2 {
            let Crossing { a, b } = terrain.bridges[id];
            for unit in [Unit::Infantry, Unit::Engineer, Unit::Cavalry] {
                let direct = vec![a, b];
                assert_eq!(terrain.route(a, b, unit, &[]).unwrap(), direct);
                terrain.set_changes(vec![id], vec![]);
                let detour = terrain.route(a, b, unit, &[]).unwrap();
                assert!(
                    detour
                        .windows(2)
                        .any(|leg| uses(leg, &terrain.bridges[1 - id]))
                );
                assert!(!detour.windows(2).any(|leg| uses(leg, &terrain.bridges[id])));
                let ford = terrain.fords[0];
                assert_eq!(
                    terrain.route(ford.a, ford.b, unit, &[0]).unwrap(),
                    [ford.a, ford.b]
                );
                terrain.set_changes(vec![], vec![]);
                assert_eq!(terrain.route(a, b, unit, &[]).unwrap(), direct);
            }
        }
    }

    #[test]
    fn burning_and_regrowing_a_wood_updates_cached_cavalry_paths() {
        let mut terrain = Terrain {
            forests: vec![Zone {
                x: 300.,
                y: 150.,
                radius: 45.,
            }],
            river: vec![Point { x: 500., y: 0. }, Point { x: 500., y: 400. }],
            river_width: 48.,
            bridges: vec![Crossing {
                a: Point { x: 454., y: 150. },
                b: Point { x: 546., y: 150. },
            }],
            ..Terrain::empty()
        };
        let from = Point { x: 100., y: 150. };
        let to = Point { x: 700., y: 150. };
        let foot = terrain.route(from, to, Unit::Infantry, &[]).unwrap();
        let detour = terrain.route(from, to, Unit::Cavalry, &[]).unwrap();
        assert!(length(&detour) > length(&foot));
        terrain.set_changes(vec![], vec![0]);
        assert_eq!(terrain.route(from, to, Unit::Cavalry, &[]).unwrap(), foot);
        terrain.set_changes(vec![], vec![]);
        assert_eq!(terrain.route(from, to, Unit::Cavalry, &[]).unwrap(), detour);
    }

    #[test]
    fn forest_centres_allow_infantry_ambushes_but_block_cavalry() {
        let (_, terrain) = build_world(&FACTIONS, 13);
        for zone in &terrain.forests {
            let p = Point {
                x: zone.x,
                y: zone.y,
            };
            let a = Point {
                x: p.x - zone.radius - 4.,
                ..p
            };
            let b = Point {
                x: p.x + zone.radius + 4.,
                ..p
            };
            assert_eq!(terrain.route(a, p, Unit::Infantry, &[]), Some(vec![a, p]));
            assert_eq!(terrain.route(a, b, Unit::Engineer, &[]), Some(vec![a, b]));
            assert!(terrain.route(a, p, Unit::Cavalry, &[]).is_none());
            let detour = terrain.route(a, b, Unit::Cavalry, &[]).unwrap();
            assert!(length(&detour) > a.distance(b));
            assert!(detour.windows(2).all(|leg| !zone.blocks(leg[0], leg[1])));
        }
    }
}
