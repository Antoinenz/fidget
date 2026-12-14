//! The macOS menu bar while the settings window is open: the app menu, Edit
//! (for the shortcut box), Controls, Window and Help.

use std::sync::mpsc::{Receiver, channel};

use eframe::egui;

use crate::help::HelpLink;
use fidget_core::{Mode, SessionLength};
use tray_icon::menu::accelerator::{Accelerator, Code, Modifiers};
use tray_icon::menu::{
    AboutMetadata, CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Toggle,
    TurnOnFor(SessionLength),
    SetMode(Mode),
    Close,
    Quit,
    Help(HelpLink),
}

#[derive(Clone, Copy)]
enum Edit {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

impl Edit {
    fn event(self) -> Option<egui::Event> {
        Some(match self {
            Edit::Cut => egui::Event::Cut,
            Edit::Copy => egui::Event::Copy,
            Edit::Paste => egui::Event::Paste(
                arboard::Clipboard::new()
                    .and_then(|mut c| c.get_text())
                    .ok()
                    .filter(|t| !t.is_empty())?,
            ),
            Edit::SelectAll => egui::Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            },
        })
    }
}

pub struct NativeMenu {
    _menu: Menu,
    ids: Vec<(MenuId, Cmd)>,
    edit: Vec<(MenuId, Edit)>,
    queued: Vec<MenuId>,
    rx: Receiver<MenuId>,
    toggle: MenuItem,
    modes: Vec<(CheckMenuItem, Mode)>,
    shown: Option<(bool, bool, Mode)>,
}

fn acc(mods: Modifiers, code: Code) -> Option<Accelerator> {
    Some(Accelerator::new(mods, code))
}

impl NativeMenu {
    /// Builds the menu bar. Call once, on the main thread, after the window exists.
    pub fn install(ctx: &egui::Context) -> Self {
        let cmd = Modifiers::META;
        let sep = PredefinedMenuItem::separator;

        let about = PredefinedMenuItem::about(
            Some("About Fidget"),
            Some(AboutMetadata {
                name: Some("Fidget".into()),
                version: Some(env!("CARGO_PKG_VERSION").into()),
                copyright: Some("© 2026 Antoine Rossi".into()),
                ..Default::default()
            }),
        );
        let quit = MenuItem::new("Quit Fidget", true, acc(cmd, Code::KeyQ));
        let app_menu = Submenu::with_items(
            "Fidget",
            true,
            &[
                &about,
                &sep(),
                &PredefinedMenuItem::services(None),
                &sep(),
                &PredefinedMenuItem::hide(Some("Hide Fidget")),
                &PredefinedMenuItem::hide_others(None),
                &PredefinedMenuItem::show_all(None),
                &sep(),
                &quit,
            ],
        )
        .expect("app menu");

        // Not muda's predefined Edit items: those go to the window's view,
        // which ignores them. These hand egui the matching events instead.
        let cut = MenuItem::new("Cut", true, acc(cmd, Code::KeyX));
        let copy = MenuItem::new("Copy", true, acc(cmd, Code::KeyC));
        let paste = MenuItem::new("Paste", true, acc(cmd, Code::KeyV));
        let select_all = MenuItem::new("Select All", true, acc(cmd, Code::KeyA));
        let edit_menu =
            Submenu::with_items("Edit", true, &[&cut, &copy, &paste, &select_all]).expect("edit");

        let toggle = MenuItem::new("Turn On", true, acc(cmd, Code::KeyT));
        let lengths = Submenu::new("Turn On For", true);
        let mut ids = Vec::new();
        let mut choices: Vec<SessionLength> = SessionLength::menu_choices().to_vec();
        choices.push(SessionLength::Indefinite);
        for len in choices {
            let item = MenuItem::new(len.label(), true, None);
            let _ = lengths.append(&item);
            ids.push((item.id().clone(), Cmd::TurnOnFor(len)));
        }
        let mut modes = Vec::new();
        let controls =
            Submenu::with_items("Controls", true, &[&toggle, &lengths, &sep()]).expect("controls");
        for m in Mode::ALL {
            let item = CheckMenuItem::new(m.name(), true, false, None);
            let _ = controls.append(&item);
            ids.push((item.id().clone(), Cmd::SetMode(m)));
            modes.push((item, m));
        }

        let close = MenuItem::new("Close", true, acc(cmd, Code::KeyW));
        let window_menu = Submenu::with_items(
            "Window",
            true,
            &[
                &PredefinedMenuItem::minimize(None),
                &sep(),
                &close,
                &sep(),
                &PredefinedMenuItem::bring_all_to_front(None),
            ],
        )
        .expect("window");

        let guide = MenuItem::new("Fidget Help", true, None);
        let report = MenuItem::new("Report a Problem…", true, None);
        let log = MenuItem::new("Show Log", true, None);
        let website = MenuItem::new("Fidget on GitHub", true, None);
        let help_menu = Submenu::with_items(
            "Help",
            true,
            &[&guide, &sep(), &report, &log, &sep(), &website],
        )
        .expect("help");

        let menu = Menu::with_items(&[&app_menu, &edit_menu, &controls, &window_menu, &help_menu])
            .expect("menu bar");
        menu.init_for_nsapp();
        window_menu.set_as_windows_menu_for_nsapp();
        help_menu.set_as_help_menu_for_nsapp();

        let (tx, rx) = channel();
        let ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            let _ = tx.send(e.id);
            ctx.request_repaint();
        })));

        ids.extend([
            (toggle.id().clone(), Cmd::Toggle),
            (quit.id().clone(), Cmd::Quit),
            (close.id().clone(), Cmd::Close),
            (guide.id().clone(), Cmd::Help(HelpLink::Guide)),
            (report.id().clone(), Cmd::Help(HelpLink::Report)),
            (log.id().clone(), Cmd::Help(HelpLink::Log)),
            (website.id().clone(), Cmd::Help(HelpLink::Website)),
        ]);
        let edit = vec![
            (cut.id().clone(), Edit::Cut),
            (copy.id().clone(), Edit::Copy),
            (paste.id().clone(), Edit::Paste),
            (select_all.id().clone(), Edit::SelectAll),
        ];
        NativeMenu {
            _menu: menu,
            ids,
            edit,
            queued: Vec::new(),
            rx,
            toggle,
            modes,
            shown: None,
        }
    }

    /// Edit menu events, for eframe's `raw_input_hook`, so text boxes see
    /// them like key presses. Other commands wait for `commands`.
    pub fn edit_events(&mut self) -> Vec<egui::Event> {
        let mut out = Vec::new();
        for id in self.rx.try_iter() {
            match self.edit.iter().find(|(i, _)| *i == id) {
                Some((_, e)) => out.extend(e.event()),
                None => self.queued.push(id),
            }
        }
        out
    }

    pub fn commands(&mut self) -> Vec<Cmd> {
        let mut ids = std::mem::take(&mut self.queued);
        ids.extend(self.rx.try_iter());
        ids.into_iter()
            .filter_map(|id| {
                self.ids
                    .iter()
                    .find(|(i, _)| *i == id)
                    .map(|(_, c)| c.clone())
            })
            .collect()
    }

    /// Matches the Controls menu to the app: on or off, reachable, and the mode.
    pub fn sync(&mut self, running: bool, on: bool, mode: Mode) {
        if self.shown == Some((running, on, mode)) {
            return;
        }
        self.toggle
            .set_text(if on { "Turn Off" } else { "Turn On" });
        self.toggle.set_enabled(running);
        for (item, m) in &self.modes {
            item.set_checked(*m == mode);
        }
        self.shown = Some((running, on, mode));
    }
}
