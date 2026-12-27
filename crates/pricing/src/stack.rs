//! The price of what is exchanged in the game: it comes from what was really paid, and needs no search.

use super::estimate::{Confidence, Estimate, Price};
use super::query::steps;
use super::PriceResult;
use item::{Item, Limits};
use serde::{Deserialize, Serialize};
use settings::{PriceCurrency, Settings};
use trade::{exchange_url, is_main, Rates, Traded};

/// This many exchanged tell the price for sure, and this many well enough.
const MANY: f64 = 50.0;
pub(crate) const ENOUGH: f64 = 5.0;
/// How much better a currency has to be, or it does not matter which one is taken.
const BETTER: f64 = 1.01;

/// What is known about a stack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stack {
    pub count: u32,
    /// What became of others like it.
    pub traded: Traded,
    /// For how many hours.
    pub hours: u32,
    /// The same in a whole day, as far as it is known. It tells only which currency others like it usually bring.
    #[serde(default)]
    pub day: Traded,
}

impl Stack {
    /// Looking at more hours would hardly change the price.
    pub fn is_settled(&self, rates: &Rates) -> bool {
        self.usual(rates).is_some_and(|currency| self.is_enough(currency))
    }

    fn is_enough(&self, currency: &str) -> bool {
        self.traded.pair(currency).is_some_and(|(_, amount)| amount >= ENOUGH)
    }

    /// The exchange deals only in whole orbs, so a stack that is worth less than one of them cannot be given for it.
    pub fn brings_one(&self, each: f64) -> bool {
        each * self.count as f64 >= 1.0
    }

    /// The currency the price is looked for in. Cheap things bring very different amounts in different currencies, and
    /// the one in which the most was paid changes from hour to hour. So the whole day decides, or the price would jump.
    fn usual(&self, rates: &Rates) -> Option<&'static str> {
        self.busiest(if self.day.amount() >= ENOUGH { &self.day } else { &self.traded }, rates)
    }

    /// The currency the price comes from.
    pub fn currency(&self, rates: &Rates) -> Option<&'static str> {
        self.usual(rates).filter(|currency| self.is_enough(currency)).or_else(|| self.busiest(&self.traded, rates))
    }

    /// Where the most was paid, which is the most exact price. A few trades may be luck, and it is better if this stack
    /// can get that currency too.
    fn busiest(&self, traded: &Traded, rates: &Rates) -> Option<&'static str> {
        let pairs = traded.pairs().filter_map(|(currency, each, amount)| {
            Some((currency, (amount >= ENOUGH, self.brings_one(each)), each * amount * rates.get(currency)?))
        });
        pairs.max_by(|a, b| a.1.cmp(&b.1).then(a.2.total_cmp(&b.2))).map(|(currency, ..)| currency)
    }

    /// What one of them is worth, in Exalted Orbs.
    pub fn each(&self, name: &str, rates: &Rates) -> Option<f64> {
        let rate = rates.get(name);
        if is_main(name) {
            return rate; // all prices are compared by these
        }
        let price = |currency| Some(self.traded.pair(currency)?.0 * rates.get(currency)?);
        self.currency(rates).and_then(price).or(rate)
    }

    /// What one of them brings in every currency, in Exalted Orbs. In a few trades a good price is only luck, so those
    /// currencies are left out, and so are those of which the whole stack does not bring a single one.
    pub fn offers<'a>(&'a self, rates: &'a Rates) -> impl Iterator<Item = (&'static str, f64)> + 'a {
        let pairs = self.traded.pairs().filter(|(_, each, amount)| *amount >= ENOUGH && self.brings_one(*each));
        pairs.filter_map(|(currency, each, _)| Some((currency, each * rates.get(currency)?)))
    }

    /// The currency in which it brings the most, if it makes a difference, and what one of them brings there, in Exalted
    /// Orbs.
    pub fn best(&self, rates: &Rates) -> Option<(&'static str, f64)> {
        let mut offers: Vec<_> = self.offers(rates).collect();
        offers.sort_by(|a, b| b.1.total_cmp(&a.1));
        let is_better = match offers[..] {
            [] => false,
            // Others get another currency for it as well, but not for so few.
            [_] => self.traded.pairs().filter(|(.., amount)| *amount >= ENOUGH).count() > 1,
            [first, second, ..] => first.1 > second.1 * BETTER,
        };
        offers.first().copied().filter(|_| is_better)
    }

    fn estimate(&self, name: &str, rates: &Rates, settings: &Settings) -> Estimate {
        let price = self.each(name, rates).map(|each| Price::exchanged(each * self.count as f64, rates, settings));
        let confidence = match self.traded.amount() {
            _ if price.is_none() => Confidence::None,
            amount if amount >= MANY => Confidence::High,
            amount if amount >= ENOUGH => Confidence::Medium,
            _ => Confidence::Low,
        };
        Estimate { price, confidence, ..Estimate::default() }
    }
}

impl Price {
    /// So many Exalted Orbs in the currency the player wants. Unlike a listing, an exchange or a sum does not need a whole
    /// number. But less than one is hard to imagine.
    pub fn exchanged(ex: f64, rates: &Rates, settings: &Settings) -> Self {
        let wanted = match settings.price_currency {
            PriceCurrency::Auto => "divine",
            chosen => chosen.id(),
        };
        let in_it = rates.get(wanted).map(|rate| ex / rate).filter(|amount| *amount >= 1.0);
        let (exact, currency) = in_it.map_or((ex, "exalted"), |amount| (amount, wanted));
        Self { amount: (exact.round() as u32).max(1), exact: Some(exact), currency: currency.into(), ex, low: ex, high: ex }
    }

    /// The same in the currency it is not given in: Divine Orbs in Exalted Orbs and the other way round. `None` when that
    /// would be next to nothing.
    pub fn other(&self, rates: &Rates) -> Option<Self> {
        let (exact, currency) = match self.currency.as_str() {
            "exalted" => (self.ex / rates.get("divine")?, "divine"),
            _ => (self.ex, "exalted"),
        };
        (exact >= 0.01).then(|| Self {
            amount: (exact.round() as u32).max(1),
            exact: Some(exact),
            currency: currency.into(),
            ..self.clone()
        })
    }
}

impl PriceResult {
    /// The price of a stack. `found_at`: until when the exchange was looked at.
    pub fn exchanged(item: &Item, stack: Stack, rates: &Rates, settings: &Settings, found_at: i64) -> Self {
        let name = item.good().map_or("", |good| good.what().trade);
        Self {
            spec: steps(item, None, settings).swap_remove(0), // nobody looks at it
            own: Limits::new(),
            url: exchange_url(&settings.league),
            total: None,
            estimate: stack.estimate(name, rates, settings),
            stage: 0,
            listings: Vec::new(),
            count: stack.count,
            stack: Some((name, stack)),
            found_at,
        }
    }

    /// What one thing of the stack is worth, while the price is that of all of them.
    pub fn one(&self, rates: &Rates, settings: &Settings) -> Option<Price> {
        let all = self.estimate.price.as_ref()?;
        Some(match self.stack {
            Some((_, stack)) => Price::exchanged(all.ex / stack.count.max(1) as f64, rates, settings),
            None => all.of_one(self.count),
        })
    }

    pub(super) fn estimate_stack(&mut self, rates: &Rates, settings: &Settings) -> bool {
        let Some((name, stack)) = &self.stack else { return false };
        self.estimate = stack.estimate(name, rates, settings);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::rates;
    use super::*;
    use trade::Goods;

    fn priced(name: &str, count: u32, given: f64, got: f64, settings: &Settings) -> PriceResult {
        let text = format!("Item Class: Omen\nRarity: Currency\n{name}\n--------\nStack Size: {count}/10\n");
        let item = item::parse(&text).unwrap();
        let place = item.good().unwrap().place;
        let traded = Goods::fixed(&[(place, given, got)]).get(place).copied().unwrap_or_default();
        PriceResult::exchanged(&item, Stack { count, traded, hours: 1, ..Stack::default() }, &rates(), settings, 0)
    }

    #[test]
    fn a_stack_is_worth_as_much_as_was_paid_for_others() {
        let usual = Settings::default();
        let price = |r: PriceResult| r.estimate.price.map(|p| (p.text(), p.currency, p.ex));
        // 40 of them for 4800 ex: 120 ex each.
        let result = priced("Omen of Chance", 5, 40.0, 4800.0, &usual);
        assert_eq!(result.estimate.confidence, Confidence::Medium);
        assert_eq!(price(result), Some(("2".into(), "divine".into(), 600.0)));
        assert_eq!(price(priced("Omen of Chance", 1, 40.0, 4800.0, &usual)), Some(("120".into(), "exalted".into(), 120.0)));
        assert_eq!(price(priced("Adept Rune", 3, 100.0, 5.0, &usual)).unwrap().0, "0.15");
        // The rate of a currency is the one all prices are compared by.
        assert_eq!(price(priced("Divine Orb", 3, 1.0, 1.0, &usual)), Some(("3".into(), "divine".into(), 900.0)));
        let chaos = Settings { price_currency: PriceCurrency::Chaos, ..Settings::default() };
        assert_eq!(price(priced("Divine Orb", 1, 1.0, 1.0, &chaos)).unwrap().0, "27.3");
    }

    #[test]
    fn one_of_a_stack_has_a_price_of_its_own() {
        let usual = Settings::default();
        let one = |r: PriceResult| r.one(&rates(), &usual).map(|p| (p.text(), p.currency));
        // All of them are worth 2 Divine Orbs, and one is worth less than one.
        assert_eq!(one(priced("Omen of Chance", 5, 40.0, 4800.0, &usual)), Some(("120".into(), "exalted".into())));
        assert_eq!(one(priced("Omen of Chance", 5, 10.0, 4500.0, &usual)), Some(("1.5".into(), "divine".into())));
        assert_eq!(one(priced("Omen of Chance", 5, 0.0, 0.0, &usual)), None);
    }

    #[test]
    fn the_best_currency_is_named_when_it_matters() {
        // How many were given for Exalted, Divine and Chaos Orbs, and how many orbs that brought.
        let best = |given, got| Stack { count: 5, traded: Traded::fixed(given, got), ..Stack::default() }.best(&rates());
        assert_eq!(best([50.0, 20.0, 0.0], [5000.0, 8.0, 0.0]), Some(("divine", 120.0)), "100 ex or 0.4 div");
        assert_eq!(best([50.0, 20.0, 0.0], [6000.0, 8.0, 0.0]), None, "both are the same");
        assert_eq!(best([50.0, 2.0, 0.0], [5000.0, 8.0, 0.0]), None, "two trades may be luck");
        assert_eq!(best([50.0, 0.0, 0.0], [5000.0, 0.0, 0.0]), None, "there is nothing to choose from");
    }

    #[test]
    fn a_stack_cannot_bring_a_part_of_an_orb() {
        // 100 ex or 0.4 div for one, and twice as many were given for Divine Orbs.
        let traded = Traded::fixed([50.0, 100.0, 0.0], [5000.0, 40.0, 0.0]);
        let stack = |count| Stack { count, traded, ..Stack::default() };
        let known = |count| (stack(count).currency(&rates()), stack(count).each("omen", &rates()), stack(count).best(&rates()));
        assert_eq!(known(3), (Some("divine"), Some(120.0), Some(("divine", 120.0))));
        assert_eq!(known(2), (Some("exalted"), Some(100.0), Some(("exalted", 100.0))), "0.8 div");
        // What is worth less than any orb still has a price.
        let cheap = Stack { count: 1, traded: Traded::fixed([900.0, 0.0, 800.0], [90.0, 0.0, 16.0]), ..Stack::default() };
        assert_eq!((cheap.currency(&rates()), cheap.best(&rates())), (Some("chaos"), None));
        assert!((cheap.each("omen", &rates()).unwrap() - 0.22).abs() < 1e-9);
    }

    #[test]
    fn the_whole_day_tells_which_currency_is_the_usual_one() {
        // In this hour a little more was paid in Exalted Orbs, but not in the whole day.
        let hour = Traded::fixed([60.0, 0.0, 50.0], [120.0, 0.0, 9.0]);
        let day = Traded::fixed([400.0, 0.0, 900.0], [800.0, 0.0, 180.0]);
        let stack = |traded, day| Stack { count: 10, traded, day, ..Stack::default() };
        assert_eq!(stack(hour, Traded::default()).currency(&rates()), Some("exalted"));
        assert_eq!(stack(hour, day).currency(&rates()), Some("chaos"));
        // Older hours are looked at until there are enough trades in it, and if there never are, another one will do.
        let few = Traded::fixed([60.0, 0.0, 2.0], [120.0, 0.0, 1.0]);
        assert!(stack(hour, day).is_settled(&rates()) && !stack(few, day).is_settled(&rates()));
        assert_eq!((stack(few, day).currency(&rates()), stack(few, day).each("omen", &rates())), (Some("exalted"), Some(2.0)));
        assert!(stack(few, Traded::default()).is_settled(&rates()));
    }

    #[test]
    fn only_the_main_currencies_are_worth_what_their_rate_says() {
        let rates = Rates::fixed(&[("divine", 300.0), ("chaos", 11.0), ("mirror", 90_000.0)]);
        let stack = |traded| Stack { count: 1, traded, hours: 9, ..Stack::default() };
        let traded = Traded::fixed([0.0, 5.0, 0.0], [0.0, 2000.0, 0.0]);
        assert_eq!(stack(traded).each("mirror", &rates), Some(120_000.0), "nine hours tell more than one");
        assert_eq!(stack(traded).each("divine", &rates), Some(300.0));
        assert_eq!(stack(Traded::default()).each("mirror", &rates), Some(90_000.0));
    }

    #[test]
    fn a_price_can_be_told_in_another_currency() {
        let other = |ex: f64| priced("Omen of Chance", 1, 40.0, 40.0 * ex, &Settings::default()).estimate.price?.other(&rates());
        let text = |ex| other(ex).map(|price| (price.text(), price.currency));
        assert_eq!(text(120.0), Some(("0.4".into(), "divine".into())));
        assert_eq!(text(450.0), Some(("450".into(), "exalted".into())));
        assert_eq!(text(1.0), None);
    }

    #[test]
    fn what_nobody_exchanges_has_no_price() {
        let result = priced("Omen of Chance", 5, 0.0, 0.0, &Settings::default());
        assert!(result.estimate.price.is_none() && result.estimate.confidence == Confidence::None);
        assert!(!result.stack.unwrap().1.is_settled(&rates()));
        assert_eq!(priced("Omen of Chance", 5, 1.0, 100.0, &Settings::default()).estimate.confidence, Confidence::Low);
    }

    #[test]
    fn newer_rates_change_the_price_of_a_stack() {
        let mut result = priced("Divine Orb", 1, 1.0, 1.0, &Settings::default());
        result.estimate_again(&Rates::fixed(&[("divine", 250.0)]), &Settings::default());
        assert_eq!(result.estimate.price.unwrap().ex, 250.0);
    }
}
