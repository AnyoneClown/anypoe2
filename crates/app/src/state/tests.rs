//! The list of items: adding, removing, undoing, sorting, and what the settings change.

use super::*;
use item::testing::text;
use pricing::testing::priced;
use std::time::Duration;

fn names(s: &State) -> Vec<&str> {
    s.entries.iter().map(|e| e.item.name.as_str()).collect()
}

#[test]
fn same_stone_is_added_once() {
    let mut s = State::default();
    assert!(s.add(&text("A")) && s.add(&text("B")) && s.add(&text("A")));
    assert_eq!(names(&s), ["B", "A"]);
    assert_eq!(s.selected, Some(1)); // pressing again shows the stone already in the list
    assert!(s.add(&(text("A") + "--------\nNote: ~b/o 3 exalted\n")));
    assert_eq!(s.entries.len(), 2);
    assert_eq!(s.entries[1].item.note.as_deref(), Some("~b/o 3 exalted"));
    assert!(!s.add("not a waystone"));
}

fn rows(s: &State) -> Vec<&str> {
    s.shown().iter().map(|e| e.item.name.as_str()).collect()
}

/// Trade has answered.
fn price(s: &mut State, id: u64, ex: impl Into<Option<f64>>) {
    let settings = s.settings.clone();
    let entry = s.entries.iter_mut().find(|e| e.id == id).unwrap();
    let (result, conditions) = priced(&entry.item, ex.into(), &settings);
    entry.set_result(result, conditions, &settings);
    entry.status = Status::Done;
}

#[test]
fn a_second_press_is_told_from_the_first() {
    let mut s = State::default();
    assert_eq!(s.take(&text("A")), Some(Added { id: 1, before: Before::New }));
    assert_eq!(s.take(&text("A")), Some(Added { id: 1, before: Before::Waiting }), "it is still being priced");
    s.entries[0].status = Status::Failed("trade answered 400".into());
    assert_eq!(s.take(&text("A")), Some(Added { id: 1, before: Before::Answered }));
    assert!(s.entries[0].is_queued(), "and it is tried again");
    for answer in [None, Some(3.0)] {
        s.entries[0].queue();
        price(&mut s, 1, answer);
        assert_eq!(s.take(&text("A")), Some(Added { id: 1, before: Before::Waiting }), "nobody has seen the answer yet");
        s.entries[0].answered_at = Instant::now().checked_sub(Duration::from_secs(1));
        assert_eq!(s.take(&text("A")), Some(Added { id: 1, before: Before::Answered }));
    }
    s.reprice();
    s.entries[0].queue();
    assert_eq!(s.take(&text("A")), Some(Added { id: 1, before: Before::Answered }), "the old price is still there");
    assert_eq!(s.take("not a waystone"), None);
    assert_eq!((s.picks, s.selected), (8, Some(1)));
}

#[test]
fn removed_stones_can_be_brought_back() {
    let mut s = State::default();
    for name in ["A", "B", "C"] {
        s.add(&text(name));
    }
    s.pick(2);
    s.remove(2);
    assert_eq!((rows(&s), s.selected), (vec!["C", "A"], Some(1)));
    s.undo();
    assert_eq!((rows(&s), s.selected), (vec!["C", "B", "A"], Some(1)));
    s.remove(1);
    assert_eq!((rows(&s), s.selected), (vec!["C", "B"], Some(2))); // there is no next one
    s.undo();

    s.clear();
    assert!(s.entries.is_empty() && s.selected().is_none());
    s.undo();
    assert_eq!((rows(&s), s.selected), (vec!["C", "B", "A"], Some(2)), "as if nothing had happened");

    s.clear();
    s.add(&text("B"));
    s.undo();
    assert_eq!((rows(&s), s.selected), (vec!["B", "C", "A"], Some(4))); // the B added again is the newest

    s.clear();
    s.add(&text("D"));
    s.undo();
    assert_eq!(rows(&s), ["D", "B", "C", "A"]);

    // Undo is there until its time is over, whatever else has been said in the meantime.
    s.remove(5);
    s.notify("Copied ~price 3 exalted");
    s.undo();
    assert_eq!((rows(&s), s.removal.is_none()), (vec!["D", "B", "C", "A"], true));

    s.clear();
    s.forget_removed();
    s.undo();
    assert!(s.entries.is_empty() && s.order.is_empty() && s.removal.is_none());

    // Something is selected again even if it was the only one.
    s.add(&text("A"));
    s.remove(6);
    assert_eq!(s.selected, None);
    s.undo();
    assert_eq!(s.selected, Some(6));
}

#[test]
fn only_what_was_removed_last_can_be_brought_back() {
    let mut s = State::default();
    s.add(&text("A"));
    let regex = SavedRegex::new("Safe", "tier 16").unwrap();
    s.clear();
    s.removed_regex(3, regex.clone());
    assert_eq!(s.removal.as_ref().unwrap().text, "Deleted Safe");
    s.undo();
    assert_eq!((s.take_regex(), s.take_regex(), s.entries.len()), (Some((3, regex.clone())), None, 0));
    s.add(&text("B"));
    s.removed_regex(0, regex.clone());
    s.remove(2);
    s.undo();
    assert_eq!((s.take_regex(), rows(&s)), (None, vec!["B"]));
    s.removed_regex(0, regex);
    s.forget_removed();
    assert_eq!((s.take_regex(), s.removal.is_none()), (None, true));
}

/// The last searches are for what the player has just copied or picked out.
#[test]
fn what_is_only_priced_again_can_wait() {
    let can_wait = |s: &State| s.entries.iter().map(|e| e.can_wait).collect::<Vec<_>>();
    let mut s = State::default();
    assert!(s.add(&text("A")) && s.add(&text("B")) && s.add(&text("C")));
    s.entries.iter_mut().for_each(|e| e.status = Status::Failed("trade answered 400".into()));
    assert!(s.add(&text("C")));
    s.reprice();
    assert_eq!(can_wait(&s), [false, true, true]);
    s.clear();
    s.undo();
    assert_eq!(can_wait(&s), [false, true, true], "as if nothing had happened");
    s.add(&text("A"));
    s.search_again(2, None);
    assert_eq!(can_wait(&s), [false, false, false]);

    let mut next = State::default();
    assert!(next.restore(&s.snapshot().to_json()));
    assert_eq!(can_wait(&next), [true, true, true], "nobody has asked for them since the start");
    s.apply_settings(Settings { league: "Other".into(), ..Settings::default() });
    assert_eq!(can_wait(&s), [true, true, true]);
}

fn tablet(base: &str, uses: u32) -> String {
    format!(
        "Item Class: Tablet\nRarity: Normal\n{base}\n--------\nItem Level: 80\n--------\nAdds something to a Map\n{uses} uses remaining\n"
    )
}

#[test]
fn rows_move_only_when_the_player_sorts_them() {
    let ids = |s: &State| s.shown().iter().map(|e| e.id).collect::<Vec<_>>();
    let mut s = State::default();
    let added = [text("A"), tablet("Ritual Tablet", 10), tablet("Breach Tablet", 10), text("B").replace("15", "16"), text("C")];
    for text in &added {
        assert!(s.add(text));
    }
    assert_eq!(ids(&s), [5, 4, 3, 2, 1]);
    for (id, ex) in [(1, 90.0), (3, 500.0), (2, 1.0), (5, 7.0)] {
        price(&mut s, id, ex);
        assert_eq!(ids(&s), [5, 4, 3, 2, 1], "a price has moved a row");
    }
    s.add(&added[0]);
    s.set_rates(Rates::fixed(&[("divine", 200.0), ("chaos", 9.0)]));
    s.apply_settings(Settings { undercut: 10, ..s.settings.clone() });
    assert_eq!(ids(&s), [5, 4, 3, 2, 1], "something else has moved a row");

    s.arrange();
    assert_eq!(ids(&s), [4, 1, 5, 3, 2], "by tier and price, then the tablets by name");
    price(&mut s, 4, 3.0);
    price(&mut s, 5, 900.0);
    s.add(&text("D"));
    assert_eq!(ids(&s), [6, 4, 1, 5, 3, 2], "what is new comes on top, and the rest stays");

    // What was removed before the sorting comes back to its place in the new order.
    s.remove(1);
    s.arrange();
    assert_eq!(ids(&s), [4, 6, 5, 3, 2]);
    s.undo();
    assert_eq!(ids(&s), [4, 6, 5, 1, 3, 2]);
    s.clear();
    assert_eq!(s.removal.unwrap().text, "Cleared 6 items");
}

#[test]
fn a_modifier_left_out_is_not_needed_by_hand_picked_limits_either() {
    let mut s = State::default();
    let mods =
        "--------\n{ Suffix Modifier }\nBreaches in Map have 5% increased Pack Size\n{ Prefix Modifier }\n10% increased Rarity of Items found in Map\n";
    assert!(s.add(&(tablet("Breach Tablet", 10) + mods)));
    let limits = s.entries[0].item.measures();
    let [uses, pack, rarity] = limits[..] else { panic!("{limits:?}") };
    let item = s.entries[0].item.clone();
    s.search_again(1, Some(limits.clone()));
    let mut settings = s.settings.clone();
    settings.toggle_modifier(&item, rarity.0);
    s.apply_settings(settings.clone());
    assert_eq!(s.entries[0].custom, Some(vec![uses, pack]));
    // It is turned on again for this tablet, and another setting does not change that.
    s.search_again(1, Some(limits.clone()));
    s.apply_settings(Settings { undercut: 10, ..settings.clone() });
    assert_eq!(s.entries[0].custom, Some(limits.clone()));

    // Taken back, it has the same limit again.
    let toggle = |s: &mut State| {
        let mut settings = s.settings.clone();
        settings.toggle_modifier(&item, rarity.0);
        s.apply_settings(settings);
    };
    for custom in [limits, vec![rarity]] {
        s.apply_settings(Settings::default());
        s.search_again(1, Some(custom.clone()));
        toggle(&mut s);
        assert_eq!(s.entries[0].custom, (custom.len() > 1).then(|| vec![uses, pack]));
        s.search_again(1, s.entries[0].custom.clone());
        toggle(&mut s);
        assert_eq!(s.entries[0].custom, Some(custom));
    }
}

#[test]
fn whatever_changes_makes_a_price_outdated_at_once() {
    let mut s = State::default();
    for (id, name) in [(1, "A"), (2, "B")] {
        assert!(s.add(&text(name)));
        price(&mut s, id, 5.0);
    }
    s.search_again(1, Some(s.entries[1].item.measures()));
    assert!(s.entries[1].is_outdated(), "the price was found without these limits");
    s.remove(2);
    s.apply_settings(Settings { similarity: 70, ..s.settings.clone() });
    s.undo();
    assert!(s.entries[0].is_outdated(), "what was removed follows the settings too");
}

/// Only the player knows what matters on it, so nothing asks trade before they have told.
#[test]
fn a_rare_item_waits_for_the_choice_of_the_player() {
    use item::testing::BOOTS;
    let mut s = State::default();
    assert_eq!(s.take(BOOTS), Some(Added { id: 1, before: Before::New }));
    let is_waiting = |s: &State| s.entries[0].status == Status::Choosing && s.entries[0].needs_choice() && !s.entries[0].needs_search();
    assert!(is_waiting(&s));
    s.reprice();
    s.apply_settings(Settings { league: "Another".into(), similarity: 70, ..s.settings.clone() });
    assert_eq!(s.take(BOOTS), Some(Added { id: 1, before: Before::Answered }), "the next press opens it again");
    s.remove(1);
    s.undo();
    s.search_again(1, None);
    assert!(is_waiting(&s) && !s.entries[0].is_queued());
    // They may look for the type alone.
    s.search_again(1, Some(Vec::new()));
    assert!(s.entries[0].is_queued() && !s.entries[0].needs_choice());
    s.search_again(1, None);
    assert!(is_waiting(&s));

    let life = s.entries[0].item.measures().into_iter().find(|(measure, _)| measure.key() == "pseudo.pseudo_total_life").unwrap();
    s.search_again(1, Some(vec![life]));
    assert!(s.entries[0].is_queued() && !s.entries[0].needs_choice());
    // In another league the same is searched for.
    s.apply_settings(Settings { league: "Standard".into(), ..s.settings.clone() });
    assert!(s.entries[0].is_queued());
}

/// Its popup has the older answer and a link for a new one. A search nobody has clicked for would be missing later.
#[test]
fn a_press_on_a_rare_item_does_not_search_for_it_again() {
    use item::testing::BOOTS;
    let mut s = State::default();
    assert!(s.add(BOOTS));
    let chosen: item::Limits = s.entries[0].item.measures().into_iter().take(2).collect();
    s.search_again(1, Some(chosen.clone()));
    price(&mut s, 1, 5.0);
    s.entries[0].priced_at = Some(unix_now() - 700);
    for status in [Status::Done, Status::Failed("trade answered 400".into())] {
        s.entries[0].status = status.clone();
        assert!(s.add(BOOTS) && s.entries[0].needs_search(), "it can be searched for again");
        assert_eq!((&s.entries[0].status, s.entries[0].price_ex()), (&status, Some(5.0)));
    }
    // In another league it is searched for in any case, and now the player waits for it.
    s.apply_settings(Settings { league: "Another".into(), ..s.settings.clone() });
    assert!(s.entries[0].can_wait && s.add(BOOTS));
    assert_eq!((&s.entries[0].status, s.entries[0].can_wait, &s.entries[0].custom), (&Status::Pending, false, &Some(chosen)));
}

#[test]
fn a_popup_goes_with_its_item() {
    use item::testing::BOOTS;
    let mut s = State::default();
    assert!(s.add(&text("A")) && s.add(BOOTS));
    assert!(!s.close_popup() && s.in_popup().is_none());
    s.open_popup(2, true);
    s.remove(1);
    assert_eq!(s.in_popup().map(|entry| entry.id), Some(2));
    // The details stay with an item that has them.
    s.undo();
    assert_eq!(s.selected, Some(1));
    s.remove(1);
    assert_eq!(s.selected, None);
    // The panel is there only because of it, however many items follow.
    s.open_popup(2, false);
    assert!(s.close_popup() && !s.close_popup());
    for leave in [|s: &mut State| s.remove(2), |s: &mut State| s.clear()] {
        s.open_popup(2, true);
        leave(&mut s);
        assert_eq!(s.popup, None);
        s.undo();
    }
}

/// The player may have hidden the panel while the last popup was open.
#[test]
fn a_popup_that_comes_to_a_hidden_panel_hides_it_again() {
    let mut s = State::default();
    assert!(s.add(item::testing::BOOTS));
    s.open_popup(1, false);
    s.open_popup(1, true);
    assert!(s.close_popup());
}

#[test]
fn a_removed_sale_comes_back_to_its_place() {
    let offer =
        |name: &str| Offer { id: name.into(), text: text(name), amount: 5.0, currency: "chaos".into(), listed_at: None, spot: None };
    let names = |s: &State| s.shop.sales.iter().map(|sale| sale.item.name.clone()).collect::<Vec<_>>();
    let mut s = State::default();
    s.show_shop(["A", "B", "C", "D"].map(offer).to_vec(), 100);
    s.show_shop(vec![offer("D")], 200);
    let all = names(&s);
    s.forget_sale(&all[1], 200);
    assert_eq!(
        (names(&s), s.removal.as_ref().unwrap().text.clone()),
        (vec![all[0].clone(), all[2].clone()], format!("Removed {}", all[1]))
    );
    // The next check may end in the meantime.
    s.show_shop(Vec::new(), 300);
    s.undo();
    assert_eq!((names(&s), s.removal.is_none()), ([vec!["D".to_string()], all.clone()].concat(), true));

    // Only what was removed last comes back, and nothing after its time.
    assert!(s.add(&text("Mine")));
    let id = s.entries[0].id;
    s.forget_sale("D", 300);
    s.remove(id);
    s.undo();
    assert_eq!((names(&s), rows(&s)), (all.clone(), vec!["Mine"]));
    s.remove(id);
    s.forget_sale(&all[0], 200);
    s.undo();
    assert_eq!((names(&s), rows(&s).len()), (all.clone(), 0));
    s.forget_sale(&all[0], 200);
    s.forget_removed();
    s.undo();
    assert_eq!(names(&s), all[1..]);
    // One that is not there takes no chance away.
    assert!(s.add(&text("Mine")));
    s.clear();
    s.forget_sale("nobody", 1);
    assert_eq!(s.removal.as_ref().unwrap().text, "Cleared 1 waystone");
}

#[test]
fn the_panel_opens_at_the_start_only_when_there_is_something_to_see() {
    let mut s = State::default();
    assert!(s.opens_panel(), "nobody has seen the program before");
    s.settings.league = "Standard".into();
    assert!(!s.opens_panel());
    s.troubles.insert(Trouble::LeagueOver, "Now comparing in Standard: Runes is over".into());
    assert!(!s.opens_panel(), "that can wait");
    s.troubles.insert(Trouble::UpdateFailed, "The update could not be installed".into());
    assert!(s.opens_panel());
}
