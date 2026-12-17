use std::collections::BTreeMap;

use sim::{
    Bay, Buttons, Lure, Offer, PlayerCommand, PlayerId, Rod, STATIONS, Sim, SimEvent, Snapshot,
    Species, TICK_SECONDS, aim, glow,
};

mod common;
use common::{Fisher, Style, flat, go_to_the_end, setup};

#[derive(Default, Debug)]
struct Tally {
    caught: BTreeMap<Species, u32>,
    total: u32,
    broke: u32,
    unhooked: u32,
    missed: u32,
    spooked: u32,
    bites: u32,
    waits: Vec<f32>,
    fights: Vec<f32>,
    /// Seconds of each catch.
    times: Vec<f32>,
}

/// Minutes of fishing from the end of the pier.
fn fish(seed: u64, minutes: f32, mut fisher: Fisher) -> Tally {
    let mut setup = setup(1);
    setup.seed = seed;
    let mut sim = Sim::new(&setup);
    go_to_the_end(&mut sim);
    let mut tally = Tally::default();
    let (mut waited, mut fought) = (0.0, 0.0);
    for i in 0..(minutes * 60.0 / TICK_SECONDS) as u32 {
        let state = sim.snapshot().players[0];
        match state.rod {
            Rod::Waiting {
                lure: Lure::Quiet { age, .. },
                ..
            } => waited = age,
            Rod::Fighting(_) => fought += TICK_SECONDS,
            _ => {}
        }
        let command = fisher.command(&mut sim);
        for event in sim.step(&[command]) {
            match event {
                SimEvent::Nibbled(_) if waited > 0.0 => {
                    tally.waits.push(waited);
                    waited = 0.0;
                }
                SimEvent::Bit(_) => tally.bites += 1,
                SimEvent::LineBroke(_) => tally.broke += 1,
                SimEvent::Unhooked(_) => tally.unhooked += 1,
                SimEvent::MissedBite(_) => tally.missed += 1,
                SimEvent::Spooked(_) => tally.spooked += 1,
                SimEvent::Hooked(_) => fought = 0.0,
                SimEvent::Caught { species, .. } => {
                    *tally.caught.entry(species).or_default() += 1;
                    tally.total += 1;
                    tally.fights.push(fought);
                    tally.times.push(i as f32 * TICK_SECONDS);
                }
                _ => {}
            }
        }
    }
    assert_eq!(sim.snapshot().notebook.len() as u32, tally.total);
    tally
}

fn heading() -> f32 {
    Bay::new().comforts.yaw
}

#[test]
fn a_careful_player_fills_the_notebook() {
    let mut caught: BTreeMap<Species, u32> = BTreeMap::new();
    let (mut lost, mut total) = (0, 0);
    for seed in 0..12 {
        let tally = fish(seed, 10.0, Fisher::new(heading(), Style::Careful));
        println!("{seed}: {tally:?}");
        // Three catches in four to eight minutes lead to the second act.
        assert!(tally.total >= 5, "{tally:?}");
        // Read one tick late.
        assert!(tally.waits.iter().all(|wait| (9.9..=36.0).contains(wait)));
        assert!(tally.fights.iter().all(|fight| (3.0..80.0).contains(fight)));
        lost += tally.broke + tally.unhooked;
        total += tally.total;
        for (species, count) in tally.caught {
            *caught.entry(species).or_default() += count;
        }
    }
    println!("{caught:?}, lost {lost} of {}", lost + total);
    assert!(lost * 4 < total);
    for species in Species::ALL {
        assert!(caught.contains_key(&species), "no {species:?}");
    }
}

#[test]
fn careless_players_lose_fish() {
    let (mut brutal, mut absent) = (Tally::default(), 0);
    for seed in 0..20 {
        let tally = fish(seed, 8.0, Fisher::new(heading(), Style::Brutal));
        brutal.broke += tally.broke;
        brutal.total += tally.total;
        absent += fish(seed, 8.0, Fisher::new(heading(), Style::Absent)).total;
    }
    println!("brutal: {} caught, {} broke", brutal.total, brutal.broke);
    // About one time out of two.
    let share = brutal.broke as f32 / (brutal.broke + brutal.total) as f32;
    assert!((0.42..0.65).contains(&share), "{share}");
    assert_eq!(absent, 0);
}

#[test]
fn slow_hands_miss_the_bite() {
    let mut fisher = Fisher::new(heading(), Style::Careful);
    fisher.reaction = 0.8;
    let tally = fish(3, 5.0, fisher);
    assert!(tally.missed > 0);
    assert_eq!(tally.missed, tally.bites);
    assert_eq!(tally.total, 0);
}

#[test]
fn the_burned_fish_come_later() {
    for seed in 0..12 {
        let mut setup = setup(1);
        setup.seed = seed;
        let mut sim = Sim::new(&setup);
        go_to_the_end(&mut sim);
        let mut fisher = Fisher::new(heading(), Style::Careful);
        for _ in 0..60 * 60 * 10 {
            let command = fisher.command(&mut sim);
            sim.step(&[command]);
        }
        let notebook = sim.snapshot().notebook;
        assert!(notebook.iter().take(2).all(|c| !c.species.is_burned()));
    }
}

#[test]
fn pulling_too_often_spooks_the_fish() {
    let mut sim = Sim::new(&setup(1));
    go_to_the_end(&mut sim);
    let mut fisher = Fisher::new(heading(), Style::Careful);
    let mut spooked = 0;
    for tick in 0..60 * 30 {
        let mut command = fisher.command(&mut sim);
        command
            .buttons
            .set(Buttons::SECONDARY, (tick / 15) % 2 == 0);
        spooked += sim
            .step(&[command])
            .iter()
            .filter(|event| matches!(event, SimEvent::Spooked(_)))
            .count();
    }
    assert!(spooked > 3);
}

#[test]
fn bench_coffee_and_radio() {
    let mut sim = Sim::new(&setup(2));
    go_to_the_end(&mut sim);
    let comforts = Bay::new().comforts;
    let mut command = PlayerCommand {
        yaw: comforts.yaw,
        ..Default::default()
    };
    let mut press = |sim: &mut Sim, yaw: f32| {
        command.yaw = yaw;
        command.buttons.set(Buttons::INTERACT, false);
        for _ in 0..10 {
            sim.step(&[command]);
        }
        let offer = sim.snapshot().players[0].offer;
        command.buttons.set(Buttons::INTERACT, true);
        (offer, sim.step(&[command]))
    };
    let id = PlayerId(0);
    let towards = |sim: &mut Sim, at| {
        let d = flat(at) - flat(sim.snapshot().players[0].position);
        f32::atan2(-d.x, -d.y)
    };
    let yaw = towards(&mut sim, comforts.seats[0]);
    let (offer, events) = press(&mut sim, yaw);
    assert!(matches!(offer, Some(Offer::Sit(_))), "{offer:?}");
    assert_eq!(events, [SimEvent::Sat(id)]);
    assert!(sim.snapshot().players[0].seat.is_some());

    // Both stay within reach of the bench.
    let yaw = towards(&mut sim, comforts.coffee);
    assert_eq!(press(&mut sim, yaw).1, [SimEvent::Sipped(id)]);
    assert!(sim.snapshot().players[0].sip > 5.0);
    let yaw = towards(&mut sim, comforts.radio);
    for station in (1..STATIONS).chain([0]) {
        let events = press(&mut sim, yaw).1;
        assert_eq!(events, [SimEvent::RadioTuned(id, station)]);
        assert_eq!(sim.snapshot().radio, station);
    }
    assert_eq!(
        press(&mut sim, comforts.yaw),
        (Some(Offer::Stand), vec![SimEvent::Stood(id)])
    );
    assert_eq!(sim.snapshot().players[0].seat, None);
}

#[test]
fn shoals_and_glow_stay_in_the_water() {
    let bay = Bay::new();
    let mut sim = Sim::new(&setup(1));
    for tick in 0..60 * 60 * 10 {
        sim.step(&[]);
        if tick % 60 == 0 {
            let now = sim.snapshot();
            let light = glow(now.act, &now.story, tick as f64).unwrap();
            assert!(bay.is_water(light.at, -2.0), "glow at {tick}");
            for shoal in now.shoals {
                assert!(bay.is_water(shoal.at, 0.0), "{shoal:?}");
            }
        }
    }
}

#[test]
fn fishing_from_the_moored_boat_never_gets_stuck() {
    // Towards the open water, along the pier, and across it.
    for heading in [-1.2, -0.4, 0.2, 0.8] {
        fish_from_the_boat(heading);
    }
}

fn fish_from_the_boat(heading: f32) {
    let mut sim = Sim::new(&setup(1));
    let boat = flat(sim.snapshot().boats[0].position);
    for _ in 0..60 * 60 {
        let state = sim.snapshot().players[0];
        if flat(state.position).distance(boat) < 3.2 {
            break;
        }
        sim.step(&[common::towards(state.position, boat)]);
    }
    let mut command = PlayerCommand {
        yaw: -0.2,
        ..Default::default()
    };
    command.buttons.set(Buttons::INTERACT, true);
    sim.step(&[command]);
    assert!(sim.snapshot().players[0].aboard.is_some());
    let mut fisher = Fisher::new(heading, Style::Careful);
    let mut fought = 0.0;
    for _ in 0..60 * 60 * 4 {
        let state = sim.snapshot().players[0];
        let fighting = matches!(state.rod, Rod::Fighting(_));
        fought = if fighting { fought + TICK_SECONDS } else { 0.0 };
        assert!(fought < 90.0, "{heading}: {state:?}");
        let command = fisher.command(&mut sim);
        sim.step(&[command]);
    }
    let end = sim.snapshot();
    assert!(end.players[0].aboard.is_some());
    assert!(!end.notebook.is_empty(), "{heading}");
}

#[test]
fn nothing_bites_without_fish() {
    let mut sim = Sim::new(&setup(1));
    // From the start of the pier, towards the empty side.
    let mut fisher = Fisher::new(1.2, Style::Careful);
    fisher.aims = false;
    for _ in 0..60 * 60 * 4 {
        let command = fisher.command(&mut sim);
        for event in sim.step(&[command]) {
            assert!(!matches!(event, SimEvent::Nibbled(_) | SimEvent::Bit(_)));
        }
        let snapshot = sim.snapshot();
        if let Some(at) = snapshot.players[0].rod.float() {
            assert!(
                snapshot
                    .shoals
                    .iter()
                    .all(|shoal| shoal.interest(at) == 0.0)
            );
        }
    }
}

#[test]
fn the_first_fish_forgives_everything_but_neglect() {
    for seed in 0..12 {
        let mut setup = setup(1);
        setup.seed = seed;
        let mut sim = Sim::new(&setup);
        go_to_the_end(&mut sim);
        // Holds the button from the strike to the end.
        let mut fisher = Fisher::new(heading(), Style::Brutal);
        while sim.snapshot().notebook.is_empty() {
            assert!(sim.tick() < 60 * 60 * 4, "seed {seed}: too long");
            let command = fisher.command(&mut sim);
            for event in sim.step(&[command]) {
                assert!(!matches!(event, SimEvent::LineBroke(_)), "seed {seed}");
            }
        }
    }
}

#[test]
fn the_float_falls_where_one_aims() {
    let setup = setup(1);
    let mut sim = Sim::new(&setup);
    go_to_the_end(&mut sim);
    let mut fisher = Fisher::new(heading() + 0.3, Style::Careful);
    fisher.aims = false;
    let mut aimed = None;
    for _ in 0..60 * 10 {
        let command = fisher.command(&mut sim);
        let state = sim.snapshot().players[0];
        if let Rod::Charging { power } = state.rod {
            aimed = Some(aim(
                &setup.config.fishing,
                state.position,
                command.yaw,
                power,
                0.0,
            ));
        }
        sim.step(&[command]);
        if let Some(at) = sim.snapshot().players[0].rod.float() {
            let error = at.distance(aimed.unwrap());
            assert!(error < 1.0, "{error} m");
            return;
        }
    }
    panic!("no cast");
}

/// Median time between the float on the water and the first touch, with a pull now and then or not.
fn median_wait(every: Option<u64>) -> f32 {
    let mut waits = Vec::new();
    for seed in 0..20 {
        let mut setup = setup(1);
        setup.seed = seed;
        let mut sim = Sim::new(&setup);
        go_to_the_end(&mut sim);
        let mut fisher = Fisher::new(heading(), Style::Careful);
        let mut landed = None;
        'game: for _ in 0..60 * 120 {
            let mut command = fisher.command(&mut sim);
            let Snapshot { tick, players, .. } = sim.snapshot();
            if let (Some(every), Rod::Waiting { .. }) = (every, players[0].rod) {
                let since = tick - *landed.get_or_insert(tick);
                command
                    .buttons
                    .set(Buttons::SECONDARY, since % every > every - 4);
            }
            for event in sim.step(&[command]) {
                match event {
                    SimEvent::FloatLanded(_) => landed = Some(sim.tick()),
                    SimEvent::Nibbled(_) => {
                        waits.push((sim.tick() - landed.unwrap()) as f32 * TICK_SECONDS);
                        break 'game;
                    }
                    SimEvent::Spooked(_) => panic!("seed {seed}: spooked"),
                    _ => {}
                }
            }
        }
    }
    assert_eq!(waits.len(), 20, "a fish always comes");
    waits.sort_by(f32::total_cmp);
    waits[10]
}

#[test]
fn moving_the_bait_helps_but_is_not_required() {
    let (still, moved) = (median_wait(None), median_wait(Some(60 * 4)));
    println!("first touch after {still} s, {moved} s when moving the bait");
    assert!(still < 22.0);
    assert!(moved < still - 3.0);
}
