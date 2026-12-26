//! Rare items: the player chooses what a similar one must have, and then sees what such ones cost.

use super::*;
use item::testing::BOOTS;
use pricing::testing::quoted;

impl Screen {
    /// The popup of boots, which are on top of three waystones. Nothing was searched for yet.
    fn with_boots() -> Self {
        let mut screen = Self::with_stones(Settings::default());
        screen.press_on(BOOTS);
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

    /// Four sellers have such boots, and the cheapest of them asks this many Chaos Orbs.
    fn quote(&mut self, cheapest: f64) {
        let mut state = self.state();
        let (settings, rates) = (state.settings.clone(), state.rates.unwrap());
        let entry = &mut state.entries[0];
        let chosen = entry.custom.clone().unwrap();
        let listing = |i: usize| Listing {
            seller: format!("Cobbler {i}"),
            amount: cheapest * (i + 1) as f64,
            currency: "chaos".into(),
            indexed: Some(unix_now() - 7200 * i as i64),
            instant: true,
            corrupted: false,
            values: chosen.iter().map(|(measure, value)| (*measure, value + 100 * i as i32)).collect(),
            lines: vec!["+38% to Fire Resistance".into(), "20% increased Light Radius".into()],
        };
        let (result, conditions) = quoted(&entry.item, &chosen, (0..4).map(listing), &rates, &settings);
        entry.set_result(result, conditions, &settings);
        entry.status = Status::Done;
        drop(state);
        self.wait();
    }

    fn chosen(&self) -> Option<Vec<(String, i32)>> {
        let custom = self.state().entries[0].custom.clone();
        Some(custom?.into_iter().map(|(measure, limit)| (measure.key(), limit)).collect())
    }
}

#[test]
fn nothing_is_searched_for_before_the_player_has_chosen() {
    let mut screen = Screen::with_boots();
    for text in ["Not searched yet", "What must a similar one have?", "Fortress Sabatons  ·  5 modifiers"] {
        assert!(screen.sees(text), "{text}");
    }
    // Everything the item has is there, in the words of the game, and how good it is.
    let numbers = ["Armour: 418", "Item Level: 81", "Quality: 20%", "Boots"];
    let lines = ["+71% total Elemental Resistance", "30% increased Movement Speed", "+124 to maximum Life", "T3"];
    for text in numbers.into_iter().chain(lines) {
        assert!(screen.sees(text), "{text}");
    }
    assert!(!screen.sees("Choose none"), "nothing is chosen yet");
    screen.click("Search");
    assert_eq!((screen.chosen(), screen.state().entries[0].is_queued()), (None, false));
    screen.click("Something that was added to the game yesterday");
    assert!(screen.sees("not on trade"));
    screen.click("Search");
    assert_eq!(screen.chosen(), None, "trade cannot be asked for that");
}

#[test]
fn a_click_chooses_what_is_searched_for() {
    let mut screen = Screen::with_boots();
    screen.click("+124 to maximum Life");
    screen.click("30% increased Movement Speed");
    screen.click("+71% total Elemental Resistance");
    // A tenth less is good enough, as the settings say.
    assert!(screen.sees("≥ 112") && screen.sees("≥ 27%") && screen.sees("≥ 64%"));
    let limit = screen.find("≥ 27%");
    screen.click_at(limit + vec2(39.0, 0.0));
    assert!(screen.sees("≥ 28%"), "the plus asks for more");
    screen.click_at(screen.find("≥ 112") - vec2(39.0, 0.0));
    assert!(screen.sees("≥ 110"), "and the minus for less, in round steps");
    screen.click("+71% total Elemental Resistance");
    assert!(!screen.sees("≥ 64%"), "another click takes it back");
    // What every item has is in chips, with the signs at both ends. A click moves none of them.
    let quality = screen.find("Quality: 20%");
    screen.click("Item Level: 81");
    screen.click_at(screen.find("Item Level ≥ 81") - vec2(54.0, 0.0));
    assert!(screen.sees("Item Level ≥ 80"), "it begins with its own level, and every one counts");
    assert_eq!(screen.find("Quality: 20%"), quality);
    screen.click("Item Level ≥ 80");
    assert!(screen.sees("Item Level: 81"));
    screen.click("Search");
    let wanted = [("explicit.stat_3299347043", 11_000), ("explicit.stat_2250533757", 2_800)];
    let mut chosen = screen.chosen().unwrap();
    chosen.sort_by_key(|(_, limit)| -limit);
    assert_eq!(chosen, wanted.map(|(key, limit)| (key.to_string(), limit)));
    assert!(screen.state().entries[0].is_queued());
    // Nothing moves when the answer is there.
    let before = screen.texts.clone();
    screen.quote(6.0);
    assert!(screen.sees("4 listed"));
    assert_eq!(screen.moved(&before), Vec::<String>::new());
}

#[test]
fn a_click_moves_nothing_and_never_loses_a_limit() {
    let mut screen = Screen::with_boots();
    let before = screen.texts.clone();
    screen.click("+124 to maximum Life");
    assert_eq!(screen.moved(&before), Vec::<String>::new());
    screen.click_at(screen.find("≥ 112") - vec2(39.0, 0.0));
    // Whoever misses the sign clicks on the number.
    screen.click("≥ 110");
    assert!(screen.sees("≥ 110"));
    screen.click("+124 to maximum Life");
    assert!(!screen.sees("≥ 110"));
}

/// To choose is work, and the player may look at something else in between.
#[test]
fn a_choice_waits_while_another_item_is_looked_at() {
    let mut screen = Screen::with_boots();
    screen.click("+124 to maximum Life");
    screen.click("30% increased Movement Speed");
    screen.click_at(screen.find("≥ 27%") + vec2(39.0, 0.0));
    screen.key(Key::Escape, Modifiers::NONE);
    screen.click("Second Stone");
    assert!(!screen.sees("≥ 28%"));
    screen.click("Doom Track");
    assert!(screen.sees("≥ 28%") && screen.sees("≥ 112"));
    // The usual limits follow the settings, and the one that was moved does not.
    let settings = Settings { similarity: 80, ..screen.state().settings.clone() };
    screen.state().apply_settings(settings);
    screen.wait();
    assert!(screen.sees("≥ 28%") && screen.sees("≥ 99"));
}

#[test]
fn a_pasted_rare_item_asks_what_matters() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.on_the_clipboard(OTHER_BOOTS);
    screen.click("Paste");
    assert!(screen.sees("What must a similar one have?") && screen.sees("35% increased Movement Speed"));
}

/// It takes the whole panel, and what was there before comes back.
#[test]
fn the_popup_leaves_everything_as_it_was() {
    let mut screen = Screen::with_stones(Settings::default());
    screen.click("Maps");
    let before = screen.texts.clone();
    screen.press_on(BOOTS);
    assert!(screen.sees("What must a similar one have?") && !screen.sees("Prices") && !screen.sees("Shop"));
    screen.key(Key::Escape, Modifiers::NONE);
    assert_eq!(screen.texts.len(), before.len());
    assert!(!screen.asked.0.lock().unwrap().contains(&"minimize".to_string()));
    // Its row opens it again, and the details stay with the waystone they were about.
    screen.click("Prices");
    assert!(screen.sees("Not searched") && !screen.sees("What must a similar one have?") && screen.shows_details());
    screen.click("Doom Track");
    assert!(screen.sees("What must a similar one have?") && screen.state().settings.details_open);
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
    assert!(!screen.sees("What must a similar one have?") && screen.sees("Nothing to price yet"));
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
    assert!(screen.sees("Gloom Stride"));
    screen.key(Key::Escape, Modifiers::NONE);
    assert_eq!(screen.asked.0.lock().unwrap().iter().filter(|call| *call == "minimize").count(), 1);
}

#[test]
fn a_row_tells_what_a_rare_item_is() {
    let mut screen = Screen::with_boots();
    screen.key(Key::Escape, Modifiers::NONE);
    let row = |screen: &Screen, part: &str| screen.texts.iter().any(|(text, _)| text == part);
    let corrupted = OTHER_BOOTS.replace("--------\nItem Level", "--------\nCorrupted\n--------\nItem Level");
    let normal = "Item Class: Helmets\nRarity: Normal\nDivine Crown\n--------\nArmour: 174\n--------\nItem Level: 81\n";
    assert!(screen.state().add(&corrupted) && screen.state().add(normal));
    screen.wait();
    let mods = "35% increased Movement Speed  ·  +40% to Fire Resistance  ·  +25 to Dexterity";
    assert!(row(&screen, &format!("Wrapped Sandals  ·  Corrupted  ·  {mods}")), "{:?}", screen.texts);
    assert!(row(&screen, "No modifiers"), "its type is its name");
}

#[test]
fn what_the_sellers_ask_is_told_and_no_price_suggested() {
    let mut screen = Screen::with_boots();
    screen.click("+124 to maximum Life");
    screen.click("Search");
    screen.quote(6.0);
    for text in ["from", "6", "4 listed", "Listed", "Life", "112"] {
        assert!(screen.sees(text), "{text}");
    }
    for text in ["Rough guess", "Approximate", "Reliable", "No price", "Note"] {
        assert!(!screen.sees(text), "{text}");
    }
    assert!(screen.texts.iter().any(|(text, _)| text.contains("the first 4 ask 6 – 24 chaos")));
    // The other modifiers of a listing tell what the money is for.
    let row = screen.texts.iter().find(|(text, _)| text == "2 h ago").unwrap().1.center();
    screen.hover(row);
    assert!(screen.sees("Cobbler 1") && screen.sees("20% increased Light Radius"));
    // It says nothing about the worth of the boots, so it is not added up.
    assert_eq!(screen.state().total().0, 1);
}

#[test]
fn a_choice_is_changed_after_a_search() {
    let mut screen = Screen::with_boots();
    screen.click("+124 to maximum Life");
    screen.click("Search");
    screen.quote(6.0);
    screen.click("Search");
    assert!(!screen.state().entries[0].is_queued(), "it was searched for just now");
    // What was chosen is still there, together with the prices.
    screen.click("30% increased Movement Speed");
    assert!(screen.sees("Reset") && screen.sees("≥ 27%") && screen.sees("≥ 112"));
    screen.click("Reset");
    assert!(!screen.sees("Reset") && !screen.sees("≥ 27%"));
    screen.click("+124 to maximum Life");
    screen.click("Search");
    assert_eq!(screen.chosen().unwrap().len(), 1, "without anything there is nothing to search for");
    screen.click("+38% to Fire Resistance");
    screen.click("Search");
    assert_eq!(screen.chosen(), Some(vec![("explicit.stat_3372524247".into(), 3_400)]));
    // The older answer stays until the new one comes.
    assert!(screen.sees("6") && screen.sees("4 listed"));
}

#[test]
fn nothing_similar_is_said_in_so_many_words() {
    let mut screen = Screen::with_boots();
    screen.click("+124 to maximum Life");
    screen.click("Search");
    let answer = |screen: &mut Screen, offers: Vec<Listing>| {
        let mut state = screen.state();
        let (settings, rates) = (Settings { account: "Me#1234".into(), ..state.settings.clone() }, state.rates.unwrap());
        let entry = &mut state.entries[0];
        let (result, conditions) = quoted(&entry.item, &entry.custom.clone().unwrap(), offers, &rates, &settings);
        entry.set_result(result, conditions, &settings);
        entry.status = Status::Done;
        drop(state);
        screen.wait();
    };
    answer(&mut screen, Vec::new());
    assert!(screen.sees("No similar listings"));
    let hint = "is selling anything with all of that right now. Choose less or lower a limit above, and search again.";
    assert!(screen.sees(&format!("Nobody {hint}")));
    // Trade has found one, but it is what the player sells.
    let own = pricing::testing::listing("Me#1234", 5.0, "chaos");
    answer(&mut screen, vec![own.clone()]);
    assert!(screen.sees("1 listed") && screen.sees(&format!("Nobody else {hint}")));
    // A single price is no range.
    answer(&mut screen, vec![Listing { seller: "Ann".into(), ..own }]);
    assert!(screen.sees("1 listed") && !screen.texts.iter().any(|(text, _)| text.contains("the first")));
}

#[test]
fn the_values_of_the_listings_fit_into_their_columns() {
    use crate::format::{code, narrow};
    assert_eq!([150_800, 33_317, 3_642, 653, 133, -1_250].map(narrow), ["1508", "333", "36.4", "6.53", "1.33", "-12.5"]);
    let head = |line: &str| {
        let text = format!("Item Class: Gloves\nRarity: Rare\nX\nY\n--------\n{{ Prefix Modifier }}\n{line}\n");
        let own = item::parse(&text).unwrap().gear().unwrap().own.iter().rev().find_map(|own| own.what).unwrap();
        code(own)
    };
    let lines =
        ["+150 to Accuracy Rating", "+61 to Armour", "62% increased Armour", "Adds 11 to 23 Fire damage to Attacks", "+30 to Spirit"];
    assert_eq!(lines.map(head), ["Acc.", "+AR", "%AR", "Fire d.", "Spirit"]);
}

/// Another pair: faster, with one resistance and without Life.
const OTHER_BOOTS: &str = "Item Class: Boots\nRarity: Rare\nGloom Stride\nWrapped Sandals\n--------\nItem Level: 80\n--------\n{ Prefix Modifier }\n35% increased Movement Speed\n{ Suffix Modifier }\n+40% to Fire Resistance\n{ Suffix Modifier }\n+25 to Dexterity\n";

#[test]
fn the_next_one_of_the_class_has_the_same_lines_chosen() {
    let mut screen = Screen::with_boots();
    for text in ["+124 to maximum Life", "30% increased Movement Speed", "+71% total Elemental Resistance"] {
        screen.click(text);
    }
    screen.click("Search");
    screen.press_on(OTHER_BOOTS);
    // The limits are its own, and it is still the player who begins the search.
    assert!(screen.sees("≥ 32%") && screen.sees("≥ 36%") && !screen.sees("≥ 23"));
    assert!(screen.state().entries[0].needs_choice());
    screen.click("Search");
    let chosen = [("pseudo.pseudo_total_elemental_resistance", 3_600), ("explicit.stat_2250533757", 3_200)];
    assert_eq!(screen.chosen(), Some(chosen.map(|(key, limit)| (key.to_string(), limit)).to_vec()));

    // These had no Life, so it is still wanted on the next ones, and a ring has nothing to do with it.
    screen.press_on(&BOOTS.replace("Doom Track", "Dire Span"));
    assert!(screen.sees("≥ 112") && screen.sees("≥ 27%") && screen.sees("≥ 64%"));
    screen.press_on(&OTHER_BOOTS.replace("Item Class: Boots", "Item Class: Rings"));
    assert!(!screen.sees("≥ 32%"));
}

#[test]
fn what_was_chosen_from_the_beginning_can_be_taken_back() {
    let mut screen = Screen::with_boots();
    screen.click("30% increased Movement Speed");
    screen.click("Search");
    screen.press_on(OTHER_BOOTS);
    screen.click("Choose none");
    assert!(!screen.sees("≥ 32%"));
    screen.wait();
    screen.click("Search");
    assert_eq!(screen.chosen(), None, "it does not come back by itself");
    screen.click("+25 to Dexterity");
    screen.click("Search");
    // From now on the speed is not wanted any more.
    screen.press_on(&OTHER_BOOTS.replace("Gloom Stride", "Dread Pace"));
    assert!(screen.sees("≥ 23") && !screen.sees("≥ 32%"));
}

/// The page works on a copy of the settings, and the choice was made in the meantime or before.
#[test]
fn saving_the_settings_forgets_no_choice() {
    let mut screen = Screen::with_boots();
    screen.click("30% increased Movement Speed");
    screen.click("Search");
    let before = screen.state().settings.choices.clone();
    assert_eq!(before["armour.boots"].len(), 1);
    screen.key(Key::Escape, Modifiers::NONE);
    screen.open_settings("Pricing");
    screen.click("Save");
    assert_eq!(screen.state().settings.choices, before);
}
