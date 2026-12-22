//! Панель у стилі Exiled Exchange 2.

use crate::app::{Entry, Shared, State, Status};
use crate::parser::{Rarity, PROPS};
use crate::pricing::{short_currency, Confidence, PriceResult};
use crate::settings::Settings;
use crate::trade::{search_page_url, unix_now, Rates};
use crate::win;
use eframe::egui::{
    self, vec2, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Ui,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

// Палітра EE2 (tailwind gray).
const G200: Color32 = Color32::from_rgb(0xed, 0xf2, 0xf7);
const G400: Color32 = Color32::from_rgb(0xcb, 0xd5, 0xe0);
const G500: Color32 = Color32::from_rgb(0xa0, 0xae, 0xc0);
const G600: Color32 = Color32::from_rgb(0x8a, 0x98, 0xad); // трохи світліший, ніж в EE2: дрібний текст має читатися
const G700: Color32 = Color32::from_rgb(0x4a, 0x55, 0x68);
const G800: Color32 = Color32::from_rgb(0x2d, 0x37, 0x48);
const G900: Color32 = Color32::from_rgb(0x1a, 0x20, 0x2c);
const STRIPE: Color32 = Color32::from_rgb(0x32, 0x3d, 0x50);
const RED: Color32 = Color32::from_rgb(0xfc, 0x81, 0x81);
const YELLOW: Color32 = Color32::from_rgb(0xf6, 0xe0, 0x5e);
const GREEN: Color32 = Color32::from_rgb(0x68, 0xd3, 0x91);
const RARE: Color32 = Color32::from_rgb(0xff, 0xff, 0x77);
const MAGIC: Color32 = Color32::from_rgb(0x9a, 0x9a, 0xff);

const ROW_HEIGHT: f32 = 46.0;
const NOTICE_TIME: Duration = Duration::from_secs(6);

pub struct App {
    shared: Arc<Shared>,
    /// Чернетка налаштувань, поки відкрито їхню сторінку.
    draft: Option<Settings>,
    by_price: bool,
}

/// Дія, яку треба виконати після малювання, коли стан уже не позичено.
enum Action {
    Select(u64),
    Remove(u64),
    Reprice,
    Clear,
    Paste,
    Toggle(&'static str),
    Open(String),
    Settings,
}

impl App {
    pub fn new(shared: Arc<Shared>, context: &egui::Context) -> Self {
        set_style(context);
        shared.attach(context);
        Self { shared, draft: None, by_price: false }
    }

    fn apply(&mut self, action: Action) {
        let mut state = self.shared.lock();
        match action {
            Action::Select(id) => state.selected = Some(id),
            Action::Remove(id) => state.remove(id),
            Action::Reprice => state.requeue_all(),
            Action::Clear => state.clear(),
            Action::Paste => {
                let added = win::read_clipboard().is_some_and(|text| state.add(&text));
                if !added {
                    state.notify("У буфері немає waystone");
                }
            }
            Action::Toggle(key) => {
                state.settings.toggle(key);
                save(&mut state);
            }
            Action::Open(url) => win::open_url(&url),
            Action::Settings => {
                self.draft = Some(state.settings.clone());
                win::set_editing(true);
            }
        }
        drop(state);
        self.shared.changed();
    }
}

fn save(state: &mut State) {
    if let Err(e) = state.settings.save() {
        state.notify(format!("Не вдалося зберегти налаштування: {e}"));
    }
}

impl eframe::App for App {
    fn update(&mut self, context: &egui::Context, _: &mut eframe::Frame) {
        let mut action = None;
        {
            let shared = self.shared.clone();
            let state = shared.lock();
            egui::TopBottomPanel::top("title").frame(Frame::new().fill(G900)).exact_height(28.0).show_separator_line(false).show(context, |ui| {
                title_bar(ui, &state, self.draft.is_some(), &mut action);
            });
            if self.draft.is_none() {
                egui::TopBottomPanel::bottom("footer")
                    .frame(Frame::new().fill(G900).inner_margin(Margin::symmetric(10, 8)))
                    .show_separator_line(false)
                    .show(context, |ui| footer(ui, &state, &mut self.by_price, &mut action));
                let selected = state.entries.iter().find(|e| Some(e.id) == state.selected);
                if let Some(entry) = selected {
                    egui::TopBottomPanel::bottom("details")
                        .frame(Frame::new().fill(G800).inner_margin(Margin::symmetric(10, 8)).stroke(Stroke::new(1.0_f32, G700)))
                        .show_separator_line(false)
                        .exact_height(320.0)
                        .show(context, |ui| details(ui, entry, &state, &mut action));
                }
                egui::CentralPanel::default().frame(Frame::new().fill(G800)).show(context, |ui| {
                    compare_chips(ui, &state.settings, &mut action);
                    if state.entries.is_empty() {
                        empty_hint(ui, &state);
                    } else {
                        list(ui, &state, self.by_price, &mut action);
                    }
                });
            }
            if let Some(until) = state.waiting_until {
                if until > Instant::now() {
                    context.request_repaint_after(Duration::from_secs(1));
                }
            }
            if state.notice.is_some() {
                context.request_repaint_after(NOTICE_TIME);
            }
        }
        if self.draft.is_some() {
            self.settings_page(context);
        }
        if let Some(action) = action {
            self.apply(action);
        }
    }
}

// ---------- частини панелі ----------

fn title_bar(ui: &mut Ui, state: &State, editing: bool, action: &mut Option<Action>) {
    let bar = ui.max_rect();
    let drag = ui.interact(bar, ui.id().with("drag"), Sense::click_and_drag());
    if drag.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    let rate = state.rates.as_ref().and_then(|r| r.get("divine")).map(|d| format!("1 div = {d:.0} ex")).unwrap_or_default();
    ui.painter().text(bar.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, rate, FontId::proportional(13.0), G600);
    let title = if state.settings.league.is_empty() { "Waystone Pricer" } else { &state.settings.league };
    ui.painter().text(bar.center(), Align2::CENTER_CENTER, title, FontId::proportional(13.0), G500);

    ui.scope_builder(egui::UiBuilder::new().max_rect(bar).layout(Layout::right_to_left(Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if title_button(ui, Icon::Close, "Закрити програму") {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if title_button(ui, Icon::Minimize, &format!("Згорнути ({} — показати знову)", state.settings.hotkey_toggle)) {
            win::minimize_panel();
        }
        if !editing && title_button(ui, Icon::Settings, "Налаштування") {
            *action = Some(Action::Settings);
        }
    });
}

#[derive(PartialEq)]
enum Icon {
    Close,
    Minimize,
    Settings,
}

/// Значки намальовані лініями, щоб не залежати від шрифту.
fn title_button(ui: &mut Ui, icon: Icon, hint: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(32.0, 28.0), Sense::click());
    let hovered = response.hovered();
    if hovered {
        let fill = if icon == Icon::Close { Color32::from_rgb(0xc5, 0x30, 0x30) } else { G700 };
        ui.painter().rect_filled(rect, 0, fill);
    }
    let (c, stroke) = (rect.center(), Stroke::new(1.5_f32, if hovered { G200 } else { G500 }));
    let line = |a: (f32, f32), b: (f32, f32)| ui.painter().line_segment([c + vec2(a.0, a.1), c + vec2(b.0, b.1)], stroke);
    match icon {
        Icon::Close => {
            line((-4.0, -4.0), (4.0, 4.0));
            line((-4.0, 4.0), (4.0, -4.0));
        }
        Icon::Minimize => {
            line((-5.0, 3.0), (5.0, 3.0));
        }
        Icon::Settings => {
            for (y, knob) in [(-4.0, 2.5), (0.0, -2.5), (4.0, 1.0)] {
                line((-6.0, y), (6.0, y));
                ui.painter().circle_filled(c + vec2(knob, y), 2.2, stroke.color);
            }
        }
    }
    response.on_hover_text(hint).clicked()
}

fn compare_chips(ui: &mut Ui, settings: &Settings, action: &mut Option<Action>) {
    Frame::new().inner_margin(Margin { left: 10, right: 10, top: 10, bottom: 8 }).show(ui, |ui| {
        ui.label(RichText::new("Порівнювати за").size(12.0).color(G600));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for prop in &PROPS {
                let hint = format!("Не враховується, якщо менше {}%", prop.notable);
                if chip(ui, prop.label, settings.is_on(prop.key)).on_hover_text(hint).clicked() {
                    *action = Some(Action::Toggle(prop.key));
                }
            }
        });
    });
}

fn chip(ui: &mut Ui, text: &str, on: bool) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(13.0), if on { G200 } else { G600 });
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(16.0, 8.0), Sense::click());
    let border = if on { G400 } else if response.hovered() { G700 } else { G900 };
    ui.painter().rect(rect, 4, G900, Stroke::new(1.0_f32, border), StrokeKind::Inside);
    ui.painter().galley(rect.min + vec2(8.0, 4.0), galley, G200);
    response
}

fn empty_hint(ui: &mut Ui, state: &State) {
    Frame::new().inner_margin(Margin::symmetric(10, 24)).show(ui, |ui| {
        ui.label(RichText::new("Список порожній").size(18.0).color(G200));
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!(
                "Відкрий інвентар у грі, наведи курсор на waystone і натисни {}. Одне натискання додає один камінь.",
                state.settings.hotkey_add
            ))
            .color(G500),
        );
    });
}

fn list(ui: &mut Ui, state: &State, by_price: bool, action: &mut Option<Action>) {
    let mut order: Vec<&Entry> = state.entries.iter().collect();
    if by_price {
        order.sort_by(|a, b| price_ex(b).total_cmp(&price_ex(a)));
    }
    ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, entry) in order.into_iter().enumerate() {
            let selected = Some(entry.id) == state.selected;
            if row(ui, entry, selected, i % 2 == 1, state.rates.as_ref()).clicked() {
                *action = Some(Action::Select(entry.id));
            }
        }
    });
}

fn price_ex(entry: &Entry) -> f64 {
    match &entry.status {
        Status::Done(PriceResult { price: Some(p), .. }) => p.ex,
        _ => -1.0,
    }
}

fn row(ui: &mut Ui, entry: &Entry, selected: bool, striped: bool, rates: Option<&Rates>) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let fill = if selected || response.hovered() { G700 } else if striped { STRIPE } else { G800 };
    let p = ui.painter();
    p.rect_filled(rect, 0, fill);

    let badge = Rect::from_min_size(rect.min + vec2(10.0, 11.0), vec2(38.0, 24.0));
    p.rect_filled(badge, 4, G900);
    p.text(badge.center(), Align2::CENTER_CENTER, format!("T{}", entry.stone.tier), FontId::proportional(13.0), G200);

    // Ціна праворуч; назва займає решту ширини.
    let right = rect.right() - 12.0;
    let top = rect.top() + 6.0;
    let mut price_width = 90.0;
    let mut status = |text: &str, color: Color32| {
        let r = p.text(Pos2::new(right, rect.center().y), Align2::RIGHT_CENTER, text, FontId::proportional(13.0), color);
        price_width = r.width().max(price_width);
    };
    match &entry.status {
        Status::Pending => status("у черзі", G600),
        Status::Working => status("шукаю…", G500),
        Status::Failed(_) => status("помилка", RED),
        Status::Done(PriceResult { price: None, .. }) => status("немає схожих", G500),
        Status::Done(PriceResult { price: Some(price), confidence, .. }) => {
            let text = format!("{} {}", price.amount, short_currency(&price.currency));
            let main = p.text(Pos2::new(right, top), Align2::RIGHT_TOP, text, semibold(17.0), G200);
            p.circle_filled(Pos2::new(main.left() - 10.0, main.center().y), 4.0, confidence_color(*confidence));
            let range = p.text(Pos2::new(right, rect.bottom() - 5.0), Align2::RIGHT_BOTTOM, range(price.low, price.high, rates), FontId::proportional(12.0), G600);
            price_width = (main.width() + 18.0).max(range.width());
        }
    }

    let text_rect = Rect::from_min_max(Pos2::new(badge.right() + 10.0, rect.top()), Pos2::new(right - price_width - 10.0, rect.bottom()));
    let clip = p.with_clip_rect(text_rect);
    clip.text(Pos2::new(text_rect.left(), top), Align2::LEFT_TOP, &entry.stone.name, FontId::proportional(15.0), rarity_color(entry.stone.rarity));
    clip.text(Pos2::new(text_rect.left(), rect.bottom() - 5.0), Align2::LEFT_BOTTOM, summary(entry), FontId::proportional(12.0), G500);
    response
}

fn summary(entry: &Entry) -> String {
    if entry.stone.unidentified {
        return "неопізнаний".into();
    }
    let mut parts: Vec<String> = PROPS.iter().zip(entry.stone.values).filter(|(_, v)| *v > 0).map(|(p, v)| format!("{} {v}", p.short)).collect();
    if entry.stone.corrupted {
        parts.push("corrupted".into());
    }
    parts.join("   ")
}

fn details(ui: &mut Ui, entry: &Entry, state: &State, action: &mut Option<Action>) {
    let rates = state.rates.as_ref();
    let stone = &entry.stone;
    ui.horizontal(|ui| {
        ui.label(RichText::new(&stone.name).size(16.0).color(rarity_color(stone.rarity)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button("Прибрати").clicked() {
                *action = Some(Action::Remove(entry.id));
            }
            if let Status::Done(result) = &entry.status {
                if ui.button("Trade").on_hover_text("Відкрити цей пошук на сайті").clicked() {
                    *action = Some(Action::Open(search_page_url(&state.settings.league, &result.search_id)));
                }
            }
        });
    });

    let mut facts = Vec::new();
    if let Some(mods) = stone.mods {
        facts.push(format!("модів: {mods}"));
    }
    if let Some(revives) = stone.revives {
        facts.push(format!("revives: {revives}"));
    }
    if let Some(note) = &stone.note {
        facts.push(format!("зараз виставлено: {}", note.trim_start_matches("~b/o ").trim_start_matches("~price ")));
    }
    if !facts.is_empty() {
        ui.label(RichText::new(facts.join("  ·  ")).size(12.0).color(G500));
    }
    ui.add_space(4.0);

    match &entry.status {
        Status::Pending => drop(ui.label(RichText::new("Камінь у черзі на пошук.").color(G500))),
        Status::Working => drop(ui.label(RichText::new("Шукаю схожі лоти…").color(G500))),
        Status::Failed(message) => drop(ui.label(RichText::new(format!("Не вдалося оцінити: {message}. «Перерахувати» спробує ще раз.")).color(RED))),
        Status::Done(result) => comparables(ui, result, rates),
    }
}

fn comparables(ui: &mut Ui, result: &PriceResult, rates: Option<&Rates>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
        let spec = &result.spec;
        let mut filters = vec![format!("Tier {}", spec.tier)];
        if spec.eight_mods {
            filters.push("8+ модів".into());
        }
        if spec.unidentified {
            filters.push("неопізнаний".into());
        }
        filters.extend(PROPS.iter().zip(spec.mins).filter(|(_, min)| *min > 0).map(|(p, min)| format!("{} ≥ {min}", p.label)));
        for text in filters {
            // Чип малюється цілим, щоб довга назва не ламалася посередині.
            let galley = ui.painter().layout_no_wrap(text, FontId::proportional(12.0), G400);
            let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(12.0, 5.0), Sense::hover());
            ui.painter().rect_filled(rect, 4, G900);
            ui.painter().galley(rect.min + vec2(6.0, 2.5), galley, G400);
        }
    });
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        let (dot, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 4.0, confidence_color(result.confidence));
        let confidence = match result.confidence {
            Confidence::High => "Надійна оцінка",
            Confidence::Medium => "Приблизна оцінка",
            Confidence::Low => "Ненадійна оцінка",
            Confidence::None => "Схожих лотів немає",
        };
        let total = result.total.map(|t| format!("  ·  усього лотів: {t}{}", if t >= 10_000 { "+" } else { "" })).unwrap_or_default();
        ui.label(RichText::new(format!("{confidence}{total}")).size(12.0).color(G500));
    });
    if result.comparables.is_empty() {
        return;
    }
    ui.add_space(4.0);

    // Таблиця як в EE2: темна шапка, смугасті рядки.
    let width = ui.available_width();
    let columns: [f32; 7] = [0.0, 142.0, 182.0, 222.0, 262.0, 302.0, width - 8.0];
    let line = |ui: &mut Ui, fill: Color32, cells: [String; 7], color: Color32, strike: bool| {
        let (rect, _) = ui.allocate_exact_size(vec2(width, 21.0), Sense::hover());
        ui.painter().rect_filled(rect, 0, fill);
        for (i, text) in cells.into_iter().enumerate() {
            let (x, align) = if i == 6 { (columns[i], Align2::RIGHT_CENTER) } else { (columns[i] + 8.0, Align2::LEFT_CENTER) };
            let size = if i == 0 { 14.0 } else { 12.5 };
            let drawn = ui.painter().text(Pos2::new(rect.left() + x, rect.center().y), align, text, FontId::proportional(size), color);
            if strike && i == 0 {
                ui.painter().hline(drawn.x_range(), drawn.center().y, Stroke::new(1.0_f32, color));
            }
        }
    };
    ui.spacing_mut().item_spacing.y = 0.0;
    let short = |i: usize| PROPS[i].short.to_string();
    line(ui, G900, ["Ціна".into(), short(0), short(1), short(2), short(3), short(4), "Виставлено".into()], G500, false);
    ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        for (i, c) in result.comparables.iter().enumerate() {
            let l = &c.listing;
            let mut price = format!("{} {}", trim(l.amount), short_currency(&l.currency));
            if l.currency != "exalted" && l.currency != "divine" {
                price += &format!(" ({})", format_ex(c.ex, rates));
            }
            let v = |i: usize| if l.values[i] == 0 { "–".to_string() } else { l.values[i].to_string() };
            let age = l.indexed.map(|t| age(unix_now() - t)).unwrap_or_default();
            let color = if c.outlier { G600 } else { G200 };
            line(ui, if i % 2 == 1 { STRIPE } else { G800 }, [price, v(0), v(1), v(2), v(3), v(4), age], color, c.outlier);
        }
    });
}

fn footer(ui: &mut Ui, state: &State, by_price: &mut bool, action: &mut Option<Action>) {
    let queued = state.entries.iter().filter(|e| matches!(e.status, Status::Pending | Status::Working)).count();
    let waiting = state.waiting_until.and_then(|t| t.checked_duration_since(Instant::now())).map(|d| d.as_secs() + 1).filter(|s| *s > 2);
    let notice = state.notice.as_ref().filter(|(_, at)| at.elapsed() < NOTICE_TIME);
    let (text, color) = if let Some((text, _)) = notice {
        (text.clone(), YELLOW)
    } else if let Some(s) = waiting {
        (format!("Ліміт trade: чекаю {}:{:02}, у черзі {queued}", s / 60, s % 60), G400)
    } else if queued > 0 {
        (format!("У черзі: {queued}"), G400)
    } else {
        (format!("Каменів: {}", state.entries.len()), G600)
    };
    ui.label(RichText::new(text).size(13.0).color(color));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui.button(if *by_price { "Спершу дорогі" } else { "Спершу нові" }).on_hover_text("Змінити порядок").clicked() {
            *by_price = !*by_price;
        }
        if ui.button("Перерахувати").on_hover_text("Оцінити всі камені з поточними умовами").clicked() {
            *action = Some(Action::Reprice);
        }
        if ui.button("З буфера").on_hover_text("Додати waystone, скопійований через Ctrl+C").clicked() {
            *action = Some(Action::Paste);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button("Очистити").clicked() {
                *action = Some(Action::Clear);
            }
        });
    });
}

impl App {
    fn settings_page(&mut self, context: &egui::Context) {
        let leagues = self.shared.lock().leagues.clone();
        let Some(draft) = self.draft.as_mut() else { return };
        let mut done = None;
        egui::CentralPanel::default().frame(Frame::new().fill(G800).inner_margin(Margin::same(16))).show(context, |ui| {
            ui.label(RichText::new("Налаштування").size(18.0).color(G200));
            ui.add_space(12.0);

            field(ui, "Ліга", "");
            egui::ComboBox::from_id_salt("league").width(280.0).selected_text(&draft.league).show_ui(ui, |ui| {
                for league in &leagues {
                    ui.selectable_value(&mut draft.league, league.clone(), league);
                }
            });

            field(ui, "Які лоти порівнювати", "");
            let options = [("securable", "Миттєва купівля"), ("online", "Продавець у грі"), ("any", "Усі, навіть офлайн")];
            for (value, label) in options {
                ui.radio_value(&mut draft.listing_status, value.to_string(), label);
            }

            field(ui, "Твій акаунт", "Щоб не порівнювати камінь із власними лотами. Можна лишити порожнім.");
            ui.add(egui::TextEdit::singleline(&mut draft.account).desired_width(280.0).margin(Margin::symmetric(8, 6)));

            field(ui, "Додати waystone під курсором", "Напр. Ctrl+Q, Alt+W або F4");
            hotkey_edit(ui, &mut draft.hotkey_add);
            field(ui, "Показати або згорнути панель", "");
            hotkey_edit(ui, &mut draft.hotkey_toggle);

            ui.add_space(20.0);
            let keys = (win::parse_hotkey(&draft.hotkey_add), win::parse_hotkey(&draft.hotkey_toggle));
            let valid = keys.0.is_some() && keys.1.is_some() && keys.0 != keys.1;
            ui.horizontal(|ui| {
                if ui.add_enabled(valid, egui::Button::new("Зберегти")).clicked() {
                    done = Some(true);
                }
                if ui.button("Скасувати").clicked() {
                    done = Some(false);
                }
            });
            if !valid {
                ui.label(RichText::new("Потрібні два різні хоткеї з Ctrl чи Alt або клавіші F1–F24. Ctrl+C зайнята копіюванням.").size(12.0).color(RED));
            }
        });

        let Some(saved) = done else { return };
        let draft = self.draft.take().unwrap_or_default();
        if saved {
            let mut state = self.shared.lock();
            let search_changed = (&draft.league, &draft.listing_status, &draft.account)
                != (&state.settings.league, &state.settings.listing_status, &state.settings.account);
            state.settings = draft;
            save(&mut state);
            if search_changed {
                state.rates = None;
                state.requeue_all();
            }
            drop(state);
            win::settings_changed();
        }
        win::set_editing(false);
        self.shared.changed();
    }
}

fn field(ui: &mut Ui, label: &str, hint: &str) {
    ui.add_space(12.0);
    ui.label(RichText::new(label).color(G200));
    if !hint.is_empty() {
        ui.label(RichText::new(hint).size(12.0).color(G500));
    }
}

fn hotkey_edit(ui: &mut Ui, text: &mut String) {
    let color = if win::parse_hotkey(text).is_some() { G200 } else { RED };
    ui.add(egui::TextEdit::singleline(text).desired_width(140.0).text_color(color).margin(Margin::symmetric(8, 6)));
}

// ---------- дрібниці ----------

fn confidence_color(c: Confidence) -> Color32 {
    match c {
        Confidence::High => GREEN,
        Confidence::Medium => YELLOW,
        Confidence::Low => RED,
        Confidence::None => G600,
    }
}

fn rarity_color(r: Rarity) -> Color32 {
    match r {
        Rarity::Normal => G200,
        Rarity::Magic => MAGIC,
        Rarity::Rare => RARE,
        Rarity::Unique => Color32::from_rgb(0xd9, 0x8a, 0x4a),
    }
}

fn trim(value: f64) -> String {
    let text = format!("{value:.1}");
    text.strip_suffix(".0").map(str::to_string).unwrap_or(text)
}

fn format_ex(ex: f64, rates: Option<&Rates>) -> String {
    match rates.and_then(|r| r.get("divine")) {
        Some(div) if ex >= div => format!("{} div", trim(ex / div)),
        _ if ex >= 10.0 => format!("{ex:.0} ex"),
        _ => format!("{} ex", trim(ex)),
    }
}

fn range(low: f64, high: f64, rates: Option<&Rates>) -> String {
    let (a, b) = (format_ex(low, rates), format_ex(high, rates));
    if a == b { a } else { format!("{a} – {b}") }
}

fn age(seconds: i64) -> String {
    match seconds.max(0) / 60 {
        0 => "щойно".into(),
        m @ 1..=59 => format!("{m} хв"),
        m @ 60..=1439 => format!("{} год", m / 60),
        m => format!("{} дн", m / 1440),
    }
}

fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

fn set_style(context: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("exo".into(), Arc::new(FontData::from_static(include_bytes!("../assets/Exo2-Regular.ttf"))));
    fonts.font_data.insert("exo-semibold".into(), Arc::new(FontData::from_static(include_bytes!("../assets/Exo2-SemiBold.ttf"))));
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.insert(FontFamily::Proportional, [vec!["exo".to_string()], fallback.clone()].concat());
    fonts.families.insert(FontFamily::Name("semibold".into()), [vec!["exo-semibold".to_string()], fallback].concat());
    context.set_fonts(fonts);

    context.set_theme(egui::Theme::Dark);
    context.all_styles_mut(|style| {
        for (_, font) in style.text_styles.iter_mut() {
            font.size = 14.0;
        }
        style.spacing.button_padding = vec2(10.0, 4.0);
        style.interaction.selectable_labels = false;
        let v = &mut style.visuals;
        v.panel_fill = G800;
        v.window_fill = G900;
        v.extreme_bg_color = G900;
        v.override_text_color = None;
        v.selection.bg_fill = G700;
        for (w, fill, text) in [
            (&mut v.widgets.inactive, G700, G200),
            (&mut v.widgets.hovered, Color32::from_rgb(0x5a, 0x67, 0x7d), G200),
            (&mut v.widgets.active, G900, G200),
            (&mut v.widgets.open, G900, G200),
            (&mut v.widgets.noninteractive, G800, G400),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::NONE;
            w.fg_stroke = Stroke::new(1.0_f32, text);
            w.corner_radius = CornerRadius::same(4);
            w.expansion = 0.0;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_naturally() {
        let rates = Rates::fixed(&[("divine", 300.0)]);
        assert_eq!(format_ex(3.0, Some(&rates)), "3 ex");
        assert_eq!(format_ex(450.0, Some(&rates)), "1.5 div");
        assert_eq!(format_ex(450.0, None), "450 ex");
        assert_eq!(range(3.0, 3.0, None), "3 ex");
        assert_eq!(range(3.0, 12.4, None), "3 ex – 12 ex");
        assert_eq!((age(-5), age(300), age(7200), age(200_000)), ("щойно".into(), "5 хв".into(), "2 год".into(), "2 дн".into()));
    }
}
