//! Main launcher window: Material Expressive 3 interface on top of egui.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{
    pos2, vec2, Align, Align2, Color32, Context, CornerRadius, Id, Layout, Margin, Rect, RichText,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};
use wdps_ui::i18n::{self, Lang};
use wdps_ui::icons;
use wdps_ui::theme;
use wdps_ui::widgets::{self, ExpressiveButton, TonalButton};
use wdps_ui::{Icon, Weight};

use crate::account::{self, AccountState};
use crate::backend::{
    self, AppError, Shared, Task, TaskKind, Toast, ToastKind, UpdateState,
};
use crate::config::{self, Config, DriveInfo};
use crate::consts::*;
use wdps_ui::{tr, trf};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialog {
    None,
    ChooseDrive,
    Settings,
    ConfirmDelete,
    Account,
    BetaNotice,
    #[cfg(not(windows))]
    InstallProton,
}

#[derive(Clone)]
struct Snap {
    cfg: Config,
    running_pids: Vec<u32>,
    task: Option<Task>,
    error: Option<AppError>,
    toast: Option<Toast>,
    update: UpdateState,
    installed: bool,
    account: AccountState,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatusAction {
    None,
    Install,
    Play,
    StopGame,
    CancelTask,
}

pub struct LauncherApp {
    shared: Arc<Mutex<Shared>>,
    logo: egui::TextureHandle,
    dialog: Dialog,
    dialog_opened_at: Instant,
    error_was_present: bool,
    drives: Vec<DriveInfo>,
    drive_selected: usize,
    settings_drive: Option<String>,
    login_user: String,
    login_pass: String,
    status_menu_open: bool,
    time: f64,
}

impl LauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>, shared: Arc<Mutex<Shared>>) -> Self {
        wdps_ui::install(&cc.egui_ctx);
        let logo = wdps_ui::logo_texture(&cc.egui_ctx);
        {
            let mut s = shared.lock().unwrap();
            s.drives = config::list_drives();
            s.installed = s.cfg.is_installed();
            s.running_pids = crate::win::find_pids_by_name(GAME_EXE_NAME);
            let has_error = s.error.is_some();
            drop(s);
            let _ = has_error;
        }
        let drives = config::list_drives();
        let error_was_present = shared.lock().unwrap().error.is_some();
        let show_beta = !shared.lock().unwrap().cfg.beta_notice_shown;
        Self {
            shared,
            logo,
            dialog: if show_beta {
                Dialog::BetaNotice
            } else {
                Dialog::None
            },
            dialog_opened_at: Instant::now(),
            error_was_present,
            drives,
            drive_selected: 0,
            settings_drive: None,
            login_user: String::new(),
            login_pass: String::new(),
            status_menu_open: false,
            time: 0.0,
        }
    }

    fn snapshot(&self) -> Snap {
        let s = self.shared.lock().unwrap();
        Snap {
            cfg: s.cfg.clone(),
            running_pids: s.running_pids.clone(),
            task: s.task.clone(),
            error: s.error.clone(),
            toast: s.toast.clone(),
            update: s.update.clone(),
            installed: s.installed,
            account: s.account.clone(),
        }
    }

    fn open_dialog(&mut self, d: Dialog) {
        self.dialog = d;
        self.dialog_opened_at = Instant::now();
        self.drives = config::list_drives();
    }

    // ------------------------------------------------------------------ main screen

    fn central(&mut self, ui: &mut Ui, snap: &Snap) {
        let rect = ui.max_rect();
        let ctx = ui.ctx().clone();
        let t = self.time as f32;
        let cx = rect.center().x;
        let painter = ui.painter().clone();

        // Slow drifting snow on the background.
        if snap.cfg.snow_enabled {
            paint_snow(&painter, rect, t);
        }

        // Ambient glows.
        let pulse = 1.0 + (t * 1.4).sin() * 0.035;
        painter.add(
            egui::epaint::RectShape::filled(
                Rect::from_center_size(pos2(cx, rect.top() + 168.0), Vec2::splat(300.0 * pulse)),
                CornerRadius::same(150),
                Color32::from_rgba_unmultiplied(0x2F, 0xC0, 0x96, 30),
            )
            .with_blur_width(90.0),
        );
        painter.add(
            egui::epaint::RectShape::filled(
                Rect::from_center_size(
                    pos2(rect.right() - 140.0, rect.bottom() - 96.0),
                    Vec2::splat(270.0),
                ),
                CornerRadius::same(135),
                Color32::from_rgba_unmultiplied(0x4C, 0x8D, 0xFF, 14),
            )
            .with_blur_width(110.0),
        );

        // Account button, top-left.
        if snap.cfg.show_account_button {
            let acc_rect = Rect::from_min_size(
                pos2(rect.left() + 26.0, rect.top() + 8.0),
                Vec2::splat(46.0),
            );
            let logged_in = snap.account.is_logged_in();
            let fill = if logged_in {
                theme::PRIMARY_CONTAINER
            } else {
                theme::SURFACE_3
            };
            let tint = if logged_in {
                theme::ON_PRIMARY_CONTAINER
            } else {
                theme::TEXT_DIM
            };
            if widgets::icon_button_at(
                ui,
                acc_rect,
                Id::new("wdps-open-account"),
                Icon::User,
                fill,
                tint,
            )
            .clicked()
            {
                self.open_dialog(Dialog::Account);
            }
            if logged_in {
                painter.circle_filled(
                    pos2(acc_rect.right() - 8.0, acc_rect.top() + 8.0),
                    5.0,
                    theme::GREEN,
                );
            }
        }

        // Settings (gear) button, top-right.
        let gear_rect = Rect::from_min_size(
            pos2(rect.right() - 26.0 - 46.0, rect.top() + 8.0),
            Vec2::splat(46.0),
        );
        if widgets::icon_button_at(
            ui,
            gear_rect,
            Id::new("wdps-open-settings"),
            Icon::Gear,
            theme::SURFACE_3,
            theme::TEXT_DIM,
        )
        .clicked()
        {
            self.settings_drive = Some(snap.cfg.install_drive.clone());
            self.open_dialog(Dialog::Settings);
        }

        // Logo avatar with gentle float.
        let avatar_size = 150.0;
        let bob = (t * 1.3).sin() * 2.5;
        let avatar_rect = Rect::from_center_size(
            pos2(cx, rect.top() + 76.0 + avatar_size * 0.5 + bob),
            Vec2::splat(avatar_size),
        );
        widgets::paint_logo(&painter, &self.logo, avatar_rect, 1.0);

        // Titles.
        let title_y = avatar_rect.bottom() + 40.0;
        painter.text(
            pos2(cx, title_y),
            Align2::CENTER_CENTER,
            "Winger Dash",
            Weight::Black.font(34.0),
            theme::TEXT,
        );
        painter.text(
            pos2(cx, title_y + 31.0),
            Align2::CENTER_CENTER,
            if cfg!(windows) {
                tr!("Лаунчер для Windows", "Launcher for Windows")
            } else {
                tr!("Лаунчер для Linux", "Launcher for Linux")
            },
            Weight::Medium.font(15.0),
            theme::TEXT_DIM,
        );

        // Version + "Проверить обновления" row, centered.
        let row_y = title_y + 76.0;
        let ver_text = trf!("Версия {}", "Version {}", LAUNCHER_VERSION);
        let ver_galley = painter.layout_no_wrap(ver_text, Weight::SemiBold.font(15.0), theme::TEXT_DIM);
        let btn_w = 218.0;
        let btn_h = 42.0;
        let gap = 16.0;
        let total_w = ver_galley.size().x + gap + btn_w;
        let start_x = cx - total_w / 2.0;
        painter.galley(
            pos2(
                start_x,
                row_y + (btn_h - ver_galley.size().y) * 0.5,
            ),
            ver_galley.clone(),
            theme::TEXT_DIM,
        );
        let upd_rect = Rect::from_min_size(
            pos2(start_x + ver_galley.size().x + gap, row_y),
            vec2(btn_w, btn_h),
        );
        let checking = matches!(snap.update, UpdateState::Checking);
        let upd_label = if checking {
            tr!("Проверяем…", "Checking…")
        } else {
            tr!("Проверить обновления", "Check for updates")
        };
        let upd_resp = ui
            .scope_builder(UiBuilder::new().max_rect(upd_rect), |ui| {
                TonalButton::new("wdps-check-updates", upd_label)
                    .icon(Icon::Refresh)
                    .size(btn_w, btn_h)
                    .accent(theme::PRIMARY)
                    .enabled(!checking)
                    .show(ui)
            })
            .inner;
        if upd_resp.clicked() {
            backend::check_updates(self.shared.clone(), ctx.clone());
        }

        // Update status line.
        let msg_y = row_y + btn_h + 30.0;
        match &snap.update {
            UpdateState::Idle | UpdateState::Checking => {}
            UpdateState::Latest(v) => {
                painter.text(
                    pos2(cx, msg_y),
                    Align2::CENTER_CENTER,
                    trf!("У вас последняя версия · v{v}", "You have the latest version · v{v}"),
                    Weight::Medium.font(14.0),
                    theme::TEXT_DIM,
                );
            }
            UpdateState::Newer { version, url } => {
                painter.text(
                    pos2(cx, msg_y),
                    Align2::CENTER_CENTER,
                    trf!("Доступно обновление v{version}", "Update v{version} is available"),
                    Weight::SemiBold.font(15.5),
                    theme::PRIMARY,
                );
                let dl_rect = Rect::from_center_size(pos2(cx, msg_y + 36.0), vec2(196.0, 38.0));
                let url = url.clone();
                let r = ui
                    .scope_builder(UiBuilder::new().max_rect(dl_rect), |ui| {
                        TonalButton::new("wdps-open-release", tr!("Открыть релиз", "Open release"))
                            .icon(Icon::OpenExternal)
                            .size(196.0, 38.0)
                            .accent(theme::PRIMARY)
                            .show(ui)
                    })
                    .inner;
                if r.clicked() {
                    open_url(&url);
                }
            }
            UpdateState::Failed => {
                painter.text(
                    pos2(cx, msg_y),
                    Align2::CENTER_CENTER,
                    tr!("Не удалось проверить обновления", "Could not check for updates"),
                    Weight::Medium.font(14.0),
                    theme::YELLOW,
                );
            }
        }

        // Discord button, bottom-left.
        let discord_rect = Rect::from_min_size(
            pos2(rect.left() + 26.0, rect.bottom() - 26.0 - 42.0),
            vec2(152.0, 42.0),
        );
        let dr = ui
            .scope_builder(UiBuilder::new().max_rect(discord_rect), |ui| {
                TonalButton::new("wdps-discord", "Discord")
                    .icon(Icon::Chat)
                    .size(152.0, 42.0)
                    .accent(theme::DISCORD_BLURPLE)
                    .show(ui)
            })
            .inner;
        if dr.clicked() {
            open_url(DISCORD_URL);
        }

        // Status button, bottom-right.
        let status_rect = Rect::from_min_size(
            pos2(rect.right() - 28.0 - 218.0, rect.bottom() - 28.0 - 64.0),
            vec2(218.0, 64.0),
        );

        // Progress block above the status button while a task is running.
        if let Some(task) = &snap.task {
            let bar_w = 340.0;
            let bar_rect = Rect::from_min_size(
                pos2(status_rect.right() - bar_w, status_rect.top() - 22.0 - 10.0),
                vec2(bar_w, 10.0),
            );
            if task.fraction.is_some() {
                widgets::progress_bar(&painter, bar_rect, task.fraction.unwrap_or(0.0), theme::YELLOW);
            } else {
                widgets::indeterminate_bar(&painter, bar_rect, theme::YELLOW, t);
            }
            painter.text(
                pos2(bar_rect.left(), bar_rect.top() - 38.0),
                Align2::LEFT_CENTER,
                &task.title,
                Weight::SemiBold.font(15.0),
                theme::TEXT,
            );
            if let Some(f) = task.fraction {
                painter.text(
                    pos2(bar_rect.right(), bar_rect.top() - 38.0),
                    Align2::RIGHT_CENTER,
                    format!("{}%", (f * 100.0).round() as i32),
                    Weight::SemiBold.font(15.0),
                    theme::YELLOW,
                );
            }
            painter.text(
                pos2(bar_rect.left(), bar_rect.top() - 15.0),
                Align2::LEFT_CENTER,
                &task.detail,
                Weight::Regular.font(12.5),
                theme::TEXT_FAINT,
            );
        }

        let busy = snap.task.is_some();
        let running = !snap.running_pids.is_empty();
        let (label, icon, bg_target, fg_target, enabled, action) = if let Some(task) = &snap.task
        {
            if task.kind == TaskKind::Delete {
                (
                    tr!("Удаление…", "Deleting…"),
                    Icon::Trash,
                    theme::YELLOW,
                    theme::ON_YELLOW,
                    false,
                    StatusAction::None,
                )
            } else {
                (
                    tr!("Остановить", "Stop"),
                    Icon::Pause,
                    theme::YELLOW,
                    theme::ON_YELLOW,
                    true,
                    StatusAction::CancelTask,
                )
            }
        } else if running {
            (
                tr!("Остановить", "Stop"),
                Icon::Stop,
                theme::RED,
                theme::ON_RED,
                true,
                StatusAction::StopGame,
            )
        } else if snap.installed {
            (
                tr!("Играть", "Play"),
                Icon::Play,
                theme::GREEN,
                theme::ON_GREEN,
                true,
                StatusAction::Play,
            )
        } else {
            (
                tr!("Установить", "Install"),
                Icon::Download,
                theme::BLUE,
                theme::ON_BLUE,
                true,
                StatusAction::Install,
            )
        };
        let _ = busy;
        let bg = widgets::anim_color(&ctx, Id::new("wdps-status-bg"), bg_target, 0.30);
        let fg = widgets::anim_color(&ctx, Id::new("wdps-status-fg"), fg_target, 0.30);
        let split = enabled && matches!(action, StatusAction::Play | StatusAction::Install);
        if !split {
            self.status_menu_open = false;
        }
        let mut do_status_action = false;
        if split {
            let arrow_w = 54.0;
            let main_rect = Rect::from_min_max(
                status_rect.min,
                pos2(status_rect.right() - arrow_w, status_rect.bottom()),
            );
            let arrow_rect = Rect::from_min_max(
                pos2(status_rect.right() - arrow_w, status_rect.top()),
                status_rect.max,
            );
            let main_resp = ui.interact(main_rect, Id::new("wdps-status-main"), Sense::click());
            let arrow_resp = ui.interact(arrow_rect, Id::new("wdps-status-arrow"), Sense::click());
            let mh = ctx.animate_bool_with_time(Id::new("wdps-status-main-h"), main_resp.hovered(), 0.14);
            let mp = ctx.animate_bool_with_time(
                Id::new("wdps-status-main-p"),
                main_resp.is_pointer_button_down_on(),
                0.08,
            );
            let ah = ctx.animate_bool_with_time(Id::new("wdps-status-arrow-h"), arrow_resp.hovered(), 0.14);
            let radius = CornerRadius::same(32);
            painter.add(
                egui::epaint::RectShape::filled(
                    status_rect.translate(vec2(0.0, 5.0)),
                    radius,
                    Color32::from_black_alpha(75),
                )
                .with_blur_width(18.0),
            );
            let bg_main = widgets::mix(
                widgets::mix(bg, Color32::WHITE, 0.10 * mh),
                Color32::BLACK,
                0.14 * mp,
            );
            let bg_arrow = widgets::mix(bg, Color32::WHITE, 0.10 * ah);
            painter.rect_filled(status_rect, radius, bg);
            let clip_main = painter.with_clip_rect(main_rect.intersect(rect));
            clip_main.rect_filled(status_rect, radius, bg_main);
            let clip_arrow = painter.with_clip_rect(arrow_rect.intersect(rect));
            clip_arrow.rect_filled(status_rect, radius, bg_arrow);
            let sep_x = status_rect.right() - arrow_w;
            painter.line_segment(
                [
                    pos2(sep_x, status_rect.top() + 14.0),
                    pos2(sep_x, status_rect.bottom() - 14.0),
                ],
                Stroke::new(1.2, with_alpha(fg, 0.28)),
            );
            let font = Weight::Bold.font(20.0);
            let galley = painter.layout_no_wrap(label.to_owned(), font, fg);
            let icon_size = 24.0;
            let gap = icon_size * 0.42;
            let icons_w = icon_size + gap;
            let total = galley.size().x + icons_w;
            let start_x = main_rect.center().x - total * 0.5;
            icons::paint(
                &painter,
                icon,
                pos2(start_x + icon_size * 0.5, main_rect.center().y),
                icon_size,
                fg,
            );
            painter.galley(
                pos2(
                    start_x + icons_w,
                    main_rect.center().y - galley.size().y * 0.5,
                ),
                galley,
                fg,
            );
            let arrow_color = widgets::mix(fg, Color32::WHITE, 0.2 * ah);
            icons::paint(&painter, Icon::ChevronUp, arrow_rect.center(), 18.0, arrow_color);
            if main_resp.clicked() {
                self.status_menu_open = false;
                do_status_action = true;
            }
            if arrow_resp.clicked() {
                self.status_menu_open = !self.status_menu_open;
            }
            if self.status_menu_open {
                let menu_w = 236.0;
                let menu_h = 78.0;
                let menu_rect = Rect::from_min_size(
                    pos2(
                        status_rect.right() - menu_w,
                        status_rect.top() - 12.0 - menu_h,
                    ),
                    vec2(menu_w, menu_h),
                );
                let mpainter = ui.painter_at(rect);
                mpainter.add(
                    egui::epaint::RectShape::filled(
                        menu_rect.translate(vec2(0.0, 4.0)),
                        CornerRadius::same(20),
                        Color32::from_black_alpha(90),
                    )
                    .with_blur_width(18.0),
                );
                mpainter.rect_filled(menu_rect, CornerRadius::same(20), theme::SURFACE_3);
                mpainter.rect_stroke(
                    menu_rect,
                    CornerRadius::same(20),
                    Stroke::new(1.0, theme::OUTLINE_VARIANT),
                    StrokeKind::Inside,
                );
                let ic_center = pos2(menu_rect.left() + 34.0, menu_rect.center().y);
                mpainter.circle_filled(ic_center, 18.0, theme::SURFACE_4);
                icons::paint(&mpainter, Icon::Play, ic_center, 18.0, theme::TEXT_FAINT);
                mpainter.text(
                    pos2(menu_rect.left() + 64.0, menu_rect.center().y - 10.0),
                    Align2::LEFT_CENTER,
                    "RemotePlay",
                    Weight::SemiBold.font(15.0),
                    theme::TEXT_FAINT,
                );
                mpainter.text(
                    pos2(menu_rect.left() + 64.0, menu_rect.center().y + 10.0),
                    Align2::LEFT_CENTER,
                    tr!("Недоступно · скоро", "Unavailable · coming soon"),
                    Weight::Regular.font(12.0),
                    theme::TEXT_FAINT,
                );
                let clicked_out = ctx.input(|i| {
                    i.pointer.any_click()
                        && i.pointer
                            .interact_pos()
                            .map(|p| !menu_rect.contains(p) && !status_rect.contains(p))
                            .unwrap_or(false)
                });
                if clicked_out || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.status_menu_open = false;
                }
            }
        } else {
            let sb_resp = ui
                .scope_builder(UiBuilder::new().max_rect(status_rect), |ui| {
                    ExpressiveButton::new("wdps-status-btn", label)
                        .icon(icon)
                        .size(218.0, 64.0)
                        .colors(bg, fg)
                        .font_size(20.0)
                        .weight(Weight::Bold)
                        .enabled(enabled)
                        .show(ui)
                })
                .inner;
            if sb_resp.clicked() {
                do_status_action = true;
            }
        }
        if do_status_action {
            match action {
                StatusAction::Install => {
                    let idx = self
                        .drives
                        .iter()
                        .position(|d| config::same_root(&d.root, &snap.cfg.install_drive))
                        .unwrap_or(0);
                    self.drive_selected = idx;
                    self.open_dialog(Dialog::ChooseDrive);
                }
                StatusAction::Play => backend::start_launch(self.shared.clone(), ctx.clone()),
                StatusAction::StopGame => backend::stop_game(self.shared.clone(), ctx.clone()),
                StatusAction::CancelTask => backend::cancel_task(self.shared.clone(), ctx.clone()),
                StatusAction::None => {}
            }
        }

        // Toast (snackbar) bottom-left, above Discord.
        if let Some(toast) = &snap.toast {
            let elapsed = toast.at.elapsed().as_secs_f32();
            if elapsed < 5.0 {
                let a_in = (elapsed / 0.25).clamp(0.0, 1.0);
                let a_out = ((5.0 - elapsed) / 0.5).clamp(0.0, 1.0);
                let alpha = a_in.min(a_out);
                let slide = (1.0 - theme::ease_out(a_in)) * 18.0;
                let toast_rect = Rect::from_min_size(
                    pos2(
                        rect.left() + 26.0,
                        rect.bottom() - 26.0 - 42.0 - 14.0 - 54.0 + slide,
                    ),
                    vec2(392.0, 54.0),
                );
                let tp = ui.painter_at(rect);
                tp.rect_filled(
                    toast_rect.translate(vec2(0.0, 3.0)),
                    CornerRadius::same(18),
                    Color32::from_black_alpha((90.0 * alpha) as u8),
                );
                tp.rect_filled(
                    toast_rect,
                    CornerRadius::same(18),
                    with_alpha(theme::SURFACE_4, alpha),
                );
                let (ticon, accent) = match toast.kind {
                    ToastKind::Success => (Icon::Check, theme::GREEN),
                    ToastKind::Error => (Icon::Warning, theme::RED),
                    ToastKind::Info => (Icon::Info, theme::PRIMARY),
                };
                let ic_center = pos2(toast_rect.left() + 30.0, toast_rect.center().y);
                tp.circle_filled(ic_center, 16.0, with_alpha(accent, 0.22 * alpha));
                icons::paint(&tp, ticon, ic_center, 18.0, with_alpha(accent, alpha));
                tp.text(
                    pos2(toast_rect.left() + 56.0, toast_rect.center().y),
                    Align2::LEFT_CENTER,
                    &toast.text,
                    Weight::Medium.font(14.5),
                    with_alpha(theme::TEXT, alpha),
                );
            }
            ctx.request_repaint_after(Duration::from_millis(60));
        }
    }

    // ------------------------------------------------------------------ dialogs

    fn draw_choose_drive(&mut self, ctx: &Context, snap: &Snap, e: f32) {
        let drives = self.drives.clone();
        let selected = self.drive_selected.min(drives.len().saturating_sub(1));
        let mut chosen: Option<usize> = None;
        let mut cancel = false;
        let mut confirm = false;

        modal_shell(ctx, e, |ui| {
            ui.set_width(500.0);
            ui.label(
                RichText::new(tr!("Выберите диск для установки", "Choose where to install"))
                    .font(Weight::Bold.font(24.0))
                    .color(theme::TEXT),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(trf!(
                    "Игра будет установлена в папку «{INSTALL_DIR_NAME}» на выбранном диске.",
                    "The game will be installed to the “{INSTALL_DIR_NAME}” folder on the selected drive."
                ))
                .font(Weight::Regular.font(13.5))
                .color(theme::TEXT_DIM),
            );
            ui.add_space(14.0);
            if drives.is_empty() {
                ui.label(
                    RichText::new(tr!("Не найдено ни одного локального диска", "No local drives found"))
                        .font(Weight::Medium.font(14.0))
                        .color(theme::ERROR),
                );
                ui.add_space(10.0);
            }
            for (i, d) in drives.iter().enumerate() {
                if drive_card(ui, Id::new(("wdps-choose-drive", i)), d, i == selected).clicked() {
                    chosen = Some(i);
                }
                ui.add_space(10.0);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    confirm = ExpressiveButton::new("wdps-drive-install", tr!("Установить", "Install"))
                        .icon(Icon::Download)
                        .size(184.0, 46.0)
                        .colors(theme::BLUE, theme::ON_BLUE)
                        .enabled(!drives.is_empty())
                        .show(ui)
                        .clicked();
                    cancel = TonalButton::new("wdps-drive-cancel", tr!("Отмена", "Cancel"))
                        .size(128.0, 46.0)
                        .show(ui)
                        .clicked();
                });
            });
        });

        if let Some(i) = chosen {
            self.drive_selected = i;
        }
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if cancel || esc {
            self.dialog = Dialog::None;
            return;
        }
        if confirm {
            if let Some(d) = drives.get(self.drive_selected) {
                let drive = d.root.clone();
                self.dialog = Dialog::None;
                backend::start_install(self.shared.clone(), ctx.clone(), drive, false);
            } else {
                let _ = snap;
            }
        }
    }

    fn draw_settings(&mut self, ctx: &Context, snap: &Snap, e: f32) {
        let drives = self.drives.clone();
        let selected_drive = self
            .settings_drive
            .clone()
            .unwrap_or_else(|| snap.cfg.install_drive.clone());
        let mut new_selected: Option<String> = None;
        let mut close = false;
        let mut toggle_nb = false;
        let mut toggle_fw = false;
        let mut toggle_account = false;
        let mut toggle_snow = false;
        let mut relocate = false;
        let mut ask_delete = false;
        let mut new_lang: Option<Lang> = None;

        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, Id::new("wdps-settings-dim")))
            .rect_filled(
                screen,
                CornerRadius::ZERO,
                Color32::from_black_alpha((130.0 * e) as u8),
            );

        egui::Area::new(Id::new("wdps-settings-area"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_TOP, vec2((1.0 - e) * 540.0, 0.0))
            .movable(false)
            .show(ctx, |ui| {
                let screen = ui.ctx().screen_rect();
                let _ = ui.interact(screen, Id::new("wdps-settings-block"), Sense::click());
                egui::Frame::new()
                    .fill(theme::SURFACE_2)
                    .corner_radius(CornerRadius {
                        nw: 30,
                        sw: 30,
                        ne: 0,
                        se: 0,
                    })
                    .inner_margin(Margin {
                        left: 24,
                        right: 24,
                        top: 22,
                        bottom: 18,
                    })
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 8],
                        blur: 40,
                        spread: 0,
                        color: Color32::from_black_alpha(140),
                    })
                    .show(ui, |ui| {
                        ui.set_min_size(vec2(452.0, screen.height() - 40.0));
                        ui.set_max_width(452.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr!("Настройки", "Settings"))
                                    .font(Weight::Bold.font(24.0))
                                    .color(theme::TEXT),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if widgets::icon_button(
                                    ui,
                                    Id::new("wdps-settings-close"),
                                    Icon::Close,
                                    40.0,
                                    theme::SURFACE_3,
                                    theme::TEXT_DIM,
                                )
                                .clicked()
                                {
                                    close = true;
                                }
                            });
                        });
                        ui.add_space(4.0);

                        egui::ScrollArea::vertical()
                            .max_height((screen.height() - 150.0).max(200.0))
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(tr!("ИНТЕРФЕЙС", "INTERFACE"))
                                        .font(Weight::SemiBold.font(12.0))
                                        .color(theme::PRIMARY),
                                );
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    for (lang, label) in
                                        [(Lang::Russian, "Русский"), (Lang::English, "English")]
                                    {
                                        let clicked = if lang == i18n::current() {
                                            ExpressiveButton::new(("wdps-lang", label), label)
                                                .icon(Icon::Check)
                                                .size(160.0, 42.0)
                                                .show(ui)
                                                .clicked()
                                        } else {
                                            TonalButton::new(("wdps-lang", label), label)
                                                .size(160.0, 42.0)
                                                .show(ui)
                                                .clicked()
                                        };
                                        if clicked {
                                            new_lang = Some(lang);
                                        }
                                    }
                                });
                                ui.add_space(8.0);
                                let mut show_acc = snap.cfg.show_account_button;
                                if flag_card(
                                    ui,
                                    Id::new("wdps-opt-account"),
                                    tr!("Кнопка аккаунта", "Account button"),
                                    tr!(
                                        "Показывать значок входа в профиль Winger Dash в левом верхнем углу",
                                        "Show the Winger Dash profile button in the top-left corner"
                                    ),
                                    &mut show_acc,
                                ) {
                                    toggle_account = true;
                                }
                                ui.add_space(8.0);
                                let mut snow = snap.cfg.snow_enabled;
                                if flag_card(
                                    ui,
                                    Id::new("wdps-opt-snow"),
                                    tr!("Снег на фоне", "Background snow"),
                                    tr!(
                                        "Медленно падающий снег на заднем плане",
                                        "Slowly falling snow in the background"
                                    ),
                                    &mut snow,
                                ) {
                                    toggle_snow = true;
                                }
                                ui.add_space(18.0);

                                ui.label(
                                    RichText::new(tr!("ФЛАГИ ЗАПУСКА", "LAUNCH FLAGS"))
                                        .font(Weight::SemiBold.font(12.0))
                                        .color(theme::PRIMARY),
                                );
                                ui.add_space(2.0);
                                let mut nb = snap.cfg.flag_noboarder;
                                let mut fw = snap.cfg.flag_fixwindow;
                                if flag_card(
                                    ui,
                                    Id::new("wdps-flag-noboarder"),
                                    "-noboarder",
                                    tr!(
                                        "Запускать в окне без рамок на весь экран",
                                        "Run in a borderless fullscreen window"
                                    ),
                                    &mut nb,
                                ) {
                                    toggle_nb = true;
                                }
                                ui.add_space(8.0);
                                if flag_card(
                                    ui,
                                    Id::new("wdps-flag-fixwindow"),
                                    "-fixwindow",
                                    if cfg!(windows) {
                                        tr!(
                                            "Чинит окно: после Alt+Tab игра не уходит в угол и нормально разворачивается",
                                            "Fixes the window: after Alt+Tab the game no longer jumps to a corner and restores properly"
                                        )
                                    } else {
                                        tr!(
                                            "Только передаётся игре: на Linux окном управляет оконный менеджер",
                                            "Only passed to the game: on Linux the window manager controls the window"
                                        )
                                    },
                                    &mut fw,
                                ) {
                                    toggle_fw = true;
                                }
                                ui.add_space(18.0);

                                ui.label(
                                    RichText::new(tr!(
                                        "ПАПКА УСТАНОВКИ И ПЕРЕУСТАНОВКА",
                                        "INSTALL FOLDER AND REINSTALL"
                                    ))
                                        .font(Weight::SemiBold.font(12.0))
                                        .color(theme::PRIMARY),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(trf!(
                                        "Сейчас: {}", "Current: {}",
                                        snap.cfg.install_dir().display()
                                    ))
                                    .font(Weight::Regular.font(13.5))
                                    .color(theme::TEXT_DIM),
                                );
                                ui.add_space(8.0);
                                for (i, d) in drives.iter().enumerate() {
                                    if drive_card(
                                        ui,
                                        Id::new(("wdps-settings-drive", i)),
                                        d,
                                        config::same_root(&d.root, &selected_drive),
                                    )
                                    .clicked()
                                    {
                                        new_selected = Some(d.root.clone());
                                    }
                                    ui.add_space(8.0);
                                }
                                let can_relocate = snap.installed
                                    && !config::same_root(&snap.cfg.install_drive, &selected_drive)
                                    && snap.running_pids.is_empty()
                                    && snap.task.is_none();
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    let label = if snap.installed {
                                        tr!("Переустановить", "Reinstall")
                                    } else {
                                        tr!("Выбрать диск", "Choose drive")
                                    };
                                    if ExpressiveButton::new("wdps-relocate-btn", label)
                                        .icon(Icon::Folder)
                                        .size(232.0, 46.0)
                                        .colors(theme::PRIMARY, theme::ON_PRIMARY)
                                        .enabled(can_relocate)
                                        .show(ui)
                                        .clicked()
                                    {
                                        relocate = true;
                                    }
                                });
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(
                                        tr!(
                                            "Если перенести файлы не получится, игра удалится с прежнего диска и загрузится заново на выбранный.",
                                            "If the files cannot be moved, the game is deleted from the old drive and downloaded again to the selected one."
                                        ),
                                    )
                                    .font(Weight::Regular.font(12.5))
                                    .color(theme::TEXT_FAINT),
                                );
                                ui.add_space(18.0);

                                ui.label(
                                    RichText::new(tr!("УДАЛЕНИЕ", "REMOVAL"))
                                        .font(Weight::SemiBold.font(12.0))
                                        .color(theme::PRIMARY),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(tr!(
                                        "Полностью удалить файлы игры с диска.",
                                        "Completely delete the game files from the drive."
                                    ))
                                        .font(Weight::Regular.font(13.5))
                                        .color(theme::TEXT_DIM),
                                );
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    if ExpressiveButton::new("wdps-delete-btn", tr!(
                                        "Удалить игру",
                                        "Delete game"
                                    ))
                                        .icon(Icon::Trash)
                                        .size(232.0, 46.0)
                                        .colors(theme::ERROR_CONTAINER, theme::ON_ERROR_CONTAINER)
                                        .enabled(
                                            snap.installed
                                                && snap.task.is_none()
                                                && snap.running_pids.is_empty(),
                                        )
                                        .show(ui)
                                        .clicked()
                                    {
                                        ask_delete = true;
                                    }
                                });
                                ui.add_space(12.0);
                            });

                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!(
                                "Winger Dash Launcher v{LAUNCHER_VERSION} · WingerOpenSource"
                            ))
                            .font(Weight::Regular.font(12.0))
                            .color(theme::TEXT_FAINT),
                        );
                    });
            });

        if let Some(root) = new_selected {
            self.settings_drive = Some(root);
        }
        if let Some(lang) = new_lang {
            i18n::set(lang);
            let mut s = self.shared.lock().unwrap();
            s.cfg.language = Some(lang.code().to_owned());
            config::save(&s.cfg);
            drop(s);
            // Drive names are translated too.
            self.drives = config::list_drives();
        }
        if toggle_nb {
            let mut s = self.shared.lock().unwrap();
            s.cfg.flag_noboarder = !s.cfg.flag_noboarder;
            config::save(&s.cfg);
        }
        if toggle_fw {
            let mut s = self.shared.lock().unwrap();
            s.cfg.flag_fixwindow = !s.cfg.flag_fixwindow;
            config::save(&s.cfg);
        }
        if toggle_account {
            let mut s = self.shared.lock().unwrap();
            s.cfg.show_account_button = !s.cfg.show_account_button;
            config::save(&s.cfg);
        }
        if toggle_snow {
            let mut s = self.shared.lock().unwrap();
            s.cfg.snow_enabled = !s.cfg.snow_enabled;
            config::save(&s.cfg);
        }
        if relocate {
            self.dialog = Dialog::None;
            backend::start_relocate(self.shared.clone(), ctx.clone(), selected_drive.clone());
        }
        if ask_delete {
            self.dialog = Dialog::ConfirmDelete;
            self.dialog_opened_at = Instant::now();
        }
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if (close || esc) && snap.error.is_none() {
            self.dialog = Dialog::None;
        }
    }

    fn draw_confirm_delete(&mut self, ctx: &Context, snap: &Snap, e: f32) {
        let dir = snap.cfg.install_dir().display().to_string();
        let mut confirmed = false;
        let mut cancel = false;
        modal_shell(ctx, e, |ui| {
            ui.set_width(420.0);
            ui.label(
                RichText::new(tr!("Удалить игру?", "Delete the game?"))
                    .font(Weight::Bold.font(24.0))
                    .color(theme::TEXT),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(trf!(
                    "Все файлы игры в папке {dir} будут удалены без возможности восстановления.",
                    "All game files in {dir} will be permanently deleted."
                ))
                .font(Weight::Regular.font(14.5))
                .color(theme::TEXT_DIM),
            );
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    confirmed = ExpressiveButton::new("wdps-confirm-delete-yes", tr!("Удалить", "Delete"))
                        .icon(Icon::Trash)
                        .size(160.0, 46.0)
                        .colors(theme::ERROR_CONTAINER, theme::ON_ERROR_CONTAINER)
                        .show(ui)
                        .clicked();
                    cancel = TonalButton::new("wdps-confirm-delete-no", tr!("Отмена", "Cancel"))
                        .size(120.0, 46.0)
                        .show(ui)
                        .clicked();
                });
            });
        });
        if confirmed {
            self.dialog = Dialog::None;
            backend::start_delete(self.shared.clone(), ctx.clone());
        }
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if (cancel || esc) && snap.error.is_none() {
            self.dialog = Dialog::None;
        }
    }

    #[cfg(not(windows))]
    fn draw_install_proton(&mut self, ctx: &Context, snap: &Snap, e: f32) {
        let mut confirmed = false;
        let mut cancel = false;
        modal_shell(ctx, e, |ui| {
            ui.set_width(460.0);
            ui.label(
                RichText::new(tr!("Proton не найден", "Proton not found"))
                    .font(Weight::Bold.font(24.0))
                    .color(theme::TEXT),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(
                    tr!(
                        "Winger Dash — игра для Windows, на Linux она запускается через Proton. Ни GE-Proton, ни Proton из Steam на компьютере не нашлись.\n\nУстановить последнюю версию GE-Proton с GitHub? Загрузка около 600 МБ, на диске понадобится около 2,5 ГБ.",
                        "Winger Dash is a Windows game and runs on Linux through Proton. Neither GE-Proton nor Steam's Proton was found on this computer.\n\nInstall the latest GE-Proton from GitHub? The download is about 600 MB and needs about 2.5 GB of disk space."
                    ),
                )
                .font(Weight::Regular.font(14.5))
                .color(theme::TEXT_DIM),
            );
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    confirmed = ExpressiveButton::new("wdps-proton-yes", tr!("Установить", "Install"))
                        .icon(Icon::Download)
                        .size(184.0, 46.0)
                        .colors(theme::BLUE, theme::ON_BLUE)
                        .show(ui)
                        .clicked();
                    cancel = TonalButton::new("wdps-proton-no", tr!("Не сейчас", "Not now"))
                        .size(140.0, 46.0)
                        .show(ui)
                        .clicked();
                });
            });
        });
        if confirmed {
            self.dialog = Dialog::None;
            backend::start_proton_install(self.shared.clone(), ctx.clone());
        }
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if (cancel || esc) && snap.error.is_none() {
            self.dialog = Dialog::None;
        }
    }

    fn draw_beta_notice(&mut self, ctx: &Context, e: f32) {
        let mut ok = false;
        modal_shell(ctx, e, |ui| {
            ui.set_width(470.0);
            ui.vertical_centered(|ui| {
                ui.add_space(4.0);
                let (badge, _) = ui.allocate_exact_size(Vec2::splat(68.0), Sense::hover());
                ui.painter()
                    .circle_filled(badge.center(), 34.0, theme::PRIMARY_CONTAINER);
                icons::paint(
                    ui.painter(),
                    Icon::Sparkle,
                    badge.center(),
                    32.0,
                    theme::ON_PRIMARY_CONTAINER,
                );
                ui.add_space(12.0);
                ui.label(
                    RichText::new(tr!("Бета-сборка", "Beta build"))
                        .font(Weight::Bold.font(24.0))
                        .color(theme::TEXT),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(trf!(
                        "Вы участвуете в бета-сборке Winger Dash Launcher {LAUNCHER_VERSION}.",
                        "You are using a beta build of Winger Dash Launcher {LAUNCHER_VERSION}."
                    ))
                    .font(Weight::SemiBold.font(15.5))
                    .color(theme::PRIMARY),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        tr!(
                            "Спасибо, что тестируете новые возможности раньше остальных: профиль Winger Dash, копирование статистики и снежный фон. Бета-версия может содержать ошибки — сообщайте о них в Discord.",
                            "Thank you for testing new features before everyone else: the Winger Dash profile, copying statistics and the snowy background. The beta may contain bugs, so please report them on Discord."
                        ),
                    )
                    .font(Weight::Regular.font(14.0))
                    .color(theme::TEXT_DIM),
                );
                ui.add_space(22.0);
                ok = ExpressiveButton::new("wdps-beta-ok", tr!("Понятно", "Got it"))
                    .icon(Icon::Check)
                    .size(196.0, 46.0)
                    .show(ui)
                    .clicked();
            });
        });
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if ok || esc {
            let mut s = self.shared.lock().unwrap();
            if !s.cfg.beta_notice_shown {
                s.cfg.beta_notice_shown = true;
                config::save(&s.cfg);
            }
            drop(s);
            self.dialog = Dialog::None;
            ctx.request_repaint();
        }
    }

    fn draw_account(&mut self, ctx: &Context, snap: &Snap, e: f32) {
        let mut user = self.login_user.clone();
        let mut pass = self.login_pass.clone();
        let mut do_login = false;
        let mut do_logout = false;
        let mut do_refresh = false;
        let mut do_copy = false;
        let mut close = false;

        modal_shell(ctx, e, |ui| {
            ui.set_width(520.0);
            match &snap.account {
                AccountState::LoggedOut | AccountState::Failed(_) => {
                    ui.label(
                        RichText::new(tr!("Аккаунт Winger Dash", "Winger Dash account"))
                            .font(Weight::Bold.font(24.0))
                            .color(theme::TEXT),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            tr!(
                                "Войдите в профиль Winger Dash, чтобы посмотреть статистику, демонов, звёзды и комментарии.",
                                "Sign in to your Winger Dash profile to see your statistics, demons, stars and comments."
                            ),
                        )
                        .font(Weight::Regular.font(13.5))
                        .color(theme::TEXT_DIM),
                    );
                    ui.add_space(14.0);
                    ui.label(
                        RichText::new(tr!("Логин", "Username"))
                            .font(Weight::SemiBold.font(13.0))
                            .color(theme::TEXT_DIM),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut user)
                            .hint_text(tr!("Имя пользователя", "Username"))
                            .font(Weight::Regular.font(15.0))
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(tr!("Пароль", "Password"))
                            .font(Weight::SemiBold.font(13.0))
                            .color(theme::TEXT_DIM),
                    );
                    let pass_resp = ui.add(
                        egui::TextEdit::singleline(&mut pass)
                            .hint_text(tr!("Пароль", "Password"))
                            .password(true)
                            .font(Weight::Regular.font(15.0))
                            .desired_width(f32::INFINITY),
                    );
                    if let AccountState::Failed(err) = &snap.account {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(err.as_str())
                                .font(Weight::Medium.font(13.5))
                                .color(theme::ERROR),
                        );
                    }
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            do_login = ExpressiveButton::new("wdps-account-login", tr!("Войти", "Sign in"))
                                .icon(Icon::ArrowRight)
                                .size(164.0, 46.0)
                                .colors(theme::PRIMARY, theme::ON_PRIMARY)
                                .enabled(!user.trim().is_empty() && !pass.is_empty())
                                .show(ui)
                                .clicked();
                            close = TonalButton::new("wdps-account-cancel", tr!("Отмена", "Cancel"))
                                .size(128.0, 46.0)
                                .show(ui)
                                .clicked();
                        });
                    });
                    if pass_resp.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        && !user.trim().is_empty()
                        && !pass.is_empty()
                    {
                        do_login = true;
                    }
                }
                AccountState::LoggingIn => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(10.0);
                        let (badge, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
                        widgets::spinner(
                            ui.painter(),
                            badge.center(),
                            26.0,
                            snap_time(ui),
                            theme::PRIMARY,
                            theme::SURFACE_5,
                        );
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(tr!("Вход в аккаунт…", "Signing in…"))
                                .font(Weight::Bold.font(20.0))
                                .color(theme::TEXT),
                        );
                        ui.label(
                            RichText::new(tr!(
                                "Проверяем данные и загружаем профиль",
                                "Checking your details and loading the profile"
                            ))
                                .font(Weight::Regular.font(13.5))
                                .color(theme::TEXT_DIM),
                        );
                    });
                }
                AccountState::LoggedIn(p) | AccountState::Refreshing(p) => {
                    let refreshing = matches!(snap.account, AccountState::Refreshing(_));
                    ui.horizontal(|ui| {
                        let (badge, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                        ui.painter()
                            .circle_filled(badge.center(), 22.0, theme::PRIMARY_CONTAINER);
                        icons::paint(
                            ui.painter(),
                            Icon::User,
                            badge.center(),
                            22.0,
                            theme::ON_PRIMARY_CONTAINER,
                        );
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(&p.username)
                                    .font(Weight::Bold.font(21.0))
                                    .color(theme::TEXT),
                            );
                            ui.label(
                                RichText::new(tr!("Профиль Winger Dash", "Winger Dash profile"))
                                    .font(Weight::Regular.font(12.5))
                                    .color(theme::TEXT_DIM),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if TonalButton::new("wdps-account-logout", tr!("Выйти", "Sign out"))
                                .size(104.0, 38.0)
                                .accent(theme::ERROR)
                                .show(ui)
                                .clicked()
                            {
                                do_logout = true;
                            }
                        });
                    });
                    ui.add_space(12.0);

                    ui.label(
                        RichText::new(tr!("СТАТИСТИКА", "STATISTICS"))
                            .font(Weight::SemiBold.font(12.0))
                            .color(theme::PRIMARY),
                    );
                    ui.add_space(2.0);
                    stats_block(ui, &p.stats);
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(tr!("КОММЕНТАРИИ В ПРОФИЛЕ", "PROFILE COMMENTS"))
                            .font(Weight::SemiBold.font(12.0))
                            .color(theme::PRIMARY),
                    );
                    ui.add_space(2.0);
                    comments_block(ui, &p.comments);

                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if TonalButton::new(
                                "wdps-account-refresh",
                                if refreshing { tr!("Обновляем…", "Refreshing…") } else { tr!("Обновить", "Refresh") },
                            )
                            .icon(Icon::Refresh)
                            .size(148.0, 44.0)
                            .accent(theme::PRIMARY)
                            .enabled(!refreshing)
                            .show(ui)
                            .clicked()
                            {
                                do_refresh = true;
                            }
                            if ExpressiveButton::new("wdps-account-copy", tr!("Скопировать", "Copy"))
                                .icon(Icon::Copy)
                                .size(196.0, 44.0)
                                .colors(theme::PRIMARY, theme::ON_PRIMARY)
                                .show(ui)
                                .clicked()
                            {
                                do_copy = true;
                            }
                            if TonalButton::new("wdps-account-close", tr!("Закрыть", "Close"))
                                .size(120.0, 44.0)
                                .show(ui)
                                .clicked()
                            {
                                close = true;
                            }
                        });
                    });
                }
            }
        });

        self.login_user = user;
        self.login_pass = pass;

        if close {
            self.dialog = Dialog::None;
        }
        if do_login {
            let u = self.login_user.clone();
            let p = self.login_pass.clone();
            account::start_login(self.shared.clone(), ctx.clone(), u, p);
        }
        if do_logout {
            self.login_pass.clear();
            account::logout(self.shared.clone(), ctx.clone());
        }
        if do_refresh {
            account::start_refresh(self.shared.clone(), ctx.clone());
        }
        if do_copy {
            if let Some(profile) = snap.account.profile() {
                ctx.copy_text(account::profile_to_text(profile));
                let mut s = self.shared.lock().unwrap();
                s.show_toast(tr!(
                    "Данные скопированы в буфер обмена",
                    "Copied to the clipboard"
                ), ToastKind::Success);
            }
        }
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if (close || esc) && !matches!(snap.account, AccountState::LoggingIn) {
            self.dialog = Dialog::None;
        }
    }

    fn draw_error_dialog(&mut self, ctx: &Context, err: &AppError, e: f32) {
        let mut ok = false;
        modal_shell(ctx, e, |ui| {
            ui.set_width(430.0);
            ui.vertical_centered(|ui| {
                ui.add_space(4.0);
                let (badge, _) = ui.allocate_exact_size(Vec2::splat(68.0), Sense::hover());
                ui.painter()
                    .circle_filled(badge.center(), 34.0, theme::ERROR_CONTAINER);
                icons::paint(
                    ui.painter(),
                    Icon::Warning,
                    badge.center(),
                    34.0,
                    theme::ON_ERROR_CONTAINER,
                );
                ui.add_space(12.0);
                ui.label(
                    RichText::new(err.code.as_str())
                        .font(Weight::Bold.font(24.0))
                        .color(theme::ERROR),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new(err.desc.as_str())
                        .font(Weight::SemiBold.font(16.0))
                        .color(theme::TEXT),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(err.detail.as_str())
                        .font(Weight::Regular.font(13.5))
                        .color(theme::TEXT_DIM),
                );
                ui.add_space(22.0);
                ok = ExpressiveButton::new("wdps-error-ok", tr!("Понятно", "Got it"))
                    .icon(Icon::Check)
                    .size(196.0, 46.0)
                    .show(ui)
                    .clicked();
            });
        });
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if ok || esc {
            let resume = {
                let mut s = self.shared.lock().unwrap();
                s.error = None;
                match s.resume.take() {
                    Some((action, err2))
                        if err2.code == err.code && err2.detail == err.detail =>
                    {
                        Some(action)
                    }
                    Some(other) => {
                        s.resume = Some(other);
                        None
                    }
                    None => None,
                }
            };
            if let Some(action) = resume {
                backend::run_resume(self.shared.clone(), ctx.clone(), action);
            }
            ctx.request_repaint();
        }
    }
}

impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.time = ctx.input(|i| i.time);
        ctx.request_repaint_after(Duration::from_millis(33));

        // A second instance asked us to show up.
        let raise = {
            let mut s = self.shared.lock().unwrap();
            let r = s.raise;
            s.raise = false;
            r
        };
        if raise {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }

        #[cfg(not(windows))]
        if std::mem::take(&mut self.shared.lock().unwrap().proton_missing) {
            self.open_dialog(Dialog::InstallProton);
        }

        let snap = self.snapshot();
        if snap.error.is_some() && !self.error_was_present {
            self.dialog_opened_at = Instant::now();
        }
        self.error_was_present = snap.error.is_some();

        let mut title_action = widgets::TitleBarAction::default();
        egui::TopBottomPanel::top("wdps-titlebar")
            .exact_height(46.0)
            .frame(egui::Frame::new().fill(theme::BG))
            .show(ctx, |ui| {
                title_action = widgets::title_bar(ctx, ui, &self.logo, "Winger Dash", 46.0, true);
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
                self.central(ui, &snap);
            });

        let e = theme::ease_out((self.dialog_opened_at.elapsed().as_secs_f32() / 0.22).clamp(0.0, 1.0));
        match self.dialog {
            Dialog::ChooseDrive => self.draw_choose_drive(ctx, &snap, e),
            Dialog::Settings => self.draw_settings(ctx, &snap, e),
            Dialog::ConfirmDelete => self.draw_confirm_delete(ctx, &snap, e),
            Dialog::Account => self.draw_account(ctx, &snap, e),
            Dialog::BetaNotice => self.draw_beta_notice(ctx, e),
            #[cfg(not(windows))]
            Dialog::InstallProton => self.draw_install_proton(ctx, &snap, e),
            Dialog::None => {}
        }
        if let Some(err) = snap.error.clone() {
            self.draw_error_dialog(ctx, &err, e);
        }
    }
}

// ---------------------------------------------------------------------- helpers

fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

fn snap_time(ui: &Ui) -> f32 {
    ui.input(|i| i.time) as f32
}

/// Deterministic pseudo-random value in [0, 1].
fn hash01(i: u32, salt: u32) -> f32 {
    let mut x = i.wrapping_add(salt.wrapping_mul(0x9E37_79B9));
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

/// Slow, softly swaying snow painted behind the main screen content.
fn paint_snow(painter: &egui::Painter, rect: Rect, t: f32) {
    const COUNT: u32 = 80;
    let w = rect.width().max(1.0);
    let h = rect.height() + 24.0;
    for i in 0..COUNT {
        let r0 = hash01(i, 1);
        let r1 = hash01(i, 2);
        let r2 = hash01(i, 3);
        let r3 = hash01(i, 4);
        let r4 = hash01(i, 5);
        let r5 = hash01(i, 6);
        let speed = 7.0 + r0 * 14.0; // px per second — slow fall
        let phase = r1 * h;
        let y = rect.top() - 12.0 + ((phase + t * speed) % h);
        let sway = (t * (0.25 + r2 * 0.35) + r3 * std::f32::consts::TAU).sin()
            * (8.0 + r4 * 16.0);
        let x = rect.left() + ((r5 * w + sway).rem_euclid(w));
        let radius = 1.0 + r2 * 2.1;
        let alpha = (40.0 + r4 * 110.0) as u8;
        painter.circle_filled(
            pos2(x, y),
            radius,
            Color32::from_rgba_unmultiplied(235, 245, 255, alpha),
        );
    }
}

/// Rounded card with the profile statistics as compact tiles.
fn stats_block(ui: &mut Ui, stats: &[account::StatItem]) {
    egui::Frame::new()
        .fill(theme::SURFACE_1)
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if stats.is_empty() {
                ui.label(
                    RichText::new(tr!("Нет данных статистики", "No statistics"))
                        .font(Weight::Regular.font(13.5))
                        .color(theme::TEXT_FAINT),
                );
                return;
            }
            ui.horizontal_wrapped(|ui| {
                for stat in stats {
                    egui::Frame::new()
                        .fill(theme::SURFACE_3)
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(&stat.value)
                                        .font(Weight::Bold.font(20.0))
                                        .color(theme::PRIMARY),
                                );
                                ui.label(
                                    RichText::new(&stat.label)
                                        .font(Weight::Medium.font(12.0))
                                        .color(theme::TEXT_DIM),
                                );
                            });
                        });
                }
            });
        });
}

/// Scrollable list of profile comment cards (without replies).
fn comments_block(ui: &mut Ui, comments: &[account::Comment]) {
    egui::Frame::new()
        .fill(theme::SURFACE_1)
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if comments.is_empty() {
                ui.label(
                    RichText::new(tr!("Комментариев нет", "No comments"))
                        .font(Weight::Regular.font(13.5))
                        .color(theme::TEXT_FAINT),
                );
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt("wdps-profile-comments")
                .max_height(230.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for c in comments {
                        egui::Frame::new()
                            .fill(theme::SURFACE_3)
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let author = if c.author.is_empty() {
                                        tr!("Без имени", "No name").to_owned()
                                    } else {
                                        c.author.clone()
                                    };
                                    ui.label(
                                        RichText::new(author)
                                            .font(Weight::SemiBold.font(14.5))
                                            .color(theme::PRIMARY),
                                    );
                                    if let Some(likes) = &c.likes {
                                        ui.label(
                                            RichText::new(format!("♥ {likes}"))
                                                .font(Weight::Regular.font(12.0))
                                                .color(theme::TEXT_FAINT),
                                        );
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if !c.time.is_empty() {
                                            ui.label(
                                                RichText::new(&c.time)
                                                    .font(Weight::Regular.font(12.0))
                                                    .color(theme::TEXT_FAINT),
                                            );
                                        }
                                    });
                                });
                                ui.add_space(3.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&c.body)
                                            .font(Weight::Regular.font(14.0))
                                            .color(theme::TEXT),
                                    )
                                    .wrap(),
                                );
                            });
                        ui.add_space(8.0);
                    }
                });
        });
}

/// Dim overlay + centered dialog card in Material Expressive 3 style.
fn modal_shell<R>(ctx: &Context, e: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let screen = ctx.screen_rect();
    let dim = Color32::from_black_alpha((165.0 * e) as u8);
    ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, Id::new("wdps-modal-dim-layer")))
        .rect_filled(screen, CornerRadius::ZERO, dim);
    let e = theme::ease_out(e);
    egui::Area::new(Id::new("wdps-modal-area"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, (1.0 - e) * 18.0))
        .movable(false)
        .show(ctx, |ui| {
            let screen = ui.ctx().screen_rect();
            let _ = ui.interact(screen, Id::new("wdps-modal-block"), Sense::click());
            ui.multiply_opacity(0.15 + 0.85 * e);
            theme::dialog_frame().show(ui, add).inner
        })
        .inner
}

/// Selectable drive row (used in the install dialog and in Settings).
fn drive_card(ui: &mut Ui, id: Id, d: &DriveInfo, selected: bool) -> egui::Response {
    let ctx = ui.ctx().clone();
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 72.0), Sense::click());
    let h = ctx.animate_bool_with_time(id.with("h"), resp.hovered(), 0.16);
    let s = ctx.animate_bool_with_time(id.with("s"), selected, 0.22);
    let painter = ui.painter();
    let bg = widgets::mix(
        widgets::mix(theme::SURFACE_3, theme::SURFACE_5, h * 0.7),
        theme::PRIMARY_CONTAINER,
        0.55 * s,
    );
    let stroke_col = widgets::mix(theme::OUTLINE_VARIANT, theme::PRIMARY, s);
    let cr = CornerRadius::same(22);
    painter.rect_filled(rect, cr, bg);
    painter.rect_stroke(
        rect,
        cr,
        Stroke::new(1.0 + 1.2 * s, stroke_col),
        StrokeKind::Inside,
    );
    let ic_center = pos2(rect.left() + 40.0, rect.center().y);
    painter.circle_filled(
        ic_center,
        21.0,
        widgets::mix(theme::SURFACE_4, theme::PRIMARY, 0.25 * s),
    );
    icons::paint(
        painter,
        Icon::Disc,
        ic_center,
        22.0,
        widgets::mix(theme::TEXT_DIM, theme::PRIMARY, s),
    );
    painter.text(
        pos2(rect.left() + 76.0, rect.center().y - 11.0),
        Align2::LEFT_CENTER,
        &d.label,
        Weight::SemiBold.font(16.5),
        theme::TEXT,
    );
    let sub = if d.total > 0 {
        trf!(
            "Свободно {} из {}", "{} free of {}",
            config::format_bytes(d.free),
            config::format_bytes(d.total)
        )
    } else {
        tr!("Нет доступа", "No access").to_owned()
    };
    painter.text(
        pos2(rect.left() + 76.0, rect.center().y + 12.0),
        Align2::LEFT_CENTER,
        sub,
        Weight::Regular.font(13.0),
        theme::TEXT_DIM,
    );
    let rc = pos2(rect.right() - 32.0, rect.center().y);
    painter.circle_stroke(
        rc,
        10.5,
        Stroke::new(2.0, widgets::mix(theme::OUTLINE, theme::PRIMARY, s)),
    );
    if s > 0.01 {
        painter.circle_filled(rc, 5.5 * s, theme::PRIMARY);
    }
    resp
}

/// Settings card with a title, description and Material switch.
fn flag_card(ui: &mut Ui, id: Id, title: &str, desc: &str, value: &mut bool) -> bool {
    let mut changed = false;
    egui::Frame::new()
        .fill(theme::SURFACE_3)
        .corner_radius(CornerRadius::same(22))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let text_w = (ui.available_width() - 72.0).max(180.0);
                ui.allocate_ui_with_layout(
                    vec2(text_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.label(
                            RichText::new(title)
                                .font(Weight::SemiBold.font(16.0))
                                .color(theme::TEXT),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(desc)
                                .font(Weight::Regular.font(13.0))
                                .color(theme::TEXT_DIM),
                        );
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::switch(ui, id, value).changed() {
                        changed = true;
                    }
                });
            });
        });
    changed
}

/// Keeps the `Ordering` import used when the watchdog is stopped from the UI.
#[allow(dead_code)]
fn _ordering_marker(a: &std::sync::atomic::AtomicBool) -> bool {
    a.load(Ordering::Relaxed)
}
