use std::collections::BTreeSet;

use super::*;

fn send(from: &str, to: &str, count: u32) -> Order {
    Order::Send {
        from: from.into(),
        to: to.into(),
        unit: Unit::Infantry,
        ford: None,
        count,
    }
}

fn invest(camp: &str, count: u32) -> Order {
    Order::Invest {
        camp: camp.into(),
        count,
    }
}

fn starting_camp(game: &Game, faction: &str) -> usize {
    game.camps
        .iter()
        .position(|camp| camp.faction == Some(faction))
        .unwrap()
}

fn launch_for_test(game: &mut Game, from: usize, to: usize, count: u32) {
    let owner = game.camps[from].faction.unwrap();
    let order = send(game.camps[from].id, game.camps[to].id, count);
    game.execute_orders(owner, &[order]).unwrap();
}

fn neutral_camp(game: &Game) -> usize {
    game.camps
        .iter()
        .position(|camp| camp.faction.is_none())
        .unwrap()
}

#[test]
fn each_supported_faction_count_distributes_one_starting_camp_per_faction() {
    for faction_count in MIN_FACTIONS..=MAX_FACTIONS {
        for seed in [0, 1, 73, u64::MAX] {
            let game = Game::new(faction_count, seed);
            let snapshot = game.snapshot(None);
            assert_eq!(snapshot.camps.len(), 25);
            assert_eq!((snapshot.map.width, snapshot.map.height), (1920, 1280));
            assert_eq!(snapshot.terrain.river.last().unwrap().y, 1280.);
            assert_eq!(snapshot.terrain.river_width, 48.);
            assert_eq!(snapshot.factions.len(), faction_count);
            assert_eq!(game.faction_ids().len(), faction_count);

            let mut starts = BTreeSet::new();
            let mut positions = BTreeSet::new();
            for view in &snapshot.camps {
                let camp = view.camp;
                assert!((128..=1792).contains(&camp.x));
                assert!((140..=1140).contains(&camp.y));
                assert!(positions.insert((camp.x, camp.y)));
                if let Some(faction) = camp.faction {
                    assert!(starts.insert(faction));
                    assert_eq!((camp.level, camp.hp, camp.soldiers), (3, 30, 12));
                } else {
                    assert!((1..=5).contains(&camp.level));
                    assert_eq!((camp.hp, camp.soldiers), (10 * u32::from(camp.level), 0));
                    assert_eq!(view.soldiers_per_second, 0.0);
                }
            }
            assert_eq!(
                starts.into_iter().collect::<BTreeSet<_>>(),
                game.faction_ids().into_iter().collect()
            );
            assert!(snapshot.winner.is_none());
        }
    }
}

#[test]
fn seed_repeats_the_layout_but_different_seeds_move_and_reassign_camps() {
    let layout = |seed| {
        Game::new(6, seed)
            .snapshot(None)
            .camps
            .into_iter()
            .map(|view| view.camp)
            .map(|camp| (camp.x, camp.y, camp.faction, camp.level, camp.special))
            .collect::<Vec<_>>()
    };
    let first = layout(88);
    let second = layout(89);
    assert_eq!(first, layout(88));
    assert!(
        first
            .iter()
            .zip(&second)
            .any(|(a, b)| (a.0, a.1) != (b.0, b.1))
    );
    assert!(first.iter().zip(&second).any(|(a, b)| a.2 != b.2));
}

#[test]
fn capture_uses_overflow_to_fill_health_then_stations_survivors() {
    let mut game = Game::new(3, 0);
    let target = starting_camp(&game, "cang");
    let camp = &game.camps[target];
    let max_hp = camp.max_hp;
    game.arrive("yue", target, camp.soldiers + camp.hp + max_hp + 2);
    let camp = &game.camps[target];
    assert_eq!(camp.faction, Some("yue"));
    assert_eq!(camp.level, 3);
    assert_eq!(camp.hp, max_hp);
    assert_eq!(camp.soldiers, 3);
}

#[test]
fn exact_capture_starts_at_one_hp() {
    let mut game = Game::new(3, 0);
    let target = neutral_camp(&game);
    game.arrive("yue", target, game.camps[target].hp);
    assert_eq!(game.camps[target].faction, Some("yue"));
    assert_eq!(game.camps[target].hp, 1);
    assert_eq!(game.camps[target].soldiers, 0);
}

#[test]
fn investments_reach_exact_threshold_and_damage_does_not_remove_levels() {
    let mut game = Game::new(3, 0);
    let target = starting_camp(&game, "yue");
    let id = game.camps[target].id;
    game.execute_orders("yue", &[invest(id, 9)]).unwrap();
    assert_eq!(game.camps[target].level, 3);
    assert_eq!(game.camps[target].hp, 39);
    assert_eq!(game.camps[target].upgrade_at_hp, Some(40));

    game.execute_orders("yue", &[invest(id, 1)]).unwrap();
    assert_eq!(game.camps[target].level, 4);
    assert_eq!(game.camps[target].hp, 40);
    assert_eq!(game.camps[target].recruitment_cap, 40);
    assert_eq!(game.camps[target].soldiers, 2);

    game.arrive("cang", target, 33);
    assert_eq!(game.camps[target].hp, 9);
    assert_eq!(game.camps[target].level, 4);
}

#[test]
fn investing_stops_at_level_six_max_and_keeps_surplus() {
    let mut game = Game::new(3, 0);
    let target = starting_camp(&game, "yue");
    let id = game.camps[target].id;
    game.camps[target].soldiers = 100;
    game.execute_orders("yue", &[invest(id, 100)]).unwrap();
    let camp = &game.camps[target];
    assert_eq!(camp.level, 6);
    assert_eq!(camp.hp, 60);
    assert_eq!(camp.upgrade_at_hp, None);
    assert_eq!(camp.soldiers, 70);
}

#[test]
fn losing_the_final_camp_clears_all_marching_troops() {
    let mut game = Game::new(3, 0);
    let target = starting_camp(&game, "cang");
    let outpost = neutral_camp(&game);
    let yue = starting_camp(&game, "yue");
    let target_id = game.camps[target].id;
    let yue_id = game.camps[yue].id;
    game.arrive("cang", outpost, game.camps[outpost].hp);
    game.execute_orders("cang", &[send(target_id, yue_id, 3)])
        .unwrap();
    game.arrive("shuo", outpost, 100);
    assert!(game.is_alive("cang"));
    assert_eq!(game.marches[0].count, 3);

    game.arrive("shuo", target, 100);
    assert!(!game.is_alive("cang"));
    assert_eq!(game.marches[0].count, 0);
    game.tick();
    assert!(game.snapshot(None).marches.is_empty());
}

#[test]
fn events_keep_the_original_faction_and_destination_after_camps_change_hands() {
    let mut game = Game::new(3, 0);
    let cang = starting_camp(&game, "cang");
    let shuo = starting_camp(&game, "shuo");
    let source = game.camps[cang].id;
    let target = game.camps[shuo].id;
    game.execute_orders("cang", &[invest(source, 1), send(source, target, 2)])
        .unwrap();
    game.arrive("yue", cang, 100);
    game.arrive("yue", cang, 70);
    game.arrive("yue", shuo, 1);
    game.execute_orders("yue", &[send(source, target, 80)])
        .unwrap();
    let eta = game.eta_ticks(game.marches.last().unwrap());
    advance(&mut game, u64::from(eta));

    let snapshot = game.snapshot(None);
    assert_eq!(snapshot.winner, Some("yue"));
    assert_eq!(snapshot.victory_reason, Some(VictoryReason::Elimination));
    let events = snapshot
        .events
        .iter()
        .map(|event| (event.kind, event.faction, event.camp))
        .collect::<Vec<_>>();
    assert_eq!(
        events,
        [
            ("invest", Some("cang"), Some(source)),
            ("send", Some("cang"), Some(target)),
            ("capture", Some("yue"), Some(source)),
            ("eliminated", Some("cang"), Some(source)),
            ("reinforce", Some("yue"), Some(source)),
            ("attack", Some("yue"), Some(target)),
            ("send", Some("yue"), Some(target)),
            ("capture", Some("yue"), Some(target)),
            ("eliminated", Some("shuo"), Some(target)),
            ("win", Some("yue"), None),
        ]
    );
}

#[test]
fn production_matches_the_level_rates_without_rounding_and_skips_neutral_camps() {
    for rules in LEVELS {
        let mut camp = Camp::neutral("camp-01", "丹陵", 0, 0);
        let mut neutral = camp.clone();
        camp.faction = Some("yue");
        camp.set_level(rules);
        neutral.set_level(rules);
        for _ in 0..(5000 / TICK_MS) {
            camp.produce(None);
            neutral.produce(None);
        }
        assert_eq!(camp.soldiers, u32::from(rules.level) + 4);
        assert_eq!(neutral.soldiers, 0);
    }
}

#[test]
fn level_one_fills_a_soldier_per_second_up_to_ten_without_banking_production() {
    let mut camp = Camp::neutral("camp-01", "丹陵", 0, 0);
    camp.faction = Some("yue");
    camp.soldiers = 9;

    for _ in 0..4 {
        camp.produce(None);
        assert_eq!(camp.soldiers, 9);
    }
    for _ in 0..100 {
        camp.produce(None);
        assert_eq!(camp.soldiers, 10);
    }
    camp.station(2);
    camp.produce(None);
    assert_eq!(camp.soldiers, 12);

    camp.soldiers = 9;
    for _ in 0..4 {
        camp.produce(None);
        assert_eq!(camp.soldiers, 9);
    }
    camp.produce(None);
    assert_eq!(camp.soldiers, 10);
}

#[test]
fn crossing_marches_in_the_same_tick_cancel_one_for_one() {
    let mut game = Game::new(3, 0);
    let supply = game.terrain.supply_camps;
    game.terrain = Terrain::empty();
    game.terrain.supply_camps = supply;
    let left = starting_camp(&game, "yue");
    let right = starting_camp(&game, "cang");
    let left_id = game.camps[left].id;
    let right_id = game.camps[right].id;
    game.camps[left].x = 0;
    game.camps[left].y = 130;
    game.camps[right].x = 24;
    game.camps[right].y = 130;
    game.execute_orders("yue", &[send(left_id, right_id, 3)])
        .unwrap();
    game.execute_orders("cang", &[send(right_id, left_id, 5)])
        .unwrap();
    game.tick();
    assert_eq!(game.marches.len(), 1);
    assert_eq!(game.marches[0].count, 2);
    advance(&mut game, 2);
    assert!(game.marches.is_empty());
    assert_eq!(game.camps[left].soldiers, 7);
    assert_eq!(game.camps[right].soldiers, 7);
    assert_eq!(game.camps[left].hp, 30);
    let clash = game
        .events
        .iter()
        .find(|event| event.kind == "clash")
        .unwrap();
    assert_eq!((clash.faction, clash.camp), (None, None));
}

#[test]
fn order_batches_are_validated_cumulatively_without_mutation() {
    let mut game = Game::new(3, 0);
    let yue = starting_camp(&game, "yue");
    let yue_id = game.camps[yue].id;
    let cang_id = game.camps[starting_camp(&game, "cang")].id;
    let target_id = game.camps[neutral_camp(&game)].id;
    let result = game.execute_orders("yue", &[invest(yue_id, 4), send(yue_id, target_id, 9)]);
    assert!(result.is_err());
    let result = game.execute_orders("yue", &[send(cang_id, target_id, 1)]);
    assert!(result.is_err());
    assert_eq!(game.camps[yue].soldiers, 12);
    assert_eq!(game.camps[yue].hp, 30);
    assert!(game.marches.is_empty());
}

fn site(game: &Game, kind: Special) -> usize {
    game.camp_index(game.special_camp(kind).id).unwrap()
}

fn advance(game: &mut Game, ticks: u64) {
    for _ in 0..ticks {
        game.tick();
    }
}

#[test]
fn granary_applies_to_its_current_owner_only_and_does_not_round_down() {
    let mut game = Game::new(3, 1);
    let yue = starting_camp(&game, "yue");
    let cang = starting_camp(&game, "cang");
    let granary = site(&game, Special::Granary);
    game.arrive("yue", granary, game.camps[granary].hp);
    let board = game.snapshot(Some("yue"));
    assert_eq!(board.factions[0].specials, [Special::Granary]);
    assert_eq!(board.camps[yue].soldiers_per_second, 1.54);
    assert_eq!(board.camps[cang].soldiers_per_second, 1.4);
    advance(&mut game, 10_000 / TICK_MS);
    assert_eq!(game.camps[yue].soldiers, 12 + 15);
    assert_eq!(game.camps[cang].soldiers, 12 + 14);
    game.arrive("cang", granary, 100);
    let board = game.snapshot(None);
    assert!(board.factions[0].specials.is_empty());
    assert_eq!(board.camps[yue].soldiers_per_second, 1.4);
    assert_eq!(board.camps[cang].soldiers_per_second, 1.54);
    advance(&mut game, 10_000 / TICK_MS);
    assert_eq!(game.camps[yue].soldiers, 30);
    assert_eq!(game.camps[cang].soldiers, 30);
}

#[test]
fn stable_changes_only_new_departures_and_keeps_whole_tick_travel() {
    let mut game = Game::new(3, 1);
    let supply = game.terrain.supply_camps;
    game.terrain = Terrain::empty();
    game.terrain.supply_camps = supply;
    let from = starting_camp(&game, "yue");
    let to = starting_camp(&game, "cang");
    let stable = site(&game, Special::Stable);
    game.camps[from].x = 0;
    game.camps[from].y = 0;
    game.camps[to].x = 96;
    game.camps[to].y = 0;
    launch_for_test(&mut game, from, to, 1);
    game.arrive("yue", stable, game.camps[stable].hp);
    launch_for_test(&mut game, from, to, 1);
    game.arrive("cang", stable, 1);
    launch_for_test(&mut game, from, to, 1);
    launch_for_test(&mut game, to, from, 1);
    let durations: Vec<_> = game
        .marches
        .iter()
        .map(|m| m.route.duration_ticks)
        .collect();
    assert_eq!(durations, [12, 10, 12, 10]);
}

#[test]
fn fortress_repairs_from_capture_time_without_upgrading_or_erasing_investment() {
    let mut game = Game::new(3, 1);
    let fort = site(&game, Special::Fortress);
    let max = game.camps[fort].max_hp;
    game.arrive("yue", fort, 1);
    advance(&mut game, REPAIR_TICKS + 4);
    assert_eq!(game.camps[fort].hp, max - 1);
    game.arrive("yue", fort, max - 1);
    advance(&mut game, REPAIR_TICKS - 1);
    assert_eq!(game.camps[fort].hp, 1);
    game.tick();
    assert_eq!(game.camps[fort].hp, 2);
    advance(&mut game, REPAIR_TICKS / 2);
    game.arrive(
        "cang",
        fort,
        game.camps[fort].hp + game.camps[fort].soldiers,
    );
    advance(&mut game, REPAIR_TICKS - 1);
    assert_eq!(game.camps[fort].hp, 1);
    advance(&mut game, REPAIR_TICKS * u64::from(max));
    assert_eq!(game.camps[fort].hp, max);
    game.invest(fort, 2);
    advance(&mut game, REPAIR_TICKS * 2);
    assert_eq!(game.camps[fort].hp, max + 2);
}

#[test]
fn watchtower_reports_enemy_destination_in_range_to_owner_and_spectators() {
    let mut game = Game::new(3, 7);
    let supply = game.terrain.supply_camps;
    game.terrain = Terrain::empty();
    game.terrain.supply_camps = supply;
    let tower = site(&game, Special::Watchtower);
    let yue = starting_camp(&game, "yue");
    let cang = starting_camp(&game, "cang");
    let target = site(&game, Special::Fortress);
    let far = site(&game, Special::Capital);
    for (index, x) in [
        (tower, 0),
        (target, 600),
        (far, 601),
        (cang, 1640),
        (yue, 80),
    ] {
        game.camps[index].x = x;
        game.camps[index].y = 100;
    }
    launch_for_test(&mut game, cang, target, 1);
    launch_for_test(&mut game, cang, far, 1);
    launch_for_test(&mut game, yue, target, 1);
    assert!(
        game.snapshot(None)
            .marches
            .iter()
            .all(|m| m.eta_ticks.is_none())
    );
    game.arrive("yue", tower, game.camps[tower].hp);
    game.tick();
    for viewer in [None, Some("yue")] {
        let board = game.snapshot(viewer);
        assert_eq!(board.marches[0].eta_ticks, Some(129));
        if viewer.is_none() {
            assert!(board.marches[1].eta_ticks.is_none());
            assert!(board.marches[2].eta_ticks.is_none());
        } else {
            assert_eq!(board.marches.len(), 2);
            assert_eq!(board.marches[1].eta_ticks, Some(64));
        }
    }
    for viewer in ["shuo", "cang"] {
        let board = serde_json::to_value(game.snapshot(Some(viewer))).unwrap();
        assert!(
            board["marches"]
                .as_array()
                .unwrap()
                .iter()
                .all(|m| m["faction"] == viewer || m.get("eta_ticks").is_none())
        );
    }
    game.arrive("cang", tower, 2);
    let board = game.snapshot(Some("cang"));
    assert_eq!(board.marches[0].eta_ticks, Some(129));
    assert_eq!(board.marches[2].eta_ticks, Some(64));
}

#[test]
fn capital_victory_requires_exactly_180_seconds() {
    let mut game = Game::new(4, 42);
    let capital = site(&game, Special::Capital);
    game.arrive("shuo", capital, game.camps[capital].hp);
    game.arrive("shuo", game.terrain.supply_camps[0], 100);
    assert_eq!(game.capital().required_ticks * TICK_MS, 180_000);

    advance(&mut game, 60_000 / TICK_MS);
    assert!(!game.is_finished());
    advance(&mut game, 120_000 / TICK_MS - 1);
    assert!(!game.is_finished());
    game.tick();
    let board = game.snapshot(None);
    assert_eq!(board.winner, Some("shuo"));
    assert!(board.events.last().unwrap().message.contains("180 秒"));
}

#[test]
fn last_tick_recapture_cancels_a_win_and_a_new_full_hold_ends_play() {
    let mut game = Game::new(3, 3);
    let supply = game.terrain.supply_camps;
    game.terrain = Terrain::empty();
    game.terrain.supply_camps = supply;
    let capital = site(&game, Special::Capital);
    let cang = starting_camp(&game, "cang");
    game.arrive("yue", supply[0], 100);
    game.arrive("cang", supply[1], 100);
    advance(&mut game, CAPITAL_HOLD_TICKS);
    assert_eq!(game.capital().held_ticks, 0);
    game.arrive("yue", capital, game.camps[capital].hp);
    advance(&mut game, CAPITAL_HOLD_TICKS - 1);
    game.arrive("yue", capital, 1);
    assert_eq!(game.capital().held_ticks, CAPITAL_HOLD_TICKS - 1);
    assert!(!game.is_finished());
    game.camps[cang].x = game.camps[capital].x + 8;
    game.camps[cang].y = game.camps[capital].y;
    game.camps[cang].soldiers = 100;
    launch_for_test(&mut game, cang, capital, 100);
    game.tick();
    assert!(!game.is_finished());
    assert_eq!(game.capital().faction, Some("cang"));
    assert_eq!(game.capital().held_ticks, 0);
    advance(&mut game, CAPITAL_HOLD_TICKS - 1);
    game.arrive("yue", capital, 1);
    assert!(!game.is_finished());
    game.tick();
    let finished = game.tick_count();
    let board = game.snapshot(None);
    assert_eq!(board.winner, Some("cang"));
    assert_eq!(board.victory_reason, Some(VictoryReason::Capital));
    assert_eq!(board.capital.held_ticks, CAPITAL_HOLD_TICKS);
    assert!(board.factions.iter().all(|f| f.alive));
    assert_eq!(board.events.last().unwrap().camp, Some(board.capital.camp));
    assert!(
        game.execute_orders("cang", &[invest(game.camps[cang].id, 1)])
            .is_err()
    );
    game.tick();
    assert_eq!(game.tick_count(), finished);
}

#[test]
fn supply_loss_pauses_progress_and_either_post_resumes_it() {
    let mut g = Game::new(4, 55);
    let seat = site(&g, Special::Capital);
    let [a, b] = g.terrain.supply_camps;
    g.arrive("shuo", seat, 80);
    advance(&mut g, 25);
    assert_eq!(g.capital().held_ticks, 0);
    g.arrive("shuo", a, 80);
    advance(&mut g, 850);
    assert!(g.capital().supplied);
    g.arrive("yue", a, 200);
    advance(&mut g, 100);
    assert!(!g.capital().supplied);
    assert_eq!(g.capital().held_ticks, 850);
    g.arrive("shuo", b, 80);
    advance(&mut g, 49);
    assert!(!g.is_finished());
    g.tick();
    assert_eq!(g.victory(), Some(("shuo", VictoryReason::Capital)));
}

#[test]
fn fog_redacts_camps_orders_and_battle_details_even_from_public_events() {
    let mut g = Game::new(4, 73);
    let a = starting_camp(&g, "shuo");
    let b = starting_camp(&g, "yue");
    let c = neutral_camp(&g);
    g.terrain = Terrain::empty();
    g.camps[a].x = 50;
    g.camps[a].y = 100;
    g.camps[b].x = 850;
    g.camps[b].y = 100;
    g.camps[c].x = 120;
    g.camps[c].y = 100;
    launch_for_test(&mut g, b, c, 7);
    let own = g.snapshot(Some("yue"));
    assert_eq!(own.marches[0].path.len(), 2);
    assert_eq!(own.events.len(), 1);
    let seen = serde_json::to_value(g.snapshot(Some("shuo"))).unwrap();
    assert_eq!(seen["view"], "shuo");
    assert_eq!(seen["camps"][a]["soldiers"], 12);
    assert_eq!(seen["camps"][b]["faction"], "yue");
    assert_eq!(seen["camps"][b]["visible"], false);
    assert_eq!(seen["camps"][b]["hp"], serde_json::Value::Null);
    assert_eq!(seen["camps"][b]["soldiers"], serde_json::Value::Null);
    assert!(seen["marches"].as_array().unwrap().is_empty());
    assert!(seen["events"].as_array().unwrap().is_empty());
    advance(&mut g, 60);
    let nearby = g.snapshot(Some("shuo"));
    let m = &nearby.marches[0];
    assert_eq!(m.from, None);
    assert_eq!(m.to, Some(g.camps[c].id));
    assert_eq!(m.path.len(), 1);
    assert_eq!(m.eta_ticks, None);
    assert!(g.snapshot(Some("public")).marches.is_empty());
    g.arrive("shuo", b, 150);
    let public = g.snapshot(Some("public"));
    assert!(
        public
            .camps
            .iter()
            .all(|c| !c.visible && c.soldiers.is_none() && c.hp.is_none())
    );
    assert!(
        public
            .events
            .iter()
            .all(|e| matches!(e.kind, "capture" | "eliminated") && !e.message.contains("兵"))
    );
    assert!(
        g.snapshot(None)
            .events
            .iter()
            .any(|e| e.message.contains("驻留"))
    );
}

fn forest_scenario() -> (Game, usize, usize) {
    let mut g = Game::new(3, 48);
    let a = starting_camp(&g, "shuo");
    let b = starting_camp(&g, "yue");
    g.terrain = Terrain::empty();
    g.terrain.forests.push(terrain::Zone {
        x: 230.,
        y: 150.,
        radius: 32.,
    });
    g.camps[a].x = 100;
    g.camps[a].y = 150;
    g.camps[b].x = 360;
    g.camps[b].y = 150;
    let order = Order::Ambush {
        from: g.camps[a].id.into(),
        forest: 0,
        count: 8,
    };
    g.execute_orders("shuo", &[order]).unwrap();
    advance(&mut g, 17);
    (g, a, b)
}

#[test]
fn ambush_hides_in_vision_fights_once_per_soldier_and_can_redeploy() {
    let (mut g, a, b) = forest_scenario();
    assert_eq!(g.snapshot(Some("shuo")).ambushes[0].count, 8);
    assert!(g.snapshot(Some("yue")).ambushes.is_empty());
    assert!(g.snapshot(Some("yue")).events.is_empty());
    let tower = site(&g, Special::Watchtower);
    g.camps[tower].x = 200;
    g.camps[tower].y = 100;
    g.arrive("yue", tower, 70);
    assert_eq!(g.snapshot(Some("yue")).ambushes[0].count, 8);
    assert!(g.snapshot(Some("public")).ambushes.is_empty());
    launch_for_test(&mut g, b, a, 5);
    advance(&mut g, 13);
    assert!(g.marches.is_empty());
    assert_eq!(g.ambushes[0].count, 3);
    assert!(
        g.snapshot(Some("yue"))
            .events
            .iter()
            .any(|e| e.message.contains("伏击"))
    );
    let move_back = Order::Redeploy {
        forest: 0,
        to: g.camps[a].id.into(),
        count: 2,
    };
    assert!(
        g.execute_orders("shuo", &[move_back.clone(), move_back.clone()])
            .is_err()
    );
    assert_eq!(g.ambushes[0].count, 3);
    g.execute_orders("shuo", &[move_back]).unwrap();
    assert_eq!(g.ambushes[0].count, 1);
    assert_eq!(g.marches[0].count, 2);
    g.arrive("yue", a, 100);
    assert!(g.ambushes.is_empty());
    g.tick();
    assert!(g.marches.is_empty());
}

#[test]
fn cavalry_detours_around_the_reserve_and_is_faster_on_clear_ground() {
    let (mut g, a, b) = forest_scenario();
    let (from, to) = (g.camps[b].id, g.camps[a].id);
    let cavalry = g.plan_route("yue", from, to, Unit::Cavalry, None).unwrap();
    let foot = g.plan_route("yue", from, to, Unit::Infantry, None).unwrap();
    assert!(cavalry.path.len() > 2);
    assert_eq!(foot.path.len(), 2);
    let order = Order::Send {
        from: from.into(),
        to: to.into(),
        unit: Unit::Cavalry,
        count: 5,
        ford: None,
    };
    g.execute_orders("yue", &[order]).unwrap();
    advance(&mut g, cavalry.duration_ticks.into());
    assert!(g.marches.is_empty());
    assert_eq!(g.ambushes[0].count, 8);
    g.terrain = Terrain::empty();
    let duration = |unit| {
        g.plan_route("yue", from, to, unit, None)
            .unwrap()
            .duration_ticks
    };
    assert_eq!(duration(Unit::Infantry), 33);
    assert_eq!(duration(Unit::Cavalry), 21);
    assert_eq!(duration(Unit::Engineer), 37);
}

#[test]
fn wildfire_forces_a_retreat_and_rejects_pending_ambush_orders() {
    let (mut g, a, _) = forest_scenario();
    let camp = g.camps[a].id;
    let stationed = g.camps[a].soldiers;
    let order = Order::Ambush {
        from: camp.into(),
        forest: 0,
        count: 2,
    };
    g.execute_orders("shuo", std::slice::from_ref(&order))
        .unwrap();
    let id = g.marches[0].id;
    let eta = g.eta_ticks(&g.marches[0]);
    g.terrain.set_changes(vec![], vec![0]);
    g.evacuate_forest(0);
    assert!(g.ambushes.is_empty());
    assert_eq!(g.marches.len(), 2);
    assert!(g.execute_orders("shuo", &[invest(camp, 1), order]).is_err());
    assert_eq!(g.camps[a].soldiers, stationed - 2);
    for _ in 0..eta {
        g.move_troops();
    }
    assert_eq!(g.camps[a].soldiers, stationed - 2 + 8);
    assert!(g.ambushes.is_empty());
    assert_eq!(g.marches.len(), 1);
    assert_eq!(g.marches[0].id, id);
    assert_eq!(g.snapshot(Some("shuo")).marches[0].to, Some(camp));
    assert!(
        g.snapshot(Some("yue"))
            .events
            .iter()
            .all(|e| e.kind != "reroute")
    );
    for _ in 0..eta {
        g.move_troops();
    }
    assert!(g.marches.is_empty());
    assert_eq!(g.camps[a].soldiers, stationed + 8);
}

#[test]
fn bridges_only_close_to_new_departures() {
    let mut g = Game::new(3, 77);
    let a = starting_camp(&g, "shuo");
    let b = starting_camp(&g, "yue");
    let bridge = g.terrain.bridges[0];
    for (i, p) in [(a, bridge.a), (b, bridge.b)] {
        g.camps[i].x = p.x as u16;
        g.camps[i].y = p.y as u16;
    }
    launch_for_test(&mut g, a, b, 1);
    let first_eta = g.eta_ticks(&g.marches[0]);
    g.terrain.set_changes(vec![0], vec![]);
    launch_for_test(&mut g, a, b, 1);
    assert_eq!(g.marches[0].route.path, [bridge.a, bridge.b]);
    assert!(g.eta_ticks(&g.marches[1]) > first_eta);
    for _ in 0..first_eta {
        g.move_troops();
    }
    assert_eq!(g.camps[b].soldiers, 11);
    assert_eq!(g.marches.len(), 1);
    assert_eq!(g.marches[0].id, 2);
}

fn ford_scenario() -> (Game, usize, usize) {
    let mut g = Game::new(3, 42);
    let a = starting_camp(&g, "shuo");
    let b = starting_camp(&g, "yue");
    let crossing = g.terrain.fords[0];
    for (i, p, offset) in [(a, crossing.a, -6.), (b, crossing.b, 6.)] {
        g.camps[i].x = (p.x + offset).round() as u16;
        g.camps[i].y = p.y.round() as u16;
    }
    (g, a, b)
}

#[test]
fn flood_preview_includes_delayed_approach_and_fixed_construction_time() {
    use cards::{Card, Target};

    let (mut g, a, b) = ford_scenario();
    let (from, to) = (g.camps[a].id, g.camps[b].id);
    g.tactics.deal_for_test("yue", Card::Flood);
    let centre = Target::Point {
        x: g.camps[b].x,
        y: g.camps[b].y,
    };
    g.play_card("yue", Card::Flood, centre).unwrap();
    let preview = g
        .plan_route("shuo", from, to, Unit::Engineer, Some(0))
        .unwrap();
    let json = serde_json::to_value(&preview).unwrap();
    assert_eq!(json["construction"]["start_tick"], 3);
    assert_eq!(json["construction"]["end_tick"], 8);
    assert_eq!(preview.duration_ticks, 43);
    g.execute_orders(
        "shuo",
        &[Order::Send {
            from: from.into(),
            to: to.into(),
            unit: Unit::Engineer,
            count: 7,
            ford: Some(0),
        }],
    )
    .unwrap();
    for tick in 0..preview.duration_ticks {
        let m = &g.snapshot(Some("shuo")).marches[0];
        assert_eq!(m.eta_ticks, Some(preview.duration_ticks - tick));
        assert_eq!(m.building, (3..8).contains(&tick));
        assert_eq!(m.count, if tick < 8 { 7 } else { 5 });
        assert_eq!(g.pontoons.is_empty(), tick < 8);
        g.tick();
    }
    assert!(g.marches.is_empty());
}

#[test]
fn speed_changes_on_entering_an_area_and_reverts_when_it_expires() {
    use cards::{Card, Target};

    let mut g = Game::new(3, 42);
    let a = starting_camp(&g, "shuo");
    let b = starting_camp(&g, "yue");
    g.terrain = Terrain::empty();
    g.camps[a].x = 100;
    g.camps[a].y = 100;
    g.camps[b].x = 903;
    g.camps[b].y = 100;
    g.tactics.deal_for_test("yue", Card::Flood);
    g.play_card("yue", Card::Flood, Target::Point { x: 500, y: 100 })
        .unwrap();
    let preview = g
        .plan_route("shuo", g.camps[a].id, g.camps[b].id, Unit::Infantry, None)
        .unwrap();
    assert_eq!(preview.duration_ticks, 146);
    launch_for_test(&mut g, a, b, 1);
    // Reach the flood after 25 ticks. Spend the remaining 75 flooded ticks
    // at 40% speed, then move normally even inside the old flood radius.
    for (ticks, x) in [(25, 300.), (75, 540.), (1, 548.), (44, 900.)] {
        advance(&mut g, ticks);
        let march = &g.marches[0];
        assert!((march.position().x - x).abs() < 1e-8);
        assert_eq!(g.eta_ticks(march), preview.duration_ticks - g.tick as u32);
    }
    g.tick();
    assert!(g.marches.is_empty());
}

#[test]
fn haste_applies_to_one_march_and_ends_even_when_its_route_is_longer() {
    use cards::{Card, Target};

    let mut g = Game::new(3, 42);
    let a = starting_camp(&g, "shuo");
    let b = starting_camp(&g, "yue");
    g.terrain = Terrain::empty();
    g.camps[a].x = 100;
    g.camps[a].y = 100;
    g.camps[b].x = 900;
    g.camps[b].y = 100;
    launch_for_test(&mut g, a, b, 1);
    launch_for_test(&mut g, a, b, 1);
    g.tactics.deal_for_test("shuo", Card::Haste);
    let boosted = Target::March {
        march: g.marches[0].id,
    };
    g.play_card("shuo", Card::Haste, boosted).unwrap();
    // Forty ticks at 1.8x cover 576 units. The final 224 take 28 normal ticks.
    for tick in 0..68 {
        let view = g.snapshot(Some("shuo"));
        assert_eq!(view.marches[0].eta_ticks, Some(68 - tick));
        assert_eq!(view.marches[1].eta_ticks, Some(100 - tick));
        if tick == 40 {
            assert!((view.marches[0].position.x - 676.).abs() < 1e-8);
        }
        g.tick();
    }
    assert_eq!(g.marches.len(), 1);
    assert_eq!(g.marches[0].id, 2);
    assert_eq!(g.eta_ticks(&g.marches[0]), 32);
}

#[test]
fn pontoon_cost_time_enemy_access_and_expiry_match_the_route_preview() {
    let (mut g, a, b) = ford_scenario();
    let (from, to) = (g.camps[a].id, g.camps[b].id);
    let order = |count| Order::Send {
        from: from.into(),
        to: to.into(),
        unit: Unit::Engineer,
        count,
        ford: Some(0),
    };
    assert!(
        g.plan_route("shuo", from, to, Unit::Cavalry, Some(0))
            .is_err()
    );
    assert!(
        g.plan_route("shuo", from, to, Unit::Engineer, Some(9))
            .is_err()
    );
    assert!(g.execute_orders("shuo", &[order(2)]).is_err());
    let plan = g
        .plan_route("shuo", from, to, Unit::Engineer, Some(0))
        .unwrap();
    let before = g.plan_route("yue", to, from, Unit::Cavalry, None).unwrap();
    assert_eq!(plan.bridge_cost, 2);
    assert_eq!(g.camps[a].soldiers, 12);
    g.execute_orders("shuo", &[order(7)]).unwrap();
    g.tick();
    assert!(g.marches[0].building());
    assert_eq!(g.marches[0].route.path, plan.path);
    advance(&mut g, 4);
    assert!(g.pontoons.is_empty());
    g.tick();
    assert_eq!(g.marches[0].count, 5);
    assert_eq!(g.pontoons[0].expires_tick, g.tick + 100);
    let shortcut = g.plan_route("yue", to, from, Unit::Cavalry, None).unwrap();
    assert!(shortcut.duration_ticks < before.duration_ticks);
    let reuse = g
        .plan_route("yue", to, from, Unit::Engineer, Some(0))
        .unwrap();
    assert_eq!(reuse.bridge_cost, 0);
    advance(&mut g, u64::from(plan.duration_ticks) - 6);
    assert!(g.marches.is_empty());
    let expires = g.pontoons[0].expires_tick;
    let remaining = expires - g.tick;
    advance(&mut g, remaining - 1);
    assert_eq!(g.pontoons.len(), 1);
    g.tick();
    assert!(g.pontoons.is_empty());
    assert_eq!(
        g.plan_route("yue", to, from, Unit::Cavalry, None)
            .unwrap()
            .path,
        before.path
    );
}

#[test]
fn lone_surviving_engineer_switches_to_a_permanent_crossing() {
    let (mut g, a, b) = ford_scenario();
    let order = Order::Send {
        from: g.camps[a].id.into(),
        to: g.camps[b].id.into(),
        unit: Unit::Engineer,
        count: 3,
        ford: Some(0),
    };
    g.execute_orders("shuo", &[order]).unwrap();
    g.tick();
    g.marches[0].count = 1;
    advance(&mut g, 5);
    assert!(g.pontoons.is_empty());
    assert_eq!(g.marches[0].count, 1);
    assert_eq!(g.marches[0].route.bridge_cost, 0);
    assert!(g.events.iter().any(|e| e.kind == "reroute"));
    let eta = g.eta_ticks(&g.marches[0]);
    advance(&mut g, u64::from(eta));
    assert!(g.marches.is_empty());
}
