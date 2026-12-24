//! What is different about tablets: their uses, their modifiers and the limits for them.

use super::*;
use eframe::egui::pos2;
use pricing::testing::{wanting, IDLE_MODS};

#[test]
fn a_tablet_shows_its_type_and_uses() {
    let screen = Screen::with_tablet(wanting(&IDLE_MODS));
    for text in ["Breach Tablet", "Planar Challenge", "Uses left", "≥ 6", "≥ 18%", "≤ −18%", "required", "With 2 of 3 modifiers", "4 items"]
    {
        assert!(screen.sees(text), "{text}");
    }
    assert!(screen.texts.iter().any(|(text, _)| text.starts_with("7 uses  Pack Size 20%")));
}

#[test]
fn the_row_of_a_tablet_begins_with_what_players_pay_for() {
    let mut screen = Screen::with_stones(Settings::default());
    let mods = [
        "Monsters have 13% increased Effectiveness",
        "Map has 36% increased Magic Monsters",
        "45% increased Quantity of Hiveblood found in Map",
        "52% increased Quantity of Wombgifts found in Map",
    ];
    let text = |mods: &[&str]| {
        let mods: String = mods.iter().map(|line| format!("{{ Prefix Modifier }}\n{line}\n")).collect();
        format!("Item Class: Tablet\nRarity: Rare\nPlanar Challenge\nBreach Tablet\n--------\n7 uses remaining\n--------\n{mods}")
    };
    assert!(screen.state().add(&text(&mods)));
    screen.wait();
    let whole = "7 uses  Hiveblood 45%  Wombgifts 52%  Effectiveness 13%  Magic Monsters 36%";
    let place = screen.texts.iter().find(|(text, _)| text.trim_end() == whole).expect("in this order").1.center();
    assert!(!screen.sees(whole));
    screen.hover(place);
    assert!(screen.sees(whole), "the hint tells what the row has no place for");
    screen.click_at(place);
    assert!(!screen.sees("Planar Challenge"), "a click on it is a click on the row");

    assert!(screen.state().add(&text(&mods[2..])));
    screen.wait();
    let short = "7 uses  Hiveblood 45%  Wombgifts 52%";
    screen.hover(screen.texts.iter().find(|(text, _)| text.trim_end() == short).unwrap().1.center());
    assert!(!screen.sees(short), "there is nothing to add");
}

#[test]
fn limits_of_a_tablet_are_changed_by_hand() {
    let mut screen = Screen::with_tablet(wanting(&IDLE_MODS));
    let measures = screen.state().entries[0].item.measures();
    let [uses, pack, reroll] = [0, 1, 3].map(|i| measures[i].0);
    screen.click_at(screen.find("≥ 6") + vec2(28.0, 0.0));
    assert!(screen.sees("≥ 7"));
    let limit = screen.find("≤ −18%");
    // It is alone in its line, so its plus is far away. More of what is reduced is worse.
    screen.click_at(pos2(SIZE.x - 23.0, limit.y));
    assert!(screen.sees("≤ −16%"));
    // A modifier without a number is either needed or not.
    screen.click("required");
    assert!(!screen.sees("required"));
    screen.click("any");
    assert!(screen.sees("required"));
    screen.click("required");
    screen.click("Search again");
    assert_eq!(screen.state().entries[0].custom, Some(vec![(uses, 7), (pack, 18), (reroll, -16)]));
    screen.click("Reset");
    assert!(screen.sees("≤ −18%") && screen.sees("required") && !screen.sees("Reset"));
}

#[test]
fn a_tablet_found_without_one_of_its_modifiers_says_so() {
    let mut screen = Screen::with_tablet(wanting(&IDLE_MODS));
    assert!(screen.sees("With 2 of 3 modifiers"));
    // The game says "reduced", and trade calls the same a negative increase.
    screen.hover(screen.find("Reroll Cost"));
    assert!(screen.sees("Rerolling Favours at Ritual Altars in Map costs 20% reduced Tribute"));
    assert!(screen.sees("They may lack 1 of the modifiers."));
    // Limits chosen by hand are what a listing must have.
    screen.click_at(screen.find("≥ 6") + vec2(28.0, 0.0));
    assert!(screen.sees("All needed") && !screen.sees("With 2 of 3 modifiers"));
    screen.click("Reset");
    assert!(!screen.sees("All needed"));
    // The listings that are left out do not hide it.
    screen.state().entries[0].result.as_mut().unwrap().estimate.unknown_currency = 2;
    screen.wait();
    assert!(screen.sees("With 2 of 3 modifiers") && screen.sees("2 skipped"));
}

#[test]
fn a_unique_tablet_that_is_not_known_says_so() {
    let mut screen = Screen::with_tablet(Settings::default());
    let notice = "Compared with other unique ones";
    for (name, known) in [("Visions of Paradise", true), ("Something New", false)] {
        let text = format!("Item Class: Tablet\nRarity: Unique\n{name}\nRitual Tablet\n--------\n5 uses remaining\n");
        assert!(screen.state().add(&text));
        screen.wait();
        let told = screen.texts.iter().any(|(text, _)| text.contains(notice));
        assert_eq!((screen.sees(name), told), (true, !known), "{name}");
    }
}

#[test]
fn a_modifier_nobody_pays_for_is_off_until_it_is_wanted() {
    let mut screen = Screen::with_tablet(Settings::default());
    assert!(screen.sees("any") && !screen.sees("required") && !screen.sees("With 2 of 3 modifiers"));
    screen.hover(screen.find("Reroll Cost"));
    assert!(screen.sees("Hardly anybody pays for it on tablets of this type."));
    screen.click("Modifiers 4");
    assert!(screen.sees("left out"));
    let line = "Rerolling Favours at Ritual Altars in Map costs 20% reduced Tribute";
    screen.click(line);
    assert_eq!(screen.state().settings.wanted_mods.len(), 1);
    assert!(screen.state().entries[0].is_outdated());
    // Trade does not know this one, and it is not a warning of the waystones either.
    assert!(screen.sees("not on trade"));
    screen.click("Something that was added to the game yesterday");
    assert!(screen.state().settings.warn_mods.is_empty());

    screen.open_settings("Search");
    screen.size.y = 1400.0;
    screen.wait();
    assert!(screen.sees("Modifiers of tablets added to the search"));
    screen.click("Remove");
    assert!(screen.state().settings.wanted_mods.is_empty());
    screen.click("Save");
    assert!(screen.state().settings.wanted_mods.is_empty(), "the page does not bring it back");
    screen.click(line);
    screen.click(line);
    assert_eq!(screen.state().settings.wanted_mods, Default::default());
}

#[test]
fn a_modifier_of_a_tablet_is_left_out_of_the_search() {
    let mut screen = Screen::with_tablet(Settings::default());
    let rarity = "12% increased Rarity of Items found in Map";
    let text = TABLET.replace("20(15-25)% increased Pack Size in Map", rarity);
    assert!(screen.state().add(&text));
    let id = screen.state().entries[0].id;
    screen.price(id, Some(20.0));
    screen.click("Modifiers 4");
    screen.click(rarity);
    assert_eq!(screen.state().settings.ignored_mods.len(), 1);
    assert!(screen.state().entries[0].is_outdated());
    screen.open_settings("Search");
    screen.size.y = 1400.0;
    screen.wait();
    assert!(screen.sees("Modifiers of tablets left out of the search"));
    screen.click("Remove");
    assert!(screen.state().settings.ignored_mods.is_empty());
}
