//! Rare items: the popup is the price check of Exiled Exchange 2. What such an item usually must have is chosen already, the
//! player changes that, and only their click searches.

use super::*;
use item::gear::{Ink, Look, Told};
use item::testing::BOOTS;
use pricing::testing::{listing, quoted};
use settings::{ListedWithin, ListingStatus};
use trade::Presence;

const LIFE: &str = "124 total maximum Life";
const SPEED: &str = "30% increased Movement Speed";
const RESISTANCE: &str = "71% total Elemental Resistance";
const MIN: usize = 0;
const MAX: usize = 1;

/// Another pair: faster, with one resistance and without Life.
const OTHER_BOOTS: &str = "Item Class: Boots\nRarity: Rare\nGloom Stride\nWrapped Sandals\n--------\nItem Level: 80\n--------\n{ Prefix Modifier }\n35% increased Movement Speed\n{ Suffix Modifier }\n+40% to Fire Resistance\n{ Suffix Modifier }\n+25 to Dexterity\n";

const BOW: &str = "Item Class: Bows\nRarity: Rare\nOblivion Strike\nRider Bow\n--------\nPhysical Damage: 36-61\nElemental Damage: 27-36 (fire), 9-13 (cold), 5-82 (lightning)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.20\n--------\nItem Level: 80\n--------\n{ Prefix Modifier \"Shocking\" (Tier: 4) }\nAdds 5(1-5) to 82(62-89) Lightning Damage\n{ Prefix Modifier \"Scorching\" (Tier: 5) }\nAdds 27(20-30) to 36(31-46) Fire Damage\n{ Prefix Modifier \"Icy\" (Tier: 8) }\nAdds 9(6-9) to 13(10-15) Cold Damage\n";

impl Screen {
    /// The popup of boots, which are on top of three waystones. Nothing was searched for yet.
    fn with_boots() -> Self {
        let mut screen = Self::with_stones(Settings::default());
        screen.press_on(BOOTS);
        screen.asked();
        screen
    }

    /// The hotkey was pressed on this item in the game.
    fn press_on(&mut self, text: &str) {
        let mut state = self.state();
        let added = state.take(text).unwrap();
        state.open_popup(added.id, false);
        drop(state);
        self.wait();
    }

    /// Trade has answered with these listings.
    fn answer(&mut self, listings: Vec<Listing>) {
        let mut state = self.state();
        let (settings, rates) = (state.settings.clone(), state.rates.unwrap());
        let entry = &mut state.entries[0];
        let chosen = entry.custom.clone().unwrap();
        let (result, conditions) = quoted(&entry.item, &chosen, listings, &rates, &settings);
        entry.set_result(result, conditions, &settings);
        entry.status = Status::Done;
        drop(state);
        self.wait();
    }

    /// Four sellers have such boots, and the first of them asks for six Chaos Orbs.
    fn quote(&mut self) {
        let hours = |i: i64| Some(unix_now() - 7200 * i);
        self.answer(
            (0..4).map(|i| Listing { indexed: hours(i), ..listing(&format!("Cobbler {i}"), 6.0 * (i + 1) as f64, "chaos") }).collect(),
        );
    }

    fn chosen(&self) -> Vec<(String, i32)> {
        let custom = self.state().entries[0].custom.clone();
        custom.into_iter().flatten().map(|(measure, limit)| (measure.key(), limit)).collect()
    }

    /// Searches, and tells what for.
    fn search(&mut self) -> Vec<(String, i32)> {
        self.click("Search");
        assert!(self.state().entries[0].is_queued());
        self.chosen()
    }

    /// The field for the least or for the most of a row.
    #[track_caller]
    fn field(&self, row: &str, side: usize) -> Pos2 {
        Pos2::new(self.size.x - 16.0 - [73.0, 24.0][side], self.find(row).y)
    }

    /// What is written in it.
    #[track_caller]
    fn limit(&self, row: &str, side: usize) -> String {
        let place = self.field(row, side);
        self.texts.iter().find(|(_, r)| (r.center() - place).length() < 8.0).map(|(text, _)| text.clone()).unwrap_or_default()
    }

    fn type_in(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.into())]);
        self.wait();
    }
}

fn keys(chosen: &[(String, i32)]) -> Vec<&str> {
    chosen.iter().map(|(key, _)| key.as_str()).collect()
}

#[test]
fn what_matters_is_chosen_and_only_a_click_searches() {
    let mut screen = Screen::with_boots();
    for text in ["Category: Boots", "Not Corrupted", "Item Level:", "81", "4 of 6, stats", "Armour: 418", RESISTANCE, LIFE, SPEED] {
        assert!(screen.sees(text), "{text}: {:?}", screen.texts);
    }
    for text in ["pseudo x 2", "Tier 2", "Something that was added to the game yesterday", "modifier not recognized"] {
        assert!(screen.sees(text), "{text}");
    }
    // A tenth less will do, but nothing below the lowest roll of the tier.
    assert_eq!([RESISTANCE, LIFE, SPEED].map(|row| screen.limit(row, MIN)), ["67", "120", "30"]);
    assert_eq!(screen.limit(LIFE, MAX), "max");
    assert!(screen.state().entries[0].custom.is_none() && !screen.state().entries[0].is_queued());
    let chosen = screen.search();
    assert_eq!(chosen.len(), 4);
    assert!(chosen.contains(&("pseudo.pseudo_total_life".into(), 12_000)), "{chosen:?}");
}

#[test]
fn a_click_on_the_words_chooses_and_moves_nothing() {
    let mut screen = Screen::with_boots();
    let before = screen.texts.clone();
    screen.click(LIFE);
    assert!(screen.sees("3 of 6, stats"));
    assert_eq!(screen.moved(&before), Vec::<String>::new());
    screen.click(SPEED);
    screen.click(LIFE);
    assert!(screen.sees("3 of 6, stats"), "another click takes it back");
    let chosen = screen.search();
    assert!(keys(&chosen).contains(&"pseudo.pseudo_total_life") && !keys(&chosen).contains(&"pseudo.pseudo_increased_movement_speed"));
}

#[test]
fn limits_are_typed_into_the_fields() {
    let mut screen = Screen::with_boots();
    screen.click(LIFE);
    screen.click_at(screen.field(LIFE, MIN));
    assert!(screen.sees("4 of 6, stats"), "whoever changes a limit wants it");
    assert_eq!(screen.asked(), ["take the keyboard"]);
    // All of it is marked, so what is typed takes its place.
    screen.type_in("110");
    assert_eq!(screen.limit(LIFE, MIN), "110");
    // The wheel and the arrows count.
    screen.key(Key::ArrowUp, Modifiers::NONE);
    assert_eq!(screen.limit(LIFE, MIN), "111");
    screen.scroll(screen.field(LIFE, MIN), -50.0);
    assert_eq!(screen.limit(LIFE, MIN), "110");
    // An empty one gets what is usual on its side, and a right click empties it.
    screen.click_at(screen.field(LIFE, MAX));
    assert_eq!(screen.limit(LIFE, MAX), "134");
    screen.press_button(screen.field(LIFE, MIN), PointerButton::Secondary);
    assert_eq!(screen.limit(LIFE, MIN), "min");
    assert_eq!(screen.asked(), Vec::<String>::new(), "it has the keyboard all the time");
    // Enter searches, and the game gets the keyboard back.
    screen.key(Key::Enter, Modifiers::NONE);
    assert_eq!(screen.asked()[0], "give the keyboard back");
    assert!(screen.chosen().contains(&("pseudo.pseudo_total_life far".into(), 13_400)));
    assert!(!keys(&screen.chosen()).contains(&"pseudo.pseudo_total_life"));
}

#[test]
fn a_row_without_numbers_only_has_to_be_there() {
    let mut screen = Screen::with_boots();
    screen.press_button(screen.field(SPEED, MIN), PointerButton::Secondary);
    assert_eq!(screen.limit(SPEED, MIN), "min");
    screen.key(Key::Enter, Modifiers::NONE);
    assert!(screen.chosen().contains(&("pseudo.pseudo_increased_movement_speed any".into(), 100)), "{:?}", screen.chosen());
}

/// Letters that belong to the game must not end in a field.
#[test]
fn only_numbers_can_be_typed() {
    let mut screen = Screen::with_boots();
    screen.click_at(screen.field(LIFE, MIN));
    screen.type_in("1a0.5b");
    assert_eq!(screen.limit(LIFE, MIN), "10.5");
    screen.key(Key::Escape, Modifiers::NONE);
    assert!(!screen.sees(LIFE), "Esc closes the popup from there too");
    assert_eq!(screen.asked().iter().filter(|call| *call == "give the keyboard back").count(), 1);
}

#[test]
fn chips_ask_for_what_every_item_has() {
    let mut screen = Screen::with_boots();
    screen.click("Item Level:");
    let level = screen.find("81");
    screen.click_at(level);
    screen.type_in("79");
    screen.click("Category: Boots");
    assert!(screen.sees("Fortress Sabatons") && !screen.sees("Category: Boots"));
    screen.click("Not Corrupted");
    assert!(screen.sees("Corrupted") && !screen.sees("Not Corrupted"));
    let chosen = screen.search();
    for (key, value) in [("ilvl", 7_900), ("exact_type", 100), ("other_corruption", 100)] {
        assert!(chosen.contains(&(key.into(), value)), "{key}: {chosen:?}");
    }
}

#[test]
fn enter_in_a_chip_searches_as_well() {
    let mut screen = Screen::with_boots();
    screen.click_at(screen.find("81"));
    screen.type_in("79");
    screen.key(Key::Enter, Modifiers::NONE);
    assert!(screen.state().entries[0].is_queued(), "{:?}", screen.asked());
    assert!(screen.chosen().contains(&("ilvl".into(), 7_900)), "{:?}", screen.chosen());
}

/// Most items are found whether they are corrupted or not, and the label must not promise anything else.
#[test]
fn the_hint_of_the_corruption_tells_what_is_searched_for() {
    let hints = |text: &str| {
        let mut screen = Screen::with_stones(Settings::default());
        screen.press_on(text);
        let mut hint = || {
            let (label, place) = screen.texts.iter().find(|(text, _)| text.ends_with("orrupted")).unwrap().clone();
            screen.hover(place.center());
            let hint = screen.texts.last().unwrap().0.clone();
            screen.click_at(place.center());
            format!("{label}: {hint}")
        };
        [hint(), hint()]
    };
    let [without, with] =
        ["Not Corrupted: Click to find corrupted ones too", "Corrupted: Finds others too. Click to leave out the corrupted ones"];
    assert_eq!(hints(BOOTS), [without, with]);
    let corrupted = OTHER_BOOTS.replace("--------\nItem Level", "--------\nCorrupted\n--------\nItem Level");
    assert_eq!(hints(&corrupted), [with, without]);
    // What is done to a magic jewel cannot be done to a corrupted one, so these are never mixed.
    let jewel = "Item Class: Jewels\nRarity: Magic\nHearty Ruby\n--------\nItem Level: 80\n--------\n{ Prefix Modifier }\n10% increased Fire Damage\n";
    let apart = ["Not Corrupted: Click to find only corrupted ones", "Corrupted: Click to find only ones that are not corrupted"];
    assert_eq!(hints(jewel), apart);
    // Of a sanctified one trade is not asked about it at all.
    let both = "Finds corrupted ones and others, because yours is sanctified";
    assert_eq!(hints(&format!("{OTHER_BOOTS}--------\nSanctified\n")), [format!("Not Corrupted: {both}"), format!("Corrupted: {both}")]);
}

#[test]
fn what_hardly_matters_is_hidden_until_somebody_asks() {
    let mut screen = Screen::with_boots();
    assert!(!screen.sees("38% total to Fire Resistance"));
    screen.click("Hidden");
    assert!(screen.sees("38% total to Fire Resistance") && !screen.sees(LIFE), "{:?}", screen.texts);
    screen.click("38% total to Fire Resistance");
    assert!(screen.sees("5 of 6, stats"), "it counts although it is hidden again");
    screen.click("Hidden");
    assert!(screen.sees(LIFE));
    assert!(keys(&screen.search()).contains(&"pseudo.pseudo_total_fire_resistance"));
}

#[test]
fn the_modifiers_of_a_row_are_seen_when_somebody_asks() {
    let mut screen = Screen::with_boots();
    let title = "Prefix \"Fecund\" (Tier: 3)";
    screen.hover(screen.find(LIFE));
    assert!(!screen.sees(title));
    screen.click("Mods");
    screen.hover(screen.find(LIFE));
    assert!(screen.sees(title) && screen.sees("+124 to maximum Life"), "{:?}", screen.texts);
    screen.hover(screen.find("Search"));
    assert!(!screen.sees(title));
}

#[test]
fn the_rows_fold_up_and_make_room() {
    let mut screen = Screen::with_boots();
    let before = screen.find("Search");
    screen.click("Collapse");
    assert!(!screen.sees(LIFE) && screen.sees("4 of 6, stats") && screen.find("Search").y < before.y);
    screen.click("4 of 6, stats");
    assert!(screen.sees(LIFE));
    assert_eq!(screen.find("Search"), before);
    // The next item begins with all of them.
    screen.click("Collapse");
    screen.press_on(OTHER_BOOTS);
    assert!(screen.sees("35% increased Movement Speed"));
}

#[test]
fn a_good_base_is_searched_for_as_a_base() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.press_on(&BOOTS.replace("Quality: +20% (augmented)\n", ""));
    let boots = screen.find("Pseudo");
    screen.click("Base item");
    assert!(screen.sees("Fortress Sabatons") && !screen.sees("Category: Boots"));
    assert!(screen.sees("38% to Fire Resistance") && !screen.sees(RESISTANCE));
    assert!(keys(&screen.search()).contains(&"base_item"));
    // The first one is as it was.
    screen.click_at(boots);
    assert!(screen.sees("Category: Boots") && screen.sees("4 of 6, stats"));
    assert!(!keys(&screen.search()).contains(&"base_item"));
}

#[test]
fn one_kind_of_damage_is_searched_for_alone() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.press_on(BOW);
    let all = "Elemental DPS: 103";
    assert!(screen.sees(all), "{:?}", screen.texts);
    screen.click("Lightning");
    assert!(screen.sees("Elemental DPS: 52") && !screen.sees(all), "{:?}", screen.texts);
    assert!(keys(&screen.search()).contains(&"edps_lightning"));
    screen.click("Any");
    assert!(screen.sees(all));
    // However much of it: it only matters that there is nothing of the others.
    screen.press_button(screen.find("Cold"), PointerButton::Secondary);
    assert_eq!(screen.search().iter().filter(|(key, _)| key.starts_with("edps_")).collect::<Vec<_>>(), [&("edps_cold any".into(), 100)]);
}

/// To choose is work, and the player may look at something else in between.
#[test]
fn a_choice_waits_while_another_item_is_looked_at() {
    let mut screen = Screen::with_boots();
    screen.click(SPEED);
    screen.click_at(screen.field(LIFE, MIN));
    screen.type_in("99");
    screen.key(Key::Escape, Modifiers::NONE);
    screen.click("Second Stone");
    screen.click("Doom Track");
    assert!(screen.sees("3 of 6, stats"));
    assert_eq!(screen.limit(LIFE, MIN), "99");
    // The usual limits follow the settings, and the one that was typed does not.
    let settings = Settings { similarity: 100, ..screen.state().settings.clone() };
    screen.state().apply_settings(settings);
    screen.wait();
    assert_eq!([LIFE, RESISTANCE].map(|row| screen.limit(row, MIN)), ["99", "71"]);
}

#[test]
fn a_pasted_rare_item_opens_its_popup() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.on_the_clipboard(OTHER_BOOTS);
    screen.click("Paste");
    assert!(screen.sees("Category: Boots") && screen.sees("35% increased Movement Speed"));
}

/// It takes the whole panel, and what was there before comes back.
#[test]
fn the_popup_leaves_everything_as_it_was() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.click("Maps");
    let before = screen.texts.clone();
    screen.press_on(BOOTS);
    assert!(screen.sees(LIFE) && !screen.sees("Prices") && !screen.sees("Shop"));
    screen.key(Key::Escape, Modifiers::NONE);
    assert_eq!(screen.texts.len(), before.len());
    assert!(!screen.asked().contains(&"hide".to_string()));
    // Its row opens it again, and the details stay with the waystone they were about.
    screen.click("Prices");
    assert!(screen.sees("Not searched") && !screen.sees(LIFE) && screen.shows_details());
    screen.click("Doom Track");
    assert!(screen.sees(LIFE) && screen.state().settings.details_open);
    screen.key(Key::Escape, Modifiers::NONE);
    let before = screen.texts.clone();
    let id = screen.state().entries[0].id;
    screen.state().remove(id);
    screen.wait();
    assert!(screen.shows_details());
    let stays = |text: &str| before.iter().find(|(t, _)| t.starts_with(text)).map(|(_, r)| r.min);
    assert_eq!(stays("Tier 15"), screen.texts.iter().find(|(t, _)| t.starts_with("Tier 15")).map(|(_, r)| r.min));
    screen.press_on(BOOTS);
    // Without the item there is nothing to show.
    screen.state().clear();
    screen.wait();
    assert!(!screen.sees(LIFE) && screen.sees("Nothing to price yet"));
}

/// The player has hidden the panel, and one item does not bring it back for good.
#[test]
fn a_hidden_panel_hides_again_with_the_popup() {
    let mut screen = Screen::with_stones(Settings::default());
    let press = |screen: &mut Screen, text: &str, is_hidden: bool| {
        let mut state = screen.state();
        let added = state.take(text).unwrap();
        state.open_popup(added.id, is_hidden);
        drop(state);
        screen.wait();
    };
    press(&mut screen, BOOTS, true);
    // The panel is there only because of the first one.
    press(&mut screen, OTHER_BOOTS, false);
    assert!(screen.sees("35% increased Movement Speed"));
    screen.key(Key::Escape, Modifiers::NONE);
    assert_eq!(screen.asked().iter().filter(|call| *call == "hide").count(), 1);
}

#[test]
fn a_row_tells_what_a_rare_item_is() {
    let mut screen = Screen::with_boots();
    screen.key(Key::Escape, Modifiers::NONE);
    let corrupted = OTHER_BOOTS.replace("--------\nItem Level", "--------\nCorrupted\n--------\nItem Level");
    let normal = "Item Class: Helmets\nRarity: Normal\nDivine Crown\n--------\nArmour: 174\n--------\nItem Level: 81\n";
    assert!(screen.state().add(&corrupted) && screen.state().add(normal));
    screen.wait();
    let mods = "35% increased Movement Speed  ·  +40% to Fire Resistance  ·  +25 to Dexterity";
    assert!(screen.sees(&format!("Wrapped Sandals  ·  Corrupted  ·  {mods}")), "{:?}", screen.texts);
    assert!(screen.sees("No modifiers"), "its type is its name");
}

#[test]
fn what_the_sellers_ask_is_told_and_no_price_suggested() {
    let mut screen = Screen::with_boots();
    screen.search();
    assert!(screen.sees("Matched: ...") && !screen.sees("Search"));
    screen.quote();
    for text in ["Matched: 4", "Instant", "Trade", "Price", "iLvl", "Listed", "6 chaos (60 ex)", "2 hr. ago"] {
        assert!(screen.sees(text), "{text}: {:?}", screen.texts);
    }
    for text in ["Rough guess", "Approximate", "Reliable", "No price", "Search"] {
        assert!(!screen.sees(text), "{text}");
    }
    // It says nothing about the worth of the boots, so it is not added up.
    assert_eq!(screen.state().total().0, 1);
}

#[test]
fn another_choice_hides_the_answer_and_the_same_one_brings_it_back() {
    let mut screen = Screen::with_boots();
    screen.search();
    screen.quote();
    screen.click(SPEED);
    assert!(!screen.sees("Matched: 4") && screen.sees("Search"));
    screen.click(SPEED);
    assert!(screen.sees("Matched: 4") && !screen.sees("Search"));
    screen.click(SPEED);
    assert_eq!(screen.search().len(), 3);
    // The older answer says nothing about this.
    assert!(screen.sees("Matched: ...") && !screen.sees("6 chaos (60 ex)"));
}

#[test]
fn other_terms_are_searched_for_at_once() {
    let mut screen = Screen::with_boots();
    screen.search();
    screen.quote();
    screen.click("Instant");
    screen.click("1 Day Ago");
    assert!(screen.state().entries[0].is_queued());
    assert!(keys(&screen.chosen()).contains(&"listed_1day"));
    screen.quote();
    screen.click("Instant");
    screen.click("Ex/Div Orbs");
    let chosen = screen.chosen();
    assert!(keys(&chosen).contains(&"listed_1day") && keys(&chosen).contains(&"price_exalted_divine"));
    // The next one of the same type is looked at in the same currency, and at first with the usual terms otherwise.
    screen.quote();
    screen.press_on(&BOOTS.replace("Doom Track", "Dire Span"));
    let chosen = screen.search();
    assert!(!keys(&chosen).contains(&"listed_1day") && keys(&chosen).contains(&"price_exalted_divine"), "{chosen:?}");
    screen.press_on(OTHER_BOOTS);
    assert!(!keys(&screen.search()).contains(&"price_exalted_divine"));
}

/// The settings know a few terms that are not in the list, and nothing would be marked there.
#[test]
fn the_terms_of_the_settings_can_be_chosen_again() {
    let settings = Settings { listing_status: ListingStatus::OnlineLeague, listed_within: ListedWithin::Hour1, ..Settings::default() };
    let mut screen = Screen::with_stones(settings);
    screen.press_on(BOOTS);
    screen.search();
    screen.quote();
    screen.click("Online in league");
    for text in ["In person, seller online in league", "Last hour", "Any Currency"] {
        let place = screen.texts.iter().find(|(known, _)| known == text).unwrap_or_else(|| panic!("{text}: {:?}", screen.texts)).1;
        assert!(place.left() > 0.0 && place.right() < screen.size.x, "{text}: {place:?}");
    }
    screen.click("1 Day Ago");
    assert!(keys(&screen.chosen()).contains(&"listed_1day"));
    screen.quote();
    screen.click("Online in league");
    screen.click("Last hour");
    assert!(!keys(&screen.chosen()).contains(&"listed_1day"));
    screen.quote();
    // They are different searches, so the button does not say the same for both.
    screen.click("Online in league");
    screen.click("Online");
    screen.quote();
    assert!(screen.sees("Online") && !screen.sees("Online in league"), "{:?}", screen.texts);
    screen.click("Online");
    screen.click("Offline & Online");
    assert!(keys(&screen.chosen()).contains(&"status_any"));
    screen.quote();
    screen.click("Offline");
    screen.click("In person, seller online in league");
    assert!(!keys(&screen.chosen()).contains(&"status_any"));
}

/// Its colour alone does not say what leaves out some of the listings.
#[test]
fn the_button_of_the_terms_tells_them() {
    let mut screen = Screen::with_boots();
    screen.search();
    screen.quote();
    let hint = |screen: &mut Screen, button: &str| {
        screen.hover(screen.find(button));
        screen.texts.last().unwrap().0.clone()
    };
    let begin = "Who sells it, when it was listed and for which currency";
    assert_eq!(hint(&mut screen, "Instant"), format!("{begin}\nInstant  ·  Listed: Any Time  ·  Any Currency"));
    for (button, choice) in [("Instant", "Instant or Online"), ("Instant or Online", "Ex/Div Orbs"), ("Instant or Online", "3 Days Ago")] {
        screen.click(button);
        screen.click(choice);
        screen.quote();
    }
    assert_eq!(hint(&mut screen, "Instant or Online"), format!("{begin}\nInstant or Online  ·  Listed: 3 Days Ago  ·  Ex/Div Orbs"));
}

/// The widest words there can be in the line above the listings.
#[test]
fn everything_above_the_listings_has_its_place() {
    let mut screen = Screen::with_boots();
    screen.search();
    screen.quote();
    screen.click("Instant");
    screen.click("Instant or Online");
    screen.quote();
    let mut state = screen.state();
    let entry = &mut state.entries[0];
    entry.result.as_mut().unwrap().total = Some(trade::MOST_COUNTED);
    entry.priced_at = Some(unix_now() - 700);
    drop(state);
    screen.wait();
    let place = |text: &str| screen.texts.iter().find(|(known, _)| known == text).unwrap_or_else(|| panic!("{text}")).1;
    let line = ["Matched: 10000+", "Instant or Online", "Search again", "Trade"].map(place);
    assert!(line.windows(2).all(|pair| pair[0].right() + 8.0 <= pair[1].left()), "{line:?}");
}

#[test]
fn a_listing_shows_its_item_and_what_is_special_about_it() {
    let mut screen = Screen::with_stones(Settings { account: "Me#1234".into(), ..Settings::default() });
    screen.press_on(BOOTS);
    screen.search();
    let told = |text: &str| Told { text: text.into(), tier: "P1".into(), ink: Ink::Plain };
    let look = Look {
        names: vec!["Gloom Stride".into(), "Wrapped Sandals".into()],
        rarity: "Rare".into(),
        sections: vec![vec![told("20% increased Light Radius")]],
    };
    let first = Listing {
        look: Some(Box::new(look)),
        in_demand: true,
        instant: false,
        presence: Presence::Online,
        ..listing("Ann#1", 5.0, "divine")
    };
    screen.answer(vec![first, listing("Me#1234", 6.0, "divine"), listing("Bob#2", 1.0, "perfect-chaos-orb")]);
    for text in ["5 divine", "in demand", "You", "1 P. chaos"] {
        assert!(screen.sees(text), "{text}: {:?}", screen.texts);
    }
    screen.hover(screen.find("5 divine"));
    for text in ["Gloom Stride", "5 divine  ·  Ann#1  ·  in person, online"] {
        assert!(screen.sees(text), "{text}: {:?}", screen.texts);
    }
    assert!(screen.texts.iter().any(|(text, _)| text.starts_with("20% increased Light Radius")));
    assert!(screen.sees("The trade site marks it as in demand: many players want it"), "{:?}", screen.texts);
}

#[test]
fn what_stands_beside_a_price_is_told_in_words() {
    let mut screen = Screen::with_boots();
    screen.search();
    let of_ann = |amount: f64| Listing { indexed: Some(unix_now() - 7200), ..listing("Ann#1", amount, "divine") };
    screen.answer(vec![of_ann(5.0), of_ann(5.0), of_ann(6.0), listing("Bob#2", 7.0, "divine")]);
    assert!(screen.sees("× 3") && !screen.sees("6 divine"), "{:?}", screen.texts);
    let hint = "The seller has at least 3 like it, and asks this for one of them";
    screen.hover(screen.find("5 divine"));
    assert!(screen.sees(hint), "{:?}", screen.texts);
    screen.hover(screen.find("7 divine"));
    assert!(!screen.sees(hint) && !screen.texts.iter().any(|(text, _)| text.contains("as in demand")));
}

#[test]
fn unusual_currencies_can_be_left_out() {
    let mut screen = Screen::with_boots();
    screen.search();
    screen.answer((0..18).map(|i| listing(&format!("Seller {i}"), 40.0, "transmute")).collect());
    assert!(screen.sees("Mostly non-standard currency"));
    screen.click("Filter by Exalt/Divine");
    assert!(screen.state().entries[0].is_queued());
    assert!(keys(&screen.chosen()).contains(&"price_exalted_divine"));
}

#[test]
fn nothing_similar_is_said_in_so_many_words() {
    let mut screen = Screen::with_boots();
    screen.search();
    screen.answer(Vec::new());
    assert!(screen.sees("Matched: 0") && screen.texts.iter().any(|(text, _)| text.starts_with("Nobody sells anything")));
    // Somebody who sells it in person may be left out only by the terms.
    assert!(screen.sees("Or click “Instant” and change the terms"), "{:?}", screen.texts);
    screen.click("Instant");
    screen.click("Instant or Online");
    screen.answer(Vec::new());
    // It is one button and not two.
    assert!(screen.sees("Or click “Instant or Online” and change the terms"), "{:?}", screen.texts);
    screen.click("Instant or Online");
    screen.click("Offline & Online");
    screen.answer(Vec::new());
    assert!(!screen.texts.iter().any(|(text, _)| text.contains("change the terms")));
    screen.click("Offline");
    screen.click("Chaos Orb");
    screen.answer(Vec::new());
    assert!(screen.sees("Or click “Offline” and change the terms"), "{:?}", screen.texts);
}

#[test]
fn a_failed_search_is_repeated_or_opened_in_the_browser() {
    let mut screen = Screen::with_boots();
    screen.search();
    screen.state().entries[0].status = Status::Failed("no connection (timeout: global)".into());
    screen.wait();
    assert!(screen.sees("Trade site request failed") && screen.sees("Error: No connection (timeout: global)"), "{:?}", screen.texts);
    screen.asked();
    screen.click("Browser");
    assert!(screen.asked()[0].starts_with("open https://www.pathofexile.com/trade2/search/poe2/"));
    let chosen = screen.chosen();
    screen.click("Retry");
    assert!(screen.state().entries[0].is_queued());
    assert_eq!(screen.chosen(), chosen);
}

/// The older prices are still worth more than none, as they are in the list.
#[test]
fn a_failed_refresh_keeps_the_listings() {
    let mut screen = Screen::with_boots();
    let fail = |screen: &mut Screen, why: &str| {
        screen.state().entries[0].status = Status::Failed(why.into());
        screen.wait();
    };
    screen.search();
    screen.quote();
    screen.state().entries[0].priced_at = Some(unix_now() - 700);
    screen.wait();
    screen.click("Search again");
    fail(&mut screen, "no connection");
    for text in ["Trade site request failed", "Retry", "Browser", "Price", "6 chaos (60 ex)"] {
        assert!(screen.sees(text), "{text}: {:?}", screen.texts);
    }
    // However long the reason is and however low the window, nothing lies over anything else.
    for (height, why) in [900.0, 600.0, 540.0, 420.0, 333.0].into_iter().flat_map(|height| [(height, 1), (height, 8)]) {
        screen.size.y = height;
        fail(&mut screen, &"trade has refused this search ".repeat(why));
        let place = |start: &str| screen.texts.iter().find(|(text, _)| text.starts_with(start)).map(|(_, place)| *place);
        let error = place("Error:").unwrap();
        let below = [place("Price"), place("wiki")].into_iter().flatten().map(|place| place.top()).fold(height - 30.0, f32::min);
        assert!(error.bottom() < below, "{height}, {why}: {error:?} and {below}");
        assert!(place("Retry").unwrap().bottom() < below, "{height}, {why}");
        assert!(why > 1 || height < 600.0 || screen.sees("6 chaos (60 ex)"), "{height}");
    }
    screen.size.y = 900.0;
    screen.wait();
    // Other settings are no other choice.
    let settings = Settings { listed_within: ListedWithin::Month1, ..screen.state().settings.clone() };
    screen.state().apply_settings(settings);
    screen.click("Retry");
    fail(&mut screen, "no connection");
    assert!(screen.sees("Retry") && screen.sees("6 chaos (60 ex)"), "{:?}", screen.texts);
    // What was found for something else is no answer to this.
    screen.click(SPEED);
    screen.search();
    fail(&mut screen, "no connection");
    assert!(screen.sees("Retry") && !screen.sees("6 chaos (60 ex)"));
}

#[test]
fn other_sites_know_more_about_an_item() {
    let mut screen = Screen::with_boots();
    screen.click("wiki");
    screen.click("poedb");
    screen.click("Trade");
    let asked = screen.asked();
    assert_eq!(asked[..2], ["open https://www.poe2wiki.net/wiki/Fortress_Sabatons", "open https://poe2db.tw/us/Fortress_Sabatons"]);
    assert!(asked[2].starts_with("open https://www.pathofexile.com/trade2/search/poe2/"));
    assert!(screen.state().entries[0].custom.is_none(), "that is no search of this program");
}

#[test]
fn the_next_one_of_the_class_has_the_same_rows_chosen() {
    let mut screen = Screen::with_boots();
    screen.click(SPEED);
    screen.search();
    screen.press_on(OTHER_BOOTS);
    let (speed, dexterity) = ("35% increased Movement Speed", "25 total to Dexterity");
    let chosen = screen.search();
    assert!(!keys(&chosen).contains(&"pseudo.pseudo_increased_movement_speed"), "{chosen:?}");
    // What was not usual is wanted from now on, and what was not wanted is again.
    screen.click(speed);
    screen.click(dexterity);
    screen.search();
    screen.press_on(&OTHER_BOOTS.replace("Gloom Stride", "Dread Pace"));
    let chosen = screen.search();
    for key in ["pseudo.pseudo_increased_movement_speed", "pseudo.pseudo_total_dexterity"] {
        assert!(keys(&chosen).contains(&key), "{key}: {chosen:?}");
    }
    // A ring has nothing to do with it.
    screen.press_on(&OTHER_BOOTS.replace("Item Class: Boots", "Item Class: Rings"));
    assert!(!keys(&screen.search()).contains(&"pseudo.pseudo_total_dexterity"));
}

/// The last choice is that of the other pair.
#[test]
fn asking_once_more_is_no_new_choice_for_the_class() {
    let mut screen = Screen::with_boots();
    screen.click(SPEED);
    screen.search();
    screen.quote();
    screen.press_on(OTHER_BOOTS);
    screen.click("35% increased Movement Speed");
    screen.search();
    let habits = screen.state().settings.choices.clone();
    screen.state().entries[1].priced_at = Some(unix_now() - 700);
    screen.press_on(BOOTS);
    screen.click("Search again");
    assert!(screen.state().entries.iter().any(|entry| entry.custom.is_some() && entry.is_queued()));
    assert_eq!(screen.state().settings.choices, habits);
}

/// The page works on a copy of the settings, and the choice was made in the meantime or before.
#[test]
fn saving_the_settings_forgets_no_choice() {
    let mut screen = Screen::with_boots();
    screen.click(SPEED);
    screen.search();
    let before = screen.state().settings.choices.clone();
    assert_eq!(before["armour.boots"].len(), 1);
    screen.key(Key::Escape, Modifiers::NONE);
    screen.open_settings("Pricing");
    screen.click("Save");
    assert_eq!(screen.state().settings.choices, before);
}

#[test]
fn everything_the_item_has_is_seen_at_once() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.size.y = 820.0;
    screen.press_on(BOW);
    let last = screen.find("Critical Hit Chance: 5%").y;
    let fold = screen.find("Collapse").y;
    assert!((20.0..60.0).contains(&(fold - last)), "the button stands right below the last row: {last} and {fold}");
    // In a low window the rows are scrolled, and the way to search stays.
    screen.size.y = 420.0;
    screen.wait();
    assert!(screen.sees("Search") && screen.sees("wiki") && !screen.sees("Critical Hit Chance: 5%"));
    screen.scroll(screen.find("Total DPS: 173"), -400.0);
    assert!(screen.sees("Critical Hit Chance: 5%"));
}

/// The panel gets the keyboard only when it asks for it, so nothing may depend on having it before.
#[test]
fn a_field_works_while_the_game_is_in_front() {
    let mut screen = Screen::with_boots();
    screen.has_keyboard = Some(false);
    screen.click_at(screen.field(LIFE, MIN));
    screen.type_in("110");
    assert_eq!((screen.limit(LIFE, MIN).as_str(), screen.asked()), ("110", vec!["take the keyboard".to_string()]));
    screen.click_at(screen.field(LIFE, MAX));
    assert_eq!(screen.asked(), Vec::<String>::new(), "another field goes on with it");
    // A click into the game ends it, and one into the field begins it again.
    screen.has_keyboard = Some(false);
    screen.wait();
    assert_eq!(screen.asked(), ["give the keyboard back"]);
    screen.type_in("5");
    assert_eq!(screen.limit(LIFE, MAX), "134");
    screen.click_at(screen.field(LIFE, MIN));
    screen.type_in("99");
    screen.key(Key::Enter, Modifiers::NONE);
    assert!(screen.chosen().contains(&("pseudo.pseudo_total_life".into(), 9_900)));
}

/// The hotkeys do not wait until somebody looks at the panel again.
#[test]
fn a_panel_hidden_while_somebody_types_gives_the_keyboard_back() {
    let mut screen = Screen::with_boots();
    screen.has_keyboard = Some(false);
    screen.click_at(screen.field(LIFE, MIN));
    screen.type_in("110");
    assert_eq!(screen.asked(), ["take the keyboard"]);
    screen.hidden_frame();
    screen.hidden_frame();
    assert_eq!(screen.asked(), ["give the keyboard back"]);
    // When it is back, the number is still there, and the game keeps the keyboard.
    screen.has_keyboard = Some(false);
    screen.wait();
    assert_eq!((screen.limit(LIFE, MIN).as_str(), screen.asked()), ("110", Vec::new()));
}

/// Whoever types sees what they change.
#[test]
fn the_fields_of_a_low_window_come_into_sight() {
    let mut screen = Screen::with_boots();
    screen.size.y = 340.0;
    screen.wait();
    assert!(screen.stops(Key::Tab, Modifiers::NONE) > 15);
}

#[test]
fn an_emptied_chip_is_switched_off() {
    let level = |screen: &Screen| screen.chosen().iter().filter(|(key, _)| key.starts_with("ilvl")).count();
    let mut screen = Screen::with_boots();
    screen.has_keyboard = Some(false);
    screen.press_button(screen.find("81"), PointerButton::Secondary);
    assert!(!screen.sees("81"));
    // Esc is a hotkey while the game is in front.
    screen.state().close_popup();
    screen.wait();
    let id = screen.state().entries[0].id;
    screen.state().open_popup(id, false);
    screen.wait();
    assert!(screen.sees("81"));
    screen.search();
    assert_eq!(level(&screen), 0);
}

#[test]
fn a_letter_does_not_empty_a_field() {
    let mut screen = Screen::with_boots();
    screen.click_at(screen.field(LIFE, MIN));
    screen.type_in("q");
    assert_eq!(screen.limit(LIFE, MIN), "120");
}

#[test]
fn tab_goes_from_field_to_field() {
    let mut screen = Screen::with_boots();
    screen.click_at(screen.field(RESISTANCE, MIN));
    for number in ["81", "82", "83"] {
        screen.key(Key::Tab, Modifiers::NONE);
        screen.type_in(number);
    }
    assert_eq!([screen.limit(RESISTANCE, MAX), screen.limit(LIFE, MIN), screen.limit(LIFE, MAX)], ["81", "82", "83"]);
    assert_eq!(screen.asked(), ["take the keyboard"]);
}

#[test]
fn a_search_changes_no_choice() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.press_on(&BOOTS.replace("Quality: +20% (augmented)\n", ""));
    let usual = screen.find("Pseudo");
    screen.click(SPEED);
    screen.click_at(screen.field(LIFE, MIN));
    screen.type_in("99");
    screen.click("Base item");
    screen.search();
    screen.quote();
    // The other tab is as it was, and so are the numbers of a row that is switched off.
    screen.click_at(usual);
    assert!(screen.sees("3 of 6, stats"));
    screen.click(LIFE);
    screen.search();
    screen.quote();
    screen.click(LIFE);
    assert_eq!(screen.limit(LIFE, MIN), "99");
}

#[test]
fn a_new_answer_begins_with_the_cheapest() {
    let mut screen = Screen::with_boots();
    let offers = |currency: &str| (1..=40).map(|i| listing(&format!("{currency} {i}"), i as f64, currency)).collect::<Vec<_>>();
    screen.search();
    screen.answer(offers("exalted"));
    screen.scroll(screen.find("5 exalted"), -2_000.0);
    assert!(!screen.sees("1 exalted"));
    screen.click(SPEED);
    screen.search();
    screen.answer(offers("divine"));
    assert!(screen.sees("1 divine"));
}

/// The first answer may take the place of some rows, but a click on one of them moves nothing.
#[test]
fn a_click_moves_nothing_in_a_low_window_either() {
    let mut screen = Screen::with_boots();
    screen.size.y = 480.0;
    screen.wait();
    screen.search();
    screen.quote();
    screen.scroll(screen.find(RESISTANCE), -2_000.0);
    let before = screen.texts.clone();
    screen.click(SPEED);
    assert_eq!(screen.moved(&before), Vec::<String>::new());
}

#[test]
fn the_way_to_search_is_there_in_the_lowest_window() {
    for height in [540.0, 480.0, 420.0, 360.0, 333.0] {
        let mut screen = Screen::with_stones(Settings::default());
        screen.size.y = height;
        screen.press_on(BOW);
        screen.asked();
        screen.search();
        assert!(screen.asked().iter().all(|call| !call.starts_with("open")), "{height}");
        screen.quote();
        let bottom = screen.texts.iter().filter(|(text, _)| text.ends_with("ex)")).map(|(_, place)| place.bottom()).fold(0.0, f32::max);
        let links = screen.texts.iter().find(|(text, _)| text == "wiki").map_or(height, |(_, place)| place.top());
        assert!(bottom <= links, "{height}: the listings end at {bottom}, and the links begin at {links}");
    }
}

#[test]
fn whatever_was_folded_can_be_unfolded() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.press_on("Item Class: Rings\nRarity: Rare\nX\nIron Ring\n--------\nItem Level: 80\n--------\n{ Prefix Modifier }\nSomething that was added to the game yesterday\n--------\nCorrupted\n");
    let unknown = "Something that was added to the game yesterday";
    assert!(screen.sees(unknown));
    screen.click("Collapse");
    assert!(!screen.sees(unknown));
    screen.click("Stats ignored");
    assert!(screen.sees(unknown));
}

#[test]
fn prices_are_told_as_the_sellers_wrote_them() {
    let mut screen = Screen::with_boots();
    screen.search();
    let offers = [
        (1.25, "divine"),
        (0.04, "divine"),
        (3.0, "greater-orb-of-transmutation"),
        (3.0, "perfect-orb-of-augmentation"),
        (2.0, "greater-essence-of-ice"),
    ];
    let mut offers: Vec<Listing> = offers.map(|(amount, currency)| listing(&format!("{amount} {currency}"), amount, currency)).to_vec();
    offers[0].of_tab = true;
    screen.answer(offers);
    for text in ["1.25 divine", "0.04 divine", "?"] {
        assert!(screen.sees(text), "{text}: {:?}", screen.texts);
    }
    for start in ["3 G. transmute", "3 P. aug", "2 greater-essence-of-ice"] {
        assert!(screen.texts.iter().any(|(text, _)| text.starts_with(start)), "{start}: {:?}", screen.texts);
    }
    assert_eq!(screen.texts.iter().filter(|(text, _)| text == "?").count(), 1);
}

#[test]
fn a_cannon_is_searched_for_by_its_type() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.press_on("Item Class: Crossbows\nRarity: Rare\nX\nTrarthan Cannon\n--------\nPhysical Damage: 95-219\nAttacks per Second: 1.40\n--------\nItem Level: 60\n");
    screen.click("Trarthan Cannon");
    assert!(!screen.sees("Category: Crossbow"));
    assert!(keys(&screen.search()).contains(&"exact_type"));
}

const BELT: &str = "Item Class: Belts\nRarity: Unique\nMageblood\nUtility Belt\n--------\nItem Level: 81\n--------\n{ Implicit Modifier }\n20% of Flask Recovery applied Instantly\n{ Implicit Modifier — Charm }\nHas 2(1-3) Charm Slots\n--------\n{ Unique Modifier }\nLegacy of Topaz(Amethyst-Topaz) — Unscalable Value\n{ Unique Modifier }\nLegacy of Topaz(Amethyst-Topaz) — Unscalable Value\n{ Unique Modifier }\nLegacy of Gold(Amethyst-Topaz) — Unscalable Value\n{ Unique Modifier }\nAll Mage's Legacies have 40(25-50)% increased effect per duplicate Mage's Legacy you have\n";

/// It is the same popup, but with the name, and only what differs from one to another is there from the beginning.
#[test]
fn a_unique_item_is_searched_for_by_its_name() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.press_on(BELT);
    let place = screen.find("Mageblood  ·  Utility Belt");
    for text in ["Not Corrupted", "2 of 5, stats", "Legacy of Topaz", "variant x 2", "Legacy of Gold", "Has 2 Charm Slots"] {
        assert!(screen.sees(text), "{text}: {:?}", screen.texts);
    }
    assert_eq!(screen.limit("Legacy of Topaz", MIN), "2");
    // What every one of them has is hidden, and it has nothing that one could craft with.
    for text in ["Item Level:", "Category: Belt", "20% of Flask Recovery applied Instantly", "Base item", "CoE"] {
        assert!(!screen.sees(text), "{text}");
    }
    screen.click("Hidden");
    assert!(screen.sees("20% of Flask Recovery applied Instantly") && !screen.sees("Legacy of Gold"));
    screen.click("Hidden");
    // There is nothing else to ask for instead of the name.
    screen.click_at(place);
    assert!(screen.state().entries[0].custom.is_none() && !screen.state().entries[0].is_queued(), "only Search searches");
    let chosen = screen.search();
    assert_eq!(chosen, [("explicit.stat_264262054|5".into(), 100), ("explicit.stat_264262054|14".into(), 200)]);
    screen.asked();
    screen.click("wiki");
    screen.click("poedb");
    assert_eq!(screen.asked(), ["open https://www.poe2wiki.net/wiki/Mageblood", "open https://poe2db.tw/us/Mageblood"]);
    // Nobody has to choose less of nothing.
    screen.click("Legacy of Topaz");
    screen.click("Legacy of Gold");
    screen.search();
    screen.answer(Vec::new());
    assert!(screen.sees("Nobody sells one like it on these terms"), "{:?}", screen.texts);
    assert!(screen.sees("Click “Instant” to change them"));
    screen.click("Instant");
    screen.click("Offline & Online");
    screen.answer(Vec::new());
    assert!(screen.sees("Nobody sells one like it right now"), "{:?}", screen.texts);
    // The panel remembers nothing of that for other belts.
    assert!(screen.state().settings.choices.is_empty());
}

/// Only this type is searched for, and most unique items have more than one.
#[test]
fn a_unique_item_tells_its_type() {
    let is_cut = |class: &str, name: &str, base: &str| {
        let mut screen = Screen::with_stones(Settings::default());
        screen.press_on(&format!("Item Class: {class}\nRarity: Unique\n{name}\n{base}\n--------\nItem Level: 81\n"));
        let place = |text: &str| screen.texts.iter().find(|(known, _)| known == text).unwrap_or_else(|| panic!("{:?}", screen.texts)).1;
        let (line, label) = (place(&format!("{name}  ·  {base}")), place("Not Corrupted"));
        assert!(line.right() < label.left(), "{line:?} {label:?}");
        // What has no room is in the hint.
        screen.hover(line.left_center());
        screen.sees(&format!("{name}\n{base}"))
    };
    assert!(!is_cut("Body Armours", "Tabula Rasa", "Runeforged Garment"));
    assert!(is_cut("Helmets", "Mask of the Stitched Demon", "Runemastered Feathered Tiara"));
}

/// Without a name it is compared with others that may be something else, and the player has to know that.
#[test]
fn a_unique_item_without_a_known_name_says_so() {
    let notice = |text: &str| {
        let mut screen = Screen::with_stones(Settings::default());
        screen.press_on(text);
        let all = screen.texts.iter().find(|(text, _)| text.starts_with("Compared with")).map(|(text, _)| text.clone());
        (all.unwrap_or_default(), screen.sees("Rawhide Belt"))
    };
    let unidentified = "Item Class: Belts\nRarity: Unique\nRawhide Belt\n--------\nItem Level: 81\n--------\nUnidentified\n";
    assert_eq!(notice(unidentified), ("Compared with other unidentified unique ones of its type".into(), true));
    let german = "Gegenstandsklasse: Gürtel\nSeltenheit: Einzigartig\nNeuestes Ding\nRawhide Belt\n--------\nGegenstandsstufe: 81\n";
    assert_eq!(notice(german), ("Compared with other unique ones of its type".into(), true));
    // The English client writes a new name like trade.
    assert_eq!(notice("Item Class: Belts\nRarity: Unique\nNewest Thing\nRawhide Belt\n--------\nItem Level: 81\n").0, "");
    assert_eq!(notice(BELT).0, "");
}
