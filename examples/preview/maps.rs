//! Made-up maps for the pictures: a session with one map still going on, the days before it, and what is shown over the game.

use super::cells::columns;
use app::{Log, Maps};
use journal::{Experience, Look, Played, Run};
use marks::{Clock, Progress};
use paint::{draw_clock, draw_progress, Picture};
use settings::ThemeName;

/// The name, the level and the seconds, from the first to the last one.
const SESSION: [(&str, u32, u32); 17] = [
    ("Stronghold", 79, 201),
    ("Mezzanine", 80, 329),
    ("Seepage", 81, 327),
    ("Penitentiary", 80, 306),
    ("Bastille", 80, 125),
    ("Academy", 81, 178),
    ("Academy", 80, 138),
    ("Excavation", 79, 95),
    ("Urban Park", 79, 129),
    ("Septic", 79, 101),
    ("The Jade Isles, Refuge of the Forgotten Fleet", 79, 82),
    ("Bastille", 80, 70),
    ("Mausoleum", 80, 163),
    ("Penitentiary", 80, 197),
    ("Augury", 80, 135),
    ("Mausoleum", 81, 112),
    ("Headland", 80, 0),
];
/// The days before now, how many maps, and how long they took.
const BEFORE: [(i64, u32, u32); 8] =
    [(0, 4, 301), (1, 38, 224), (2, 19, 260), (3, 31, 238), (4, 34, 271), (6, 17, 306), (9, 52, 243), (14, 44, 251)];

/// `first`: only the first two maps, and nobody has looked at the experience yet.
pub(super) fn fill_maps(maps: &mut Maps, first: bool) {
    let now = maps.now();
    maps.log = Log::Read;
    let mut end = now - 72;
    let mut runs = Vec::new();
    let map = |name: &str, level: u32, started: i64, seconds: u32| Run {
        name: name.into(),
        level,
        started,
        ended: started + seconds as i64 + 40,
        seconds,
        deaths: 0,
        is_map: true,
    };
    let count = if first { 2 } else { SESSION.len() };
    for (name, level, seconds) in SESSION[SESSION.len() - count..].iter().rev() {
        end -= if *seconds == 0 { 0 } else { *seconds as i64 + 150 };
        runs.push(map(name, *level, end, *seconds));
    }
    if !first {
        runs[13].deaths = 1; // the Penitentiary
        for (days, count, usual) in BEFORE {
            // Every session has a break of some hours before the next one.
            let mut end = now - days * 86_400 - 5 * 3600;
            for i in 0..count {
                let seconds = usual * (60 + i * 37 % 90) / 100;
                end -= seconds as i64 + 90;
                let mut run = map("Bluff", 81 - i % 5, end, seconds);
                run.deaths = (i % 23 == 7) as u32;
                runs.push(run);
            }
        }
    }
    runs.sort_by_key(|run| run.started);
    maps.played = Played { runs, is_inside: true, inside_since: Some(now - 72), tells_deaths: true }.into();
    if !first {
        let start = maps.played.session()[0].started;
        look(maps, start - 60, 2_891_637_000);
        look(maps, now - 250, 2_958_905_000);
    }
}

fn look(maps: &mut Maps, at: i64, points: u64) {
    maps.look(at, Experience::new(points).unwrap());
}

/// The card with the experience and the clock in every state, or only as they are most of the time.
pub(super) fn over_game(output: &str, height: i32, theme: ThemeName, all: bool) {
    let mut maps = Maps::default();
    fill_maps(&mut maps, false);
    let now = maps.now();
    let looks = |points: &[u64]| {
        let at = |i: usize| now - 60 - 3500 * (points.len() - 1 - i) as i64;
        points.iter().enumerate().map(|(i, points)| Look { at: at(i), experience: Experience::new(*points).unwrap() }).collect::<Vec<_>>()
    };
    let mut cards = Vec::new();
    for points in [
        &[2_958_905_000][..],
        &[2_891_637_000, 2_958_905_000],
        &[3_050_000_000, 3_121_280_000],
        &[2_958_905_000, 2_944_100_000],
        &[4_200_000_000, 4_250_334_444],
    ] {
        maps.looks = looks(points);
        cards.push(draw_progress(&Progress::of(&maps).unwrap(), height, theme));
    }
    let clock = |time: &str, note: &str, is_running| draw_clock(&Clock { time: time.into(), note: note.into(), is_running }, height, theme);
    let mut clocks: Vec<Picture> = vec![
        clock("3:42", "map 17, usually 2:17", true),
        clock("3:42", "map 17, paused", false),
        clock("0:48", "map 1", true),
        clock("0:00", "no map yet", false),
        clock("1:11:11", "map 117, usually 12:17", true),
        clock("0:00", "no log of the game", false),
        clock("7:08", "not a usual map", true),
    ];
    if !all {
        return columns(output, height, &[vec![cards.swap_remove(1)], vec![clocks.swap_remove(0)]]);
    }
    let second = cards.split_off(3);
    columns(output, height, &[cards, second, clocks]);
}
