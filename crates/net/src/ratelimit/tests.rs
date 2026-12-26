use super::*;
use std::time::Duration;

// Real trade2 search limits, December 2026.
const SEARCH: &str = "5:10:60,15:60:300,30:300:1800,600:21600:3600";

/// Four of them are for us, and one is for the others.
const FIVE: &str = "5:10:60";

/// Sends a request and gets its answer at once.
fn ask(gate: &mut RateGate, now: f64, limits: &str, states: &str) {
    let ticket = gate.on_sent(now);
    gate.on_response(ticket, now, limits, states, None);
}

/// The same with the limit of five, of which so many are used up.
fn ask_five(gate: &mut RateGate, now: f64, used: usize) {
    ask(gate, now, FIVE, &format!("{used}:10:0"));
}

/// How much is used up at a moment, for every rule.
fn used(gate: &RateGate, now: f64) -> Vec<usize> {
    let start = Instant::now();
    let instant = |seconds: f64| start + Duration::from_secs_f64(seconds);
    gate.usage(now, instant).iter().map(|u| u.used(instant(now))).collect()
}

#[test]
fn first_request_is_immediate() {
    assert_eq!(RateGate::default().next_allowed(100.0), Next::Now);
}

#[test]
fn waits_out_requests_made_by_other_programs() {
    let mut gate = RateGate::default();
    // 23 of 30 in 5 minutes: 1 is ours, 22 are not. 24 are allowed, so one more is fine.
    ask(&mut gate, 0.0, SEARCH, "1:10:0,1:60:0,23:300:0,78:21600:0");
    assert_eq!(gate.next_allowed(1.0), Next::Now);
    ask(&mut gate, 1.0, SEARCH, "2:10:0,2:60:0,24:300:0,79:21600:0");
    // Now it has to wait for its own first request or the foreign ones to expire.
    assert_eq!(gate.next_allowed(2.0), Next::At(301.0));
    assert_eq!(used(&gate, 2.0), [2, 2, 24, 79]);
    // What was counted once is forgotten by itself, without another request.
    let (start, seconds) = (Instant::now(), Duration::from_secs_f64);
    let usage = gate.usage(2.0, |t| start + seconds(t));
    let after = |t: f64| usage.iter().map(|u| u.used(start + seconds(t))).collect::<Vec<_>>();
    assert_eq!((after(10.5), after(400.0)), (vec![1, 2, 24, 79], vec![0, 0, 0, 79]));
}

#[test]
fn foreign_requests_keep_their_first_seen_time() {
    let mut gate = RateGate::default();
    ask(&mut gate, 0.0, "10:100:60", "8:100:0");
    ask(&mut gate, 50.0, "10:100:60", "9:100:0");
    // The seven were seen at 0, so they are gone at 101, not at 151.
    assert_eq!(gate.next_allowed(51.0), Next::At(101.0));
    // Another program has just sent two more.
    ask(&mut gate, 102.0, "10:100:60", "4:100:0");
    assert_eq!(used(&gate, 102.0), [4]);
}

#[test]
fn a_heavy_day_does_not_stop_the_program() {
    let mut gate = RateGate::default();
    ask(&mut gate, 0.0, "600:21600:3600", "481:21600:0");
    assert_eq!(gate.next_allowed(1.0), Next::Now);
    ask(&mut gate, 2.0, "600:21600:3600", "580:21600:0");
    assert!(matches!(gate.next_allowed(3.0), Next::At(at) if at > 3.0));
}

#[test]
fn long_run_never_exceeds_any_limit() {
    let limits = [(5u32, 10.0), (15, 60.0), (30, 300.0), (600, 21600.0)];
    let mut gate = RateGate::default();
    let mut sent: Vec<f64> = Vec::new();
    let mut now = 0.0;
    for _ in 0..700 {
        if let Next::At(at) = gate.next_allowed(now) {
            now = at;
        }
        assert_eq!(gate.next_allowed(now), Next::Now);
        sent.push(now);
        let count = |p: f64| sent.iter().filter(|t| **t > now - p).count();
        for (max, period) in limits {
            assert!((count(period) as u32) < max, "{max} per {period} s, t={now}");
        }
        let state: Vec<String> = limits.iter().map(|(_, p)| format!("{}:{p}:0", count(*p))).collect();
        ask(&mut gate, now, SEARCH, &state.join(","));
    }
}

#[test]
fn retry_after_and_active_penalty_block() {
    let mut gate = RateGate::default();
    let ticket = gate.on_sent(10.0);
    gate.on_response(ticket, 10.0, "", "", Some(60));
    assert_eq!((gate.next_allowed(11.0), gate.free(11.0)), (Next::At(71.0), 0));
    ask(&mut gate, 10.0, FIVE, "6:10:55");
    ask(&mut gate, 10.0, FIVE, "1:10:300");
    assert_eq!(gate.next_allowed(11.0), Next::At(311.0));
}

#[test]
fn a_shorter_pause_does_not_replace_a_longer_one() {
    let mut gate = RateGate::default();
    ask(&mut gate, 0.0, FIVE, "6:10:1800");
    let ticket = gate.on_sent(1.0);
    gate.on_response(ticket, 1.0, "", "", Some(60));
    assert_eq!(gate.next_allowed(1.0), Next::At(1801.0));
}

#[test]
fn requests_sent_before_the_limits_were_known_have_their_own_time() {
    let mut gate = RateGate::default();
    for second in 0..4 {
        ask(&mut gate, second as f64, "", "");
    }
    ask(&mut gate, 4.0, "5:300:60", "1:300:0");
    // One has to be forgotten before there is room for the fourth.
    assert_eq!(gate.next_allowed(4.0), Next::At(302.0));
}

#[test]
fn after_a_long_breakdown_of_trade_the_next_request_does_not_have_to_wait() {
    for is_lost in [false, true] {
        let mut gate = RateGate::default();
        ask(&mut gate, 0.0, SEARCH, "1:10:0,1:60:0,1:300:0,1:21600:0");
        // For three hours it answers without its numbers, or not at all, and the queue tries every minute.
        for minute in 1..180 {
            let now = minute as f64 * 60.0;
            assert_eq!(gate.next_allowed(now), Next::Now, "minute {minute}, lost: {is_lost}");
            let ticket = gate.on_sent(now);
            if is_lost {
                gate.on_lost(ticket, now + 30.0);
            } else {
                gate.on_response(ticket, now, "", "", None);
            }
        }
    }
}

#[test]
fn after_a_complaint_requests_are_sent_one_at_a_time() {
    let mut gate = RateGate::default();
    ask_five(&mut gate, 0.0, 1);
    let together = [gate.on_sent(1.0), gate.on_sent(1.0)];
    assert_eq!(gate.next_allowed(1.0), Next::Now);
    gate.on_response(together[0], 1.5, FIVE, "6:10:60", Some(60));
    gate.on_response(together[1], 1.5, FIVE, "6:10:60", Some(60));
    assert_eq!(gate.next_allowed(2.0), Next::At(62.5));
    let alone = gate.on_sent(70.0);
    assert_eq!(gate.next_allowed(70.0), Next::AfterAnswer);
    gate.on_response(alone, 70.5, FIVE, "1:10:0", None);
    assert_eq!(gate.next_allowed(70.5), Next::Now);
    // An hour later that is forgotten.
    ask_five(&mut gate, 3700.0, 1);
    gate.on_sent(3701.0);
    assert_eq!(gate.next_allowed(3701.0), Next::Now);
}

/// So many requests, and the last one is refused for ten minutes. Returns the moment when this is over.
fn refused_after(gate: &mut RateGate, start: f64, count: usize, limits: &str, states: impl Fn(usize) -> String) -> f64 {
    for n in 1..count {
        ask(gate, start + n as f64, limits, &states(n));
    }
    let now = start + count as f64;
    let ticket = gate.on_sent(now);
    gate.on_response(ticket, now, limits, &states(count), Some(600));
    now + 601.0
}

const THIRTY: &str = "30:300:1800";

#[test]
fn a_limit_that_the_server_does_not_tell_is_learned_and_slowly_forgotten() {
    let mut gate = RateGate::default();
    // It says that 30 are fine, and refuses the 21st.
    let end = refused_after(&mut gate, 0.0, 21, THIRTY, |n| format!("{n}:300:0"));
    assert_eq!(gate.next_allowed(30.0), Next::At(end));
    let free = |gate: &RateGate, hours: f64| gate.free(end + hours * 3600.0);
    assert_eq!([0.0, 1.0, 1.9, 4.0, 6.0, 50.0].map(|hours| free(&gate, hours)), [15, 15, 15, 19, 24, 24]);
    // Four hours later it is too much once more.
    let later = refused_after(&mut gate, 4.5 * 3600.0, 19, THIRTY, |n| format!("{n}:300:0"));
    assert_eq!(gate.free(later), 14);
    // The one for six hours stays as it is told.
    let mut gate = RateGate::default();
    let end = refused_after(&mut gate, 0.0, 21, "30:300:1800,600:21600:3600", |n| format!("{n}:300:0,{n}:21600:0"));
    assert_eq!((gate.free(end), gate.room(end, 21600.0, 580 - 21).last()), (15, Some(end)));
}

#[test]
fn a_complaint_about_a_limit_that_is_told_teaches_nothing() {
    for states in ["30:300:600", "31:300:600"] {
        let mut gate = RateGate::default();
        let end = refused_after(&mut gate, 0.0, 5, THIRTY, |n| if n < 5 { format!("{n}:300:0") } else { states.into() });
        assert_eq!(gate.free(end), 24, "others have used it up");
    }
}

/// The program may be started again while the address is still blocked. If the server tells how much was used by then,
/// that is worth knowing.
#[test]
fn the_first_request_of_all_is_not_to_blame() {
    for (used, left) in [(1, 24), (22, 16)] {
        let mut gate = RateGate::default();
        let end = refused_after(&mut gate, 0.0, 1, THIRTY, |_| format!("{used}:300:600"));
        assert_eq!(gate.free(end), left);
    }
}

#[test]
fn the_server_may_say_which_limit_it_complains_about() {
    let mut gate = RateGate::default();
    let states = |n| format!("{n}:60:{},{n}:300:0", if n < 13 { 0 } else { 600 });
    let end = refused_after(&mut gate, 0.0, 13, "15:60:300,30:300:1800", states);
    assert_eq!(gate.free(end), 9);
    assert_eq!(gate.room(end, 300.0, 24).last(), Some(end), "the longer one is not to blame");
}

/// It may come because of a browser. And however little is left, whoever waits for a few searches at once gets them.
#[test]
fn a_complaint_takes_away_no_more_than_half_and_never_everything() {
    let (mut gate, mut start) = (RateGate::default(), 0.0);
    ask(&mut gate, start, THIRTY, "1:300:0");
    for left in [12, 6, 3, 1, 1] {
        start = refused_after(&mut gate, start + 1.0, 1, "", |_| String::new());
        assert_eq!((gate.free(start), gate.next_allowed(start)), (left, Next::Now));
        ask(&mut gate, start, THIRTY, "1:300:0");
        assert!(gate.room(start, 300.0, 4).last().is_some_and(|at| at <= start + 301.0));
    }
    assert_eq!(gate.next_allowed(start + 1.0), Next::At(start + 301.0));
}

#[test]
fn requests_that_are_refused_together_are_one_complaint() {
    let mut gate = RateGate::default();
    (1..21).for_each(|n| ask(&mut gate, n as f64, THIRTY, &format!("{n}:300:0")));
    let together = [(); 3].map(|_| gate.on_sent(21.0));
    for (n, ticket) in together.into_iter().enumerate() {
        gate.on_response(ticket, 22.0, THIRTY, &format!("{}:300:0", 21 + n), Some(600));
    }
    assert_eq!(gate.free(700.0), 15);
}

#[test]
fn undelivered_requests_do_not_count() {
    let mut gate = RateGate::default();
    ask(&mut gate, 0.0, "3:10:60", "1:10:0");
    let ticket = gate.on_sent(1.0);
    assert_eq!(gate.next_allowed(1.0), Next::AfterAnswer);
    gate.on_not_delivered(ticket);
    assert_eq!(gate.next_allowed(1.0), Next::Now);
}

#[test]
fn malformed_headers_are_ignored() {
    let mut gate = RateGate::default();
    ask(&mut gate, 0.0, "abc,1:2", ":::");
    assert_eq!(gate.next_allowed(5.0), Next::Now);
}

/// Whoever is not in a hurry leaves a few requests of the long limits free, so nobody else has to wait for those.
#[test]
fn room_in_the_long_limits_saves_the_next_one_from_waiting_for_minutes() {
    let limits = [10.0, 60.0, 300.0, 21600.0];
    let (mut gate, mut sent, mut now) = (RateGate::default(), Vec::new(), 0.0);
    while now < 900.0 {
        let room = gate.room(now, 300.0, 4).last().unwrap();
        match gate.next_allowed(now) {
            Next::At(at) => {
                assert!(at - now < 61.5, "{at} instead of {now}");
                now = at;
            }
            _ if room > now => now = room,
            _ => {
                sent.push(now);
                let state = limits.map(|p| format!("{}:{p}:0", sent.iter().filter(|t| **t > now - p).count()));
                ask(&mut gate, now, SEARCH, &state.join(","));
            }
        }
    }
    assert_eq!(sent.len(), 3 * 21);
}

#[test]
fn every_limit_tells_when_it_has_room() {
    let mut gate = RateGate::default();
    let room = |gate: &RateGate, now: f64, period: f64| gate.room(now, period, 4).collect::<Vec<_>>();
    assert_eq!(room(&gate, 5.0, 0.0), [5.0; 4], "nobody knows of a limit yet");
    const LIMITS: &str = "5:10:60,10:300:60";
    for (now, states) in [(0.0, "1:10:0,1:300:0"), (6.0, "2:10:0,2:300:0"), (7.0, "3:10:0,6:300:0")] {
        ask(&mut gate, now, LIMITS, states); // the last time others have made three
    }
    assert_eq!(room(&gate, 8.0, 0.0), [8.0, 11.0, 301.0, 307.0]);
    assert_eq!(room(&gate, 8.0, 300.0), [8.0, 8.0, 301.0, 307.0]);
    assert_eq!(room(&gate, 8.0, 301.0), [8.0; 4]);
    // One on its way may be counted at any moment, and a complaint stops everything.
    gate.on_sent(8.0);
    assert_eq!(room(&gate, 9.0, 0.0), [11.0, 301.0, 307.0, 308.0]);
    gate.block(400.0);
    assert_eq!(room(&gate, 9.0, 0.0), [400.0; 4]);
    // Less than four cannot be free in this one, so it has to be empty.
    let mut gate = RateGate::default();
    ask(&mut gate, 0.0, "3:10:60", "1:10:0");
    assert_eq!(room(&gate, 1.0, 0.0), [1.0, 11.0, 11.0, 11.0]);
}

// ---------- several at once ----------

#[test]
fn as_long_as_the_limits_are_unknown_one_finds_out_for_all() {
    let mut gate = RateGate::default();
    assert_eq!(gate.free(0.0), 1);
    let ticket = gate.on_sent(0.0);
    assert_eq!((gate.next_allowed(0.5), gate.free(0.5)), (Next::AfterAnswer, 0));
    gate.on_response(ticket, 0.6, FIVE, "1:10:0", None);
    assert_eq!((gate.free(0.6), gate.load(0.6)), (3, 0.25));
    for _ in 0..3 {
        assert_eq!(gate.next_allowed(0.6), Next::Now);
        gate.on_sent(0.6);
    }
    assert_eq!((gate.next_allowed(0.7), gate.free(0.7), gate.load(0.7)), (Next::AfterAnswer, 0, 1.0));

    // One that gets lost has found out nothing. The next one waits, or all of them might get lost.
    let mut gate = RateGate::default();
    let ticket = gate.on_sent(0.0);
    gate.on_lost(ticket, 3.0);
    assert_eq!(gate.next_allowed(4.0), Next::At(14.0));
}

#[test]
fn when_the_numbers_are_old_one_finds_out_for_all() {
    let mut gate = RateGate::default();
    let ticket = gate.on_sent(0.0);
    // The number may be as old as the request, although its answer is new.
    gate.on_response(ticket, 8.0, FIVE, "1:10:0", None);
    let ticket = gate.on_sent(9.0);
    assert_eq!(gate.next_allowed(9.5), Next::Now);
    assert_eq!(gate.next_allowed(10.5), Next::AfterAnswer);
    gate.on_response(ticket, 10.6, FIVE, "2:10:0", None);
    assert_eq!(gate.next_allowed(10.7), Next::Now);
}

#[test]
fn a_request_on_its_way_counts_however_long_it_takes() {
    let mut gate = RateGate::default();
    ask_five(&mut gate, 0.0, 1);
    gate.on_sent(1.0);
    for (now, used) in [(8.0, 2), (8.5, 3), (9.0, 4)] {
        ask_five(&mut gate, now, used);
    }
    // Trade may count it right now, so it does not matter that it was sent 11 s ago.
    assert_eq!(gate.next_allowed(12.5), Next::AfterAnswer);

    // It may have been counted just before it was answered, and that is when its time begins.
    let mut gate = RateGate::default();
    let slow = gate.on_sent(1.0);
    gate.on_response(slow, 8.0, FIVE, "1:10:0", None);
    for (now, used) in [(8.5, 2), (9.0, 3), (9.5, 4)] {
        ask_five(&mut gate, now, used);
    }
    assert_eq!(gate.next_allowed(12.5), Next::At(18.0));
}

#[test]
fn answers_may_come_in_another_order_than_the_requests_were_counted() {
    let mut gate = RateGate::default();
    ask_five(&mut gate, 0.0, 1);
    let [first, second, third] = [1.0; 3].map(|now| gate.on_sent(now));
    // The first one is the second of the four, and somebody else has made the third.
    gate.on_response(second, 1.5, FIVE, "4:10:0", None);
    gate.on_response(first, 1.6, FIVE, "2:10:0", None);
    gate.on_not_delivered(third);
    assert_eq!((used(&gate, 2.0), gate.next_allowed(2.0)), (vec![4], Next::At(11.0)));

    // One that is on its way may be missing in the number, so another one is not taken for it.
    let mut gate = RateGate::default();
    ask_five(&mut gate, 0.0, 1);
    let [first, second] = [1.0; 2].map(|now| gate.on_sent(now));
    gate.on_response(second, 1.5, FIVE, "3:10:0", None);
    gate.on_not_delivered(first);
    assert_eq!(used(&gate, 2.0), [3]);

    // Nor is it taken for one that trade has just forgotten.
    let mut gate = RateGate::default();
    ask_five(&mut gate, 0.0, 1);
    ask_five(&mut gate, 10.5, 2);
    assert_eq!(used(&gate, 10.5), [2]);
}

#[test]
fn foreign_requests_are_gone_only_when_a_number_tells_so() {
    let mut gate = RateGate::default();
    for (now, used) in [(0.0, 2), (5.0, 3), (5.5, 4)] {
        ask_five(&mut gate, now, used);
    }
    // The one of the others was seen at 0. But whoever has made it may have made another one since then.
    assert_eq!(gate.next_allowed(11.5), Next::Now);
    gate.on_sent(11.5);
    assert_eq!(gate.next_allowed(11.6), Next::AfterAnswer);
}

#[test]
fn a_lost_request_may_have_been_counted() {
    let mut gate = RateGate::default();
    ask_five(&mut gate, 0.0, 1);
    let lost = gate.on_sent(1.0);
    gate.on_lost(lost, 6.0);
    for (now, used) in [(6.5, 2), (7.0, 3), (11.2, 3)] {
        ask_five(&mut gate, now, used);
    }
    assert_eq!(gate.next_allowed(12.5), Next::At(17.0));

    // What was left for the others may be used up by those that got lost.
    let mut gate = RateGate::default();
    ask_five(&mut gate, 0.0, 1);
    let lost = gate.on_sent(1.0);
    gate.on_lost(lost, 2.0);
    assert_eq!((gate.next_allowed(5.0), gate.next_allowed(10.5)), (Next::Now, Next::At(13.0)));
}

#[test]
fn every_request_has_its_own_fate() {
    let mut gate = RateGate::default();
    ask_five(&mut gate, 0.0, 1);
    let [first, second, third] = [1.0, 2.0, 3.0].map(|now| gate.on_sent(now));
    gate.on_not_delivered(second);
    gate.on_response(third, 5.0, FIVE, "2:10:0", None);
    assert_eq!(used(&gate, 5.0), [3]);
    gate.on_not_delivered(first);
    assert_eq!((used(&gate, 5.0), gate.next_allowed(17.0)), (vec![2], Next::Now));
}
