//! Made-up items, sellers, proxies and pictures.

use app::{Shared, Status};
use item::{table, Measure};
use net::{Health, Network, RouteStatus, Source, Usage};
use pricing::{price_now, Conditions, Engine};
use serde_json::Value;
use settings::Settings;
use std::sync::Arc;
use std::time::{Duration, Instant};
use trade::{unix_now, Call, Icon, Listing, Market, Rates, SearchResult};

/// Sellers who ask for more and more.
pub struct Fair;

fn listing(i: usize) -> Listing {
    Listing {
        seller: format!("Seller#{i:04}"),
        amount: 10.0 + i as f64,
        currency: if i.is_multiple_of(3) { "chaos" } else { "exalted" }.into(),
        indexed: Some(unix_now() - 60 * i as i64),
        instant: true,
        corrupted: false,
        values: (0..5).map(|p| (Measure::Property(p), 90)).collect(),
        ..Listing::default()
    }
}

impl Market for Fair {
    fn leagues(&mut self) -> Call<Vec<String>> {
        Box::new(|| Ok(vec!["Standard".into()]))
    }
    fn search(&mut self, _: &str, _: &Value) -> Result<Call<SearchResult>, Instant> {
        Ok(Box::new(|| Ok(SearchResult { id: "id".into(), ids: (0..100).map(|n| n.to_string()).collect(), total: 100 })))
    }
    fn fetch(&mut self, _: &str, ids: &[String]) -> Result<Call<Vec<Listing>>, Instant> {
        let listings = ids.iter().map(|id| listing(id.parse().unwrap())).collect();
        Ok(Box::new(|| Ok(listings)))
    }
    fn rates(&mut self, _: &str) -> Call<Rates> {
        Box::new(|| Ok(rates()))
    }
}

pub fn rates() -> Rates {
    Rates::fixed(&[("divine", 300.0), ("chaos", 10.0)])
}

pub fn stone(i: usize) -> String {
    let (rarity, pack, monsters) = (16 + i % 40, 10 + i % 17, 15 + i % 23);
    format!(
        "Item Class: Waystones\nRarity: Rare\nStone Number {i}\nWaystone (Tier {})\n--------\nMonster Level: 79\nRevives Available: 0 (augmented)\nItem Rarity: +{rarity}% (augmented)\nPack Size: +{pack}% (augmented)\nMonster Rarity: +{monsters}% (augmented)\nWaystone Drop Chance: +100% (augmented)\n--------\nItem Level: 81\n--------\n{{ Prefix Modifier \"Puncturing\" (Tier: 1) }}\nMonsters have 18(15-20)% chance to inflict Bleeding on Hit\n{{ Prefix Modifier \"Venomous\" (Tier: 1) }}\nMonsters have 30(27-33)% chance to Poison on Hit\n{{ Suffix Modifier \"of Fatigue\" (Tier: 1) }}\nPlayers have 27(30-25)% less Cooldown Recovery Rate\n--------\nCan be used in a Map Device, allowing you to enter a Map. Waystones can only be used once.\n",
        11 + i % 6
    )
}

pub fn tablet(i: usize) -> String {
    let base = table::types()[i % table::types().len()].name();
    format!(
        "Item Class: Tablet\nRarity: Rare\nPlanar Challenge {i}\n{base}\n--------\nItem Level: 81\n--------\n{{ Implicit Modifier }}\nAdds something to a Map\n{} uses remaining\n--------\n{{ Prefix Modifier }}\n{}(5-7)% increased Pack Size in Map\n{{ Prefix Modifier }}\nMap has {}(30-40)% increased Magic Monsters\n{{ Suffix Modifier }}\nMap contains 2 additional Shrines\n",
        1 + i % 10,
        5 + i % 3,
        30 + i % 11
    )
}

/// A list where everything has its price.
pub fn full(count: usize) -> Arc<Shared> {
    let settings = Settings { league: "Standard".into(), price_marks: true, ..Settings::default() };
    let shared = Shared::new(settings.clone());
    let mut engine = Engine::default();
    let mut state = shared.lock();
    state.rates = Some(rates());
    for i in 0..count {
        assert!(state.add(&if i % 3 == 2 { tablet(i) } else { stone(i) }));
        let entry = &mut state.entries[0];
        let result = price_now(&mut engine, &mut Fair, &entry.item, None, &settings, &rates()).unwrap();
        let conditions = Conditions::new(&entry.item, None, &settings);
        entry.set_result(result, conditions, &settings);
        entry.status = Status::Done;
    }
    drop(state);
    shared
}

/// A picture as large as the real ones.
pub fn orb(name: &str) -> Icon {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 64, 64);
    encoder.set_color(png::ColorType::Rgba);
    let pixels: Vec<u8> = (0..64 * 64).flat_map(|i| [i as u8, (i / 64 * 4) as u8, 90, if i % 64 > 8 { 255 } else { 0 }]).collect();
    encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
    Icon { name: name.into(), png }
}

/// As many proxies as may be used, written the way the settings keep them.
pub fn proxies() -> Vec<String> {
    (0..100).map(|i| format!("http://user{i}:secret{i}@10.0.{}.{}:8080", i / 10, i % 10)).collect()
}

/// All of them work and have been used.
pub fn network(proxies: &[String]) -> Network {
    let later = Instant::now() + Duration::from_secs(3600);
    let usage = [(5, 4, 10), (15, 12, 60), (30, 24, 300), (600, 580, 21600)].map(|(max, allowed, period)| Usage {
        max,
        allowed,
        period,
        ends: vec![later; max as usize / 2],
    });
    let status = |source: &String| RouteStatus {
        source: source.clone(),
        name: Source::parse(source).unwrap().name(),
        health: Health::Works,
        limited_until: None,
        usage: usage.to_vec(),
    };
    Network { routes: proxies.iter().map(status).collect(), ..Network::default() }
}
