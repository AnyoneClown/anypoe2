//! The list as it is kept until the next start of the program: `list.json` next to it.
//!
//! An item is kept as the text the game has copied, and its price as the listings it comes from. Everything
//! else is worked out of these again, so another version of the program may do it in another way.

use super::entry::{Entry, Status};
use super::maps::Maps;
use super::shop::{Sale, Shop, Ware};
use super::State;
use item::Limits;
use journal::{Experience, Look};
use pricing::{Conditions, Found, PriceResult, Stack};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use trade::{Listing, Offer, Rates};

/// What has to be written down, without the text it becomes: that takes a while, and the state must not be
/// locked in the meantime.
pub(super) struct Snapshot {
    league: String,
    rates: Option<Rates>,
    selected: Option<u64>,
    order: Vec<u64>,
    items: Vec<Kept<Arc<Listing>>>,
    shop: KeptShop<Kept<Arc<Listing>>>,
    maps: KeptMaps,
}

/// What was for sale at the last check, and what was sold before it. `T` is an item: with shared listings or as it is
/// in the file.
#[derive(Default, Serialize, Deserialize)]
#[serde(default, bound(deserialize = "T: Default + Deserialize<'de>"))]
struct KeptShop<T> {
    account: String,
    league: String,
    checked_at: Option<i64>,
    more: u64,
    #[serde(deserialize_with = "one_by_one")]
    wares: Vec<(Offer, T)>,
    #[serde(deserialize_with = "one_by_one")]
    sales: Vec<KeptSale>,
}

/// What the log of the game does not tell. The maps themselves are read from it again.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct KeptMaps {
    log: String,
    #[serde(deserialize_with = "one_by_one")]
    looks: Vec<(i64, u64)>,
}

impl KeptMaps {
    fn of(maps: &Maps) -> Self {
        let log = maps.path.as_ref().and_then(|path| path.to_str()).unwrap_or_default().into();
        Self { log, looks: maps.looks.iter().map(|look| (look.at, look.experience.points())).collect() }
    }

    fn into_maps(self) -> Maps {
        let look = |(at, points)| Some(Look { at, experience: Experience::new(points)? });
        let mut looks: Vec<Look> = self.looks.into_iter().filter_map(look).collect();
        looks.sort_by_key(|look| look.at);
        Maps { path: (!self.log.is_empty()).then(|| self.log.into()), looks, ..Maps::default() }
    }
}

/// What cannot be read does not take the others with it.
fn one_by_one<'de, D: Deserializer<'de>, T: Deserialize<'de>>(file: D) -> Result<Vec<T>, D::Error> {
    Ok(Vec::<Value>::deserialize(file)?.into_iter().filter_map(|value| T::deserialize(value).ok()).collect())
}

#[derive(Serialize, Deserialize)]
struct KeptSale {
    offer: Offer,
    league: String,
    ex: Option<f64>,
    between: (i64, i64),
}

impl KeptShop<Kept<Arc<Listing>>> {
    fn of(shop: &Shop) -> Self {
        let sale = |sale: &Sale| KeptSale { offer: sale.offer.clone(), league: sale.league.clone(), ex: sale.ex, between: sale.between };
        Self {
            account: shop.account.clone(),
            league: shop.league.clone(),
            checked_at: shop.checked_at,
            more: shop.more,
            wares: shop.wares.iter().map(|ware| (ware.offer.clone(), Kept::of(&ware.entry))).collect(),
            sales: shop.sales.iter().map(sale).collect(),
        }
    }

    fn to_file(&self) -> KeptShop<Value> {
        KeptShop {
            account: self.account.clone(),
            league: self.league.clone(),
            checked_at: self.checked_at,
            more: self.more,
            wares: self.wares.iter().map(|(offer, kept)| (offer.clone(), kept.to_value())).collect(),
            sales: self.sales.iter().map(|s| KeptSale { offer: s.offer.clone(), league: s.league.clone(), ..*s }).collect(),
        }
    }
}

impl KeptShop<Value> {
    /// What another player sells, or in another league, is not shown any more. The sales are kept all the same.
    fn into_shop(self, state: &State) -> Shop {
        let sale = |sale: KeptSale| {
            let item = in_any_case(|| item::parse(&sale.offer.text))?;
            Some(Sale { item, offer: sale.offer, league: sale.league, ex: sale.ex, between: sale.between })
        };
        let mut shop = Shop { sales: self.sales.into_iter().filter_map(sale).collect(), ..Shop::default() };
        if self.account == state.settings.account.trim() && self.league == state.settings.league {
            let ware = |(offer, kept): (Offer, Value)| {
                let kept = serde_json::from_value::<Kept<Listing>>(kept).ok()?;
                Some(Ware { offer, entry: in_any_case(|| kept.into_entry(state, true))? })
            };
            shop.wares = self.wares.into_iter().filter_map(ware).collect();
            (shop.account, shop.league, shop.checked_at, shop.more) = (self.account, self.league, self.checked_at, self.more);
        }
        shop
    }
}

/// The program has to start whatever is in the file, so an item that this version makes a mistake about is left out too.
fn in_any_case<T>(read: impl FnOnce() -> Option<T>) -> Option<T> {
    catch_unwind(AssertUnwindSafe(read)).ok().flatten()
}

/// One item. `L` is a listing: a shared one while it is written, and a new one when it is read.
#[derive(Serialize, Deserialize)]
pub(super) struct Kept<L> {
    id: u64,
    text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    custom: Option<Custom>,
    /// It was still waiting for its price.
    #[serde(default)]
    queued: bool,
    /// Why there is no price.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    failed: Option<String>,
    #[serde(default)]
    outdated: bool,
    price: Option<Price<L>>,
}

/// Limits chosen by hand.
#[derive(Serialize, Deserialize)]
struct Custom(#[serde(with = "trade::limits")] Limits);

#[derive(Serialize, Deserialize)]
struct Price<L> {
    found_at: i64,
    stage: usize,
    total: Option<u64>,
    listings: Vec<L>,
    /// Only for what is exchanged in the game.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stack: Option<Stack>,
}

impl<L> Kept<L> {
    /// The same with other listings.
    fn with<T>(&self, listing: impl Fn(&L) -> T) -> Kept<T> {
        let price = self.price.as_ref().map(|price| Price {
            found_at: price.found_at,
            stage: price.stage,
            total: price.total,
            listings: price.listings.iter().map(listing).collect(),
            stack: price.stack,
        });
        let custom = self.custom.as_ref().map(|custom| Custom(custom.0.clone()));
        Kept {
            id: self.id,
            text: self.text.clone(),
            custom,
            queued: self.queued,
            failed: self.failed.clone(),
            outdated: self.outdated,
            price,
        }
    }
}

impl Kept<Arc<Listing>> {
    pub(super) fn of(entry: &Entry) -> Self {
        let price = entry.result.as_ref().map(|result| Price {
            found_at: result.found_at,
            stage: result.stage,
            total: result.total,
            listings: result.listings.clone(),
            stack: result.stack.map(|(_, stack)| stack),
        });
        Self {
            id: entry.id,
            text: entry.text.clone(),
            custom: entry.custom.clone().map(Custom),
            queued: entry.is_queued(),
            failed: if let Status::Failed(why) = &entry.status { Some(why.clone()) } else { None },
            outdated: entry.is_outdated(),
            price,
        }
    }

    pub(super) fn to_value(&self) -> Value {
        serde_json::to_value(self.with(|listing| Listing::clone(listing))).unwrap_or_default()
    }
}

impl Kept<Listing> {
    /// `None`: this version cannot read the item. `is_same_league`: its price still means something.
    pub(super) fn into_entry(self, state: &State, is_same_league: bool) -> Option<Entry> {
        let mut entry = Entry::new(self.id, item::parse(&self.text)?, &self.text);
        entry.custom = self.custom.map(|custom| custom.0);
        if let Some(gear) = entry.item.gear() {
            entry.custom = entry.custom.map(|custom| gear.renamed(custom));
        }
        let settings = &state.settings;
        if let Some(price) = self.price.filter(|_| is_same_league) {
            let rates = state.rates.unwrap_or_default();
            let result = if let Some(stack) = price.stack {
                PriceResult::exchanged(&entry.item, stack, &rates, settings, price.found_at)
            } else {
                let listings = price.listings.into_iter().map(Arc::new).collect();
                let found = Found { listings, stage: price.stage, total: price.total, found_at: price.found_at };
                PriceResult::restored(&entry.item, entry.custom.as_deref(), found, &rates, settings)
            };
            let conditions = if self.outdated { Conditions::unknown() } else { entry.conditions_now(settings) };
            entry.set_result(result, conditions, settings);
        }
        entry.status = match self.failed {
            _ if entry.needs_choice() => Status::Choosing,
            Some(why) => Status::Failed(why),
            None if self.queued || entry.result.is_none() => Status::Pending,
            None => Status::Done,
        };
        entry.answered_at = None; // the player has seen it long ago
        Some(entry)
    }
}

/// The whole file.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct File {
    league: String,
    rates: BTreeMap<String, Value>,
    selected: Option<u64>,
    order: Vec<u64>,
    /// Read one by one, so that one that cannot be read does not take the others with it.
    items: Vec<Value>,
    shop: KeptShop<Value>,
    maps: KeptMaps,
}

impl Snapshot {
    pub(super) fn of(state: &State, order: &[u64]) -> Self {
        Self {
            league: state.settings.league.clone(),
            rates: state.rates,
            selected: state.selected,
            order: order.to_vec(),
            items: state.entries.iter().map(Kept::of).collect(),
            shop: KeptShop::of(&state.shop),
            maps: KeptMaps::of(&state.maps),
        }
    }

    pub(super) fn to_json(&self) -> String {
        let rates = self.rates.iter().flat_map(Rates::known).map(|(name, rate)| (name.to_string(), rate.into()));
        let file = File {
            league: self.league.clone(),
            rates: rates.collect(),
            selected: self.selected,
            order: self.order.clone(),
            items: self.items.iter().map(Kept::to_value).collect(),
            shop: self.shop.to_file(),
            maps: self.maps.clone(),
        };
        serde_json::to_string(&file).unwrap_or_default()
    }
}

/// Puts what was saved into an empty state. The settings have to be there already. Returns the order of the
/// rows, or `None` when the text is damaged.
pub(super) fn restore(state: &mut State, text: &str) -> Option<Vec<u64>> {
    let file: Value = serde_json::from_str(text).ok()?;
    let count = |place: &str| file.pointer(place).and_then(Value::as_array).map_or(0, Vec::len);
    let [items, wares, sales] = ["/items", "/shop/wares", "/shop/sales"].map(count);
    let file: File = serde_json::from_value(file).ok()?;
    // The settings are gone, and without these two the prices and the shop would go too.
    if state.settings.league.is_empty() {
        state.settings.league = file.league.clone();
        // It is empty too as long as trade has not told any, and then the account is what the player has written.
        if state.settings.account.trim().is_empty() {
            state.settings.account = file.shop.account.clone();
        }
    }
    let is_same_league = file.league == state.settings.league;
    if is_same_league && !file.rates.is_empty() {
        state.rates = Some(Rates::from_known(file.rates.iter().filter_map(|(name, rate)| Some((name.as_str(), rate.as_f64()?)))));
    }
    let kept = file.items.into_iter().filter_map(|item| serde_json::from_value::<Kept<Listing>>(item).ok());
    let mut entries: Vec<Entry> = kept.filter_map(|kept| in_any_case(|| kept.into_entry(state, is_same_league))).collect();
    state.lost = items - entries.len();
    entries.sort_by_key(|entry| Reverse(entry.id));
    entries.dedup_by_key(|entry| entry.id);
    state.entries = entries;
    // The wares of another account or league are left out because nobody wants them any more.
    let is_same_shop = file.shop.account == state.settings.account.trim() && file.shop.league == state.settings.league;
    state.shop = file.shop.into_shop(state);
    state.lost += sales - state.shop.sales.len() + if is_same_shop { wares - state.shop.wares.len() } else { 0 };
    state.maps = file.maps.into_maps();
    let mut order = file.order;
    let mut seen = std::collections::HashSet::new();
    order.retain(|id| state.entries.iter().any(|entry| entry.id == *id) && seen.insert(*id));
    // Whoever has no place comes on top, as if it had just been added.
    let without: Vec<u64> = state.entries.iter().map(|e| e.id).filter(|id| !seen.contains(id)).collect();
    order.splice(0..0, without);
    state.selected = file.selected.filter(|id| order.contains(id) && !state.has_popup(*id));
    Some(order)
}

#[cfg(test)]
mod tests {
    use super::*;
    use item::testing::text;
    use item::Measure;
    use pricing::testing::{found, listing, quoted, rates};
    use settings::Settings;
    use trade::{unix_now, Goods};

    const DAY: i64 = 24 * 60 * 60;

    /// Three waystones: one was priced yesterday from weaker ones, one has failed and one was still waiting.
    fn list() -> State {
        let mut state = State::default();
        ["Waiting", "Failed", "Priced"].iter().for_each(|name| assert!(state.add(&text(name))));
        state.set_rates(rates());
        let settings = state.settings.clone();
        let old = Listing { indexed: Some(unix_now() - DAY), values: vec![(Measure::Property(0), 18)], ..listing("Ann", 2.0, "divine") };
        let entry = &mut state.entries[0];
        let (mut result, conditions) = found(&entry.item, [old], &rates(), &settings, 1);
        result.found_at -= DAY;
        entry.set_result(result, conditions, &settings);
        entry.set_status(Status::Done);
        state.entries[1].set_status(Status::Failed("trade answered 400".into()));
        state
    }

    fn restarted(state: &State, settings: Settings) -> State {
        let mut next = State::default();
        next.settings = settings;
        assert!(next.restore(&state.snapshot().to_json()));
        next
    }

    #[test]
    fn the_list_is_the_same_after_a_restart() {
        let mut state = list();
        state.search_again(1, Some(vec![(Measure::Property(0), 5)]));
        state.arrange();
        state.pick(3);
        let next = restarted(&state, Settings::default());
        let look = |s: &State| s.shown().iter().map(|e| (e.id, e.item.name.clone(), e.status.clone())).collect::<Vec<_>>();
        assert_eq!(look(&next), look(&state));
        assert_eq!((next.selected, next.rates), (Some(3), state.rates));
        assert_eq!(next.entries[2].custom, state.entries[2].custom);
        let [before, after] = [&state, &next].map(|s| s.entries[0].result.as_ref().unwrap());
        assert_eq!((&after.listings, after.stage, after.total), (&before.listings, 1, Some(1)));
        assert_eq!((next.entries[0].price_ex(), after.found_at), (state.entries[0].price_ex(), before.found_at));
        let search = |r: &PriceResult, s: &State| r.spec.to_json(&s.settings, pricing::Shown::default());
        assert_eq!(search(after, &next), search(before, &state));
        // It is a day old, so the next press asks for it again.
        assert!(next.entries[0].needs_search() && !next.entries[0].is_outdated());
        assert_eq!(next.snapshot().to_json(), state.snapshot().to_json(), "nothing gets lost with every restart");
    }

    #[test]
    fn the_choice_of_the_player_is_kept() {
        use item::testing::BOOTS;
        let mut state = State::default();
        assert!(state.add(BOOTS));
        assert_eq!(restarted(&state, Settings::default()).entries[0].status, Status::Choosing);
        let chosen: Limits = state.entries[0].item.measures().into_iter().skip(1).take(3).collect();
        state.search_again(1, Some(chosen.clone()));
        let next = restarted(&state, Settings::default());
        assert_eq!((next.entries[0].status.clone(), next.entries[0].custom.clone()), (Status::Pending, Some(chosen.clone())));
        // What the sellers ask comes back too, with the modifiers of what they sell.
        let settings = state.settings.clone();
        let entry = &mut state.entries[0];
        let look = item::gear::Look { names: vec!["Gloom Stride".into()], ..Default::default() };
        let offer = Listing { look: Some(Box::new(look)), presence: trade::Presence::Away, ..listing("Ann", 6.0, "chaos") };
        let (result, conditions) = quoted(&entry.item, &chosen, [offer], &rates(), &settings);
        entry.set_result(result, conditions, &settings);
        entry.set_status(Status::Done);
        state.set_rates(rates());
        let next = restarted(&state, settings);
        let [before, after] = [&state, &next].map(|s| s.entries[0].result.as_ref().unwrap());
        assert_eq!((&after.listings, after.estimate.is_quote), (&before.listings, true));
        assert_eq!((next.entries[0].price_ex(), next.entries[0].is_outdated()), (state.entries[0].price_ex(), false));
    }

    /// Version 0.13 asked for the modifiers one by one, and the rows of today have other names.
    #[test]
    fn what_an_older_version_has_searched_for_is_still_chosen() {
        use item::testing::BOOTS;
        let limits = |all: &[(&str, i32)]| -> Limits { all.iter().map(|(key, limit)| (Measure::from_key(key).unwrap(), *limit)).collect() };
        let restarted_with = |text: &str, all: &[(&str, i32)]| {
            let mut state = State::default();
            assert!(state.add(text));
            state.search_again(1, Some(limits(all)));
            let next = restarted(&state, Settings::default());
            let entry = &next.entries[0];
            let custom = entry.custom.clone().unwrap();
            let choice = pricing::Choice::of(entry.item.gear().unwrap(), &custom, &next.settings);
            let query = pricing::QuerySpec::with_limits(&entry.item, custom.clone(), &next.settings);
            let query = query.to_json(&next.settings, pricing::Shown::default()).to_string();
            // The popup shows the answer only if it asks for the same as the search.
            (choice.limits(entry.item.gear().unwrap()) == custom, choice.count(), query)
        };
        let old = [
            ("pseudo.pseudo_total_elemental_resistance", 6_400),
            ("explicit.stat_3299347043", 11_200),
            ("explicit.stat_2250533757", 2_700),
        ];
        let (is_same, count, query) = restarted_with(BOOTS, &old);
        assert!(is_same && count == 3 && query.contains("\"min\":112"), "{count} {query}");
        // These have no row any more, but trade still knows them.
        let ring = "Item Class: Rings\nRarity: Rare\nX\nRuby Ring\n--------\nItem Level: 60\n--------\n{ Suffix Modifier }\n+40% to Fire Resistance\n";
        let (_, _, query) = restarted_with(ring, &[("pseudo.pseudo_total_resistance", 7_000)]);
        assert!(query.contains(r#"{"id":"pseudo.pseudo_total_resistance","value":{"min":70}}"#), "{query}");
        let (_, _, query) = restarted_with(BOOTS, &[("total_augment_sockets", 200)]);
        assert!(query.contains(r#""total_augment_sockets":{"min":2}"#), "{query}");
    }

    /// It was found among sellers in person, and the price is that of all of them.
    #[test]
    fn a_stack_of_keys_is_still_worth_as_much() {
        let mut state = State::default();
        assert!(state.add("Item Class: Map Fragments\nRarity: Normal\nRaven's Reflection\n--------\nStack Size: 3/10\n"));
        state.set_rates(rates());
        let settings = state.settings.clone();
        let entry = &mut state.entries[0];
        let offers = (0..5).map(|i| Listing { instant: false, ..listing(&format!("Seller {i}"), 40.0, "exalted") });
        let (result, conditions) = found(&entry.item, offers, &rates(), &settings, 1);
        entry.set_result(result, conditions, &settings);
        entry.set_status(Status::Done);
        let next = restarted(&state, settings);
        assert_eq!((next.entries[0].price_ex(), next.entries[0].is_outdated()), (Some(120.0), false));
    }

    #[test]
    fn a_stack_keeps_its_price_too() {
        let mut state = State::default();
        assert!(state.add("Item Class: Omen\nRarity: Currency\nOmen of Chance\n--------\nStack Size: 3/10\n"));
        let good = *state.entries[0].item.good().unwrap();
        let traded = *Goods::fixed(&[(good.place, 10.0, 500.0)]).get(good.place).unwrap();
        let stack = Stack { count: good.count, traded, hours: 2, ..Stack::default() };
        let settings = state.settings.clone();
        let result = PriceResult::exchanged(&state.entries[0].item, stack, &rates(), &settings, unix_now());
        state.entries[0].finish(result, &settings);
        let next = restarted(&state, settings);
        assert_eq!((next.entries[0].price_ex(), next.entries[0].status.clone()), (Some(150.0), Status::Done));
        assert_eq!(next.entries[0].result.as_ref().unwrap().stack.unwrap().1, stack);
        assert!(!next.entries[0].needs_search(), "there is nothing newer yet");
    }

    #[test]
    fn the_experience_and_the_place_of_the_log_are_kept() {
        let mut state = State::default();
        state.maps.path = Some("C:/Games/logs/Client.txt".into());
        state.maps.look(5, Experience::new(2_958_905_000).unwrap());
        state.maps.look(9, Experience::new(3_000_000_000).unwrap());
        let next = restarted(&state, Settings::default());
        assert_eq!((&next.maps.path, &next.maps.looks), (&state.maps.path, &state.maps.looks));
        // What no character can have is left out, and a file of an older version has nothing of all that.
        let mut state = State::default();
        assert!(state.restore(r#"{"maps": {"looks": [[7, 5000000000], [3, "many"], [6, 10], [2, 20]]}}"#));
        assert_eq!(state.maps.looks.iter().map(|look| look.at).collect::<Vec<_>>(), [2, 6]);
        assert!(State::default().restore("{}") && state.maps.path.is_none());
    }

    #[test]
    fn what_is_added_after_a_restart_gets_a_number_of_its_own() {
        let mut next = restarted(&list(), Settings::default());
        assert!(next.add(&text("New")) && next.add(&text("Priced")));
        assert_eq!(next.entries.iter().map(|e| e.id).collect::<Vec<_>>(), [4, 3, 2, 1]);
        assert!(next.entries[1].is_queued() && next.entries[1].result.is_some(), "the old price is shown in the meantime");
    }

    #[test]
    fn a_price_found_with_other_conditions_stays_outdated() {
        let mut state = list();
        state.apply_settings(Settings { match_corrupted: !state.settings.match_corrupted, ..state.settings.clone() });
        let outdated = state.entries[0].is_outdated();
        let next = restarted(&state, state.settings.clone());
        assert_eq!(next.entries[0].is_outdated(), outdated);
        assert_eq!(restarted(&next, next.settings.clone()).entries[0].is_outdated(), outdated);
        assert!(outdated);
    }

    /// They would be shown below the message that the search has failed.
    #[test]
    fn what_was_found_for_another_choice_is_never_taken_for_this_one() {
        let mut state = State::default();
        assert!(state.add(item::testing::BOOTS));
        let limits = |least: i32| vec![(Measure::from_key("pseudo.pseudo_total_life").unwrap(), least)];
        state.search_again(1, Some(limits(11_000)));
        let settings = state.settings.clone();
        let entry = &mut state.entries[0];
        let (result, conditions) = quoted(&entry.item, &limits(11_000), vec![listing("Ann", 5.0, "divine")], &rates(), &settings);
        entry.set_result(result, conditions, &settings);
        entry.set_status(Status::Failed("no connection".into()));
        let is_same = |state: &State| state.entries[0].has_same_choice(&state.settings);
        assert!(is_same(&state) && is_same(&restarted(&state, settings.clone())));
        state.apply_settings(Settings { listed_within: settings::ListedWithin::Week1, ..settings });
        assert!(state.entries[0].is_outdated() && is_same(&state));
        state.search_again(1, Some(limits(9_000)));
        state.entries[0].set_status(Status::Failed("no connection".into()));
        assert!(!is_same(&state) && !is_same(&restarted(&state, state.settings.clone())));
    }

    #[test]
    fn prices_of_another_league_are_asked_for_again() {
        let next = restarted(&list(), Settings { league: "Other".into(), ..Settings::default() });
        assert_eq!((next.rates, next.entries.len()), (None, 3));
        assert!(next.entries.iter().all(|e| e.result.is_none()) && next.entries[0].is_queued());
    }

    #[test]
    fn one_damaged_item_does_not_take_the_others_with_it() {
        let mut state = list();
        let offer = |id: &str| Offer { id: id.into(), text: text(id), amount: 5.0, currency: "chaos".into(), listed_at: None, spot: None };
        state.show_shop(["A", "B", "C", "D"].map(offer).to_vec(), unix_now() - DAY);
        state.show_shop(["A", "B"].map(offer).to_vec(), unix_now());
        let mut file: Value = serde_json::from_str(&state.snapshot().to_json()).unwrap();
        file["items"][0]["id"] = "three".into();
        file["items"][1]["text"] = "not a waystone".into();
        file["order"] = serde_json::json!([9, 1, 1]);
        file["shop"]["wares"][0][0]["amount"] = "five".into();
        file["shop"]["sales"][0]["between"] = "today".into();
        file["rates"]["divine"] = "many".into();
        let mut state = State::default();
        assert!(state.restore(&file.to_string()));
        assert_eq!((state.entries.len(), state.shown().len(), state.selected), (1, 1, None));
        assert_eq!((state.shop.wares.len(), state.shop.sales.len()), (1, 1));
        assert_eq!(state.lost, 2 + 1 + 1, "the player has to be told");
        assert_eq!((state.rates.unwrap().get("divine"), state.rates.unwrap().get("chaos")), (None, rates().get("chaos")));
        assert!(!State::default().restore("{\"items\": [") && State::default().restore("{}"));
    }

    #[test]
    fn the_prices_and_the_shop_stay_when_the_settings_are_lost() {
        let mut state = list();
        (state.settings.league, state.settings.account) = ("Runes".into(), "Me#1".into());
        let offer = Offer { id: "A".into(), text: text("A"), amount: 5.0, currency: "chaos".into(), listed_at: None, spot: None };
        state.show_shop(vec![offer], unix_now());
        let file = state.snapshot().to_json();
        let mut state = State::default();
        assert!(state.restore(&file));
        assert_eq!((state.settings.league.as_str(), state.settings.account.as_str()), ("Runes", "Me#1"));
        assert!(state.rates.is_some() && state.shop.wares.len() == 1);
        // Whoever has chosen another league keeps it.
        let mut state = State::default();
        state.settings.league = "Standard".into();
        assert!(state.restore(&file));
        assert_eq!((state.settings.league.as_str(), state.settings.account.as_str(), state.shop.wares.len()), ("Standard", "", 0));
        assert_eq!(state.lost, 0, "nobody misses the shop of another league");
    }

    #[test]
    fn an_account_written_before_any_league_was_known_stays() {
        let settings = Settings { account: "Me#1".into(), ..Settings::default() };
        let mut state = State::default();
        for league in ["", "Runes"] {
            state.settings.league = league.into();
            let next = restarted(&state, settings.clone());
            assert_eq!((next.settings.league.as_str(), next.settings.account.as_str()), (league, "Me#1"));
        }
    }

    // An optimised build does not notice that this number is too small to count with.
    #[cfg(debug_assertions)]
    #[test]
    fn an_item_with_a_mistake_in_it_does_not_keep_the_program_from_starting() {
        let mut state = list();
        state.entries[0].custom = Some(Vec::new()); // no listing is worse than that
        let mut file: Value = serde_json::from_str(&state.snapshot().to_json()).unwrap();
        file["items"][0]["price"]["listings"][0]["indexed"] = i64::MIN.into();
        let mut state = State::default();
        assert!(state.restore(&file.to_string()));
        assert_eq!(state.entries.iter().map(|e| e.id).collect::<Vec<_>>(), [2, 1]);
    }
}
