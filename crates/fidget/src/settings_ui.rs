//! The settings window. It runs as its own short-lived process, so the menu
//! bar app stays small: it reads and writes the settings file and tells the
//! running app to reload it over the local socket.

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, RichText, Sense, Stroke, Vec2};
use fidget_core::settings::{Activity, AfterWake, Area, Direction, OnLock};
use fidget_core::{Mode, SessionLength, Settings};

use crate::ipc::{self, Request};
use crate::paths;

const ACCENT: Color32 = Color32::from_rgb(0x12, 0x85, 0x7A);
const ACCENT_DARK: Color32 = Color32::from_rgb(0x3C, 0xC9, 0xA9);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Welcome,
    General,
    Modes,
    Sleep,
    Updates,
    About,
}

impl Page {
    const NAV: [Page; 5] = [
        Page::General,
        Page::Modes,
        Page::Sleep,
        Page::Updates,
        Page::About,
    ];
    fn title(self) -> &'static str {
        match self {
            Page::Welcome => "Welcome",
            Page::General => "General",
            Page::Modes => "Modes",
            Page::Sleep => "Sleep and power",
            Page::Updates => "Updates",
            Page::About => "About",
        }
    }
}

struct SettingsApp {
    settings: Settings,
    saved: Settings,
    page: Page,
    error: Option<String>,
    permission: Option<String>,
    running: bool,
    last_poll: Instant,
    icon: Option<egui::TextureHandle>,
    update: UpdateState,
    shortcut_text: String,
    /// The app reports Fidget as on.
    on: bool,
    #[cfg(target_os = "macos")]
    menu: crate::settings_menu::NativeMenu,
}

enum UpdateState {
    Idle,
    Checking(std::sync::mpsc::Receiver<Result<Option<fidget_update::Release>, String>>),
    UpToDate,
    Available(fidget_update::Release),
    /// The app is installing this version and will restart.
    Updating(String),
    Failed(String),
}

pub fn run(welcome: bool, page: Option<&str>) -> eframe::Result {
    let start = match page {
        _ if welcome => Page::Welcome,
        Some("modes") => Page::Modes,
        Some("sleep") => Page::Sleep,
        Some("updates") => Page::Updates,
        Some("about") => Page::About,
        _ => Page::General,
    };
    fidget_update::init_tls();
    #[allow(unused_mut)]
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([720.0, 520.0])
        .with_resizable(false)
        .with_maximize_button(false)
        .with_title("Fidget");
    // On macOS the window draws under a see-through title bar, like the
    // system's own settings, with the traffic lights over the sidebar.
    #[cfg(target_os = "macos")]
    {
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false);
    }
    #[cfg(not(target_os = "macos"))]
    if let Ok(icon) =
        eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon-256.png"))
    {
        viewport = viewport.with_icon(icon);
    }
    #[cfg(target_os = "macos")]
    {
        viewport = viewport.with_icon(egui::IconData::default());
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Fidget",
        options,
        Box::new(move |cc| Ok(Box::new(SettingsApp::new(cc, start)))),
    )
}

impl SettingsApp {
    fn new(cc: &eframe::CreationContext<'_>, page: Page) -> Self {
        #[cfg(target_os = "macos")]
        crate::mac::show_in_dock();
        crate::fonts::install(&cc.egui_ctx);
        style(&cc.egui_ctx);
        let (settings, error) = Settings::load(&paths::settings_path());
        let icon = load_icon(&cc.egui_ctx);
        let mut app = SettingsApp {
            shortcut_text: settings.shortcut.clone(),
            saved: settings.clone(),
            settings,
            page,
            error,
            permission: None,
            running: false,
            last_poll: Instant::now() - Duration::from_secs(10),
            icon,
            update: UpdateState::Idle,
            on: false,
            #[cfg(target_os = "macos")]
            menu: crate::settings_menu::NativeMenu::install(&cc.egui_ctx),
        };
        app.poll();
        app
    }

    /// Asks the running app for the permission state now and then.
    fn poll(&mut self) {
        if self.last_poll.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_poll = Instant::now();
        match ipc::send(&Request::Status) {
            Ok(r) => {
                self.running = true;
                self.on = r.status.is_some_and(|s| s.state != "off");
                self.permission = r.permission;
            }
            Err(_) => self.running = false,
        }
    }

    #[cfg(target_os = "macos")]
    fn menu_commands(&mut self, ctx: &egui::Context) {
        use crate::settings_menu::Cmd;
        for cmd in self.menu.commands() {
            match cmd {
                Cmd::Toggle => self.send(Request::Toggle),
                Cmd::TurnOnFor(len) => self.send(Request::On {
                    length: Some(len.to_string()),
                    mode: None,
                }),
                Cmd::SetMode(m) => self.settings.mode = m,
                Cmd::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Cmd::Quit => {
                    self.commit();
                    let _ = ipc::send(&Request::Quit);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Cmd::Help(link) => crate::help::open(link),
            }
        }
        self.menu.sync(self.running, self.on, self.settings.mode);
    }

    /// Sends a command to the running app, then asks for its state again.
    #[cfg(target_os = "macos")]
    fn send(&mut self, req: Request) {
        let _ = ipc::send(&req);
        self.last_poll = Instant::now() - Duration::from_secs(10);
        self.poll();
    }

    /// Saves and tells the app, when something changed.
    fn commit(&mut self) {
        if self.settings == self.saved {
            return;
        }
        self.settings = self.settings.clone().normalized();
        match self.settings.save(&paths::settings_path()) {
            Ok(()) => {
                self.saved = self.settings.clone();
                self.error = None;
                if let Err(e) = ipc::send(&Request::Reload) {
                    log::info!("app not running: {e}");
                }
            }
            Err(e) => self.error = Some(e),
        }
    }
}

impl eframe::App for SettingsApp {
    #[cfg(target_os = "macos")]
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        raw_input.events.extend(self.menu.edit_events());
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll();
        #[cfg(target_os = "macos")]
        self.menu_commands(&ctx);
        self.poll_update();
        if self.page == Page::Welcome {
            // Nothing sits under the traffic lights here, so no room for
            // them is needed.
            egui::CentralPanel::default()
                .frame(page_frame(ui).inner_margin(egui::Margin::symmetric(20, 12)))
                .show(ui, |ui| self.welcome(ui));
        } else {
            egui::Panel::left("nav")
                .resizable(false)
                .exact_size(180.0)
                .frame(egui::Frame::side_top_panel(ui.style()).fill(sidebar_fill(ui)))
                .show(ui, |ui| self.nav(ui));
            // The page's right margin lives inside the scroll area, so the
            // scroll bar runs down that margin instead of over the content.
            egui::CentralPanel::default()
                .frame(page_frame(ui).inner_margin(egui::Margin {
                    right: 0,
                    ..page_frame(ui).inner_margin
                }))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin {
                                right: page_frame(ui).inner_margin.right,
                                ..Default::default()
                            })
                            .show(ui, |ui| self.page(ui));
                    });
                });
        }
        drag_strip(ui);
        // Save when the user lets go of a slider, and right away for everything else.
        if !ctx.input(|i| i.pointer.any_down()) {
            self.commit();
        }
        ctx.request_repaint_after(Duration::from_secs(2));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.commit();
    }
}

// ------------------------------------------------------------------ pages

impl SettingsApp {
    fn nav(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0 + TITLE_BAR);
        for p in Page::NAV {
            let selected = self.page == p;
            let (rect, r) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
            let accent = accent(ui);
            if selected {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(6), accent.gamma_multiply(0.18));
            } else if r.hovered() {
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(6),
                    ui.visuals().widgets.hovered.weak_bg_fill,
                );
            }
            let color = if selected {
                accent
            } else {
                ui.visuals().text_color()
            };
            ui.painter().text(
                rect.left_center() + Vec2::new(10.0, 0.0),
                egui::Align2::LEFT_CENTER,
                p.title(),
                egui::FontId::proportional(14.0),
                color,
            );
            if r.clicked() {
                self.page = p;
            }
        }
    }

    fn welcome(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(18.0);
            if let Some(icon) = &self.icon {
                ui.add(egui::Image::new(icon).fit_to_exact_size(Vec2::splat(72.0)));
            }
            ui.add_space(6.0);
            ui.label(semibold("Fidget").size(22.0));
            let place = if cfg!(target_os = "macos") {
                "You'll find it up in the menu bar."
            } else if cfg!(windows) {
                "You'll find it in the tray by the clock. If it's hidden, click the little arrow."
            } else {
                "You'll find it in the tray."
            };
            ui.label(place);
            ui.add_space(12.0);
        });
        ui.label(semibold("Pick a mode"));
        ui.add_space(4.0);
        self.mode_cards(ui);
        ui.add_space(10.0);
        group(ui, |ui| {
            row(ui, "Open at login", None, |ui| {
                toggle(ui, &mut self.settings.start_at_login);
            });
        });
        ui.add_space(12.0);
        ui.vertical_centered(|ui| {
            let done = egui::Button::new(RichText::new("Done").size(14.0).color(Color32::WHITE))
                .fill(accent(ui))
                .min_size(Vec2::new(120.0, 30.0));
            if ui.add(done).clicked() {
                self.commit();
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }

    fn general(&mut self, ui: &mut egui::Ui) {
        let s = &mut self.settings;
        group(ui, |ui| {
            row(ui, "Open at login", None, |ui| {
                toggle(ui, &mut s.start_at_login)
            });
            row(ui, "Turn on when it opens", None, |ui| {
                toggle(ui, &mut s.start_on_launch)
            });
            row(ui, "Stay on for", None, |ui| {
                let mut choices: Vec<SessionLength> = SessionLength::menu_choices().to_vec();
                choices.push(SessionLength::Indefinite);
                egui::ComboBox::from_id_salt("len")
                    .selected_text(s.default_duration.label())
                    .show_ui(ui, |ui| {
                        for c in choices {
                            ui.selectable_value(&mut s.default_duration, c, c.label());
                        }
                    });
            });
            row(
                ui,
                "Shortcut",
                Some("Turns it on and off from anywhere"),
                |ui| {
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.shortcut_text).desired_width(140.0),
                    );
                    if r.lost_focus() {
                        let t = self.shortcut_text.trim();
                        if t.parse::<global_hotkey::hotkey::HotKey>().is_ok() {
                            s.shortcut = t.to_string();
                        } else {
                            self.shortcut_text = s.shortcut.clone();
                        }
                    }
                },
            );
            if cfg!(target_os = "macos") {
                row(ui, "Show time left in the menu bar", None, |ui| {
                    toggle(ui, &mut s.show_time_in_menu_bar)
                });
            }
            row(ui, "Notify me when it turns off", None, |ui| {
                toggle(ui, &mut s.notifications)
            });
        });
        if !self.running {
            ui.add_space(8.0);
            ui.label(
                RichText::new("Fidget isn't running, so this kicks in next time it opens.").weak(),
            );
        }
    }

    fn mode_cards(&mut self, ui: &mut egui::Ui) {
        let w = (ui.available_width() - 24.0 - 6.0) / 3.0;
        let desc = |m: Mode| match m {
            Mode::Classic => "Nudges the mouse back and forth.",
            Mode::Personified => "Moves the mouse around like a person would.",
            Mode::Virtual => "Keeps things awake without touching the mouse.",
        };
        // Give every card the height of the one with the longest text.
        let text_h = Mode::ALL
            .iter()
            .map(|&m| {
                ui.painter()
                    .layout(
                        desc(m).into(),
                        egui::FontId::proportional(12.0),
                        Color32::WHITE,
                        w - 20.0,
                    )
                    .size()
                    .y
            })
            .fold(0.0, f32::max);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for m in Mode::ALL {
                let selected = self.settings.mode == m;
                if card(ui, w, text_h, m, selected, desc(m)).clicked() {
                    self.settings.mode = m;
                }
            }
        });
    }

    fn modes(&mut self, ui: &mut egui::Ui) {
        self.mode_cards(ui);
        ui.add_space(10.0);
        if self.settings.mode.moves_pointer()
            && let Some(why) = self.permission.clone()
        {
            note(ui, |ui| {
                ui.label(why);
                if cfg!(target_os = "macos") {
                    ui.label(
                        RichText::new(
                            "Click below, then switch Fidget on in the list. \
                             If it's already on, Fidget clears the old entry first.",
                        )
                        .size(12.0)
                        .weak(),
                    );
                    if ui.button("Allow mouse movement…").clicked() {
                        let _ = ipc::send(&Request::AskPermission);
                    }
                }
            });
            ui.add_space(8.0);
        }
        let s = &mut self.settings;
        match s.mode {
            Mode::Classic => {
                heading(ui, "Classic");
                group(ui, |ui| {
                    row(ui, "Distance", None, |ui| {
                        ui.add(egui::Slider::new(&mut s.classic.distance, 1..=50).suffix(" px"));
                    });
                    row(ui, "How often", None, |ui| {
                        let mut secs = s.classic.interval.as_secs() as u32;
                        ui.add(
                            egui::Slider::new(&mut secs, 5..=600)
                                .suffix(" s")
                                .logarithmic(true),
                        );
                        s.classic.interval = Duration::from_secs(secs.into());
                    });
                    row(ui, "Direction", None, |ui| {
                        egui::ComboBox::from_id_salt("dir")
                            .selected_text(dir_label(s.classic.direction))
                            .show_ui(ui, |ui| {
                                for d in [
                                    Direction::Horizontal,
                                    Direction::Vertical,
                                    Direction::Square,
                                ] {
                                    ui.selectable_value(&mut s.classic.direction, d, dir_label(d));
                                }
                            });
                    });
                    row(ui, "Invisible moves", Some("The pointer stays put"), |ui| {
                        toggle(ui, &mut s.classic.hide_movement)
                    });
                });
            }
            Mode::Personified => {
                heading(ui, "Personified");
                group(ui, |ui| {
                    row(ui, "How busy", None, |ui| {
                        // The row lays out right to left, so add the choices in reverse.
                        for (a, label) in [
                            (Activity::Busy, "Busy"),
                            (Activity::Medium, "Medium"),
                            (Activity::Calm, "Calm"),
                        ] {
                            ui.selectable_value(&mut s.personified.activity, a, label);
                        }
                    });
                    row(ui, "Area", None, |ui| {
                        ui.selectable_value(&mut s.personified.area, Area::Screen, "Whole screen");
                        ui.selectable_value(&mut s.personified.area, Area::Near, "Close by");
                    });
                    row(ui, "Put the mouse back after", None, |ui| {
                        toggle(ui, &mut s.personified.return_home)
                    });
                });
            }
            Mode::Virtual => {
                heading(ui, "Virtual");
                group(ui, |ui| {
                    row(
                        ui,
                        "Let the display sleep",
                        Some("The screen can still turn off"),
                        |ui| toggle(ui, &mut s.virtual_mode.display_sleep),
                    );
                });
                ui.add_space(6.0);
                ui.label(RichText::new("Some chat apps might still show you as away.").weak());
            }
        }
    }

    fn sleep(&mut self, ui: &mut egui::Ui) {
        note(ui, |ui| {
            ui.label(
                "If you put the computer to sleep yourself, Fidget turns off and lets it sleep.",
            );
        });
        ui.add_space(10.0);
        let s = &mut self.settings;
        group(ui, |ui| {
            row(ui, "After waking up", None, |ui| {
                egui::ComboBox::from_id_salt("wake")
                    .selected_text(match s.power.after_wake {
                        AfterWake::StayOff => "Stay off",
                        AfterWake::TurnBackOn => "Turn back on",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut s.power.after_wake,
                            AfterWake::StayOff,
                            "Stay off",
                        );
                        ui.selectable_value(
                            &mut s.power.after_wake,
                            AfterWake::TurnBackOn,
                            "Turn back on",
                        );
                    });
            });
            row(ui, "When the screen locks", None, |ui| {
                egui::ComboBox::from_id_salt("lock")
                    .selected_text(lock_label(s.power.on_lock))
                    .show_ui(ui, |ui| {
                        for l in [OnLock::Pause, OnLock::TurnOff, OnLock::KeepGoing] {
                            ui.selectable_value(&mut s.power.on_lock, l, lock_label(l));
                        }
                    });
            });
            row(ui, "Turn off on low battery", None, |ui| {
                egui::ComboBox::from_id_salt("battery")
                    .selected_text(battery_label(s.power.battery_floor))
                    .show_ui(ui, |ui| {
                        for b in [0u8, 5, 10, 15, 20, 30, 40, 50] {
                            ui.selectable_value(&mut s.power.battery_floor, b, battery_label(b));
                        }
                    });
            });
            let virtual_mode = s.mode == Mode::Virtual;
            row(
                ui,
                "Let the display sleep",
                Some("Virtual mode only"),
                |ui| {
                    ui.add_enabled_ui(virtual_mode, |ui| {
                        toggle(ui, &mut s.virtual_mode.display_sleep)
                    });
                },
            );
        });
    }

    fn updates(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION"))).weak());
        ui.add_space(6.0);
        let method = fidget_update::method();
        group(ui, |ui| {
            row(ui, "Check for updates automatically", None, |ui| {
                ui.add_enabled_ui(method.automatic(), |ui| {
                    toggle(ui, &mut self.settings.updates.check)
                });
            });
        });
        ui.add_space(10.0);
        if let fidget_update::Method::Manual(why) = &method {
            ui.label(RichText::new(why).weak());
            return;
        }
        // Look as soon as the page opens, unless checking is turned off.
        if matches!(self.update, UpdateState::Idle) && self.settings.updates.check {
            self.start_check();
        }
        ui.horizontal(|ui| {
            let busy = matches!(
                self.update,
                UpdateState::Checking(_) | UpdateState::Updating(_)
            );
            if let UpdateState::Available(rel) = &self.update {
                let version = rel.version.clone();
                let button = egui::Button::new(
                    semibold(&format!("Update to {version}")).color(Color32::WHITE),
                )
                .fill(accent(ui));
                if ui.add(button).clicked() {
                    self.update = match ipc::send(&Request::Update) {
                        Ok(r) if r.ok => UpdateState::Updating(version),
                        Ok(r) => UpdateState::Failed(r.error.unwrap_or_default()),
                        Err(_) => UpdateState::Failed(
                            "Fidget isn't running, so it can't update. Open Fidget and try again."
                                .into(),
                        ),
                    };
                }
            } else if ui
                .add_enabled(!busy, egui::Button::new("Check now"))
                .clicked()
            {
                self.start_check();
            }
            match &self.update {
                UpdateState::Idle => {}
                UpdateState::Checking(_) => {
                    ui.spinner();
                }
                UpdateState::UpToDate => {
                    ui.label("You're up to date.");
                }
                UpdateState::Available(rel) => {
                    ui.label(format!("Version {} is out.", rel.version));
                }
                UpdateState::Updating(version) => {
                    ui.spinner();
                    ui.label(format!(
                        "Installing {version}. Fidget restarts when it's done."
                    ));
                }
                UpdateState::Failed(e) => {
                    ui.label(e.as_str());
                }
            }
        });
    }

    /// The current page under its title.
    fn page(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.label(semibold(self.page.title()).size(20.0));
        ui.add_space(4.0);
        match self.page {
            Page::General => self.general(ui),
            Page::Modes => self.modes(ui),
            Page::Sleep => self.sleep(ui),
            Page::Updates => self.updates(ui),
            Page::About => self.about(ui),
            Page::Welcome => {}
        }
        if let Some(e) = &self.error {
            ui.add_space(10.0);
            ui.colored_label(Color32::from_rgb(0xD0, 0x45, 0x30), e);
        }
    }

    fn start_check(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(fidget_update::check());
        });
        self.update = UpdateState::Checking(rx);
    }

    fn poll_update(&mut self) {
        if let UpdateState::Checking(rx) = &self.update
            && let Ok(r) = rx.try_recv()
        {
            self.update = match r {
                Ok(Some(rel)) => UpdateState::Available(rel),
                Ok(None) => UpdateState::UpToDate,
                Err(e) => UpdateState::Failed(e),
            };
        }
    }

    fn about(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if let Some(icon) = &self.icon {
                ui.add(egui::Image::new(icon).fit_to_exact_size(Vec2::splat(64.0)));
            }
            ui.vertical(|ui| {
                ui.label(semibold("Fidget").size(18.0));
                ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                ui.label("By Antoine Rossi. MIT licence.");
            });
        });
        ui.add_space(12.0);
        use crate::help::{HelpLink, open};
        for (text, link) in [
            ("Help", HelpLink::Guide),
            ("Report a problem", HelpLink::Report),
            ("Show the log", HelpLink::Log),
            ("Fidget on GitHub", HelpLink::Website),
        ] {
            if ui.link(text).clicked() {
                open(link);
            }
        }
    }
}

// ---------------------------------------------------------------- widgets

fn accent(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        ACCENT_DARK
    } else {
        ACCENT
    }
}

fn semibold(text: &str) -> RichText {
    RichText::new(text).family(egui::FontFamily::Name(crate::fonts::SEMIBOLD.into()))
}

fn style(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 8.0);
        s.spacing.button_padding = Vec2::new(10.0, 5.0);
        let accent = if s.visuals.dark_mode {
            ACCENT_DARK
        } else {
            ACCENT
        };
        s.visuals.selection.bg_fill = accent;
        s.visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        s.visuals.hyperlink_color = accent;
        let text = if s.visuals.dark_mode {
            Color32::from_gray(225)
        } else {
            Color32::from_gray(30)
        };
        s.visuals.widgets.noninteractive.fg_stroke.color = text;
        s.visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
        s.visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
        s.visuals.widgets.active.corner_radius = CornerRadius::same(6);
        // Overlay bars like the system's: hidden until you scroll or point
        // at them, thin, with no track.
        s.spacing.scroll = egui::style::ScrollStyle {
            bar_width: 8.0,
            floating_width: 5.0,
            bar_outer_margin: 2.0,
            active_background_opacity: 0.0,
            interact_background_opacity: 0.0,
            active_handle_opacity: 0.35,
            interact_handle_opacity: 0.55,
            ..egui::style::ScrollStyle::floating()
        };
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
        s.text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
    });
}

fn page_frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::central_panel(ui.style()).inner_margin(egui::Margin {
        left: 20,
        right: 20,
        // Half the title bar: the page title then lines up with the first
        // item in the sidebar.
        top: 12 + (TITLE_BAR / 2.0) as i8,
        bottom: 12,
    })
}

/// The height of the see-through title bar the window draws under.
const TITLE_BAR: f32 = if cfg!(target_os = "macos") { 24.0 } else { 0.0 };

/// Lets the window be dragged by the strip where the title bar would be.
fn drag_strip(ui: &mut egui::Ui) {
    if TITLE_BAR == 0.0 {
        return;
    }
    let rect = ui.ctx().content_rect();
    let strip = egui::Rect::from_min_size(rect.min, Vec2::new(rect.width(), TITLE_BAR + 6.0));
    let r = ui.interact(strip, egui::Id::unique("title_bar"), Sense::drag());
    if r.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}

fn sidebar_fill(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_gray(36)
    } else {
        Color32::from_gray(236)
    }
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(semibold(text).size(13.0));
}

fn group(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let inner = ui.available_width();
    egui::Frame::new()
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_width(inner - 30.0);
            add(ui);
        });
}

fn note(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let inner = ui.available_width();
    let fill = accent(ui).gamma_multiply(0.12);
    egui::Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(inner - 24.0);
            add(ui);
        });
}

/// A settings row: label (and an optional line under it) on the left, control on the right.
fn row<R>(
    ui: &mut egui::Ui,
    label: &str,
    hint: Option<&str>,
    control: impl FnOnce(&mut egui::Ui) -> R,
) {
    egui::Sides::new().height(36.0).shrink_left().show(
        ui,
        |ui| match hint {
            None => {
                ui.label(label);
            }
            Some(h) => {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(label);
                    ui.label(RichText::new(h).size(12.0).weak());
                });
            }
        },
        control,
    );
}

/// An on/off switch.
fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let size = Vec2::new(36.0, 20.0);
    let (rect, mut r) = ui.allocate_exact_size(size, Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(r.id, *on);
    let enabled = ui.is_enabled();
    let off_fill = ui.visuals().widgets.inactive.bg_fill;
    let fill = if *on { accent(ui) } else { off_fill };
    let fill = if enabled {
        fill
    } else {
        fill.gamma_multiply(0.5)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(10), fill);
    let x = egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), t);
    painter.circle(
        egui::pos2(x, rect.center().y),
        8.0,
        Color32::WHITE,
        Stroke::new(0.5, Color32::from_black_alpha(60)),
    );
    r
}

fn card(
    ui: &mut egui::Ui,
    width: f32,
    text_h: f32,
    mode: Mode,
    selected: bool,
    desc: &str,
) -> egui::Response {
    let accent = accent(ui);
    let stroke = if selected {
        Stroke::new(2.0, accent)
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    };
    let frame = egui::Frame::new()
        .stroke(stroke)
        .corner_radius(CornerRadius::same(10))
        // The thicker outline of the picked card eats into its margin, so
        // all three stay the same size.
        .inner_margin(egui::Margin::same(if selected { 9 } else { 10 }));
    let r = frame
        .show(ui, |ui| {
            ui.set_width(width - 20.0);
            ui.vertical(|ui| card_body(ui, width, text_h, mode, selected, accent, desc));
        })
        .response;
    let r = r.interact(Sense::click());
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

fn card_body(
    ui: &mut egui::Ui,
    width: f32,
    text_h: f32,
    mode: Mode,
    selected: bool,
    accent: Color32,
    desc: &str,
) {
    {
        {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width - 20.0, 56.0), Sense::hover());
            let bg = if selected {
                accent.gamma_multiply(0.12)
            } else {
                ui.visuals().faint_bg_color
            };
            ui.painter().rect_filled(rect, CornerRadius::same(7), bg);
            draw_mode(
                ui.painter(),
                rect,
                mode,
                if selected {
                    accent
                } else {
                    ui.visuals().weak_text_color()
                },
            );
            ui.label(semibold(mode.name()));
            let top = ui.cursor().top();
            ui.label(RichText::new(desc).size(12.0).weak());
            let used = ui.cursor().top() - top - ui.spacing().item_spacing.y;
            ui.add_space((text_h - used).max(0.0));
        }
    }
}

fn draw_mode(p: &egui::Painter, rect: egui::Rect, mode: Mode, color: Color32) {
    let c = rect.center();
    let s = Stroke::new(2.0, color);
    match mode {
        Mode::Classic => {
            p.line_segment([c - Vec2::new(28.0, 0.0), c + Vec2::new(28.0, 0.0)], s);
            for dir in [-1.0f32, 1.0] {
                let tip = c + Vec2::new(28.0 * dir, 0.0);
                p.line_segment([tip, tip + Vec2::new(-7.0 * dir, -6.0)], s);
                p.line_segment([tip, tip + Vec2::new(-7.0 * dir, 6.0)], s);
            }
        }
        Mode::Personified => {
            let pts: Vec<egui::Pos2> = (0..=40)
                .map(|i| {
                    let t = i as f32 / 40.0;
                    let x = rect.left() + 18.0 + t * (rect.width() - 36.0);
                    let y = c.y + (t * 9.0).sin() * 10.0 * (1.0 - t * 0.4);
                    egui::pos2(x, y)
                })
                .collect();
            let end = *pts.last().unwrap();
            p.add(egui::Shape::line(pts, s));
            p.circle_filled(end, 3.0, color);
        }
        Mode::Virtual => {
            let screen =
                egui::Rect::from_center_size(c - Vec2::new(0.0, 4.0), Vec2::new(40.0, 26.0));
            p.rect_stroke(screen, CornerRadius::same(4), s, egui::StrokeKind::Middle);
            p.line_segment(
                [
                    egui::pos2(c.x - 9.0, screen.bottom() + 7.0),
                    egui::pos2(c.x + 9.0, screen.bottom() + 7.0),
                ],
                s,
            );
            p.circle_filled(screen.center(), 4.5, color);
        }
    }
}

fn dir_label(d: Direction) -> &'static str {
    match d {
        Direction::Horizontal => "Left and right",
        Direction::Vertical => "Up and down",
        Direction::Square => "Small square",
    }
}

fn lock_label(l: OnLock) -> &'static str {
    match l {
        OnLock::Pause => "Pause",
        OnLock::TurnOff => "Turn off",
        OnLock::KeepGoing => "Keep going",
    }
}

fn battery_label(b: u8) -> String {
    if b == 0 {
        "Never".into()
    } else {
        format!("{b}%")
    }
}

fn load_icon(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let decoder = png::Decoder::new(std::io::Cursor::new(include_bytes!(
        "../../../assets/icon-256.png"
    )));
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.color_type != png::ColorType::Rgba {
        return None;
    }
    let img = egui::ColorImage::from_rgba_unmultiplied(
        [info.width as usize, info.height as usize],
        &buf[..info.buffer_size()],
    );
    Some(ctx.load_texture("icon", img, egui::TextureOptions::LINEAR))
}
