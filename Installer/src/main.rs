#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backend;
mod payload;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{
    pos2, vec2, Align, Align2, Color32, Context, CornerRadius, Id, Layout, Margin, Rect, RichText,
    Sense, Ui, UiBuilder, Vec2,
};
use wdps_ui::i18n::{self, Lang};
use wdps_ui::icons;
use wdps_ui::theme;
use wdps_ui::widgets::{self, ExpressiveButton, TonalButton};
use wdps_ui::{Icon, Weight};
use wdps_ui::{tr, trf};

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Default)]
struct StepAct {
    next: bool,
    back: bool,
    start: bool,
    retry: bool,
    finish: bool,
    close: bool,
}

struct Snap {
    dir: PathBuf,
    task: Option<backend::Task>,
    error: Option<String>,
    done: bool,
    launch_after: bool,
}

pub struct InstallerApp {
    shared: Arc<Mutex<backend::Shared>>,
    logo: egui::TextureHandle,
    step: usize,
    dest: String,
    dest_error: Option<String>,
    finished_at: Option<Instant>,
    time: f64,
}

impl InstallerApp {
    fn new(cc: &eframe::CreationContext<'_>, shared: Arc<Mutex<backend::Shared>>) -> Self {
        wdps_ui::install(&cc.egui_ctx);
        let logo = wdps_ui::logo_texture(&cc.egui_ctx);
        let dest = shared.lock().unwrap().dir.display().to_string();
        Self {
            shared,
            logo,
            step: 0,
            dest,
            dest_error: None,
            finished_at: None,
            time: 0.0,
        }
    }

    fn snapshot(&self) -> Snap {
        let s = self.shared.lock().unwrap();
        Snap {
            dir: s.dir.clone(),
            task: s.task.clone(),
            error: s.error.clone(),
            done: s.done,
            launch_after: s.launch_after,
        }
    }

    fn validate_dest(&self) -> Result<PathBuf, String> {
        let t = self.dest.trim();
        if t.is_empty() {
            return Err(tr!("Укажите папку для установки", "Enter an install folder").into());
        }
        let p = PathBuf::from(t);
        if !p.is_absolute() {
            return Err(if cfg!(windows) {
                tr!(
                    "Путь должен быть абсолютным, например C:\\WingerDash",
                    "The path must be absolute, for example C:\\WingerDash"
                )
            } else {
                tr!(
                    "Путь должен быть абсолютным, например /home/user/WingerDash",
                    "The path must be absolute, for example /home/user/WingerDash"
                )
            }
            .into());
        }
        if p.exists() && !p.is_dir() {
            return Err(tr!(
                "По этому пути находится файл — выберите другую папку",
                "There is a file at this path, choose another folder"
            ).into());
        }
        if p.parent().is_none() {
            return Err(tr!(
                "Нельзя установить лаунчер в корень диска",
                "The launcher cannot be installed to the root of a drive"
            ).into());
        }
        std::fs::create_dir_all(&p)
            .map_err(|e| trf!("Не удалось создать папку {}: {e}", "Could not create the folder {}: {e}", p.display()))?;
        Ok(p)
    }

    // ------------------------------------------------------------------ steps

    fn step_welcome(&self, ui: &mut Ui, rect: Rect, act: &mut StepAct) {
        ui.vertical_centered(|ui| {
            ui.add_space(6.0);
            let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(112.0), Sense::hover());
            widgets::paint_logo(ui.painter(), &self.logo, logo_rect, 1.0);
            ui.add_space(16.0);
            ui.label(
                RichText::new(tr!("Установка Winger Dash", "Winger Dash Setup"))
                    .font(Weight::Black.font(32.0))
                    .color(theme::TEXT),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(trf!(
                    "Лаунчер для {} · версия {APP_VERSION}",
                    "Launcher for {} · version {APP_VERSION}",
                    if cfg!(windows) { "Windows" } else { "Linux" }
                ))
                    .font(Weight::Medium.font(15.0))
                    .color(theme::PRIMARY),
            );
            ui.add_space(14.0);
            ui.label(
                RichText::new(
                    if cfg!(windows) {
                        tr!(
                            "Установщик положит лаунчер в папку пользователя, создаст ярлыки в меню «Пуск» и на рабочем столе и зарегистрирует программу в системе.",
                            "Setup will put the launcher in your user folder, create Start menu and desktop shortcuts and register the program."
                        )
                    } else {
                        tr!(
                            "Установщик положит лаунчер в папку пользователя и создаст ярлыки в меню приложений и на рабочем столе.",
                            "Setup will put the launcher in your user folder and add it to the application menu and the desktop."
                        )
                    },
                )
                .font(Weight::Regular.font(14.0))
                .color(theme::TEXT_DIM),
            );
        });
        // Switches to the other language.
        let (lang, label) = if i18n::is_english() {
            (Lang::Russian, "Русский")
        } else {
            (Lang::English, "English")
        };
        let lang_rect = Rect::from_min_size(
            pos2(rect.left(), rect.bottom() - 48.0),
            vec2(140.0, 46.0),
        );
        let switch = ui.scope_builder(UiBuilder::new().max_rect(lang_rect), |ui| {
            TonalButton::new("inst-lang", label).size(140.0, 46.0).show(ui)
        });
        if switch.inner.clicked() {
            i18n::set(lang);
        }
        let (next, cancel) = footer(ui, rect, tr!("Далее", "Next"), Icon::ArrowRight, Some(tr!("Отмена", "Cancel")), true);
        if next {
            act.next = true;
        }
        if cancel {
            act.close = true;
        }
    }

    fn step_location(&mut self, ui: &mut Ui, rect: Rect, act: &mut StepAct) {
        ui.label(
            RichText::new(tr!("Куда установить лаунчер?", "Where should the launcher be installed?"))
                .font(Weight::Bold.font(26.0))
                .color(theme::TEXT),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(tr!(
                "Выберите папку для установки. По умолчанию это папка пользователя.",
                "Choose the install folder. By default it is in your user folder."
            ))
                .font(Weight::Regular.font(14.0))
                .color(theme::TEXT_DIM),
        );
        ui.add_space(20.0);
        egui::Frame::new()
            .fill(theme::SURFACE_2)
            .corner_radius(CornerRadius::same(18))
            .inner_margin(Margin::symmetric(16, 8))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.dest)
                        .frame(false)
                        .desired_width(f32::INFINITY)
                        .font(Weight::Medium.font(15.0))
                        .text_color(theme::TEXT)
                        .hint_text(tr!("Папка установки", "Install folder")),
                );
            });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if TonalButton::new("inst-browse", tr!("Обзор…", "Browse…"))
                .icon(Icon::Folder)
                .size(150.0, 42.0)
                .show(ui)
                .clicked()
            {
                if let Some(dir) = rfd::FileDialog::new()
                    .set_title(tr!("Выберите папку установки", "Choose the install folder"))
                    .pick_folder()
                {
                    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    self.dest = if name.eq_ignore_ascii_case("Winger Dash") {
                        dir.display().to_string()
                    } else {
                        dir.join("Winger Dash").display().to_string()
                    };
                }
            }
            if TonalButton::new("inst-default", tr!("По умолчанию", "Default"))
                .icon(Icon::Refresh)
                .size(196.0, 42.0)
                .show(ui)
                .clicked()
            {
                self.dest = backend::default_install_dir().display().to_string();
            }
        });
        ui.add_space(12.0);
        let dest_path = PathBuf::from(self.dest.trim());
        ui.label(
            RichText::new(trf!(
                "Лаунчер будет установлен в: {}",
                "The launcher will be installed to: {}",
                dest_path.join(backend::EXE_NAME).display()
            ))
            .font(Weight::Regular.font(13.0))
            .color(theme::TEXT_FAINT),
        );
        if let Some(err) = &self.dest_error {
            ui.add_space(8.0);
            ui.label(
                RichText::new(err.as_str())
                    .font(Weight::Medium.font(13.5))
                    .color(theme::ERROR),
            );
        }

        let (primary, secondary) = footer(ui, rect, tr!("Установить", "Install"), Icon::Download, Some(tr!("Назад", "Back")), true);
        if primary {
            match self.validate_dest() {
                Ok(dir) => {
                    self.dest_error = None;
                    self.shared.lock().unwrap().dir = dir;
                    act.start = true;
                }
                Err(e) => self.dest_error = Some(e),
            }
        }
        if secondary {
            act.back = true;
        }
    }

    fn step_installing(&self, ui: &mut Ui, rect: Rect, snap: &Snap, act: &mut StepAct) {
        match &snap.task {
            Some(task) => {
                ui.add_space(26.0);
                ui.label(
                    RichText::new(task.title.as_str())
                        .font(Weight::Bold.font(26.0))
                        .color(theme::TEXT),
                );
                ui.add_space(4.0);
                if !task.detail.is_empty() {
                    ui.label(
                        RichText::new(task.detail.as_str())
                            .font(Weight::Medium.font(14.5))
                            .color(theme::PRIMARY),
                    );
                }
                ui.add_space(26.0);
                let (bar_rect, _) = ui.allocate_exact_size(vec2(rect.width(), 12.0), Sense::hover());
                widgets::progress_bar(ui.painter(), bar_rect, task.fraction, theme::PRIMARY);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr!(
                            "Установка Winger Dash Launcher",
                            "Installing Winger Dash Launcher"
                        ))
                            .font(Weight::Regular.font(13.0))
                            .color(theme::TEXT_FAINT),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{}%", (task.fraction * 100.0).round() as i32))
                                .font(Weight::SemiBold.font(14.0))
                                .color(theme::PRIMARY),
                        );
                    });
                });
            }
            None => {
                ui.add_space(26.0);
                ui.label(
                    RichText::new(tr!("Не удалось установить", "Installation failed"))
                        .font(Weight::Bold.font(26.0))
                        .color(theme::TEXT),
                );
                ui.add_space(8.0);
                if let Some(e) = &snap.error {
                    ui.label(
                        RichText::new(e.as_str())
                            .font(Weight::Regular.font(14.0))
                            .color(theme::ERROR),
                    );
                }
                let (retry, cancel) = footer(ui, rect, tr!("Повторить", "Retry"), Icon::Refresh, Some(tr!("Закрыть", "Close")), true);
                if retry {
                    act.retry = true;
                }
                if cancel {
                    act.close = true;
                }
            }
        }
    }

    fn step_finished(&mut self, ui: &mut Ui, rect: Rect, snap: &Snap, act: &mut StepAct) {
        let t = self.finished_at.map(|i| i.elapsed().as_secs_f32()).unwrap_or(0.0);
        let e = theme::ease_out((t / 0.55).clamp(0.0, 1.0));
        ui.vertical_centered(|ui| {
            ui.add_space(14.0);
            let (badge, _) = ui.allocate_exact_size(Vec2::splat(124.0), Sense::hover());
            let c = badge.center();
            ui.painter().circle_filled(
                c,
                56.0 * e,
                Color32::from_rgba_unmultiplied(0x4B, 0xD8, 0x87, 36),
            );
            ui.painter().circle_filled(c, 42.0 * e.max(0.01), theme::GREEN);
            if e > 0.45 {
                icons::paint(ui.painter(), Icon::Check, c, 46.0, theme::ON_GREEN);
            }
            ui.add_space(12.0);
            ui.label(
                RichText::new(tr!("Установка завершена", "Installation complete"))
                    .font(Weight::Black.font(30.0))
                    .color(theme::TEXT),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(trf!(
                    "Winger Dash Launcher установлен в {}",
                    "Winger Dash Launcher was installed to {}",
                    snap.dir.display()
                ))
                .font(Weight::Regular.font(14.0))
                .color(theme::TEXT_DIM),
            );
            ui.add_space(22.0);
            let mut launch = snap.launch_after;
            ui.allocate_ui_with_layout(
                vec2(320.0, 40.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(tr!("Запустить лаунчер", "Start the launcher"))
                            .font(Weight::Medium.font(15.0))
                            .color(theme::TEXT),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::switch(ui, Id::new("inst-launch-switch"), &mut launch).changed() {
                            self.shared.lock().unwrap().launch_after = launch;
                        }
                    });
                },
            );
        });
        let (finish, _) = footer(ui, rect, tr!("Завершить", "Finish"), Icon::Check, None, true);
        if finish {
            act.finish = true;
        }
    }
}

impl eframe::App for InstallerApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.time = ctx.input(|i| i.time);
        ctx.request_repaint_after(Duration::from_millis(33));
        let snap = self.snapshot();
        if snap.done && self.step == 2 {
            self.step = 3;
            self.finished_at = Some(Instant::now());
        }

        let mut act = StepAct::default();

        let mut title_action = widgets::TitleBarAction::default();
        egui::TopBottomPanel::top("inst-titlebar")
            .exact_height(46.0)
            .frame(egui::Frame::new().fill(theme::BG))
            .show(ctx, |ui| {
                title_action = widgets::title_bar(ctx, ui, &self.logo, tr!(
                    "Установка Winger Dash",
                    "Winger Dash Setup"
                ), 46.0, true);
            });
        if title_action.close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if title_action.minimize {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let painter = ui.painter().clone();
                let pulse = 1.0 + ((self.time as f32) * 1.4).sin() * 0.03;
                painter.add(
                    egui::epaint::RectShape::filled(
                        Rect::from_center_size(
                            pos2(rect.center().x, rect.top() + 120.0),
                            Vec2::splat(300.0 * pulse),
                        ),
                        CornerRadius::same(150),
                        Color32::from_rgba_unmultiplied(0x2F, 0xC0, 0x96, 24),
                    )
                    .with_blur_width(90.0),
                );

                // Step indicator dots.
                let n = 4usize;
                let widths: Vec<f32> = (0..n)
                    .map(|i| {
                        ctx.animate_value_with_time(
                            Id::new(("inst-dot-w", i)),
                            if i == self.step { 38.0 } else { 10.0 },
                            0.32,
                        )
                    })
                    .collect();
                let fills: Vec<f32> = (0..n)
                    .map(|i| {
                        ctx.animate_bool_with_time(
                            Id::new(("inst-dot-f", i)),
                            i <= self.step,
                            0.32,
                        )
                    })
                    .collect();
                let gap = 10.0;
                let total: f32 = widths.iter().sum::<f32>() + gap * (n as f32 - 1.0);
                let mut x = rect.center().x - total * 0.5;
                let y = rect.top() + 26.0;
                for i in 0..n {
                    let r = Rect::from_min_size(pos2(x, y), vec2(widths[i], 8.0));
                    painter.rect_filled(
                        r,
                        CornerRadius::same(4),
                        widgets::mix(theme::SURFACE_4, theme::PRIMARY, fills[i]),
                    );
                    x += widths[i] + gap;
                }

                // Sliding step content.
                let base = Rect::from_min_max(
                    pos2(rect.left() + 58.0, rect.top() + 70.0),
                    pos2(rect.right() - 58.0, rect.bottom() - 26.0),
                );
                let anim_step = ctx.animate_value_with_time(
                    Id::new("inst-step-anim"),
                    self.step as f32,
                    0.42,
                );
                for i in 0..n {
                    let offset = (i as f32 - anim_step) * 760.0;
                    if offset.abs() > 750.0 {
                        continue;
                    }
                    let alpha = (1.0 - (offset.abs() / 760.0) * 1.5).clamp(0.0, 1.0);
                    let shifted = base.translate(vec2(offset, 0.0));
                    ui.scope_builder(
                        UiBuilder::new()
                            .max_rect(shifted)
                            .layout(Layout::top_down(Align::Min)),
                        |ui| {
                            ui.multiply_opacity(alpha);
                            match i {
                                0 => self.step_welcome(ui, shifted, &mut act),
                                1 => self.step_location(ui, shifted, &mut act),
                                2 => self.step_installing(ui, shifted, &snap, &mut act),
                                _ => self.step_finished(ui, shifted, &snap, &mut act),
                            }
                        },
                    );
                }
            });

        if act.close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if act.next {
            self.step = 1;
        }
        if act.back {
            self.step = 0;
        }
        if act.retry {
            self.shared.lock().unwrap().error = None;
            act.start = true;
        }
        if act.start {
            self.step = 2;
            {
                let mut s = self.shared.lock().unwrap();
                s.error = None;
                s.done = false;
                s.installing = true;
            }
            backend::start_install(self.shared.clone(), ctx.clone());
            ctx.request_repaint();
        }
        if act.finish {
            let (launch, exe) = {
                let s = self.shared.lock().unwrap();
                (s.launch_after, backend::exe_path(&s.dir))
            };
            if launch {
                let mut cmd = std::process::Command::new(exe);
                // Keep the language picked here when it differs from the system one.
                if i18n::current() != Lang::system() {
                    cmd.arg(format!("--lang={}", i18n::current().code()));
                }
                let _ = cmd.spawn();
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// Bottom footer with primary (filled) and optional secondary (tonal) buttons.
fn footer(
    ui: &mut Ui,
    rect: Rect,
    primary_label: &str,
    primary_icon: Icon,
    secondary_label: Option<&str>,
    primary_enabled: bool,
) -> (bool, bool) {
    let prim_rect = Rect::from_min_size(
        pos2(rect.right() - 200.0, rect.bottom() - 50.0),
        vec2(200.0, 48.0),
    );
    let prim = ui
        .scope_builder(UiBuilder::new().max_rect(prim_rect), |ui| {
            ExpressiveButton::new(("inst-primary", primary_label), primary_label)
                .icon(primary_icon)
                .size(200.0, 48.0)
                .font_size(16.5)
                .enabled(primary_enabled)
                .show(ui)
        })
        .inner
        .clicked();
    let sec = if let Some(label) = secondary_label {
        let sec_rect = Rect::from_min_size(
            pos2(prim_rect.left() - 12.0 - 140.0, rect.bottom() - 48.0),
            vec2(140.0, 46.0),
        );
        ui.scope_builder(UiBuilder::new().max_rect(sec_rect), |ui| {
            TonalButton::new(("inst-secondary", label), label)
                .size(140.0, 46.0)
                .show(ui)
        })
        .inner
        .clicked()
    } else {
        false
    };
    (prim, sec)
}

fn main() -> eframe::Result<()> {
    // Silent uninstall: "WingerDashLauncher.exe --uninstall" or "WingerDashSetup.exe --uninstall".
    if std::env::args().any(|a| a == "--uninstall") {
        #[cfg(not(windows))]
        let dir = backend::default_install_dir();
        #[cfg(windows)]
        let dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(backend::default_install_dir);
        backend::finish_uninstall(&dir);
        return Ok(());
    }

    // Silent mode for the launcher's built-in uninstaller.
    if std::env::args().any(|a| a == "--uninstall-silent") {
        let dir = backend::default_install_dir();
        backend::finish_uninstall(&dir);
        return Ok(());
    }

    i18n::set(Lang::system());
    let shared = Arc::new(Mutex::new(backend::Shared::new()));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([760.0, 540.0])
            .with_min_inner_size([760.0, 540.0])
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(false)
            .with_title(tr!("Установка Winger Dash", "Winger Dash Setup"))
            .with_icon(wdps_ui::app_icon()),
        ..Default::default()
    };

    eframe::run_native(
        tr!("Установка Winger Dash", "Winger Dash Setup"),
        options,
        Box::new(move |cc| {
            Ok(Box::new(InstallerApp::new(cc, shared.clone())) as Box<dyn eframe::App>)
        }),
    )
}
