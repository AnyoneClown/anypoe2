//! A made-up game answers here, and a made-up hand moves the cursor over its inventory.

use super::*;
use crate::answers::Answer;
use crate::copying::{Copying, Outcome};
use crate::layout::{Container, Tabs};
use crate::testing::{of, waystone, FULL_HD};
use crate::{Known, Marks};
use item::{good, Class};
use settings::StashTab;

const COLUMNS: i32 = 12;
const ROWS: i32 = 5;

fn cells() -> Cells {
    Cells::of(FULL_HD, [Tab::new(StashTab::Waystones, false)].into_iter())
}

/// The point at this part of the width of a cell in the inventory, and in the middle of its height.
fn at(column: f32, row: i32) -> Point {
    let whole = of(FULL_HD, StashTab::Off).grid(Container::Inventory).unwrap().whole();
    let side = whole.width as f32 / COLUMNS as f32;
    (whole.left + (column * side) as i32, whole.top + ((row as f32 + 0.5) * side) as i32)
}

fn cell((x, y): Point) -> (i32, i32) {
    match of(FULL_HD, StashTab::Off).target(x, y) {
        Target::Cell(Container::Inventory, cell) => cell,
        other => panic!("not in the inventory: {other:?}"),
    }
}

/// What was put into which cell, in this order.
type Put = Vec<((i32, i32), Item)>;

/// How the game behaves.
#[derive(Clone, Copy, Debug)]
struct Game {
    /// The milliseconds of a frame.
    frame: u64,
    /// It answers a key before it looks where the cursor is now.
    is_behind: bool,
    /// Once in so many frames it stops for so long.
    stops: Option<(u64, u64)>,
}

const QUICK: Game = Game { frame: 8, is_behind: false, stops: None };

/// Holds the hotkey and goes through the rows, one after another in both directions, with this many cells in a second.
/// Returns how many presses it took and what was put where.
fn go(game: Game, speed: f32, item_in: impl Fn((i32, i32)) -> Option<Item>) -> (usize, Put) {
    let (cells, start) = (cells(), Instant::now());
    let row_takes = (COLUMNS as f32 / speed * 1000.0) as u64;
    let ends = row_takes * ROWS as u64;
    let cursor = |ms: u64| {
        let ms = ms.min(ends - 1);
        let (row, part) = ((ms / row_takes) as i32, (ms % row_takes) as f32 / row_takes as f32 * COLUMNS as f32);
        at(if row % 2 == 0 { part } else { COLUMNS as f32 - 0.01 - part }, row)
    };
    let time = |ms: u64| start + Duration::from_millis(ms);
    let mut sweep = Sweep::begin(cursor(0), start);
    let (mut presses, mut answers, mut put) = (vec![0], Vec::new(), Vec::new());
    let (mut hovered, mut frames, mut next_frame, mut next_tick, mut busy, mut count, mut is_first) =
        (cell(cursor(0)), 0, 5, 16, 15, 1, true);
    for ms in 0..ends + 1000 {
        if ms == next_frame {
            let under = cell(cursor(ms));
            let copied = if game.is_behind { hovered } else { under };
            answers.extend(presses.drain(..).filter_map(|_: u64| item_in(copied)));
            hovered = under;
            frames += 1;
            let stop = game.stops.filter(|(every, _)| frames % every == 0).map_or(0, |(_, stop)| stop);
            next_frame = ms + game.frame + stop;
        }
        if ms < busy || answers.is_empty() && ms < next_tick {
            continue;
        }
        if ms >= next_tick {
            next_tick = ms + 16;
        }
        for item in answers.drain(..) {
            if std::mem::take(&mut is_first) {
                sweep.skip(item);
                put.push((cell(cursor(0)), item));
            } else if let Some(point) = sweep.answer(item, cursor(ms), time(ms), &cells) {
                put.push((cell(point), item));
            }
        }
        if ms > ends {
            sweep.release();
        }
        match sweep.step(cursor(ms), true, time(ms), &cells) {
            Step::Press => {
                is_first = false;
                presses.push(ms);
                (count, busy) = (count + 1, ms + 15);
            }
            Step::Wait | Step::Listen => {}
            Step::End => return (count, put),
        }
    }
    panic!("it has not ended");
}

/// Another waystone in every cell.
fn full((column, row): (i32, i32)) -> Option<Item> {
    Some(Item::Known(waystone((row * COLUMNS + column) as u64)))
}

/// The same with a gap here and there.
fn with_gaps(cell: (i32, i32)) -> Option<Item> {
    full(cell).filter(|_| (cell.0 * 7 + cell.1 * 5) % 4 != 0)
}

fn wrong(put: &[((i32, i32), Item)]) -> usize {
    put.iter().filter(|(cell, item)| full(*cell) != Some(*item)).count()
}

#[test]
fn every_item_on_the_way_is_copied_once() {
    for frame in [7, 16, 33] {
        for is_behind in [false, true] {
            let game = Game { frame, is_behind, ..QUICK };
            // Eight cells in a second: a row of the inventory takes one and a half.
            for speed in [3.0, 5.0, 8.0] {
                let (presses, put) = go(game, speed, full);
                assert_eq!((put.len(), wrong(&put)), (60, 0), "{game:?} {speed}");
                // An item is asked twice only where the game is a whole slow frame behind.
                assert!(presses < if frame > 30 && is_behind { 90 } else { 70 }, "{presses} {game:?} {speed}");
                let (_, put) = go(game, speed, with_gaps);
                assert_eq!(wrong(&put), 0, "{game:?} {speed}");
                assert!(put.len() >= if frame > 30 && is_behind { 40 } else { 45 }, "{} {game:?} {speed}", put.len());
            }
        }
    }
}

#[test]
fn a_price_is_never_put_over_another_item() {
    for frame in [7, 16, 33, 60] {
        for is_behind in [false, true] {
            // In a hurry, and the game stops again and again. Some items are missed then.
            for stops in [None, Some((40, 200)), Some((13, 130)), Some((9, 90)), Some((70, 700))] {
                for speed in [3.0, 5.0, 8.0, 11.0, 14.0, 17.0, 25.0, 40.0] {
                    let game = Game { frame, is_behind, stops };
                    assert_eq!(wrong(&go(game, speed, full).1), 0, "{game:?} {speed}");
                    assert_eq!(wrong(&go(game, speed, with_gaps).1), 0, "{game:?} {speed}");
                }
            }
        }
    }
}

#[test]
fn items_that_read_the_same_are_all_found() {
    let plain = Item::Known(waystone(1));
    let (_, put) = go(QUICK, 5.0, |_| Some(plain));
    assert_eq!(put.len(), 60);
}

/// Plays the hand and the clipboard step by step.
struct Play {
    sweep: Sweep,
    cells: Cells,
    start: Instant,
}

impl Play {
    /// The first press was at the first cell, and has been answered.
    fn new() -> Self {
        let start = Instant::now();
        let mut sweep = Sweep::begin(at(0.8, 0), start);
        sweep.skip(Item::Known(waystone(0)));
        Self { sweep, cells: cells(), start }
    }

    fn step(&mut self, ms: u64, cursor: Point) -> Step {
        self.sweep.step(cursor, self.cells.may_hold(cursor), self.start + Duration::from_millis(ms), &self.cells)
    }

    fn answer(&mut self, ms: u64, cursor: Point, item: Item) -> Option<Point> {
        self.sweep.answer(item, cursor, self.start + Duration::from_millis(ms), &self.cells)
    }
}

#[test]
fn a_short_press_is_about_one_item() {
    let mut play = Play::new();
    let next = at(1.2, 0);
    for ms in [40, 80, 120, 149] {
        assert_eq!(play.step(ms, next), Step::Wait);
    }
    play.sweep.release();
    assert_eq!(play.step(150, next), Step::End);
}

#[test]
fn the_last_answer_is_waited_for_after_the_release() {
    let (mut play, next) = (Play::new(), at(1.2, 0));
    assert_eq!((play.step(170, next), play.step(200, next)), (Step::Wait, Step::Press));
    play.sweep.release();
    assert_eq!(play.step(216, next), Step::Wait);
    assert_eq!(play.answer(230, next, Item::Known(waystone(1))), Some(next));
    assert_eq!(play.step(230, next), Step::End);

    // Nothing lies there, so the player gets the clipboard back soon.
    let mut play = Play::new();
    assert_eq!((play.step(170, next), play.step(200, next)), (Step::Wait, Step::Press));
    play.sweep.release();
    assert_eq!((play.step(259, next), play.step(260, next)), (Step::Wait, Step::Listen));
    assert_eq!((play.step(699, next), play.step(700, next)), (Step::Listen, Step::End));
}

#[test]
fn a_busy_game_may_answer_the_last_press_after_the_release() {
    let next = at(1.2, 0);
    let released = || {
        let mut play = Play::new();
        assert_eq!((play.step(170, next), play.step(200, next)), (Step::Wait, Step::Press));
        play.sweep.release();
        assert_eq!(play.step(300, next), Step::Listen);
        play
    };
    let mut play = released();
    assert!(play.sweep.is_waiting());
    assert_eq!(play.answer(450, next, Item::Known(waystone(1))), Some(next));
    assert_eq!(play.step(450, next), Step::End);

    // The cursor has gone on, so nobody knows what this is about.
    let (mut play, later) = (released(), at(2.5, 0));
    assert_eq!(play.step(400, later), Step::Listen);
    assert_eq!(play.answer(450, later, Item::Known(waystone(1))), None);
    assert_eq!(play.step(450, later), Step::End);
}

#[test]
fn the_next_press_does_not_get_the_answer_to_the_last_one() {
    let (mut play, empty, next) = (Play::new(), at(1.2, 0), at(5.5, 0));
    assert_eq!((play.step(170, empty), play.step(200, empty)), (Step::Wait, Step::Press));
    play.sweep.release();
    assert_eq!(play.step(300, empty), Step::Listen);
    let time = |ms: u64| play.start + Duration::from_millis(ms);
    let answer = |number, id, ms| Answer { number, item: Item::Known(waystone(id)), at: time(ms) };
    // The hotkey is pressed again while the answer to the last press may still come.
    let pressed = || {
        let mut copying = Copying::default();
        let (point, at) = play.sweep.unanswered().unwrap();
        copying.press(point, at);
        copying.press(next, time(500));
        copying
    };
    // The game was busy and answers both.
    let mut copying = pressed();
    copying.answer(answer(1, 1, 510));
    assert!(copying.is_waiting());
    copying.answer(answer(2, 2, 520));
    assert_eq!(copying.finish().unwrap().last, (next, Outcome::Unclear));
    // Nothing lay under the last press, so there is only one answer.
    let mut copying = pressed();
    copying.answer(answer(1, 2, 515));
    assert_eq!(copying.patience(), Duration::from_millis(250));
    let copied = copying.finish().unwrap();
    assert_eq!((copied.earlier.len(), copied.last), (0, (next, Outcome::Item(Item::Known(waystone(2))))));

    // The first press is not told twice: whoever has made it waits for its answer.
    let mut sweep = Sweep::begin(empty, play.start);
    sweep.release();
    assert_eq!((sweep.is_waiting(), sweep.unanswered()), (true, None));
    assert_eq!(sweep.step(empty, true, time(60), &play.cells), Step::End);
}

#[test]
fn a_hold_that_begins_over_the_panel_goes_on_over_the_items() {
    let (start, cells) = (Instant::now(), cells());
    let time = |ms: u64| start + Duration::from_millis(ms);
    let (panel, first, item) = ((900, 700), at(0.8, 0), Item::Known(waystone(0)));
    let mut sweep = Sweep::beside(panel, start);
    assert!(!sweep.is_waiting(), "nothing was pressed, so what comes to the clipboard is none of our business");
    assert_eq!((sweep.step(panel, false, time(170), &cells), sweep.step(first, true, time(200), &cells)), (Step::Wait, Step::Wait));
    // The game has not told anything yet, so the first item is asked twice to be sure.
    assert_eq!(sweep.step(first, true, time(216), &cells), Step::Press);
    assert_eq!(sweep.answer(item, first, time(230), &cells), None);
    assert_eq!(sweep.step(first, true, time(230), &cells), Step::Press);
    assert_eq!(sweep.answer(item, first, time(245), &cells), Some(first));

    let mut sweep = Sweep::beside(panel, start);
    sweep.release();
    assert_eq!(sweep.step(panel, false, time(16), &cells), Step::End);
}

#[test]
fn a_cursor_at_rest_asks_for_nothing_twice() {
    let mut play = Play::new();
    let (empty, beside) = (at(3.5, 0), at(3.8, 0));
    assert_eq!((play.step(170, empty), play.step(200, empty)), (Step::Wait, Step::Press));
    for ms in 0..200 {
        assert_eq!(play.step(210 + ms * 16, if ms % 2 == 0 { empty } else { beside }), Step::Wait, "nothing lies there");
    }
    for ms in 0..200 {
        assert_eq!(play.step(3500 + ms * 16, at(0.2, 0)), Step::Wait, "this one has its price already");
    }
    // The game may have missed the key, so another visit counts again.
    assert_eq!((play.step(7000, empty), play.step(7030, empty)), (Step::Wait, Step::Press));
}

#[test]
fn what_is_uncertain_is_asked_again() {
    let (first, second) = (Item::Known(waystone(0)), Item::Known(waystone(1)));
    let (mut play, next) = (Play::new(), at(1.2, 0));
    assert_eq!((play.step(170, next), play.step(200, next)), (Step::Wait, Step::Press));
    // The game has not noticed yet that the cursor is over another item.
    assert_eq!(play.answer(215, next, first), None);
    assert_eq!(play.step(215, next), Step::Press);
    assert_eq!(play.answer(230, next, second), Some(next));

    // The cursor has left the item before the answer, so it may be about either of the two.
    let later = at(2.5, 0);
    let mut play = Play::new();
    assert_eq!((play.step(170, next), play.step(200, next)), (Step::Wait, Step::Press));
    assert_eq!(play.answer(215, later, second), None);
    assert_eq!((play.step(215, later), play.step(240, later)), (Step::Wait, Step::Press));
    assert_eq!(play.answer(255, later, second), None);
    assert_eq!(play.step(255, later), Step::Press);
    assert_eq!(play.answer(270, later, Item::Known(waystone(2))), Some(later));

    // It has come over an item that was not copied, and the answer may be about that one.
    let mut play = Play::new();
    assert_eq!((play.step(170, next), play.step(186, later), play.step(216, later)), (Step::Wait, Step::Wait, Step::Press));
    assert_eq!((play.answer(231, later, second), play.step(231, later)), (None, Step::Press));
    assert_eq!(play.answer(246, later, Item::Known(waystone(2))), Some(later));

    // Another program holds the clipboard all the time, and the player does not move on.
    let mut play = Play::new();
    let mut presses = 0;
    for ms in (170..3000).step_by(16) {
        if play.step(ms, next) == Step::Press {
            presses += 1;
            assert_eq!(play.answer(ms + 5, next, Item::Unread), None);
        }
    }
    assert_eq!(presses, TRIES);
}

#[test]
fn two_answers_at_once_belong_to_nobody() {
    let (mut play, empty, next) = (Play::new(), at(1.2, 0), at(2.5, 0));
    assert_eq!((play.step(170, empty), play.step(200, empty)), (Step::Wait, Step::Press));
    // The game has stopped, and answers both when it goes on.
    assert_eq!((play.step(230, next), play.step(320, next)), (Step::Wait, Step::Press));
    for ms in [335, 336] {
        assert_eq!((play.answer(ms, next, Item::Known(waystone(1))), play.step(ms, next)), (None, Step::Wait));
    }
    assert_eq!(play.step(350, next), Step::Press);
    assert_eq!(play.answer(365, next, Item::Known(waystone(2))), Some(next));
}

#[test]
fn nothing_is_copied_in_the_world() {
    let mut play = Play::new();
    let middle = (FULL_HD.width / 2, FULL_HD.height / 2);
    assert_eq!((play.step(170, middle), play.step(400, middle)), (Step::Wait, Step::Wait));
}

/// The cursor goes along twelve stacks in the ninth row of this tab, with this many cells in a second. Returns how many of
/// them have their price in the end.
fn swept(chosen: StashTab, real: StashTab, speed: f32, is_tablet_priced: bool) -> usize {
    let tabs = Tabs { waystones: Tab::new(StashTab::Waystones, false), tablets: Tab::new(chosen, false), shop: false };
    let omens = ["omen-of-whittling", "omen-of-chance"].map(|omen| good::all().iter().position(|good| good.trade == omen));
    let stack = |id| Item::Known(Known { class: Class::Good, is_distinct: false, good: omens[id as usize % 2], ..waystone(id) });
    let layout = Layout::of(FULL_HD, Tab::new(real, false));
    let grid = layout.grid(Container::Stash).unwrap();
    let (whole, side) = (grid.whole(), grid.whole().width as f32 / grid.size().0 as f32);
    let at = |column: f32, row: f32| (whole.left + (column * side) as i32, whole.top + (row * side) as i32);
    let cursor = |ms: u64| at(0.5 + ms as f32 * speed / 1000.0, 8.5);
    let (start, mut marks) = (Instant::now(), Marks::default());
    let time = |ms: u64| start + Duration::from_millis(ms);
    if is_tablet_priced {
        marks.answer_at(FULL_HD, &tabs, at(0.5, 2.5), Item::Known(Known { class: Class::Tablet, ..waystone(99) }));
    }
    let mut sweep = Sweep::begin(cursor(0), start);
    sweep.skip(stack(0));
    marks.answer_at(FULL_HD, &tabs, cursor(0), stack(0));
    let mut pressed = None;
    for ms in 0..(11400.0 / speed) as u64 {
        let point = cursor(ms);
        if let Some((_, item)) = pressed.take_if(|(at, _)| *at == ms) {
            if let Some(point) = sweep.answer(item, point, time(ms), &marks.cells(FULL_HD, &tabs)) {
                marks.sweep_at(FULL_HD, &tabs, point, item);
            }
        }
        if ms % 10 == 0 && sweep.step(point, true, time(ms), &marks.cells(FULL_HD, &tabs)) == Step::Press {
            pressed = Some((ms + 16, stack(((point.0 - whole.left) as f32 / side) as u64)));
        }
    }
    (0..12).filter(|id| marks.stack_at(FULL_HD, at(*id as f32 + 0.5, 8.5)).is_some_and(|(_, shown)| shown == *id)).count()
}

#[test]
fn a_row_of_a_normal_tab_is_swept_as_quickly_by_somebody_with_a_quad_tab() {
    for speed in [4.0, 8.0] {
        let [normal, quad] = [StashTab::Normal, StashTab::Quad].map(|chosen| swept(chosen, StashTab::Normal, speed, false));
        assert!(quad == normal && quad > 10, "{speed} cells a second: {quad} of 12 prices instead of {normal}");
    }
}

#[test]
fn every_stack_of_a_quad_tab_gets_its_price_once_a_tablet_has_one() {
    for speed in [2.0, 4.0] {
        assert_eq!(swept(StashTab::Quad, StashTab::Quad, speed, true), 12, "{speed} cells a second");
    }
}

#[test]
fn stacks_without_cells_are_told_apart_by_their_distance() {
    let mut play = Play::new();
    play.cells = Cells::of(FULL_HD, [Tab::GOODS].into_iter());
    let (stack, same, next) = ((120, 300), (155, 300), (175, 300));
    assert_eq!((play.step(170, stack), play.step(200, stack)), (Step::Wait, Step::Press));
    assert_eq!((play.answer(215, stack, Item::Other), play.step(215, stack)), (None, Step::Press), "it is far from the first press");
    assert_eq!(play.answer(230, stack, Item::Known(waystone(1))), Some(stack));
    assert_eq!((play.step(240, same), play.step(270, same)), (Step::Wait, Step::Wait));
    assert_eq!((play.step(286, next), play.step(316, next)), (Step::Wait, Step::Press));
    assert_eq!(play.answer(331, next, Item::Known(waystone(2))), Some(next));
}
