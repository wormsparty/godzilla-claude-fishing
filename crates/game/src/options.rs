//! Launch options, from the command line or from the page address (`?act=3&seed=42`).

use std::path::PathBuf;

use bevy::{
    math::{UVec2, Vec3},
    prelude::Resource,
};
use sim::Act;

use crate::config::PaletteName;

pub const USAGE: &str = "\
Options:
  --act N            start at act N (1 to 6)
  --seed N           seed of the simulation
  --palette NAME     calm, omens or danger, instead of the act's palette
  --wave NAME        send the colour wave towards this palette at the first tick
  --view N           fixed viewpoint instead of the camera following the player
  --eye X,Y,Z,X,Y,Z  fixed viewpoint: place of the eye, then what it looks at
  --near DEGREES     close to the player: 0 in front, 90 on their left, 180 behind
  --board NAME       studio with the player's model: sheet, close or play
  --pace on          draw as fast as possible, and log the time of images every 5 s
  --notebook on      open the notebook
  --touch on         controls for a touch screen, without waiting for a finger
  --zoom X           distance of the camera, relative to the usual one
  --orbit DEGREES    turn the fixed viewpoint, in degrees per second
  --record FILE      write a replay of the game when leaving
  --replay FILE      play a replay
  --from N           skip the replay to tick N, without drawing
  --shot FILE.png    render without a window, save an image and quit
  --shot-tick N      tick of the (first) image; end of the replay or 60 by default
  --shot-count N     number of images, numbered when more than one
  --shot-every N     ticks between images
  --size WxH         image size, 1920x1080 by default";

/// Framing of the studio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Board {
    /// Everyone.
    Sheet,
    /// Those on the left, from closer.
    Close,
    /// One of them, as the camera of the game sees it.
    Play,
}

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Options {
    pub act: Act,
    pub seed: u64,
    pub palette: Option<PaletteName>,
    pub wave: Option<PaletteName>,
    pub view: Option<usize>,
    pub orbit: f32,
    /// Eye and target of a fixed camera.
    pub eye: Option<(Vec3, Vec3)>,
    pub near: Option<f32>,
    pub zoom: f32,
    pub board: Option<Board>,
    pub pace: bool,
    pub notebook: bool,
    pub touch: bool,
    pub record: Option<PathBuf>,
    pub replay: Option<PathBuf>,
    pub from: u64,
    pub shot: Option<PathBuf>,
    pub shot_tick: Option<u64>,
    pub shot_count: u64,
    pub shot_every: u64,
    pub size: UVec2,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            act: Act::Calm,
            seed: 1,
            palette: None,
            wave: None,
            view: None,
            orbit: 0.0,
            eye: None,
            near: None,
            zoom: 1.0,
            board: None,
            pace: false,
            notebook: false,
            touch: false,
            record: None,
            replay: None,
            from: 0,
            shot: None,
            shot_tick: None,
            shot_count: 1,
            shot_every: 1,
            size: UVec2::new(1920, 1080),
        }
    }
}

impl Options {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = args.into_iter();
        while let Some(name) = args.next() {
            let value = args
                .next()
                .ok_or_else(|| format!("{name}: missing value"))?;
            let invalid = || format!("{name}: invalid value `{value}`");
            let number = || value.parse::<u64>().map_err(|_| invalid());
            match name.as_str() {
                "--act" => {
                    options.act = value
                        .parse()
                        .ok()
                        .and_then(Act::from_number)
                        .ok_or_else(invalid)?;
                }
                "--seed" => options.seed = number()?,
                "--palette" => options.palette = Some(value.parse().map_err(|()| invalid())?),
                "--wave" => options.wave = Some(value.parse().map_err(|()| invalid())?),
                "--view" => options.view = Some(number()? as usize),
                "--orbit" => {
                    options.orbit = value
                        .parse()
                        .ok()
                        .filter(|degrees: &f32| degrees.is_finite())
                        .ok_or_else(invalid)?;
                }
                "--eye" => {
                    let numbers: Vec<f32> =
                        value.split(',').filter_map(|n| n.parse().ok()).collect();
                    let [a, b, c, d, e, f] = numbers[..] else {
                        return Err(invalid());
                    };
                    options.eye = Some((Vec3::new(a, b, c), Vec3::new(d, e, f)));
                }
                "--near" => options.near = Some(value.parse().map_err(|_| invalid())?),
                "--zoom" => {
                    options.zoom = value
                        .parse()
                        .ok()
                        .filter(|zoom| (0.1..=10.0).contains(zoom))
                        .ok_or_else(invalid)?;
                }
                "--board" => {
                    options.board = Some(match value.as_str() {
                        "sheet" => Board::Sheet,
                        "close" => Board::Close,
                        "play" => Board::Play,
                        _ => return Err(invalid()),
                    });
                }
                "--pace" => options.pace = value == "on",
                "--notebook" => options.notebook = value == "on",
                "--touch" => options.touch = value == "on",
                "--record" => options.record = Some(value.into()),
                "--replay" => options.replay = Some(value.into()),
                "--from" => options.from = number()?,
                "--shot" => options.shot = Some(value.into()),
                "--shot-tick" => options.shot_tick = Some(number()?),
                "--shot-count" => options.shot_count = number()?.max(1),
                "--shot-every" => options.shot_every = number()?.max(1),
                "--size" => {
                    options.size = value
                        .split_once('x')
                        .and_then(|(w, h)| Some(UVec2::new(w.parse().ok()?, h.parse().ok()?)))
                        .filter(|size| size.min_element() > 0 && size.max_element() <= 8192)
                        .ok_or_else(invalid)?;
                }
                _ => return Err(format!("unknown option {name}")),
            }
        }
        Ok(options)
    }

    /// `?act=3&seed=42` is read like `--act 3 --seed 42`.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn parse_query(query: &str) -> Result<Self, String> {
        Self::parse(
            query
                .trim_start_matches('?')
                .split('&')
                .filter(|pair| !pair.is_empty())
                .flat_map(|pair| {
                    let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
                    [format!("--{name}"), value.to_owned()]
                }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Options, String> {
        Options::parse(line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn command_line_and_query_agree() {
        let options = parse("--act 3 --seed 42 --palette danger --size 640x360").unwrap();
        assert_eq!(options.act, Act::Emergence);
        assert_eq!(options.seed, 42);
        assert_eq!(options.size, UVec2::new(640, 360));
        assert_eq!(
            Options::parse_query("?act=3&seed=42&palette=danger&size=640x360"),
            Ok(options)
        );
        assert_eq!(Options::parse_query(""), Ok(Options::default()));
    }

    #[test]
    fn mistakes_are_reported() {
        for line in [
            "--act 0",
            "--act 7",
            "--seed",
            "--size 0x5",
            "--palette pink",
            "--what 1",
        ] {
            assert!(parse(line).is_err(), "{line}");
        }
    }
}
