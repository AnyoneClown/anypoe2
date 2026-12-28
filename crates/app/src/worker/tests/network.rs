//! The leagues, the pictures and the addresses the requests are sent from.

use super::*;
use crate::Trouble;

#[test]
fn new_proxies_help_at_once() {
    let until = Instant::now() + Duration::from_secs(100);
    let mut w = worker(vec![TradeError::Limited(until)], &["A"]);
    assert_eq!(w.drain(), Some(until));
    let proxies = vec!["http://10.0.0.1:80".to_string()];
    let settings = Settings { proxies: proxies.clone(), ..w.shared.lock().settings.clone() };
    w.shared.lock().apply_settings(settings);
    assert_eq!(w.drain(), None);
    assert_eq!((w.statuses(), &w.market.proxies, w.market.checks), (vec![Status::Done], &proxies, 0));
    w.shared.lock().check_proxies();
    w.drain();
    assert_eq!(w.market.checks, 1);
}

#[test]
fn everything_that_waits_goes_on_when_an_address_starts_working() {
    let until = Instant::now() + Duration::from_secs(1800);
    let mut w = worker(vec![TradeError::Limited(until)], &["A"]);
    w.market.no_rates = true;
    w.market.works = vec![false];
    w.market.leagues = [Err(TradeError::Refused("trade answered 403".into()))].into();
    w.leagues.at = Some(Instant::now());
    assert!(w.drain().is_some());
    assert_eq!((w.statuses(), w.shared.lock().leagues.len()), (vec![Status::Pending], 0));

    // This is what a check does when it ends.
    (w.market.no_rates, w.market.works) = (false, vec![true]);
    w.market.leagues.clear();
    w.shared.tell(News::Network);
    w.drain();
    assert_eq!((w.statuses(), w.shared.lock().leagues.len()), (vec![Status::Done], 1));
    assert!(w.shared.lock().rates.as_ref().unwrap().is_complete());

    // The same is true for a proxy the player adds, or a check the player asks for.
    w.market.leagues = [Err(TradeError::Refused("trade answered 403".into()))].into();
    w.leagues.at = Some(Instant::now());
    assert!(w.drain().is_some());
    w.market.leagues.clear();
    w.shared.lock().check_proxies();
    w.drain();
    assert!(!w.leagues.has_failed());

    // Trade refuses the own connection, which counts as working, and then a list brings a proxy.
    w.market.leagues = [Err(TradeError::Refused("trade answered 403".into()))].into();
    w.leagues.at = Some(Instant::now());
    assert!(w.drain().is_some());
    w.market.leagues.clear();
    for (works, waits) in [(vec![true, false], true), (vec![true, true], false)] {
        w.market.works = works;
        w.shared.tell(News::Network);
        w.drain();
        assert_eq!(w.leagues.has_failed(), waits);
    }
}

#[test]
fn pictures_are_loaded_until_there_are_all_of_them() {
    let mut w = worker(vec![], &[]);
    assert_eq!(w.drain(), None); // without a connection nothing is even tried
    w.market.icons = true;
    assert!(matches!(w.next(), Ok(Task::Icons(_))));
    for expected in [20, 120, 600, 600] {
        w.shared.tell(News::Pictures(false));
        let wait = w.drain().unwrap() - Instant::now();
        assert_eq!(wait.as_secs() + 1, expected);
    }
    w.shared.tell(News::Pictures(true));
    assert_eq!(w.drain(), None);
    // A failure long after that is the first one again.
    w.shared.tell(News::Pictures(false));
    assert_eq!(seconds(w.drain()), 20);

    let mut w = worker(vec![], &["A"]);
    w.market.icons = true;
    assert!(matches!(w.next(), Ok(Task::Icons(_))), "they do not wait until everything is priced");
}

#[test]
fn a_new_picture_does_not_wait_for_those_that_never_come() {
    let mut w = worker(vec![], &[]);
    w.market.icons = true;
    assert!(matches!(w.next(), Ok(Task::Icons(_))));
    (0..3).for_each(|_| w.shared.tell(News::Pictures(false)));
    assert_eq!(seconds(w.drain()), 600);
    let asked = |w: &Worker<Script>| w.market.pictures.borrow().len();
    let before = asked(&w);
    assert!(w.shared.lock().add(item::testing::BOOTS));
    assert_eq!((seconds(w.drain()), asked(&w)), (20, before), "whoever adds many while nothing loads does not ask for each of them");
    w.icons_failed = w.icons_failed.map(|at| at - Duration::from_secs(20));
    assert_eq!((w.drain(), asked(&w)), (None, before + 1));
}

#[test]
fn saved_league_is_used_while_the_list_does_not_load() {
    let mut w = worker(vec![], &["A"]);
    w.leagues.at = Some(Instant::now());
    w.market.leagues = [Err(TradeError::Temporary("no connection".into()))].into();
    assert!(w.drain().is_some_and(|at| at > Instant::now() + Duration::from_secs(20)));
    assert_eq!(w.statuses(), [Status::Done]);
    assert!(w.shared.lock().trade_problem.is_none());
}

/// A worker without a league, whose list has just failed like that. Returns it with the moment when it tries again.
fn without_a_league(error: TradeError) -> (Worker<Script>, Instant) {
    let mut w = worker(vec![], &[]);
    w.shared.lock().settings.league.clear();
    w.leagues.at = Some(Instant::now());
    w.market.leagues = [Err(error)].into();
    let until = w.drain().unwrap();
    (w, until)
}

fn seconds(until: Option<Instant>) -> u64 {
    (until.unwrap() - Instant::now()).as_secs() + 1
}

#[test]
fn whoever_adds_an_item_does_not_wait_long_for_the_first_list_of_leagues() {
    let (mut w, until) = without_a_league(TradeError::Temporary("no connection".into()));
    assert_eq!(seconds(Some(until)), LEAGUE_PAUSES[0]);
    // Every item makes one more try sooner, and after that the pauses go on growing.
    for (item, pause) in [("A", LEAGUE_PAUSES[1]), ("B", LEAGUE_PAUSES[2])] {
        assert!(w.shared.lock().add(&text(item)));
        assert_eq!(seconds(w.drain()), LEAGUE_PAUSE.as_secs());
        w.leagues_failed.as_mut().unwrap().0 -= LEAGUE_PAUSE;
        assert_eq!(seconds(w.drain()), pause);
    }
    w.market.leagues.clear();
    assert!(w.shared.lock().add(&text("C")));
    w.leagues_failed.as_mut().unwrap().0 -= LEAGUE_PAUSE;
    w.drain();
    assert_eq!(w.statuses(), vec![Status::Done; 3]);
}

/// Its popup can search for nothing before that.
#[test]
fn a_rare_item_does_not_wait_long_for_the_first_list_of_leagues_either() {
    let (mut w, _) = without_a_league(TradeError::Temporary("no connection".into()));
    assert!(w.shared.lock().add(item::testing::BOOTS));
    assert_eq!(seconds(w.drain()), LEAGUE_PAUSE.as_secs());
}

#[test]
fn an_item_does_not_shorten_the_pause_after_a_refusal() {
    let (mut w, until) = without_a_league(TradeError::Refused("trade answered 403".into()));
    assert!(w.shared.lock().add(&text("A")));
    assert_eq!((w.drain(), seconds(Some(until))), (Some(until), LEAGUE_PAUSES[3]));
    let limited = Instant::now() + Duration::from_secs(70);
    let (mut w, until) = without_a_league(TradeError::Limited(limited));
    assert!(w.shared.lock().add(&text("A")));
    assert_eq!((w.drain(), until), (Some(limited), limited));
}

#[test]
fn nothing_is_searched_for_until_the_leagues_are_known() {
    let mut w = worker(vec![], &["A"]);
    w.leagues.at = Some(Instant::now());
    let answers = hold(&mut w);
    w.drain();
    assert_eq!((answers.borrow().len(), w.market.searches.len()), (1, 0), "the saved league may be over");
    answers.take().into_iter().for_each(|answer| answer());
    w.drain();
    assert_eq!(w.market.searches.len(), 1);
}

#[test]
fn a_league_chosen_by_the_program_is_saved() {
    let mut w = worker(vec![], &["A"]);
    let saved = Arc::new(Mutex::new(Vec::new()));
    let file = saved.clone();
    w.shared.save_with(move |settings| {
        file.lock().unwrap().push(settings.league.clone());
        Ok(())
    });
    w.leagues.at = Some(Instant::now());
    w.market.leagues = [Ok(vec!["Runes".into()])].into();
    w.drain();
    assert_eq!((w.statuses(), &*saved.lock().unwrap()), (vec![Status::Done], &vec!["Runes".to_string()]));
}

#[test]
fn a_league_that_ends_while_the_program_is_open_is_noticed() {
    let mut w = worker(vec![], &["A"]);
    w.leagues.at = Some(Instant::now());
    w.market.leagues = [Ok(vec!["Runes".into()])].into();
    let next = w.drain().unwrap();
    assert!(next > Instant::now() + LEAGUES_EVERY - Duration::from_secs(5));
    let searches = w.market.searches.len();

    // The next question goes on for as long as it likes, and nobody waits for it.
    w.market.leagues = [Ok(vec!["Omens".into()])].into();
    w.leagues.at = Some(Instant::now());
    let answers = hold(&mut w);
    w.drain();
    let late = answers.take().pop().unwrap();
    assert!(w.shared.lock().add(&text("B").replace("15", "16")));
    w.run = Box::new(|job| job());
    w.drain();
    assert_eq!((w.statuses(), w.market.searches.len()), (vec![Status::Done; 2], searches + 1));
    late();
    let again = w.drain().unwrap() - Instant::now();
    assert_eq!((w.shared.lock().settings.league.as_str(), again.as_secs() + 1), ("Runes", LEAGUE_PAUSES[0]), "one answer may be wrong");
    w.market.leagues = [Ok(vec!["Omens".into()])].into();
    w.leagues.at = Some(Instant::now());
    w.drain();
    let state = w.shared.lock();
    assert_eq!((state.settings.league.as_str(), &state.leagues), ("Omens", &vec!["Omens".to_string()]));
    assert_eq!(state.troubles[&Trouble::LeagueOver], "Now comparing in Omens: Runes is over");
}

/// The panel is usually hidden, and the computer may be switched off before anybody has opened it.
#[test]
fn the_message_about_the_league_is_still_there_after_a_restart() {
    let look = |w: &mut Worker<Script>| {
        w.leagues.at = Some(Instant::now());
        w.drain();
        let state = w.shared.lock();
        (state.settings.clone(), state.troubles.get(&Trouble::LeagueOver).cloned())
    };
    let mut w = worker(vec![], &[]);
    w.shared.lock().settings.league = "Runes".into();
    let (mut settings, told) = look(&mut w);
    assert_eq!(told.as_deref(), Some("Now comparing in Standard: Runes is over"));
    for _ in 0..2 {
        let mut next = Worker::new(Shared::new(settings), Script::default());
        next.run = Box::new(|job| job());
        assert!(!next.shared.lock().opens_panel(), "it can wait until the player opens it");
        let again = look(&mut next);
        assert_eq!(again.1, told, "nobody has read it yet");
        settings = again.0;
    }
    // Whoever chooses a league has seen which one it was.
    let shared = Shared::new(settings.clone());
    shared.lock().apply_settings(Settings { league: "Hardcore".into(), ..settings });
    let chosen = shared.lock().settings.clone();
    assert!(shared.lock().troubles.is_empty() && Shared::new(chosen).lock().troubles.is_empty());
}

#[test]
fn a_league_that_begins_later_is_used_after_a_restart_too() {
    let list = |names: &[&str]| Ok(names.iter().map(|name| name.to_string()).collect());
    let mut w = worker(vec![], &["A"]);
    w.shared.lock().settings.league = "Runes".into();
    let settings = Arc::new(Mutex::new(Settings::default()));
    let look = |w: &mut Worker<Script>, leagues| {
        let file = settings.clone();
        w.shared.save_with(move |settings| {
            *file.lock().unwrap() = settings.clone();
            Ok(())
        });
        w.market.leagues = [leagues].into();
        w.leagues.at = Some(Instant::now());
        w.drain();
        settings.lock().unwrap().clone()
    };
    let saved = look(&mut w, list(&["Standard", "Hardcore"]));
    assert_eq!((saved.league.as_str(), saved.league_is_stand_in), ("Standard", true));
    let mut next = Worker::new(Shared::new(saved), Script::default());
    next.run = Box::new(|job| job());
    let saved = look(&mut next, list(&["Omens", "HC Omens", "Standard", "Hardcore"]));
    assert_eq!((saved.league.as_str(), saved.league_is_stand_in), ("Omens", false));
}

#[test]
fn a_known_list_of_leagues_that_does_not_load_again_is_not_worth_a_word() {
    let mut w = worker(vec![], &["A"]);
    w.leagues.at = Some(Instant::now());
    w.drain();
    for (answer, pause) in [
        (Err(TradeError::Temporary("no connection".into())), LEAGUE_PAUSES[0]),
        (Ok(Vec::new()), LEAGUE_PAUSES[1]),
        (Err(TradeError::Refused("trade answered 403".into())), LEAGUE_PAUSES[LEAGUE_PAUSES.len() - 1]),
    ] {
        w.market.leagues = [answer].into();
        w.leagues.at = Some(Instant::now());
        let wait = w.drain().unwrap() - Instant::now();
        assert_eq!(wait.as_secs() + 1, pause);
        let state = w.shared.lock();
        assert!(state.trade_problem.is_none() && state.notice.is_none());
        assert_eq!((state.settings.league.as_str(), state.leagues.len()), ("Standard", 1));
    }
    // It works again, and what has failed before does not count any more.
    w.market.leagues.clear();
    w.leagues.at = Some(Instant::now());
    let next = w.drain().unwrap();
    assert!(next > Instant::now() + LEAGUES_EVERY - Duration::from_secs(5) && !w.leagues.has_failed());
    // An address that starts working is no reason to look for leagues before that.
    w.shared.lock().check_proxies();
    assert_eq!(w.drain(), Some(next));
}

#[test]
fn what_trade_refuses_is_asked_for_much_later() {
    let mut w = worker(vec![], &[]);
    w.leagues.at = Some(Instant::now());
    w.market.leagues = [Err(TradeError::Refused("trade answered 403".into()))].into();
    let wait = w.drain().unwrap() - Instant::now();
    assert_eq!(wait.as_secs() + 1, LEAGUE_PAUSES[LEAGUE_PAUSES.len() - 1]);
    assert!(w.shared.lock().trade_problem.is_none(), "there is a league to go on with");
    // A limit tells by itself when to ask again.
    let until = Instant::now() + Duration::from_secs(70);
    w.leagues.at = Some(Instant::now());
    w.market.leagues = [Err(TradeError::Limited(until))].into();
    assert_eq!(w.drain(), Some(until));
}

#[test]
fn other_addresses_do_not_wait_after_a_failure() {
    let mut w = worker(vec![TradeError::Temporary("no connection".into())], &["A"]);
    w.drain();
    assert!(w.shared.lock().trade_problem.is_some());
    let settings = Settings { proxies: vec!["http://10.0.0.1:80".into()], ..w.shared.lock().settings.clone() };
    w.shared.lock().apply_settings(settings);
    let task = w.next().ok().unwrap();
    assert!(matches!(task, Task::Connect(_)));
    w.perform(task);
    assert!(w.shared.lock().trade_problem.is_none());
    w.drain();
    assert_eq!(w.statuses(), [Status::Done]);
}

#[test]
fn the_end_of_a_check_is_noticed() {
    let mut w = worker(vec![], &[]);
    let at = Instant::now() + Duration::from_secs(50);
    w.market.next_check = Some(at);
    assert_eq!(w.drain(), Some(at));
    w.market.next_check = Some(Instant::now());
    let checks = hold(&mut w);
    assert_eq!(w.drain(), None);
    assert!(w.shared.lock().news.is_empty());
    checks.take().into_iter().for_each(|check| check());
    assert_eq!(w.shared.lock().news.len(), 1);
}

#[test]
fn every_answer_tells_how_much_of_the_limits_is_left() {
    let mut w = worker(vec![], &["A"]);
    w.drain();
    w.market.works = vec![true];
    assert!(w.shared.lock().network.routes.is_empty());
    assert!(w.shared.lock().add(&text("B").replace("15", "16")));
    w.drain();
    assert_eq!(w.shared.lock().network.routes.len(), 1);
}
