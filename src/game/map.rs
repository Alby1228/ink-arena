use super::terrain::{Crossing, Terrain, Zone};
use super::{CAMP_RADIUS, Camp, Faction, LEVELS, MAP, Point, Special, Unit};
use std::cmp::Reverse;

const CAMP_NAMES: [(&str, &str); 25] = [
    ("camp-01", "丹陵"),
    ("camp-02", "芦关"),
    ("camp-03", "竹原"),
    ("camp-04", "青隘"),
    ("camp-05", "雁垒"),
    ("camp-06", "松关"),
    ("camp-07", "岚渡"),
    ("camp-08", "砚心"),
    ("camp-09", "苇津"),
    ("camp-10", "青崖"),
    ("camp-11", "鹤岭"),
    ("camp-12", "鸣涧"),
    ("camp-13", "白沙"),
    ("camp-14", "乌桥"),
    ("camp-15", "石门"),
    ("camp-16", "云岫"),
    ("camp-17", "桃坞"),
    ("camp-18", "秋浦"),
    ("camp-19", "雨川"),
    ("camp-20", "虎牢"),
    ("camp-21", "苍谷"),
    ("camp-22", "寒塘"),
    ("camp-23", "栖霞"),
    ("camp-24", "临江"),
    ("camp-25", "镇岳"),
];

const STARTING_LEVEL: usize = 3;
const STARTING_SOLDIERS: u32 = 12;

// Reject an unlucky draft before assigning any factions: every opening
// must have two unblocked, visible level-one targets on its own bank.
pub(super) fn build_world(factions: &[Faction], seed: u64) -> (Vec<Camp>, Terrain) {
    let mut rng = LayoutRandom(seed);
    loop {
        let mut terrain = river(&mut rng);
        let Some(mut camps) = scatter(&terrain, &mut rng) else {
            continue;
        };
        if !place_zones(&mut terrain, &camps, &mut rng) {
            continue;
        }
        let Some((capital, starts)) = select_starts(&terrain, &camps, factions.len(), &mut rng)
        else {
            continue;
        };
        for (faction, &index) in factions.iter().zip(&starts) {
            let camp = &mut camps[index];
            camp.faction = Some(faction.id);
            camp.set_level(LEVELS[STARTING_LEVEL - 1]);
            camp.hp = camp.max_hp;
            camp.soldiers = STARTING_SOLDIERS;
        }
        place_neutrals(&terrain, &mut camps, capital, &starts, &mut rng);
        let Some(supplies) = pick_supplies(&terrain, &camps, capital) else {
            continue;
        };
        terrain.supply_camps = supplies;
        return (camps, terrain);
    }
}

// Sample on a two-unit grid so the larger battlefield preserves layouts for existing seeds.
fn river(rng: &mut LayoutRandom) -> Terrain {
    let mut t = Terrain::default();
    t.river_width = 48.;
    let mut x = 320 + rng.index(321) as i32;
    let phase = rng.index(2);
    for i in 0..=8 {
        let y = (i * 160) as f64;
        // A bounded random walk with bends no steeper than 60:80.
        let permanent = (i / 2 + phase).is_multiple_of(2);
        let sign = if permanent { 1 } else { -1 };
        let dx = sign * (12 + rng.index(49) as i32);
        x = if (290..=670).contains(&(x + dx)) {
            x + dx
        } else {
            x - dx
        };
        let mid = Point {
            x: (x * 2) as f64,
            y,
        };
        t.river.push(mid);
        if i % 2 == 1 {
            let crossing = Crossing {
                a: Point { x: mid.x - 46., y },
                b: Point { x: mid.x + 46., y },
            };
            if permanent {
                t.bridges.push(crossing)
            } else {
                t.fords.push(crossing)
            }
        }
    }
    t
}

// More horizontal clearance for camp labels on narrow spectator screens.
fn separation(a: Point, b: Point) -> f64 {
    (a.x - b.x).powi(2) + ((a.y - b.y) * 1.35).powi(2)
}

// Best-candidate sampling, not a jittered grid. Draw more candidates only
// near saturation so a poorly placed last site cannot cause overlap.
fn scatter(t: &Terrain, rng: &mut LayoutRandom) -> Option<Vec<Camp>> {
    let mut camps: Vec<Camp> = Vec::with_capacity(CAMP_NAMES.len());
    for (id, name) in CAMP_NAMES {
        let mut best = None;
        let mut spacing = 256_f64.powi(2);
        for i in 0..400 {
            if i == 48 && best.is_some() {
                break;
            }
            let x = (64 + rng.index(833) as u16) * 2;
            let y = (70 + rng.index(501) as u16) * 2;
            let p = Point {
                x: x as f64,
                y: y as f64,
            };
            if t.shore_offset(p).abs() < 130. {
                continue;
            }
            let closest = camps
                .iter()
                .map(|c| separation(c.position(), p))
                .fold(f64::INFINITY, f64::min);
            if closest >= spacing {
                spacing = closest;
                best = Some(Camp::neutral(id, name, x, y));
            }
        }
        camps.push(best?);
    }
    Some(camps)
}

fn place_zones(t: &mut Terrain, camps: &[Camp], rng: &mut LayoutRandom) -> bool {
    // Keep room for both the patrol sprites and a navigable ring around
    // each obstacle. Put two mountains and two woods on each bank.
    for i in 0..8 {
        let mut placed = false;
        for _ in 0..500 {
            let x = (75. + rng.index(811) as f64) * 2.;
            let y = (70. + rng.index(501) as f64) * 2.;
            let radius = (34. + rng.index(21) as f64) * 2.;
            let centre = Point { x, y };
            let side = if i % 2 == 0 { 1. } else { -1. };
            if side * t.shore_offset(centre) < radius * 1.25 + 80.
                || camps
                    .iter()
                    .any(|c| centre.distance(c.position()) < radius + 76.)
                || t.mountains
                    .iter()
                    .chain(&t.forests)
                    .any(|z| centre.distance(Point { x: z.x, y: z.y }) < z.radius + radius + 60.)
            {
                continue;
            }
            let zones = if i % 4 < 2 {
                &mut t.mountains
            } else {
                &mut t.forests
            };
            zones.push(Zone { x, y, radius });
            placed = true;
            break;
        }
        if !placed {
            return false;
        }
    }
    true
}

fn nearby(t: &Terrain, camps: &[Camp], a: usize, b: usize) -> bool {
    let from = camps[a].position();
    let to = camps[b].position();
    from.distance(to) <= CAMP_RADIUS && t.clear(from, to, Unit::Infantry)
}

fn select_starts(
    t: &Terrain,
    camps: &[Camp],
    count: usize,
    rng: &mut LayoutRandom,
) -> Option<(usize, Vec<usize>)> {
    let mut sites: Vec<_> = (0..camps.len()).collect();
    rng.shuffle(&mut sites);
    let centre = Point {
        x: f64::from(MAP.width) / 2.,
        y: f64::from(MAP.height) / 2.,
    };
    let capital = *sites
        .iter()
        .find(|&&i| camps[i].position().distance(centre) < 352.)?;
    sites.retain(|&i| {
        distance_squared(&camps[i], &camps[capital]) >= 430 * 430
            && (0..camps.len())
                .filter(|&j| j != i && j != capital && nearby(t, camps, i, j))
                .count()
                >= 2
    });
    let mut starts = vec![sites.pop()?];
    while starts.len() < count {
        sites.retain(|&i| {
            starts
                .iter()
                .all(|&s| distance_squared(&camps[i], &camps[s]) >= 500 * 500)
        });
        if sites.is_empty() {
            return None;
        }
        starts.push(take_farthest(camps, &starts, &mut sites));
    }
    rng.shuffle(&mut starts);
    Some((capital, starts))
}

// Keep both depots near the capital, with at least one direct supply road.
// Prefer approaches from opposite directions.
fn pick_supplies(t: &Terrain, camps: &[Camp], capital: usize) -> Option<[usize; 2]> {
    let centre = camps[capital].position();
    let sites: Vec<_> = camps
        .iter()
        .enumerate()
        .filter(|(_, c)| c.faction.is_none() && c.special.is_none())
        .filter(|(_, c)| c.position().distance(centre) <= 640.)
        .map(|(i, c)| {
            (
                i,
                c.position().subtract(centre),
                t.clear(centre, c.position(), Unit::Infantry),
            )
        })
        .collect();
    let mut best = f64::INFINITY;
    let mut pair = None;
    for (i, &(a, x, direct_a)) in sites.iter().enumerate() {
        for &(b, y, direct_b) in &sites[..i] {
            if (!direct_a && !direct_b) || x.distance(y) < 380. {
                continue;
            }
            let dx = x.dot(x).sqrt();
            let dy = y.dot(y).sqrt();
            let cosine = x.dot(y) / (dx * dy);
            let score = dx + dy + cosine * 248.;
            if score < best {
                best = score;
                pair = Some([a, b]);
            }
        }
    }
    pair
}

// Reserve two accessible openings per start. A site shared by adjacent
// territories can count for both, keeping the level mix close to its target.
fn reserve_openings(t: &Terrain, camps: &[Camp], starts: &[usize], available: &mut Vec<usize>) {
    let mut needs: Vec<_> = starts.iter().map(|&start| (start, 2)).collect();
    while !needs.is_empty() {
        let chosen = available
            .iter()
            .enumerate()
            .max_by_key(|&(_, &site)| {
                let mut served = 0;
                let mut distance = 0;
                for &(start, _) in &needs {
                    if nearby(t, camps, start, site) {
                        served += 1;
                        distance += distance_squared(&camps[start], &camps[site]);
                    }
                }
                (served, Reverse(distance))
            })
            .map(|(index, _)| index)
            .expect("each starting camp has two neutral neighbors");
        let site = available.swap_remove(chosen);
        needs.retain_mut(|(start, count)| {
            if nearby(t, camps, *start, site) {
                *count -= 1;
            }
            *count > 0
        });
    }
}

fn place_neutrals(
    t: &Terrain,
    camps: &mut [Camp],
    capital: usize,
    starts: &[usize],
    random: &mut LayoutRandom,
) {
    let mut sites: Vec<_> = (0..camps.len())
        .filter(|&i| camps[i].faction.is_none())
        .collect();
    random.shuffle(&mut sites);
    let total = sites.len();
    sites.retain(|&i| i != capital);
    reserve_openings(t, camps, starts, &mut sites);

    // Sample a different slice of the percentile range for every neutral site.
    // Reserved sites stay at level one and consume the lowest draws first.
    let mut levels: Vec<_> = (total - sites.len() - 1..total)
        .map(|i| match (100 * i + random.index(100)) / total {
            0..45 => 1,
            45..75 => 2,
            75..90 => 3,
            90..97 => 4,
            _ => 5,
        })
        .collect();

    camps[capital].special = Some(Special::Capital);
    let mut chosen = vec![capital];
    let mut kinds = [
        Special::Granary,
        Special::Stable,
        Special::Fortress,
        Special::Watchtower,
    ];
    random.shuffle(&mut kinds);
    for kind in kinds {
        let site = take_farthest(camps, &chosen, &mut sites);
        camps[site].special = Some(kind);
        chosen.push(site);
    }

    // Reserve two of the rolled high levels for the capital and the most
    // distant special, then deal all remaining levels in random order.
    let high = levels.partition_point(|&level| level < 3);
    random.shuffle(&mut levels[high..]);
    levels.rotate_right(2);
    random.shuffle(&mut levels[2..]);
    for (site, level) in chosen.into_iter().chain(sites).zip(levels) {
        let camp = &mut camps[site];
        camp.set_level(LEVELS[level - 1]);
        camp.hp = camp.max_hp;
    }
}

fn take_farthest(camps: &[Camp], chosen: &[usize], available: &mut Vec<usize>) -> usize {
    let index = available
        .iter()
        .enumerate()
        .max_by_key(|&(_, &candidate)| {
            chosen
                .iter()
                .map(|&site| distance_squared(&camps[candidate], &camps[site]))
                .min()
        })
        .map(|(index, _)| index)
        .expect("enough unassigned sites");
    available.swap_remove(index)
}

fn distance_squared(first: &Camp, second: &Camp) -> i32 {
    let dx = i32::from(first.x) - i32::from(second.x);
    let dy = i32::from(first.y) - i32::from(second.y);
    dx * dx + dy * dy
}

struct LayoutRandom(u64);

impl LayoutRandom {
    fn index(&mut self, len: usize) -> usize {
        // SplitMix64 gives reproducible layouts and accepts every seed, including zero.
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((value ^ (value >> 31)) % len as u64) as usize
    }

    fn shuffle<T>(&mut self, values: &mut [T]) {
        for index in (1..values.len()).rev() {
            values.swap(index, self.index(index + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{FACTIONS, MAX_FACTIONS, MIN_FACTIONS};

    #[test]
    fn seed_controls_neutral_levels_and_specials() {
        let layout = |seed| {
            let (camps, _) = build_world(&FACTIONS, seed);
            let levels: Vec<_> = camps.iter().map(|camp| camp.level).collect();
            let specials: Vec<_> = camps.iter().map(|camp| camp.special).collect();
            (levels, specials)
        };
        let first = layout(0);
        let second = layout(u64::MAX);
        assert_eq!(first, layout(0));
        assert_ne!(first.0, second.0);
        assert_ne!(first.1, second.1);
    }

    #[test]
    fn openings_and_specials_are_balanced_for_all_faction_counts() {
        let mut counts = [0usize; 5];
        for count in MIN_FACTIONS..=MAX_FACTIONS {
            for seed in 0..256 {
                let (camps, t) = build_world(&FACTIONS[..count], seed);
                assert_eq!(camps.len(), 25);
                for (index, camp) in camps.iter().enumerate() {
                    let p = camp.position();
                    assert!(t.clear(p, p, Unit::Cavalry));
                    assert!(
                        camps[..index]
                            .iter()
                            .all(|other| separation(p, other.position()) >= 256_f64.powi(2))
                    );
                    if camp.faction.is_some() {
                        assert!(camp.special.is_none());
                        let openings = camps
                            .iter()
                            .enumerate()
                            .filter(|(i, c)| {
                                nearby(&t, &camps, index, *i)
                                    && c.faction.is_none()
                                    && c.special.is_none()
                                    && c.level == 1
                            })
                            .count();
                        assert!(openings >= 2, "count={count}, seed={seed}, start={index}");
                    } else {
                        assert!((1..=5).contains(&camp.level));
                        assert_eq!(camp.hp, u32::from(camp.level) * 10);
                        assert_eq!(camp.hp, camp.max_hp);
                        assert_eq!(camp.soldiers, 0);
                        counts[usize::from(camp.level) - 1] += 1;
                    }
                }
                for kind in [
                    Special::Capital,
                    Special::Granary,
                    Special::Stable,
                    Special::Fortress,
                    Special::Watchtower,
                ] {
                    assert_eq!(camps.iter().filter(|c| c.special == Some(kind)).count(), 1);
                }
                let capital = camps
                    .iter()
                    .position(|c| c.special == Some(Special::Capital))
                    .unwrap();
                assert!(
                    camps[capital]
                        .position()
                        .distance(Point { x: 960., y: 640. })
                        < 352.
                );
                assert!(camps[capital].level >= 3);
                let [a, b] = t.supply_camps.map(|i| &camps[i]);
                let centre = camps[capital].position();
                assert!(a.position().distance(b.position()) >= 380.);
                assert!([a, b].iter().all(|c| c.faction.is_none()
                    && c.special.is_none()
                    && centre.distance(c.position()) <= 640.));
                assert!(
                    [a, b]
                        .iter()
                        .any(|c| t.clear(centre, c.position(), Unit::Infantry))
                );
                assert!(camps.iter().enumerate().any(|(i, camp)| {
                    !nearby(&t, &camps, capital, i) && camp.special.is_some() && camp.level >= 3
                }));
            }
        }
        let total: usize = counts.iter().sum();
        for (count, target) in counts.into_iter().zip([45, 30, 15, 7, 3]) {
            assert!(
                (count * 100).abs_diff(target * total) <= total,
                "{counts:?}"
            );
        }
    }
}
