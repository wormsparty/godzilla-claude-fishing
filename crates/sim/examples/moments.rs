//! Prints when each player of a replay starts doing something else, to choose captures.
//!
//! cargo run -p sim --example moments -- captures/fishing.ron

use sim::{Replay, Rod, Sim};

fn main() {
    let path = std::env::args().nth(1).expect("usage: moments FILE.ron");
    let text = std::fs::read_to_string(path).expect("readable file");
    let replay: Replay = ron::from_str(&text).expect("replay of this version");
    let mut sim = Sim::new(&replay.setup);
    let mut before = Vec::new();
    for tick in 1..=replay.ticks {
        sim.step(&replay.commands_at(tick));
        let now: Vec<String> = (sim.snapshot().players.iter())
            .map(|player| {
                let rod = match player.rod {
                    Rod::Waiting { lure, reeling, .. } => {
                        let lure = format!("{lure:?}");
                        let name = lure.split(' ').next().unwrap_or_default().to_owned();
                        format!("Waiting {name}{}", if reeling { ", reeling" } else { "" })
                    }
                    rod => {
                        let rod = format!("{rod:?}");
                        rod.split([' ', '(']).next().unwrap_or_default().to_owned()
                    }
                };
                let place = match (player.aboard, player.seat) {
                    (Some(aboard), _) => format!("boat {}", aboard.seat),
                    (_, Some(_)) => "bench".to_owned(),
                    _ => {
                        let speed = player.velocity.with_y(0.0).length();
                        ["stands", "walks", "runs"]
                            [usize::from(speed > 0.3) + usize::from(speed > 2.5)]
                        .to_owned()
                    }
                };
                let cup = if player.sip > 0.0 { ", coffee" } else { "" };
                format!("{place}, {rod}{cup}")
            })
            .collect();
        if now != before {
            println!("{:6} {}", sim.tick(), now.join(" | "));
            before = now;
        }
    }
}
