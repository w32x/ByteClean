#![allow(dead_code)]
// idioma: Rust 2024, arquivo: icons.rs, runtime: desktop (egui/eframe), alvo: qualquer app VOIDCHAIN
//
// Os ícones do sistema: Lucide, 24 por 24, traço de 2, pontas arredondadas,
// embutidos no binário como SVG branco (#ffffff). A cor vem do tint no painter.
// Cada (ícone, lado em pixels físicos) é rasterizado pelo resvg via egui_extras
// na resolução física exata, arredondada para múltiplos de 8 entre 16 e 128, e
// fica em cache por sessão: o mesmo método dos ícones internos do WinBoot.
//
// Regras:
// - nunca preencha um ícone Lucide: o conjunto é de traço;
// - desenhe a 20 na barra lateral, 18 no cabeçalho, 15 ao lado de rótulo,
//   14 em linha densa, 40 em estado vazio;
// - ícone sozinho precisa de 36 pontos de área clicável;
// - todo botão só de ícone leva `widget_info` com rótulo.
//
// Depende de: egui, egui_extras (feature svg). Os arquivos ficam em
// `assets/icons/<nome>.svg`, Lucide com traço 2 e stroke #ffffff.

use std::cell::RefCell;
use std::collections::HashMap;

use egui::{
    Color32, Context, Image, Rect, Response, Sense, SizeHint, TextureHandle, TextureOptions, Ui,
    Vec2,
};

/// Declara o conjunto. O nome à esquerda é o identificador; à direita, o
/// arquivo em `assets/icons/`.
macro_rules! icons {
    ($($variant:ident => $file:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Icon {
            $($variant),*
        }

        impl Icon {
            /// O nome do arquivo, sem extensão.
            pub fn name(self) -> &'static str {
                match self {
                    $(Icon::$variant => $file),*
                }
            }

            /// Os bytes do SVG, embutidos no binário.
            pub fn bytes(self) -> &'static [u8] {
                match self {
                    $(Icon::$variant => include_bytes!(concat!("../../assets/icons/", $file, ".svg"))),*
                }
            }
        }

        /// O ícone pelo nome do arquivo, sem extensão.
        pub fn by_name(name: &str) -> Option<Icon> {
            match name {
                $($file => Some(Icon::$variant),)*
                _ => None,
            }
        }
    };
}

icons! {
    Archive => "archive",
    ArrowDown => "arrow-down",
    ArrowLeft => "arrow-left",
    Bell => "bell",
    BellOff => "bell-off",
    Calendar => "calendar",
    Check => "check",
    ChevronDown => "chevron-down",
    ChevronLeft => "chevron-left",
    ChevronRight => "chevron-right",
    ChevronUp => "chevron-up",
    CircleAlert => "circle-alert",
    CircleCheck => "circle-check",
    CircleX => "circle-x",
    Clock => "clock",
    Copy => "copy",
    Download => "download",
    Ellipsis => "ellipsis",
    Eye => "eye",
    EyeOff => "eye-off",
    File => "file",
    Folder => "folder",
    Globe => "globe",
    Image => "image",
    Info => "info",
    Link => "link",
    Lock => "lock",
    LogOut => "log-out",
    Mail => "mail",
    Maximize => "maximize",
    Mic => "mic",
    MicOff => "mic-off",
    Minus => "minus",
    Moon => "moon",
    Paperclip => "paperclip",
    Pause => "pause",
    Pencil => "pencil",
    Phone => "phone",
    PhoneOff => "phone-off",
    Pin => "pin",
    Play => "play",
    Plus => "plus",
    RefreshCw => "refresh-cw",
    Search => "search",
    Send => "send",
    Settings => "settings",
    Share => "share",
    Shield => "shield",
    Star => "star",
    Sun => "sun",
    Trash => "trash",
    TriangleAlert => "triangle-alert",
    User => "user",
    Users => "users",
    Video => "video",
    VideoOff => "video-off",
    Volume => "volume",
    VolumeX => "volume-x",
    X => "x",
}

thread_local! {
    /// Texturas brancas por (ícone, lado em pixels físicos). Vivem enquanto o
    /// contexto do egui viver; o pintor só tinge na hora de desenhar.
    static TEXTURAS: RefCell<HashMap<(Icon, u32), TextureHandle>> =
        RefCell::new(HashMap::new());
}

fn textura(ctx: &Context, icon: Icon, px: u32) -> Option<TextureHandle> {
    if let Some(handle) = TEXTURAS.with(|cache| cache.borrow().get(&(icon, px)).cloned()) {
        return Some(handle);
    }
    let imagem = egui_extras::image::load_svg_bytes_with_size(
        icon.bytes(),
        SizeHint::Size {
            width: px,
            height: px,
            maintain_aspect_ratio: true,
        },
        &Default::default(),
    )
    .ok()?;
    let handle = ctx.load_texture(
        format!("icone-{}-{}", icon.name(), px),
        imagem,
        TextureOptions::LINEAR,
    );
    TEXTURAS.with(|cache| cache.borrow_mut().insert((icon, px), handle.clone()));
    Some(handle)
}

impl Icon {
    /// A URI com que o egui guarda o SVG.
    pub fn uri(self) -> String {
        format!("bytes://icons/{}.svg", self.name())
    }

    /// A imagem do ícone, tingida e no tamanho pedido. Para pintar no painter
    /// use `paint_at`, que passa pelo cache em pixels físicos.
    pub fn image(self, color: Color32, size: f32) -> Image<'static> {
        Image::from_bytes(self.uri(), self.bytes())
            .tint(color)
            .fit_to_exact_size(Vec2::splat(size))
    }

    /// O ícone desenhado dentro de `rect`, sem ocupar espaço no layout. A
    /// textura é rasterizada no lado físico exato (múltiplo de 8) e tingida.
    pub fn paint_at(self, ui: &Ui, rect: Rect, size: f32, color: Color32) {
        let ppp = ui.ctx().pixels_per_point();
        let lado = ((size * ppp).ceil().max(1.0) as u32).clamp(16, 128);
        let px = lado.div_ceil(8) * 8;
        let Some(tex) = textura(ui.ctx(), self, px) else {
            return;
        };
        let alvo = Rect::from_center_size(rect.center(), Vec2::splat(size));
        ui.painter().image(
            tex.id(),
            alvo,
            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            color,
        );
    }
}

/// O ícone como widget, com o tamanho no layout.
pub fn icon(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        icon.paint_at(ui, rect, size, color);
    }
    response
}

/// O espaço que um botão de ícone mantém em volta do desenho.
pub const ICON_BUTTON_PAD: f32 = 12.0;

/// Botão de ícone sem moldura, com cor no hover e área de 36 pontos.
pub fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    size: f32,
    color: Color32,
    hover: Color32,
    tooltip: &str,
) -> Response {
    let edge = size.max(36.0 - ICON_BUTTON_PAD) + ICON_BUTTON_PAD;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(edge), Sense::click());
    if ui.is_rect_visible(rect) {
        if response.hovered() {
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(6),
                hover.gamma_multiply(0.16),
            );
        }
        icon.paint_at(ui, rect, size, color);
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), tooltip)
    });
    response
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}
