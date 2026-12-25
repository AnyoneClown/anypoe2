//! Made-up maps for the pictures: a session with one map still going on, the days before it, and what is shown over the game.

use super::cells::columns;
use app::{Log, Maps};
use journal::{Experience, Happened, Look, Moment, Played, Reached, Run};
use marks::{Clock, Progress};
use paint::{draw_clock, draw_progress, Picture};
use settings::ThemeName;

/// The name, the bosses, the level, the seconds, and what was in it.
type Made = (&'static str, &'static [&'static str], u32, u32, &'static [Happened]);

/// From the first to the last one.
const SESSION: [Made; 17] = {
    use Happened::*;
    [
        ("Stronghold", &["The Shackled Horror"], 79, 201, &[]),
        ("Mezzanine", &["Acheron, Priest of the Damned"], 80, 329, &[Ritual]),
        ("Seepage", &["The Fungus Behemoth"], 81, 327, &[Delirium, Exile("Taua, the Ruthless")]),
        ("Penitentiary", &["Incarnation of Death"], 80, 306, &[Exile("Taua, the Ruthless"), Delirium]),
        ("Bastille", &["Veynar, the Frostbane"], 80, 125, &[Boss, Killed]),
        ("Epitaph", &["Tycho, the Black Praetor", "Saphira, The Dread Consort"], 81, 178, &[Abyss]),
        ("Epitaph", &["Tycho, the Black Praetor", "Saphira, The Dread Consort"], 80, 138, &[]),
        ("Digsite", &["Aurelian, the Grand Adjudicator"], 79, 95, &[]),
        ("Riverhold", &["Thariel, the Umbral Wraith"], 79, 129, &[Delirium]),
        ("Septic", &["The Rabid King"], 79, 101, &[]),
        ("The Jade Isles, Refuge of the Forgotten Fleet", &[], 79, 82, &[]),
        ("Bastille", &["Veynar, the Frostbane"], 80, 70, &[Boss, Killed]),
        ("Mausoleum", &["Ravaging Blightfiend"], 80, 163, &[Wisp]),
        (
            "Epitaph",
            &["Tycho, the Black Praetor", "Saphira, The Dread Consort"],
            80,
            306,
            &[Exile("Raok, the Bloodthirsty"), Delirium, Abyss, Death, Boss],
        ),
        ("Augury", &["Gressor-Kul, the Apex"], 80, 135, &[Exile("Ulfred, the Afflicted"), Exile("Vasa, of the Death Akhara")]),
        ("Mausoleum", &["Ravaging Blightfiend"], 81, 112, &[]),
        ("Headland", &["Hask, the Fallen Son"], 80, 0, &[Delirium]),
    ]
};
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
        ended: started + seconds as i64,
        seconds,
        is_map: true,
        stays: vec![(started, started + seconds as i64)],
        ..Run::default()
    };
    let count = if first { 2 } else { SESSION.len() };
    for (i, (name, bosses, level, seconds, met)) in SESSION[SESSION.len() - count..].iter().rev().enumerate() {
        end -= if *seconds == 0 { 0 } else { *seconds as i64 + [150, 57, 41, 700, 90][i % 5] };
        let at = |i: usize| (*seconds).max(60) * (i as u32 + 1) / (met.len() as u32 + 1);
        let mut run = map(name, *level, end, *seconds);
        run.bosses = bosses;
        run.moments = met.iter().enumerate().map(|(i, what)| Moment { at: at(i), what: *what }).collect();
        run.deaths = met.contains(&Happened::Death) as u32;
        run.below = 65;
        runs.push(run);
    }
    if !first {
        for (days, count, usual) in BEFORE {
            // Every session has a break of some hours before the next one.
            let mut end = now - days * 86_400 - 5 * 3600;
            for i in 0..count {
                let seconds = usual * (60 + i * 37 % 90) / 100;
                end -= seconds as i64 + 90;
                let mut run = map(["Bluff", "Penitentiary", "Epitaph"][i as usize % 3], 81 - i % 5, end, seconds);
                run.deaths = (i % 23 == 7) as u32;
                let what = [Happened::Delirium, Happened::Ritual, Happened::Abyss, Happened::Wisp, Happened::Exile("Taua, the Ruthless")];
                run.moments = what.get(i as usize % 12).map(|what| Moment { at: 20, what: *what }).into_iter().collect();
                runs.push(run);
            }
        }
    }
    runs.sort_by_key(|run| run.started);
    let levels = [(89, 24), (90, 19), (91, 12), (92, 9), (93, 5), (94, 3)];
    let mut levels = levels.map(|(level, days)| Reached { level, at: now - days * 86_400 - 20 * 3600, who: 0 }).to_vec();
    levels.push(Reached { level: 95, at: now - 5 * 3600, who: 0 });
    let away = vec![(now - 3000, now - 2500)];
    if first {
        levels.clear();
    }
    maps.played =
        Played { runs, is_inside: true, inside_since: Some(now - 72), tells_deaths: true, levels, away, ..Played::default() }.into();
    if !first {
        let start = maps.played.session()[0].started;
        look(maps, start - 60, 2_891_637_000);
        look(maps, now - 250, 2_958_905_000);
    }
}

/// The map whose details are shown: the one in which the player has died.
pub(super) fn with_death(maps: &Maps) -> Option<i64> {
    maps.session().iter().rev().find(|run| run.deaths > 0).map(|run| run.started)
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
    let clock = |time: &str, note: &str, share: Option<f32>, is_running: bool| {
        let is_paused = !is_running && share.is_some();
        draw_clock(&Clock { time: time.into(), note: note.into(), share, is_running, is_paused }, height, theme)
    };
    let mut clocks: Vec<Picture> = vec![
        clock("4:04", "map 17  ·  usually 5:30", Some(0.74), true),
        clock("4:04", "map 17  ·  usually 5:30", Some(0.74), false),
        clock("0:48", "map 1", None, true),
        clock("0:00", "no map yet", None, false),
        clock("1:11:11", "map 117  ·  usually 12:17", Some(1.0), true),
        clock("0:00", "no log of the game", None, false),
        clock("7:08", "not a usual map", None, true),
    ];
    if !all {
        return columns(output, height, &[vec![cards.swap_remove(1)], vec![clocks.swap_remove(0)]]);
    }
    let second = cards.split_off(3);
    columns(output, height, &[cards, second, clocks]);
}
