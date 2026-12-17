use bevy_math::Vec2;
use sim::{
    Act, BPM, Bay, Buttons, Mood, PlayerCommand, Rod, Sim, SimEvent, Snapshot, TICK_RATE,
    TICK_SECONDS, bay::DEEP, glow,
};

mod common;
use common::{Fisher, Style, flat, go_to_the_end, shipped};

/// Plays until the creature has thrown its lances; returns the tick of each event.
fn play(sim: &mut Sim, fishes: bool, mut each: impl FnMut(&Snapshot)) -> Vec<(u64, SimEvent)> {
    let mut fisher = Fisher::new(Bay::new().comforts.yaw, Style::Careful);
    let mut events = Vec::new();
    while sim.tick() < 60 * 60 * 14 {
        let commands = if fishes {
            vec![fisher.command(sim)]
        } else {
            vec![]
        };
        for event in sim.step(&commands) {
            events.push((sim.tick(), event));
        }
        let snapshot = sim.snapshot();
        each(&snapshot);
        let over = |creature: &sim::Creature| creature.mood == Mood::Walking;
        if snapshot.creature.as_ref().is_some_and(over) {
            return events;
        }
    }
    panic!("the creature never came");
}

fn at(events: &[(u64, SimEvent)], wanted: impl Fn(&SimEvent) -> bool) -> f32 {
    let (tick, _) = events.iter().find(|(_, event)| wanted(event)).unwrap();
    *tick as f32 * TICK_SECONDS
}

#[test]
fn three_catches_wake_what_lies_below() {
    for seed in 0..8 {
        let mut setup = shipped(1);
        setup.seed = seed;
        let mut sim = Sim::new(&setup);
        go_to_the_end(&mut sim);
        let events = play(&mut sim, true, |_| {});
        let omens = at(&events, |e| *e == SimEvent::ActStarted(Act::Omens));
        let emergence = at(&events, |e| *e == SimEvent::ActStarted(Act::Emergence));
        let taken = at(&events, |e| matches!(e, SimEvent::LineTaken(_)));
        let rose = at(&events, |e| matches!(e, SimEvent::Rose(_)));
        let cried = at(&events, |e| matches!(e, SimEvent::CriedOut(_)));
        let drop = at(&events, |e| *e == SimEvent::Unleashed);
        println!("{seed}: {omens} {emergence} {taken} {rose} {cried} {drop}");
        assert!((240.0..=480.0).contains(&omens), "{omens}");
        assert!((60.0..=90.5).contains(&(emergence - omens)));
        assert!((2.9..3.1).contains(&(rose - taken)), "three silent seconds");
        assert!(cried > rose && drop > cried);
        let end = events.last().unwrap().0 as f32 * TICK_SECONDS;
        assert!((30.0..60.0).contains(&(end - emergence)), "{end}");
    }
}

#[test]
fn it_comes_even_for_those_who_do_not_fish() {
    let mut sim = Sim::new(&shipped(2));
    let events = play(&mut sim, false, |_| {});
    let omens = at(&events, |e| *e == SimEvent::ActStarted(Act::Omens));
    assert!((omens - 480.0).abs() < 0.1, "{omens}");
    assert!(
        !events
            .iter()
            .any(|(_, e)| matches!(e, SimEvent::LineTaken(_)))
    );
}

#[test]
fn the_world_announces_it() {
    let mut setup = shipped(1);
    setup.act = Act::Omens;
    let mut sim = Sim::new(&setup);
    go_to_the_end(&mut sim);
    let (mut lowest, mut most, mut snagged) = (0.0f32, 0, 0);
    let mut before: Option<Snapshot> = None;
    play(&mut sim, true, |now| {
        let light = glow(now.act, &now.story, now.tick as f64);
        if let Some(before) = &before {
            assert!((now.sea.level - before.sea.level).abs() < 0.01, "no jump");
            if let (Some(a), Some(b)) = (glow(before.act, &before.story, before.tick as f64), light)
            {
                assert!(a.at.distance(b.at) < 0.7, "{a:?} {b:?}");
            }
            let sunk = |s: &Snapshot| s.creature.as_ref().map(|c| c.sunk(s.tick as f64));
            if let (Some(a), Some(b)) = (sunk(before), sunk(now)) {
                assert!(b <= a && a - b < 0.4, "{a} {b}");
            }
        }
        if let Some(light) = light {
            assert!(Bay::new().is_water(light.at, now.sea.level), "{light:?}");
        }
        if now.act.act == Act::Emergence {
            assert!(now.shoals.is_empty());
        }
        if let Rod::Snagged { tension, .. } = now.players[0].rod {
            snagged += 1;
            assert!(tension <= 1.1);
        }
        lowest = lowest.min(now.sea.level);
        most = most.max(now.shoals.len());
        before = Some(now.clone());
    });
    assert_eq!(lowest, -setup.config.story.ebb);
    assert!(most > 12, "{most} shoals fled");
    assert!(snagged > 5 * TICK_RATE, "{snagged}");
    let end = sim.snapshot();
    assert_eq!(end.sea.level, 0.0);
    let creature = end.creature.unwrap();
    assert!(creature.position.distance(Vec2::new(DEEP.x, DEEP.z)) < 1.0);
    assert_eq!(creature.sunk(end.tick as f64), 0.0);
    // Still on the pier, free to go.
    assert!(flat(end.players[0].position).x < -70.0);
}

#[test]
fn lances_keep_time_with_the_music() {
    let mut setup = shipped(1);
    setup.act = Act::Emergence;
    let mut sim = Sim::new(&setup);
    let events = play(&mut sim, false, |_| {});
    let drop = sim.snapshot().story.drop_tick.unwrap();
    let quarter = 60.0 / BPM * TICK_RATE as f32 / 4.0;
    let mut count = 0;
    for (tick, event) in events {
        let SimEvent::Lanced { towards, horn } = event else {
            continue;
        };
        count += 1;
        let beats = (tick - drop) as f32 / quarter;
        assert!((beats - beats.round()).abs() * quarter <= 1.0, "{beats}");
        assert!(
            towards.z > 0.0 && towards.y > 0.0,
            "over the bay: {towards}"
        );
        assert!(horn < 6);
    }
    assert_eq!(count, 24);
}

#[test]
fn the_boat_survives_the_wave() {
    let mut setup = shipped(1);
    setup.act = Act::Emergence;
    let mut sim = Sim::new(&setup);
    play(&mut sim, false, |now| {
        let boat = now.boats[0];
        assert!(boat.position.is_finite());
        let up = boat.rotation * bevy_math::Vec3::Y;
        assert!(up.y > 0.5, "capsized at {}", now.tick);
    });
}

#[test]
fn one_can_board_and_land_at_low_tide() {
    let mut setup = shipped(1);
    setup.act = Act::Emergence;
    // Long enough to walk there.
    setup.config.story.snag_seconds = 1e4;
    let mut sim = Sim::new(&setup);
    let boat = flat(sim.snapshot().boats[0].position);
    while flat(sim.snapshot().players[0].position).distance(boat) > 3.2 {
        let from = sim.snapshot().players[0].position;
        sim.step(&[common::towards(from, boat)]);
    }
    let mut press = |yaw| {
        let mut command = PlayerCommand {
            yaw,
            ..Default::default()
        };
        sim.step(&[command]);
        command.buttons.set(Buttons::INTERACT, true);
        sim.step(&[command]);
        sim.snapshot().players[0]
    };
    assert!(press(-0.2).aboard.is_some());
    // Towards the pier.
    let player = press(1.2);
    assert!(
        player.aboard.is_none() && player.position.y > 1.0,
        "{player:?}"
    );
}
