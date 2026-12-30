//! Main launcher window: Material Expressive 3 interface on top of egui.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{
    pos2, vec2, Align, Align2, Color32, Context, CornerRadius, Id, Layout, Margin, Rect, RichText,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};
use wdps_ui::icons;
use wdps_ui::theme;
use wdps_ui::widgets::{self, ExpressiveButton, TonalButton};
use wdps_ui::{Icon, Weight};

use crate::backend::{
    self, AppError, Shared, Task, TaskKind, Toast, ToastKind, UpdateState,
};
use crate::config::{self, Config, DriveInfo};
use crate::consts::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialog {
    None,
    ChooseDrive,
    Settings,
    ConfirmDelete,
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
        Self {
            shared,
            logo,
            dialog: Dialog::None,
            dialog_opened_at: Instant::now(),
            error_was_present,
            drives,
            drive_selected: 0,
            settings_drive: None,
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
            "Р›Р°СѓРЅС‡РµСЂ РґР»СЏ Windows",
            Weight::Medium.font(15.0),
            theme::TEXT_DIM,
        );

        // Version + "РџСЂРѕРІРµСЂРёС‚СЊ РѕР±РЅРѕРІР»РµРЅРёСЏ" row, centered.
        let row_y = title_y + 76.0;
        let ver_text = format!("Р’РµСЂСЃРёСЏ {}", LAUNCHER_VERSION);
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
            "РџСЂРѕРІРµСЂСЏРµРјвЂ¦"
        } else {
            "РџСЂРѕРІРµСЂРёС‚СЊ РѕР±РЅРѕРІР»РµРЅРёСЏ"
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
                    format!("РЈ РІР°СЃ РїРѕСЃР»РµРґРЅСЏСЏ РІРµСЂСЃРёСЏ В· v{v}"),
                    Weight::Medium.font(14.0),
                    theme::TEXT_DIM,
                );
            }
            UpdateState::Newer { version, url } => {
                painter.text(
                    pos2(cx, msg_y),
                    Align2::CENTER_CENTER,
                    format!("Р”РѕСЃС‚СѓРїРЅРѕ РѕР±РЅРѕРІР»РµРЅРёРµ v{version}"),
                    Weight::SemiBold.font(15.5),
                    theme::PRIMARY,
                );
                let dl_rect = Rect::from_center_size(pos2(cx, msg_y + 36.0), vec2(196.0, 38.0));
                let url = url.clone();
                let r = ui
                    .scope_builder(UiBuilder::new().max_rect(dl_rect), |ui| {
                        TonalButton::new("wdps-open-release", "РћС‚РєСЂС‹С‚СЊ СЂРµР»РёР·")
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
                    "РќРµ СѓРґР°Р»РѕСЃСЊ РїСЂРѕРІРµСЂРёС‚СЊ РѕР±РЅРѕРІР»РµРЅРёСЏ",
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
                    "РЈРґР°Р»РµРЅРёРµвЂ¦",
                    Icon::Trash,
                    theme::YELLOW,
                    theme::ON_YELLOW,
                    false,
                    StatusAction::None,
                )
            } else {
                (
                    "РћСЃС‚Р°РЅРѕРІРёС‚СЊ",
                    Icon::Pause,
                    theme::YELLOW,
                    theme::ON_YELLOW,
                    true,
                    StatusAction::CancelTask,
                )
            }
        } else if running {
            (
                "РћСЃС‚Р°РЅРѕРІРёС‚СЊ",
                Icon::Stop,
                theme::RED,
                theme::ON_RED,
                true,
                StatusAction::StopGame,
            )
        } else if snap.installed {
            (
                "РРіСЂР°С‚СЊ",
                Icon::Play,
                theme::GREEN,
                theme::ON_GREEN,
                true,
                StatusAction::Play,
            )
        } else {
            (
                "РЈСЃС‚Р°РЅРѕРІРёС‚СЊ",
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
            match action {
                StatusAction::Install => {
                    let idx = self
                        .drives
                        .iter()
                        .position(|d| d.root.eq_ignore_ascii_case(&snap.cfg.install_drive))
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
                RichText::new("Р’С‹Р±РµСЂРёС‚Рµ РґРёСЃРє РґР»СЏ СѓСЃС‚Р°РЅРѕРІРєРё")
                    .font(Weight::Bold.font(24.0))
                    .color(theme::TEXT),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(format!(
                    "РРіСЂР° Р±СѓРґРµС‚ СѓСЃС‚Р°РЅРѕРІР»РµРЅР° РІ РїР°РїРєСѓ В«{INSTALL_DIR_NAME}В» РЅР° РІС‹Р±СЂР°РЅРЅРѕРј РґРёСЃРєРµ."
                ))
                .font(Weight::Regular.font(13.5))
                .color(theme::TEXT_DIM),
            );
            ui.add_space(14.0);
            if drives.is_empty() {
                ui.label(
                    RichText::new("РќРµ РЅР°Р№РґРµРЅРѕ РЅРё РѕРґРЅРѕРіРѕ Р»РѕРєР°Р»СЊРЅРѕРіРѕ РґРёСЃРєР°")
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
                    confirm = ExpressiveButton::new("wdps-drive-install", "РЈСЃС‚Р°РЅРѕРІРёС‚СЊ")
                        .icon(Icon::Download)
                        .size(184.0, 46.0)
                        .colors(theme::BLUE, theme::ON_BLUE)
                        .enabled(!drives.is_empty())
                        .show(ui)
                        .clicked();
                    cancel = TonalButton::new("wdps-drive-cancel", "РћС‚РјРµРЅР°")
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
        let mut relocate = false;
        let mut ask_delete = false;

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
                                RichText::new("РќР°СЃС‚СЂРѕР№РєРё")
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
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("Р¤Р›РђР“Р Р—РђРџРЈРЎРљРђ")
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
                                    "Р—Р°РїСѓСЃРєР°С‚СЊ РІ РѕРєРЅРµ Р±РµР· СЂР°РјРѕРє РЅР° РІРµСЃСЊ СЌРєСЂР°РЅ",
                                    &mut nb,
                                ) {
                                    toggle_nb = true;
                                }
                                ui.add_space(8.0);
                                if flag_card(
                                    ui,
                                    Id::new("wdps-flag-fixwindow"),
                                    "-fixwindow",
                                    "Р§РёРЅРёС‚ РѕРєРЅРѕ: РїРѕСЃР»Рµ Alt+Tab РёРіСЂР° РЅРµ СѓС…РѕРґРёС‚ РІ СѓРіРѕР» Рё РЅРѕСЂРјР°Р»СЊРЅРѕ СЂР°Р·РІРѕСЂР°С‡РёРІР°РµС‚СЃСЏ",
                                    &mut fw,
                                ) {
                                    toggle_fw = true;
                                }
                                ui.add_space(18.0);

                                ui.label(
                                    RichText::new("РџРђРџРљРђ РЈРЎРўРђРќРћР’РљР Р РџР•Р Р•РЈРЎРўРђРќРћР’РљРђ")
                                        .font(Weight::SemiBold.font(12.0))
                                        .color(theme::PRIMARY),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(format!(
                                        "РЎРµР№С‡Р°СЃ: {}",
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
                                        d.root.eq_ignore_ascii_case(&selected_drive),
                                    )
                                    .clicked()
                                    {
                                        new_selected = Some(d.root.clone());
                                    }
                                    ui.add_space(8.0);
                                }
                                let can_relocate = snap.installed
                                    && !snap
                                        .cfg
                                        .install_drive
                                        .eq_ignore_ascii_case(&selected_drive)
                                    && snap.running_pids.is_empty()
                                    && snap.task.is_none();
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    let label = if snap.installed {
                                        "РџРµСЂРµСѓСЃС‚Р°РЅРѕРІРёС‚СЊ"
                                    } else {
                                        "Р’С‹Р±СЂР°С‚СЊ РґРёСЃРє"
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
                                        "Р•СЃР»Рё РїРµСЂРµРЅРµСЃС‚Рё С„Р°Р№Р»С‹ РЅРµ РїРѕР»СѓС‡РёС‚СЃСЏ, РёРіСЂР° СѓРґР°Р»РёС‚СЃСЏ СЃ РїСЂРµР¶РЅРµРіРѕ РґРёСЃРєР° Рё Р·Р°РіСЂСѓР·РёС‚СЃСЏ Р·Р°РЅРѕРІРѕ РЅР° РІС‹Р±СЂР°РЅРЅС‹Р№.",
                                    )
                                    .font(Weight::Regular.font(12.5))
                                    .color(theme::TEXT_FAINT),
                                );
                                ui.add_space(18.0);

                                ui.label(
                                    RichText::new("РЈР”РђР›Р•РќРР•")
                                        .font(Weight::SemiBold.font(12.0))
                                        .color(theme::PRIMARY),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new("РџРѕР»РЅРѕСЃС‚СЊСЋ СѓРґР°Р»РёС‚СЊ С„Р°Р№Р»С‹ РёРіСЂС‹ СЃ РґРёСЃРєР°.")
                                        .font(Weight::Regular.font(13.5))
                                        .color(theme::TEXT_DIM),
                                );
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    if ExpressiveButton::new("wdps-delete-btn", "РЈРґР°Р»РёС‚СЊ РёРіСЂСѓ")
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
                                "Winger Dash Launcher v{LAUNCHER_VERSION} В· WingerOpenSource"
                            ))
                            .font(Weight::Regular.font(12.0))
                            .color(theme::TEXT_FAINT),
                        );
                    });
            });

        if let Some(root) = new_selected {
            self.settings_drive = Some(root);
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
                RichText::new("РЈРґР°Р»РёС‚СЊ РёРіСЂСѓ?")
                    .font(Weight::Bold.font(24.0))
                    .color(theme::TEXT),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!(
                    "Р’СЃРµ С„Р°Р№Р»С‹ РёРіСЂС‹ РІ РїР°РїРєРµ {dir} Р±СѓРґСѓС‚ СѓРґР°Р»РµРЅС‹ Р±РµР· РІРѕР·РјРѕР¶РЅРѕСЃС‚Рё РІРѕСЃСЃС‚Р°РЅРѕРІР»РµРЅРёСЏ."
                ))
                .font(Weight::Regular.font(14.5))
                .color(theme::TEXT_DIM),
            );
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    confirmed = ExpressiveButton::new("wdps-confirm-delete-yes", "РЈРґР°Р»РёС‚СЊ")
                        .icon(Icon::Trash)
                        .size(160.0, 46.0)
                        .colors(theme::ERROR_CONTAINER, theme::ON_ERROR_CONTAINER)
                        .show(ui)
                        .clicked();
                    cancel = TonalButton::new("wdps-confirm-delete-no", "РћС‚РјРµРЅР°")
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
                ok = ExpressiveButton::new("wdps-error-ok", "РџРѕРЅСЏС‚РЅРѕ")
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
        format!("Р”РёСЃРє {}:", d.letter),
        Weight::SemiBold.font(16.5),
        theme::TEXT,
    );
    let sub = if d.total > 0 {
        format!(
            "РЎРІРѕР±РѕРґРЅРѕ {} РёР· {}",
            config::format_bytes(d.free),
            config::format_bytes(d.total)
        )
    } else {
        "РќРµС‚ РґРѕСЃС‚СѓРїР°".to_owned()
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
