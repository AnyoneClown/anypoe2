//! What the player has for sale, with a word about every price, and what they have sold.

use super::footer::{one_line, problem, said};
use super::list::badge;
use super::theme::{rarity_color, regular, semibold, theme};
use super::widgets::{button, elided, icon_button, note, pieces, price, put, segmented, Icon, Tone, ROUND};
use super::{format, Action, SIDE};
use app::{plural, Check, Sale, State, Status, Verdict, Ware};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, Frame, Key, Layout, Margin, Rect, Response, RichText, ScrollArea, Sense, Ui, UiBuilder,
};
use item::Item;
use trade::{unix_now, Offer, Rates};

const ROW_HEIGHT: f32 = 54.0;
/// The room for the price, as in the list.
const PRICE_WIDTH: f32 = 116.0;
const WEEK: i64 = 7 * 86_400;

#[derive(Clone, Copy, Default, PartialEq)]
enum Tab {
    #[default]
    Wares,
    Sales,
}

const TABS: [(Tab, &str); 2] = [(Tab::Wares, "For sale"), (Tab::Sales, "Sales")];

#[derive(Default)]
pub(super) struct ShopPage {
    tab: Tab,
}

impl ShopPage {
    pub(super) fn with_sales() -> Self {
        Self { tab: Tab::Sales }
    }

    /// Returns the place of the line with the messages.
    pub(super) fn show(&mut self, context: &egui::Context, state: &State, actions: &mut Vec<Action>) -> Rect {
        let t = theme();
        if context.input(|i| i.key_pressed(Key::Escape)) {
            actions.push(Action::CloseShop);
        }
        let chrome = Frame::new().fill(t.chrome).inner_margin(Margin::symmetric(SIDE, 9));
        let bottom = egui::TopBottomPanel::bottom("shop").frame(chrome).show_separator_line(false);
        let line = bottom.show(context, |ui| self.footer(ui, state, actions)).inner;
        egui::CentralPanel::default().frame(Frame::new().fill(t.background)).show(context, |ui| {
            Frame::new().inner_margin(Margin { left: 14, right: 14, top: 12, bottom: 8 }).show(ui, |ui| {
                ui.label(RichText::new("My shop").font(semibold(20.0)).color(t.text));
                ui.add_space(4.0);
                if let Some(tab) = segmented(ui, &TABS, self.tab, Some(ui.available_width())) {
                    self.tab = tab;
                }
            });
            ScrollArea::vertical().id_salt(self.tab as usize).auto_shrink([false; 2]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                match self.tab {
                    Tab::Wares => wares(ui, state, actions),
                    Tab::Sales => sales(ui, state, actions),
                }
                ui.add_space(4.0);
            });
        });
        line
    }

    fn footer(&self, ui: &mut Ui, state: &State, actions: &mut Vec<Action>) -> Rect {
        let t = theme();
        let rates = state.rates.unwrap_or_default();
        let (count, total) = match self.tab {
            Tab::Wares => sum(state.shop.wares.iter().filter_map(|ware| ware.asked(&rates))),
            Tab::Sales => sum(of_league(state).filter(|sale| sale.between.1 >= unix_now() - WEEK).filter_map(|sale| sale.ex)),
        };
        let line = one_line(ui, Layout::right_to_left(Align::Center), |ui| {
            if count > 0 {
                ui.label(RichText::new(format!("≈ {}", format::value(total, state.rates.as_ref()))).font(semibold(14.0)).color(t.accent));
                note(ui, if self.tab == Tab::Wares { "asked" } else { "in 7 days" }, t.dim);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                // Only what stops the check matters here.
                let line = said(state).or_else(|| problem(state).filter(|_| state.shop.check != Check::Idle));
                match (&state.shop.check, line) {
                    (_, Some(line)) => drop(line.show(ui, state)),
                    (Check::Wanted | Check::Running, _) => drop(note(ui, "Looking at your shop…", t.dim)),
                    (Check::Failed(why), _) => drop(note(ui, format!("The check has failed: {why}"), t.bad)),
                    (Check::Idle, _) => {
                        let left = state.shop.wares.iter().filter(|ware| ware.entry.is_queued()).count();
                        match state.shop.checked_at {
                            Some(_) if left > 0 => drop(note(ui, format!("Pricing, {left} left"), t.dim)),
                            Some(at) => drop(note(ui, format!("Checked {}", format::ago(unix_now() - at)), t.dim)),
                            None => {}
                        }
                    }
                }
            });
        });
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let is_ready = !state.settings.account.trim().is_empty() && !matches!(state.shop.check, Check::Wanted | Check::Running);
            let hint = "Looks at everything you sell and compares the prices with similar listings.\n\
                        It uses only the searches the list does not need: about five items a minute.";
            if button(ui, Some(Icon::Refresh), "Check", Tone::Accent, is_ready).on_hover_text(hint).clicked() {
                actions.push(Action::CheckShop);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, None, "Back to the list", Tone::Plain, true).clicked() {
                    actions.push(Action::CloseShop);
                }
            });
        });
        line
    }
}

fn sum(values: impl Iterator<Item = f64>) -> (usize, f64) {
    values.fold((0, 0.0), |(n, sum), ex| (n + 1, sum + ex))
}

fn of_league(state: &State) -> impl Iterator<Item = &Sale> {
    state.shop.sales.iter().filter(|sale| sale.league == state.settings.league)
}

/// A few words instead of the rows.
fn say(ui: &mut Ui, title: &str, text: &str) {
    let t = theme();
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.5 - 60.0).max(12.0));
        ui.label(RichText::new(title).font(semibold(17.0)).color(t.text));
        ui.add_space(2.0);
        ui.set_max_width(340.0);
        note(ui, text, t.dim);
    });
}

fn wares(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    if state.settings.account.trim().is_empty() {
        say(ui, "Whose shop is it?", "Write the name of your account, like Name#1234, on the first page of the settings.");
        ui.vertical_centered(|ui| {
            ui.add_space(8.0);
            if button(ui, Some(Icon::Settings), "Open the settings", Tone::Accent, true).clicked() {
                actions.push(Action::OpenSettings);
            }
        });
        return;
    }
    if state.shop.wares.is_empty() {
        return match state.shop.checked_at {
            Some(_) => say(ui, "Nothing for sale", "Trade shows no waystones and tablets of this account in this league."),
            None => say(
                ui,
                "Not checked yet",
                "The check tells which of your prices are too low or too high, and what has been sold since the last one.",
            ),
        };
    }
    let (rates, now) = (state.rates.unwrap_or_default(), unix_now());
    for ware in &state.shop.wares {
        let response = ui.push_id(ware.entry.id, |ui| ware_row(ui, ware, state, &rates, now)).inner;
        if let Some(result) = &ware.entry.result {
            if response.on_hover_text("Open the similar listings on the trade site").clicked() {
                actions.push(Action::Open(result.url.clone()));
            }
        }
    }
    if state.shop.more > 0 {
        ui.vertical_centered(|ui| {
            note(ui, format!("Trade shows only the dearest ones. {} more are not here.", state.shop.more), theme().faint)
        });
    }
}

fn ware_row(ui: &mut Ui, ware: &Ware, state: &State, rates: &Rates, now: i64) -> Response {
    let t = theme();
    let suggested = ware.entry.price_ex().map(|ex| format!("≈ {}", format::value(ex, state.rates.as_ref())));
    let (word, color) = match ware.verdict(rates, now) {
        Verdict::Cheap => ("Too cheap".into(), t.warn),
        Verdict::Dear => ("Too dear".into(), t.bad),
        Verdict::Unsold(days) => (format!("Not sold for {}", plural(days as usize, "day")), t.warn),
        Verdict::Fine => ("Fine".into(), t.good),
        Verdict::Unknown => match &ware.entry.status {
            Status::Pending => ("Queued".into(), t.faint),
            Status::Working => ("Searching…".into(), t.dim),
            Status::Failed(_) => ("Failed".into(), t.bad),
            Status::Done if suggested.is_some() => ("Hard to compare".into(), t.dim),
            Status::Done => ("No similar listings".into(), t.dim),
        },
    };
    let listed = ware.offer.listed_at.map(|at| format!("  ·  listed {}", format::ago(now - at))).unwrap_or_default();
    let (_, response) = row(ui, &ware.entry.item, &ware.offer, &[(&word, color), (&listed, t.faint)], suggested, Sense::click());
    response
}

fn sales(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let t = theme();
    if of_league(state).next().is_none() {
        return say(
            ui,
            "No sales yet",
            "Trade does not tell what was sold. But whatever is missing at the next check of your shop has been sold or taken off, and it is written down here.",
        );
    }
    let now = unix_now();
    for (n, sale) in of_league(state).enumerate() {
        ui.push_id(n, |ui| {
            let when = format!("Sold or taken off {}", format::ago(now - sale.between.1));
            let worth =
                sale.ex.filter(|_| sale.offer.currency != "exalted").map(|ex| format!("≈ {}", format::value(ex, state.rates.as_ref())));
            let (rect, response) = row(ui, &sale.item, &sale.offer, &[(&when, t.dim)], worth, Sense::hover());
            let seen =
                format!("It was for sale {}, and it was gone {}.", format::ago(now - sale.between.0), format::ago(now - sale.between.1));
            response.on_hover_text(seen);
            // It has a place of its own, so that nothing moves when the mouse comes.
            let place = Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(24.0, 24.0));
            let mut corner = ui.new_child(UiBuilder::new().max_rect(place).layout(Layout::left_to_right(Align::Center)));
            if icon_button(&mut corner, Icon::Close, place.size(), "I have not sold it").clicked() {
                actions.push(Action::ForgetSale(sale.offer.id.clone(), sale.between.1));
            }
        });
    }
}

/// Returns its place too.
fn row(ui: &mut Ui, item: &Item, offer: &Offer, below: &[(&str, Color32)], worth: Option<String>, sense: Sense) -> (Rect, Response) {
    let t = theme();
    let (full, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), sense);
    let rect = full.shrink2(vec2(SIDE as f32, 0.0));
    if !ui.is_rect_visible(full) {
        return (rect, response);
    }
    let p = ui.painter();
    let is_button = sense.senses_click();
    p.rect_filled(rect, ROUND, if is_button && response.hovered() { t.hover } else { t.surface });
    let rarity = rarity_color(item.rarity);
    p.rect_filled(Rect::from_min_size(rect.min + vec2(5.0, 7.0), vec2(3.0, rect.height() - 14.0)), 1, rarity.gamma_multiply(0.85));
    let left = badge(p, item, pos2(rect.left() + 33.0, rect.center().y), false) + 10.0;
    let right = rect.right() - if is_button { 12.0 } else { 34.0 };
    let (above, middle) = (rect.top() + 19.0, rect.center().y);
    let y = if worth.is_some() { above } else { middle };
    let amount = format::exact(offer.amount);
    price(p, pos2(right, y), Align2::RIGHT_CENTER, 17.0, &amount, &offer.currency, t.text);
    if let Some(worth) = worth {
        p.text(pos2(right, rect.bottom() - 9.0), Align2::RIGHT_BOTTOM, worth, regular(12.0), t.faint);
    }
    let width = right - PRICE_WIDTH - left;
    put(p, pos2(left, rect.top() + 8.0), Align2::LEFT_TOP, elided(p, item.title(), semibold(14.5), rarity, width));
    put(p, pos2(left, rect.bottom() - 9.0), Align2::LEFT_BOTTOM, pieces(p, regular(12.0), below, width + 24.0));
    (rect, response)
}
