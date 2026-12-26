// idioma: Rust 2024, arquivo: app.rs, runtime: desktop (eframe/glow), alvo: voidcleaner
//
// A casca reconstruída: trilho de 64, cabeçalho de vidro com ações da tela,
// segmentos de navegação e uma única coluna de conteúdo sobre o material.
// Nenhuma coluna pinta fundo próprio; o que separa é tinta e espaço.

use std::time::Duration;

use egui::{Align, Layout, Sense, Stroke, Vec2};

use crate::backdrop;
use crate::screens;
use crate::strings as t;
use crate::theme::{self, Icon, Palette, RAIL_WIDTH, TOP_BAR_HEIGHT, CONTENT_PAD};
use crate::ui::widgets;

/// Quanto o vidro do cabeçalho continua abaixo dele, cedendo ao nítido.
const HEADER_TAIL: f32 = 20.0;
const HEADER_EASE: f32 = 0.35;
/// Item do trilho: 40 de altura, 16 de respiro nas laterais do trilho.
const RAIL_ITEM: f32 = 40.0;
const RAIL_PAD: f32 = 16.0;
/// Topo do conteúdo: abaixo do cabeçalho, com o respiro da família visual.
const CONTENT_TOP: f32 = TOP_BAR_HEIGHT + 22.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Limpeza,
    Desempenho,
    Privacidade,
    Sistema,
}

impl Group {
    pub const ALL: [Group; 4] = [
        Group::Limpeza,
        Group::Desempenho,
        Group::Privacidade,
        Group::Sistema,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Group::Limpeza => t::GROUP_CLEAN,
            Group::Desempenho => t::GROUP_PERFORMANCE,
            Group::Privacidade => t::GROUP_PRIVACY,
            Group::Sistema => t::GROUP_SYSTEM,
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Group::Limpeza => Icon::Trash,
            Group::Desempenho => Icon::Play,
            Group::Privacidade => Icon::Shield,
            Group::Sistema => Icon::Settings,
        }
    }

    pub fn screens(self) -> &'static [Screen] {
        match self {
            Group::Limpeza => &LIMPEZA_SCREENS,
            Group::Desempenho => &DESEMPENHO_SCREENS,
            Group::Privacidade => &PRIVACIDADE_SCREENS,
            Group::Sistema => &SISTEMA_SCREENS,
        }
    }
}

const LIMPEZA_SCREENS: [Screen; 2] = [
    Screen::new(ScreenId::Limpeza, t::SCREEN_CLEAN, t::SCREEN_CLEAN_SUB, Icon::Trash),
    Screen::new(
        ScreenId::Armazenamento,
        t::SCREEN_STORAGE,
        t::SCREEN_STORAGE_SUB,
        Icon::Archive,
    ),
];
const DESEMPENHO_SCREENS: [Screen; 2] = [
    Screen::new(
        ScreenId::Desempenho,
        t::SCREEN_PERFORMANCE,
        t::SCREEN_PERFORMANCE_SUB,
        Icon::Play,
    ),
    Screen::new(
        ScreenId::Atualizacoes,
        t::SCREEN_UPDATES,
        t::SCREEN_UPDATES_SUB,
        Icon::RefreshCw,
    ),
];
const PRIVACIDADE_SCREENS: [Screen; 2] = [
    Screen::new(
        ScreenId::Privacidade,
        t::SCREEN_PRIVACY,
        t::SCREEN_PRIVACY_SUB,
        Icon::Shield,
    ),
    Screen::new(
        ScreenId::Seguranca,
        t::SCREEN_SECURITY,
        t::SCREEN_SECURITY_SUB,
        Icon::Lock,
    ),
];
const SISTEMA_SCREENS: [Screen; 3] = [
    Screen::new(ScreenId::Ajustes, t::SCREEN_TWEAKS, t::SCREEN_TWEAKS_SUB, Icon::Settings),
    Screen::new(
        ScreenId::Programas,
        t::SCREEN_PROGRAMS,
        t::SCREEN_PROGRAMS_SUB,
        Icon::Folder,
    ),
    Screen::new(ScreenId::Rede, t::SCREEN_NETWORK, t::SCREEN_NETWORK_SUB, Icon::Globe),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenId {
    Limpeza,
    Armazenamento,
    Desempenho,
    Atualizacoes,
    Privacidade,
    Seguranca,
    Ajustes,
    Programas,
    Rede,
}

#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub id: ScreenId,
    pub label: &'static str,
    pub subtitle: &'static str,
    pub icon: Icon,
}

impl Screen {
    const fn new(id: ScreenId, label: &'static str, subtitle: &'static str, icon: Icon) -> Self {
        Self {
            id,
            label,
            subtitle,
            icon,
        }
    }
}

pub struct App {
    palette: Palette,
    transparent: bool,
    group: Group,
    screen: Screen,
    cleaner: screens::Cleaner,
    storage: screens::Storage,
    performance: screens::Performance,
    updates: screens::Updates,
    privacy: screens::Privacy,
    security: screens::Security,
    tweaks: screens::Tweaks,
    programs: screens::Programs,
    network: screens::Network,
}

impl App {
    pub fn new(palette: Palette, transparent: bool) -> Self {
        Self {
            palette,
            transparent,
            group: Group::Limpeza,
            screen: Group::Limpeza.screens()[0],
            cleaner: screens::Cleaner::new(),
            storage: screens::Storage::new(),
            performance: screens::Performance::new(),
            updates: screens::Updates::new(),
            privacy: screens::Privacy::new(),
            security: screens::Security::new(),
            tweaks: screens::Tweaks::new(),
            programs: screens::Programs::new(),
            network: screens::Network::new(),
        }
    }

    fn poll(&mut self) {
        self.cleaner.poll();
        self.storage.poll();
        self.performance.poll();
        self.updates.poll();
        self.privacy.poll();
        self.security.poll();
        self.tweaks.poll();
        self.programs.poll();
        self.network.poll();
    }

    fn busy(&self) -> bool {
        self.cleaner.busy()
            || self.storage.busy()
            || self.performance.busy()
            || self.updates.busy()
            || self.security.busy()
            || self.privacy.busy()
            || self.programs.busy()
            || self.network.busy()
    }

    /// Trilho lateral no padrão WinBoot/ThermalStrike: 184 de largura, item de
    /// 40 com barra âmbar à esquerda, fundo pressionado no ativo, ícone de 16
    /// e rótulo 13 semibold, ambos centrados pelo centro visual da galley.
    fn rail(&mut self, ui: &mut egui::Ui) {
        let palette = self.palette;
        let height = ui.available_height();
        let (area, _) = ui.allocate_exact_size(Vec2::new(RAIL_WIDTH, height), Sense::hover());
        let largura = (RAIL_WIDTH - 2.0 * RAIL_PAD).max(80.0);
        let mut y = area.top() + RAIL_PAD + 4.0;
        for group in Group::ALL {
            let rect = egui::Rect::from_min_size(
                egui::pos2(area.left() + RAIL_PAD, y),
                Vec2::new(largura, RAIL_ITEM),
            );
            let response = ui.interact(
                rect,
                ui.id().with(("rail", group.label())),
                Sense::click(),
            );
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    ui.is_enabled(),
                    self.group == group,
                    group.label(),
                )
            });
            let selected = self.group == group;
            if ui.is_rect_visible(rect) {
                let sobre = response.hovered();
                if selected {
                    ui.painter().rect_filled(rect, 10, palette.pressed_veil());
                } else if sobre {
                    ui.painter()
                        .rect_filled(rect, 10, palette.tint(0.09));
                }
                let barra = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 10.0, rect.center().y - 9.0),
                    Vec2::new(3.0, 18.0),
                );
                ui.painter().rect_filled(
                    barra,
                    0,
                    if selected {
                        palette.accent
                    } else if sobre {
                        palette.secondary
                    } else {
                        palette.outline
                    },
                );
                let color = if selected || sobre {
                    palette.text
                } else {
                    palette.secondary
                };
                let alvo = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 22.0, rect.center().y - 8.0),
                    Vec2::splat(16.0),
                );
                group.icon().paint_at(ui, alvo, 16.0, color);
                let g = ui
                    .painter()
                    .layout_no_wrap(group.label().to_owned(), theme::semibold(13.0), color);
                ui.painter().galley(
                    egui::pos2(
                        rect.left() + 46.0,
                        rect.center().y - theme::centro_visual(&g),
                    ),
                    g,
                    color,
                );
            }
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.group = group;
                self.screen = group.screens()[0];
            }
            y += RAIL_ITEM + 4.0;
        }
    }

    /// Navegação secundária: segmentos com ícone e rótulo do grupo atual.
    fn segments(&mut self, ui: &mut egui::Ui) {
        let palette = self.palette;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for screen in self.group.screens() {
                let item =
                    widgets::segment(ui, &palette, screen.icon, screen.label, self.screen.id == screen.id);
                if item.clicked() {
                    self.screen = *screen;
                }
                let _ = item.on_hover_text(screen.subtitle);
            }
        });
        ui.add_space(22.0);
    }

    fn content(&mut self, ui: &mut egui::Ui) {
        let palette = self.palette;
        let width = ui.available_width();
        let height = ui.available_height();
        ui.allocate_ui_with_layout(
            Vec2::new(width, height),
            Layout::top_down(Align::Min),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(self.screen.id)
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.add_space(CONTENT_TOP);
                        // A coluna é um rect explícito, não um `set_width` no
                        // primeiro filho: todo cartão herda este max_rect e
                        // termina no mesmo recuo, sem vazar pela borda direita.
                        let full = ui.available_rect_before_wrap();
                        let column = egui::Rect::from_min_size(
                            full.min + egui::vec2(CONTENT_PAD, 0.0),
                            Vec2::new(
                                (full.width() - 2.0 * CONTENT_PAD).max(240.0),
                                full.height(),
                            ),
                        );
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(column)
                                .layout(Layout::top_down(Align::Min)),
                            |ui| {
                                self.segments(ui);
                                match self.screen.id {
                                    ScreenId::Limpeza => self.cleaner.ui(ui, &palette),
                                    ScreenId::Armazenamento => self.storage.ui(ui, &palette),
                                    ScreenId::Desempenho => self.performance.ui(ui, &palette),
                                    ScreenId::Atualizacoes => self.updates.ui(ui, &palette),
                                    ScreenId::Privacidade => self.privacy.ui(ui, &palette),
                                    ScreenId::Seguranca => self.security.ui(ui, &palette),
                                    ScreenId::Ajustes => self.tweaks.ui(ui, &palette),
                                    ScreenId::Programas => self.programs.ui(ui, &palette),
                                    ScreenId::Rede => self.network.ui(ui, &palette),
                                }
                                ui.add_space(32.0);
                            },
                        );
                    });
            },
        );
    }

    /// Cabeçalho de vidro: marca à esquerda, ações da tela à direita.
    fn header(&mut self, ui: &mut egui::Ui) {
        let palette = self.palette;
        let glass = ui.painter().add(egui::Shape::Noop);
        ui.set_height(TOP_BAR_HEIGHT);
        ui.horizontal(|ui| {
            ui.set_height(TOP_BAR_HEIGHT);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(CONTENT_PAD);
                match self.screen.id {
                    ScreenId::Limpeza => self.cleaner.header_actions(ui, &palette),
                    ScreenId::Armazenamento => self.storage.header_actions(ui, &palette),
                    ScreenId::Desempenho => self.performance.header_actions(ui, &palette),
                    ScreenId::Atualizacoes => self.updates.header_actions(ui, &palette),
                    ScreenId::Privacidade => self.privacy.header_actions(ui, &palette),
                    ScreenId::Seguranca => self.security.header_actions(ui, &palette),
                    ScreenId::Ajustes => self.tweaks.header_actions(ui, &palette),
                    ScreenId::Programas => self.programs.header_actions(ui, &palette),
                    ScreenId::Rede => self.network.header_actions(ui, &palette),
                }
            });
        });
        let bar = ui.min_rect();
        let frosted = bar.with_max_y(bar.bottom() + HEADER_TAIL);
        let ease = HEADER_TAIL + bar.height() * HEADER_EASE;
        ui.painter().set(glass, crate::ui::glass::shape(frosted, ease));
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if backdrop::active() {
            [0.0; 4]
        } else {
            backdrop::clear_color(self.palette.window).to_normalized_gamma_f32()
        }
    }

    fn logic(&mut self, _ctx: &egui::Context, frame: &mut eframe::Frame) {
        backdrop::apply(frame, &self.palette, self.transparent);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        if self.busy() {
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
        if self.screen.id == ScreenId::Desempenho {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }

        let palette = self.palette;
        let screen = ui.max_rect();
        egui::Frame::NONE
            .fill(palette.vibrant_chat(palette.chat))
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    self.rail(ui);
                    self.content(ui);
                });
            });

        // O vidro precisa do conteúdo já desenhado sob o retângulo.
        egui::Area::new(egui::Id::new("header"))
            .fixed_pos(screen.min + egui::vec2(RAIL_WIDTH, 0.0))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                ui.set_width(screen.width() - RAIL_WIDTH);
                ui.set_height(TOP_BAR_HEIGHT);
                self.header(ui);
            });
    }
}

/// Pílula de ação do cabeçalho, com estado desligado visível.
pub fn action_pill(
    ui: &mut egui::Ui,
    palette: &Palette,
    label: &str,
    primary: bool,
    enabled: bool,
) -> egui::Response {
    let color = if enabled { palette.text } else { palette.dim };
    let font = theme::semibold(13.0);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let size = galley.size() + Vec2::new(36.0, 20.0);
    // Pílula desligada não pode disparar a ação: sem Sense::click o clique
    // não vira Response::clicked mesmo que a tela chame `.clicked()` nela.
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if enabled {
        theme::reveal_focus(&response);
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label)
    });
    if ui.is_rect_visible(rect) {
        let radius = rect.height() / 2.0;
        let hovered = enabled && response.hovered();
        if primary && enabled {
            let fill = if hovered {
                palette.tint(0.20)
            } else {
                palette.pressed_veil()
            };
            ui.painter().rect_filled(rect, radius, fill);
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, palette.soft_outline()),
                egui::StrokeKind::Inside,
            );
        } else if hovered {
            ui.painter().rect_filled(rect, radius, palette.tint(0.08));
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, palette.soft_outline()),
                egui::StrokeKind::Inside,
            );
        } else {
            let stroke = if enabled { palette.soft_outline() } else { palette.dim.gamma_multiply(0.4) };
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, stroke),
                egui::StrokeKind::Inside,
            );
        }
        ui.painter()
            .galley(theme::pos_texto_centrado(rect, &galley), galley, color);
        theme::focus_outline(ui, response.id, rect, radius);
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}
