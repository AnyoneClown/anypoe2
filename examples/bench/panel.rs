//! The panel without its window: what the player waits for at the start, every page of it, and a long list.

use super::data::{full, network, orb, proxies};
use super::gauge::{measure, weigh};
use app::Shared;
use eframe::egui::{self, pos2, vec2, Rect};
use item::table;
use settings::Settings;
use std::sync::Arc;
use ui::App;

struct Panel {
    app: App,
    context: egui::Context,
    time: f64,
}

impl Panel {
    fn new(shared: &Arc<Shared>) -> Self {
        let context = egui::Context::default();
        Self { app: App::new(shared.clone(), &context, ()), context, time: 0.0 }
    }

    fn frame(&mut self) -> egui::FullOutput {
        self.time += 0.05;
        let screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(460.0, 1080.0)));
        let input = egui::RawInput { screen_rect, time: Some(self.time), ..Default::default() };
        let mut frame = eframe::Frame::_new_kittest();
        let mut output = self.context.run_ui(input, |ui| eframe::App::ui(&mut self.app, ui, &mut frame));
        output.textures_delta.clear(); // there is no graphics card to give them to
        output
    }
}

/// What the first frame waits for. The window itself is not here, and neither are the settings and the
/// pictures of the player: these files are beside this program.
pub fn start() {
    let many = Settings { league: "Standard".into(), proxies: proxies(), ..Settings::default() };
    for (name, settings) in [("the settings", Settings::default()), ("the settings with 100 proxies", many)] {
        measure(&format!("saving {name}"), || settings.save().unwrap());
        settings.save().unwrap();
        measure(&format!("start: reading {name}"), Settings::load);
    }
    if std::env::current_exe().is_ok_and(|program| !program.with_file_name("pictures").exists()) {
        let orbs = ["exalted", "chaos", "divine", "regal", "vaal", "alch", "annul", "aug", "chance", "mirror", "transmute"];
        pictures::keep(orbs.into_iter().chain(table::pictures().map(|(name, _)| name)).map(orb).collect());
    }
    measure("start: reading the saved pictures", pictures::read_saved);
    for count in [0, 20] {
        let shared = full(count);
        measure(&format!("start: the first frame, {count} items"), || Panel::new(&shared).frame());
        weigh(&format!("start: memory of the panel, {count} items"), || {
            let mut panel = Panel::new(&shared);
            panel.frame();
            panel
        });
    }
    let shared = full(1);
    let korean = "아이템 종류: 경로석\n아이템 희귀도: 희귀\n고요한 진행\n경로석 (15등급)\n--------\n무리 규모: +20%\n";
    assert!(shared.lock().add(korean));
    let with_fonts = || {
        let mut panel = Panel::new(&shared);
        panel.frame();
        panel
    };
    measure("the first frame with a Korean name", with_fonts);
    weigh("memory of the panel with a Korean name", with_fonts);
}

/// What comes after a click of the player, and every page.
pub fn pages() {
    let shared = full(20);
    {
        let mut state = shared.lock();
        let settings = Settings { proxies: proxies(), ..state.settings.clone() };
        state.network = network(&settings.proxies);
        state.apply_settings(settings);
    }
    let mut panel = Panel::new(&shared);
    panel.frame();
    let output = panel.frame();
    measure("the triangles of a frame, 20 items", || panel.context.tessellate(output.shapes.clone(), output.pixels_per_point));
    let mut undercut = 0;
    measure("a frame with new prices, 20 items", || {
        undercut = (undercut + 1) % 20;
        set(&shared, |settings| settings.undercut = undercut);
        panel.frame()
    });
    let mut scale = 100;
    measure("a frame in another size, 20 items", || {
        scale = 210 - scale; // 100 and 110 by turns
        shared.lock().settings.scale = scale;
        panel.frame()
    });
    shared.lock().settings.scale = 100;
    for (tab, name) in ["Search", "Pricing", "Panel", "Hotkeys", "Proxies"].into_iter().enumerate() {
        let mut panel = Panel::new(&shared);
        panel.app.open_settings(tab);
        measure(&format!("a frame of the settings, {name}"), || panel.frame());
    }
    shared.lock().settings.details_open = true;
    for (place, name) in [(0, "a waystone"), (2, "a tablet")] {
        {
            let mut state = shared.lock();
            let id = state.entries[place].id;
            state.pick(id);
        }
        let mut panel = Panel::new(&shared);
        measure(&format!("a frame with the listings of {name}"), || panel.frame());
        panel.app.open_modifiers();
        measure(&format!("a frame with the modifiers of {name}"), || panel.frame());
    }
}

pub fn list(shared: &Arc<Shared>, count: usize) {
    let mut panel = Panel::new(shared);
    measure(&format!("a frame of the panel, {count} items"), || panel.frame());
    let mut undercut = 0;
    measure(&format!("another undercut, {count} items"), || {
        undercut = (undercut + 1) % 20;
        set(shared, |settings| settings.undercut = undercut);
    });
    let mut similarity = 90;
    measure(&format!("another similarity, {count} items"), || {
        similarity = 170 - similarity; // 90 and 80 by turns
        set(shared, |settings| settings.similarity = similarity);
    });
    set(shared, |settings| settings.similarity = 90);
}

/// The player changes one of the settings.
fn set(shared: &Shared, change: impl FnOnce(&mut Settings)) {
    let mut state = shared.lock();
    let mut settings = state.settings.clone();
    change(&mut settings);
    state.apply_settings(settings);
}
