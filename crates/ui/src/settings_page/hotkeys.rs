//! The Hotkeys tab, and the field that waits for a new key to be pressed.

use super::controls::{field, section, switch};
use super::SettingsPage;
use crate::theme::theme;
use crate::widgets::{focus_ring, key_caps, link, note, stroke, ROUND};
use eframe::egui::{vec2, Align, Event, Key, Layout, Sense, StrokeKind, Ui};
use settings::hotkey::{key_code, Hotkey};
use settings::Command;

/// A field for a key.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum KeyField {
    Hotkey(Command),
    /// The key of the game itself. It has no modifiers.
    Inventory,
}

impl SettingsPage {
    pub(super) fn hotkeys(&mut self, ui: &mut Ui) {
        let t = theme();
        section(ui, "In the game");
        note(ui, "Hotkeys only work while Path of Exile 2 is the active window.", t.faint);
        for command in Command::ALL {
            let (title, hint) = command.words();
            field(ui, title, hint);
            self.key_field(ui, KeyField::Hotkey(command));
        }
        ui.add_space(10.0);
        note(ui, "If the first hotkey has Alt or Shift, press it briefly and release all its keys before pressing it again.", t.faint);

        section(ui, "Clipboard");
        switch(
            ui,
            "Put the previous text back",
            "An item is read through the clipboard. This returns the text that was there before; pictures and files are not kept.",
            &mut self.draft.restore_clipboard,
        );
    }

    pub(super) fn key_field(&mut self, ui: &mut Ui, field: KeyField) {
        let t = theme();
        let capturing = self.capture == Some(field);
        if capturing {
            self.listen(ui, field);
        }
        let text = self.key(field).clone();
        ui.horizontal(|ui| {
            let (rect, response) = ui.allocate_exact_size(vec2(220.0, 34.0), Sense::click());
            let border = if capturing {
                t.accent
            } else if response.hovered() {
                t.faint
            } else {
                t.line
            };
            ui.painter().rect(rect, ROUND, t.inset, stroke(1.0, border), StrokeKind::Inside);
            crate::place(ui, rect.min + vec2(8.0, 0.0), rect.size() - vec2(16.0, 0.0), Layout::left_to_right(Align::Center), |ui| {
                if capturing {
                    note(ui, "Press the keys…", t.accent);
                } else if text.is_empty() {
                    note(ui, "Not set", t.faint);
                } else {
                    key_caps(ui, &text);
                }
            });
            focus_ring(ui, rect, &response);
            if response.on_hover_text("Click and press the new key").clicked() {
                self.capture = (!capturing).then_some(field);
                self.refused = None;
            }
            let may_be_empty = matches!(field, KeyField::Hotkey(command) if !command.is_needed());
            if may_be_empty && !text.is_empty() && !capturing && link(ui, "Remove").clicked() {
                self.key(field).clear();
            }
        });
        if let Some((_, why)) = self.refused.filter(|(at, _)| *at == field) {
            note(ui, why, t.bad);
        }
    }

    /// Waits for a key other than Ctrl, Alt and Shift.
    fn listen(&mut self, ui: &Ui, field: KeyField) {
        let pressed = ui.input(|input| {
            let modifiers = input.modifiers;
            input.events.iter().find_map(|event| match event {
                Event::Key { key, pressed: true, modifiers, .. } => Some((key.name().to_string(), *modifiers)),
                // These three combinations arrive already translated.
                Event::Copy => Some(("C".into(), modifiers)),
                Event::Cut => Some(("X".into(), modifiers)),
                Event::Paste(_) => Some(("V".into(), modifiers)),
                _ => None,
            })
        });
        let Some((key, held)) = pressed else { return };
        if key == Key::Escape.name() {
            self.capture = None;
            return;
        }
        if field == KeyField::Inventory {
            let key = key.to_uppercase();
            if key_code(&key).is_some() {
                self.draft.inventory_key = key;
                (self.capture, self.refused) = (None, None);
            } else {
                self.refused = Some((field, "Use a letter, a digit or F1–F24"));
            }
            return;
        }
        let modifiers = [(held.ctrl, "Ctrl+"), (held.alt, "Alt+"), (held.shift, "Shift+")];
        let text = modifiers.iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect::<String>() + &key;
        match Hotkey::parse(&text) {
            Ok(hotkey) => {
                *self.key(field) = hotkey.to_string();
                self.capture = None;
                self.refused = None;
            }
            Err(why) => self.refused = Some((field, why)),
        }
    }

    fn key(&mut self, field: KeyField) -> &mut String {
        match field {
            KeyField::Hotkey(command) => command.hotkey_mut(&mut self.draft),
            KeyField::Inventory => &mut self.draft.inventory_key,
        }
    }
}
