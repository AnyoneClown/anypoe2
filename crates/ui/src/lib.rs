//! The panel: a list of items, the details of the selected one, the shop of the player, the texts for the search field
//! of the stash, their maps, their levels, and the settings.
//!
//! Drawing only reads the state and collects `Action`s; they are carried out afterwards, when the
//! state is no longer locked. Each part of the panel has a file or a folder of its own.

mod actions;
mod details;
mod footer;
mod format;
mod list;
mod maps_page;
mod orbs;
mod proxies;
mod regex_page;
mod settings_page;
mod shop_page;
mod tabs;
#[cfg(test)]
mod tests;
mod theme;
mod title_bar;
mod widgets;
mod xp_page;

use actions::Action;
use app::{must_be_unlocked, Desktop, Entry, LockedState, Notice, Shared, State, Update};
use eframe::egui::{self, vec2, Align, Frame, Layout, Margin, Pos2, Rect, Ui, UiBuilder};
use maps_page::MapsPage;
use regex_page::RegexPage;
use settings::ThemeName;
use settings_page::SettingsPage;
use shop_page::ShopPage;
use std::sync::Arc;
use std::time::{Duration, Instant};
use theme::theme;
use title_bar::{title_bar, Page};
use widgets::stroke;
use xp_page::XpPage;

const NOTICE_TIME: Duration = Duration::from_secs(6);
/// Long enough to notice that the wrong button was pressed.
const UNDO_TIME: Duration = Duration::from_secs(12);
/// The second click of a double click comes sooner than this, in seconds, and closer than this to the
/// first one, in points.
const DOUBLE_CLICK: f64 = 0.3;
const SAME_PLACE: f32 = 8.0;
const TITLE_HEIGHT: f32 = 34.0;
/// Space on both sides of the panel.
const SIDE: i8 = 10;

pub struct App {
    shared: Arc<Shared>,
    desktop: Box<dyn Desktop>,
    settings: Option<SettingsPage>,
    /// The number of the tab the settings were left on.
    settings_tab: usize,
    /// The tab that is open. The settings are shown over it.
    page: Page,
    /// Every page stays as it was left.
    shop: ShopPage,
    maps: MapsPage,
    xp: XpPage,
    regexes: RegexPage,
    details: details::Details,
    /// The theme and the scale applied last.
    look: Option<(ThemeName, i32)>,
    /// The list has scrolled to the item of this pick; see `State::picks`.
    shown: u64,
    /// The last time the player has asked for the details; see `State::details_asked`.
    asked: u64,
    has_system_fonts: bool,
    /// When something would be lost with the program, it has to be closed twice, the second time soon after the first. The
    /// time here and below is that of the interface, in seconds.
    close_asked: Option<f64>,
    /// The player has closed it for the second time, so they know what gets lost.
    knows_loss: bool,
    /// Nothing brings the proxies back either: when it was asked about which of them.
    removal_asked: Option<(f64, Vec<String>)>,
    /// The last click whose double click would do something else.
    guarded: Option<Guarded>,
    /// A click that came in the same frame as another one, and everything after it.
    waiting: Vec<egui::Event>,
    /// Where the messages are.
    line: Rect,
    /// The panel has the keyboard because of a field in the popup, and whether Windows has given it already.
    typing: Option<bool>,
}

/// A click that has changed what the next one does.
struct Guarded {
    place: Pos2,
    /// How far from it the second one could be.
    reach: f32,
    /// When the next frame began. Before that nobody could see what the first one has done.
    since: Option<f64>,
}

impl App {
    pub fn new(shared: Arc<Shared>, context: &egui::Context, desktop: impl Desktop + 'static) -> Self {
        theme::install_fonts(context, Vec::new());
        context.options_mut(|options| {
            // The size is a setting here, and Ctrl+Plus would change it without saving.
            options.zoom_with_keyboard = false;
            // Otherwise Ctrl+Q would close the program, and that is the key an item is priced with.
            options.quit_shortcuts.clear();
        });
        let redrawn = context.clone();
        shared.watch(move || redrawn.request_repaint());
        Self {
            shared,
            desktop: Box::new(desktop),
            settings: None,
            settings_tab: 0,
            page: Page::default(),
            shop: ShopPage::default(),
            maps: MapsPage::default(),
            xp: XpPage,
            regexes: RegexPage::default(),
            details: Default::default(),
            look: None,
            shown: 0,
            asked: 0,
            has_system_fonts: false,
            close_asked: None,
            knows_loss: false,
            removal_asked: None,
            guarded: None,
            waiting: Vec::new(),
            line: Rect::NOTHING,
            typing: None,
        }
    }

    /// Opens the settings on the tab with this number. For the preview example.
    pub fn open_settings(&mut self, tab: usize) {
        let state = self.shared.lock();
        self.settings = Some(SettingsPage::new(&state, tab));
    }

    /// Opens the shop, or the sales in it. For the preview example.
    pub fn open_shop(&mut self, with_sales: bool) {
        self.page = Page::Shop;
        self.shop = if with_sales { ShopPage::with_sales() } else { ShopPage::default() };
    }

    /// Opens the texts for the search field of the stash. For the preview example.
    pub fn open_regexes(&mut self) {
        self.page = Page::Regexes;
    }

    /// Opens the form for the one at this place. For the preview example.
    pub fn edit_regex(&mut self, at: usize) {
        self.page = Page::Regexes;
        let state = self.shared.lock();
        self.regexes.edit(&state, at);
    }

    /// Opens the maps of this session, or those of the last days, or one of them. For the preview example.
    pub fn open_maps(&mut self, with_days: bool, map: Option<i64>) {
        self.page = Page::Maps;
        self.maps = MapsPage::new(with_days, map);
    }

    /// Opens the page with the levels. For the preview example.
    pub fn open_levels(&mut self) {
        self.page = Page::Xp;
    }

    /// Shows the modifiers of the selected item. For the preview example.
    pub fn open_modifiers(&mut self) {
        self.details.tab = details::Tab::Modifiers;
    }

    /// What it does may take a while, or wait for another thread.
    fn desktop(&self) -> &dyn Desktop {
        must_be_unlocked();
        &*self.desktop
    }

    /// Returns whether the fonts of Windows are needed from now on.
    fn follow_settings(&mut self, context: &egui::Context, state: &State) -> bool {
        let name = self.settings.as_ref().map_or(state.settings.theme, |page| page.draft.theme);
        let look = (name, state.settings.scale);
        if self.look != Some(look) {
            self.look = Some(look);
            theme::apply(context, name);
            context.set_zoom_factor(look.1 as f32 / 100.0);
        }
        if self.has_system_fonts {
            return false;
        }
        let names = state.entries.iter().flat_map(|e| [e.item.name.as_str(), e.item.title()]);
        // The sellers may be from anywhere. They are seen only in the details, so nobody else has to be looked at.
        let shown = match self.page {
            _ if state.popup.is_some() => state.in_popup(),
            Page::List => state.selected().filter(|_| state.settings.details_open),
            Page::Shop => self.shop.picked(state),
            _ => None,
        };
        let listings = shown.and_then(|entry| entry.result.as_ref()).into_iter().flat_map(|result| &result.estimate.comparables);
        let sellers = listings.map(|comparable| comparable.listing.seller.as_str());
        let mut texts = names.chain([state.settings.league.as_str()]).chain(sellers);
        let has_maps = self.page == Page::Maps && state.maps.played.runs.iter().any(|run| theme::needs_system_fonts(&run.name));
        let has_regexes = self.page == Page::Regexes && self.regexes.needs_system_fonts(state);
        self.has_system_fonts = has_maps || has_regexes || texts.any(theme::needs_system_fonts);
        self.has_system_fonts
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.frame(ui);
    }

    /// This comes before every picture, also while the panel is hidden, and what must not wait until it is shown is done here.
    fn logic(&mut self, context: &egui::Context, _: &mut eframe::Frame) {
        // The icon beside the clock closes the program like this, and so do Alt+F4 and other programs.
        if context.input(|i| i.viewport().close_requested()) && !self.may_close(context) {
            context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.desktop().show(); // the question is in the panel
        }
        if self.desktop().is_hidden() {
            self.stay_hidden(context);
        }
    }

    /// The second click of a double click is not meant for what the first one has put under the mouse.
    fn raw_input_hook(&mut self, context: &egui::Context, input: &mut egui::RawInput) {
        let is_left = |event: &egui::Event, down: bool| matches!(event, egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed, .. } if *pressed == down);
        // What the first one does is known only after its frame. When a frame takes long, both come in the
        // same one, and then the second one waits for the next.
        input.events.splice(0..0, self.waiting.drain(..));
        let first = input.events.iter().position(|event| is_left(event, false)).unwrap_or(input.events.len());
        if let Some(second) = input.events[first..].iter().position(|event| is_left(event, true)) {
            self.waiting = input.events.split_off(first + second);
            context.request_repaint();
        }

        let (Some(guarded), Some(now)) = (&mut self.guarded, input.time) else { return };
        if now < *guarded.since.get_or_insert(now) + DOUBLE_CLICK {
            input.events.retain(|event| match event {
                egui::Event::PointerButton { pos, .. } if is_left(event, true) => pos.distance(guarded.place) >= guarded.reach,
                _ => true,
            });
        }
    }

    /// The last change may still be on its way to the file.
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        let settings = self.shared.save_settings().err().map(|error| format!("The last settings could not be saved: {error}"));
        let list = self.shared.save_list().err().map(|error| format!("The list could not be saved: {error}"));
        let list = list.filter(|_| actions::at_stake(&self.shared.lock()).is_some());
        // Nobody was asked about it if everything could still be saved a moment ago.
        if !self.knows_loss && (settings.is_some() || list.is_some()) {
            let all: Vec<String> = settings.into_iter().chain(list).collect();
            let _ = self.shared.unsaved.set(all.join("\n\n"));
        }
    }

    /// The colour of whatever is not painted, for example for a moment while the panel is resized.
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        theme().background.to_normalized_gamma_f32()
    }
}

impl App {
    /// The game gets the keyboard back, and a setup that was asked for is started.
    fn stay_hidden(&mut self, context: &egui::Context) {
        if self.typing.take().is_some() {
            // Otherwise the panel would take the keyboard again as soon as it is back.
            context.memory_mut(|memory| {
                if let Some(field) = memory.focused() {
                    memory.surrender_focus(field);
                }
            });
            self.desktop().set_editing(false);
        }
        let loaded = install(&self.shared.lock());
        if let Some(action) = loaded {
            self.apply(context, action);
        }
    }

    fn frame(&mut self, ui: &mut Ui) {
        let context = &ui.ctx().clone();
        let mut actions = Vec::new();
        let had_list = egui::Popup::is_any_open(context);
        let shared = self.shared.clone();
        let needs_fonts;
        {
            let mut state = shared.lock();
            needs_fonts = self.follow_settings(context, &state);
            // What is being read stays, and so does the link that is about to be pressed.
            if !context.input(|i| i.pointer.hover_pos()).is_some_and(|place| self.line.contains(place)) {
                expire_notices(context, &mut state);
            }
            self.draw(ui, &state, &mut actions);
            actions.extend(install(&state));
            let has_clock = self.settings.is_some() || self.page == Page::Maps && state.maps.is_running();
            schedule_repaint(context, &state, has_clock, matches!(self.page, Page::Maps | Page::Xp));
        }
        if needs_fonts {
            must_be_unlocked();
            theme::install_fonts(context, paint::system_fonts());
            // They are there only from the next pass on, and this one has the same sign for every such letter.
            context.request_discard("fonts for another language");
        }
        // A drop-down list has opened or closed under the mouse, or one of them has opened instead of another.
        let has_list = had_list || egui::Popup::is_any_open(context);
        if has_list && context.input(|i| i.pointer.any_click()) {
            self.guard_second_click(context, SAME_PLACE);
        }
        self.follow_typing(context);
        for action in actions {
            self.apply(context, action);
        }
    }

    /// The game has the keyboard all the time, apart from while somebody types a number into the popup.
    fn follow_typing(&mut self, context: &egui::Context) {
        if !self.details.typing {
            if self.typing.take().is_some() {
                self.desktop().set_editing(false);
            }
            return;
        }
        let is_active = context.input(|input| input.focused);
        match self.typing {
            None => {
                self.typing = Some(false);
                self.desktop().set_editing(true);
            }
            Some(false) => self.typing = Some(is_active),
            // Whoever has clicked into the game goes on there.
            Some(true) if !is_active => context.memory_mut(|memory| {
                if let Some(field) = memory.focused() {
                    memory.surrender_focus(field);
                }
            }),
            Some(true) => {}
        }
    }

    fn draw(&mut self, ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
        let t = theme();
        let has_form = self.page == Page::Regexes && self.regexes.has_form();
        // They are below the list, so a press in the game leaves the other pages. What is being written is not lost: then it
        // waits until the form is closed.
        if !has_form && std::mem::replace(&mut self.asked, state.details_asked) != state.details_asked {
            self.page = Page::List;
        }
        let popup = state.in_popup();
        self.details.typing = false;
        let page = match self.page {
            _ if self.settings.is_some() => Page::Settings,
            _ if has_form => Page::RegexForm,
            _ if popup.is_some() => Page::Item,
            page => page,
        };
        let chrome = Frame::new().fill(t.chrome);
        egui::Panel::top("title").frame(chrome).exact_size(TITLE_HEIGHT).show_separator_line(false).show(ui, |ui| {
            title_bar(ui, state, page, actions);
        });
        if let Some(page) = &mut self.settings {
            self.line = page.show(ui, state, actions);
            return;
        }
        // What was open before is there again when it is closed.
        if let Some(entry) = popup.filter(|_| !has_form) {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                actions.push(Action::ClosePopup);
            }
            self.line = self.details.popup(ui, entry, state, actions);
            return;
        }
        // What is being written has to be saved or left first.
        if !has_form {
            egui::Panel::top("tabs").frame(chrome).exact_size(tabs::HEIGHT).show_separator_line(false).show(ui, |ui| {
                tabs::tabs(ui, state, page, actions);
            });
            if page != Page::List && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                actions.push(Action::Show(Page::List));
            }
        }
        match page {
            Page::Shop => return self.line = self.shop.show(ui, state, actions),
            Page::Maps => return self.line = self.maps.show(ui, state, actions),
            Page::Xp => return self.line = self.xp.show(ui, state, actions),
            Page::Regexes | Page::RegexForm => return self.line = self.regexes.show(ui, state, actions),
            Page::List | Page::Item | Page::Settings => {}
        }

        let frame = chrome.inner_margin(Margin { left: SIDE, right: SIDE, top: 8, bottom: 9 });
        let footer = egui::Panel::bottom("footer").frame(frame).show_separator_line(false);
        self.line = footer.show(ui, |ui| footer::footer(ui, state, actions)).inner;

        if let Some(entry) = state.selected().filter(|_| state.settings.details_open) {
            show_details(ui, &mut self.details, entry, state, actions);
        }
        // Only what the player does may scroll the list.
        let scroll_to = state.selected.filter(|_| self.shown != state.picks);
        self.shown = state.picks;
        egui::CentralPanel::default().frame(Frame::new().fill(t.background)).show(ui, |ui| {
            // They are there whatever is in the list, so that it always begins at the same place.
            list::property_filter(ui, &state.settings, actions);
            if state.entries.is_empty() {
                list::empty(ui, state);
            } else {
                list::list(ui, state, scroll_to, actions);
            }
        });
    }
}

/// The details below the rows of the list or of the shop.
fn show_details(ui: &mut Ui, details: &mut details::Details, entry: &Entry, state: &State, actions: &mut Vec<Action>) {
    let t = theme();
    let height = details::Details::height(ui.content_rect().height());
    let frame = Frame::new().fill(t.background).inner_margin(Margin { left: SIDE, right: SIDE, top: 8, bottom: 8 });
    egui::Panel::bottom("details").frame(frame).exact_size(height).show_separator_line(false).show(ui, |ui| {
        let inside = ui.max_rect();
        let edge = inside.expand2(vec2(SIDE as f32, 8.0));
        // Inside the panel, which cuts off what is drawn on its very edge.
        ui.painter().hline(edge.x_range(), edge.top() + 0.5, stroke(1.0, t.line));
        // A panel that hears of more than it has room for begins lower, and the list would cover the name and the price.
        place(ui, inside.min, inside.size(), Layout::top_down(Align::Min), |ui| details.show(ui, entry, state, actions));
    });
}

/// The setup of the newer version is there, and the program makes room for it.
fn install(state: &State) -> Option<Action> {
    let Update::Loaded(release, setup) = &state.update else { return None };
    Some(Action::Install(release.clone(), setup.clone()))
}

/// Notices leave on time even when nothing else redraws the panel. The state is written to only when one of
/// them does, or every frame would look like a change of it to the other threads.
fn expire_notices(context: &egui::Context, state: &mut LockedState) {
    let is_over = |notice: &Option<Notice>, time: Duration| {
        let Some(notice) = notice else { return false };
        match time.checked_sub(notice.at.elapsed()) {
            Some(left) if !left.is_zero() => {
                context.request_repaint_after(left + Duration::from_millis(20));
                false
            }
            _ => true,
        }
    };
    if is_over(&state.notice, NOTICE_TIME) {
        state.notice = None;
    }
    if is_over(&state.removal, UNDO_TIME) {
        state.forget_removed();
    }
}

fn schedule_repaint(context: &egui::Context, state: &State, has_clock: bool, has_maps: bool) {
    let ahead = |until: Option<Instant>| until.is_some_and(|until| until > Instant::now());
    // The clock of the map, the Proxies tab and the hint of the footer change every second.
    if has_clock || ahead(state.waiting_until) || state.network.routes.iter().any(|r| ahead(r.limited_until)) {
        context.request_repaint_after(Duration::from_secs(1));
    } else if !state.entries.is_empty() || state.shop.checked_at.is_some() || has_maps {
        context.request_repaint_after(Duration::from_secs(60)); // the ages of prices, listings, looks and maps
    }
}

/// Puts controls inside a card that is already painted, without moving what comes after it.
fn place<R>(ui: &mut Ui, min: Pos2, size: egui::Vec2, layout: Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    add(&mut ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(min, size)).layout(layout)))
}
