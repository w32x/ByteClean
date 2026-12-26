#![allow(dead_code)]
// idioma: Rust 2024, arquivo: palette.rs, runtime: desktop (egui/eframe), alvo: voidcleaner
//
// Família visual OptiScaler / ThermalStrike: iOS Dark sobre Mica, véus B3/CC,
// acento azul, laranja de estado. Nenhum widget pode conter cor literal: tudo
// sai daqui. Leia `backdrop::active()` para saber se o material está vivo.

use egui::{Color32, Stroke};

/// As cores de uma interface. Um app troca apenas o acento.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// Fundo da janela quando o material da plataforma não está ativo.
    pub window: Color32,
    /// Painel opaco de reserva (equivalente ao `#262627B3` com Mica).
    pub panel: Color32,
    /// Cartão levantado opaco de reserva (`#323234CC` com Mica).
    pub surface: Color32,
    pub surface_hover: Color32,
    pub surface_active: Color32,
    pub outline: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    pub danger: Color32,
    pub warning: Color32,
    pub overlay: Color32,
    pub shadow: Color32,
    pub chat: Color32,
    pub bubble_in: Color32,
    pub bubble_out: Color32,
    pub link: Color32,
    pub read: Color32,
    /// Mantém vidro, pílulas e véus. Sempre verdadeiro neste sistema.
    pub glass: bool,
}

impl Palette {
    /// Tema escuro padrão, medido dos tokens do OptiScaler e do ThermalStrike.
    pub fn dark() -> Self {
        Self {
            dark: true,
            window: rgb(0x0c, 0x0b, 0x0a),
            panel: rgba(0x0c, 0x0b, 0x0a, 0xd9),
            surface: rgb(0x24, 0x20, 0x1d),
            surface_hover: rgb(0x2e, 0x29, 0x25),
            surface_active: rgb(0x3a, 0x34, 0x2f),
            outline: rgb(0x33, 0x2e, 0x2a),
            text: rgb(0xf2, 0xed, 0xe9),
            secondary: rgb(0xa6, 0x9b, 0x93),
            dim: rgb(0x76, 0x6c, 0x65),
            accent: rgb(0xff, 0x6b, 0x2b),
            accent_hover: rgb(0xff, 0x85, 0x4a),
            on_accent: rgb(0x0c, 0x0b, 0x0a),
            danger: rgb(0xff, 0x3b, 0x5c),
            warning: rgb(0xff, 0xb8, 0x4a),
            overlay: rgb(0x17, 0x15, 0x13),
            shadow: Color32::from_black_alpha(150),
            chat: rgb(0x0c, 0x0b, 0x0a),
            bubble_in: rgb(0x1a, 0x17, 0x15),
            bubble_out: BUBBLE_GRADIENT[1],
            link: rgb(0xe8, 0xa8, 0x60),
            read: rgb(0xe8, 0xa8, 0x60),
            glass: true,
        }
    }
    /// O mesmo sistema em claro: vidro mais fino, texto escurecido.
    pub fn light() -> Self {
        Self {
            dark: false,
            window: rgb(0xec, 0xec, 0xee),
            panel: rgb(0xf2, 0xf2, 0xf4),
            surface: rgb(0xe4, 0xe4, 0xe7),
            surface_hover: rgb(0xda, 0xda, 0xde),
            surface_active: rgb(0xcd, 0xcd, 0xd2),
            outline: rgb(0xd0, 0xd0, 0xd4),
            text: rgb(0x1c, 0x1c, 0x1e),
            secondary: rgb(0x5e, 0x5e, 0x63),
            dim: rgb(0x75, 0x75, 0x7a),
            accent: rgb(0xd9, 0x56, 0x1b),
            accent_hover: rgb(0xbf, 0x48, 0x14),
            on_accent: Color32::WHITE,
            danger: rgb(0xd7, 0x00, 0x15),
            warning: rgb(0xb2, 0x50, 0x00),
            overlay: rgb(0xfa, 0xfa, 0xfc),
            shadow: Color32::from_black_alpha(50),
            chat: rgb(0xec, 0xec, 0xee),
            bubble_in: rgb(0xe9, 0xe9, 0xeb),
            bubble_out: rgb(0xff, 0x6b, 0x2b),
            link: rgb(0xa8, 0x45, 0x14),
            read: rgb(0xd9, 0x56, 0x1b),
            glass: true,
        }
    }

    /// Intenção do tema. Não depende do material: `backdrop::apply` precisa
    /// desta resposta para pedir o Mica, que por sua vez liga `material()`.
    pub fn vibrant(&self) -> bool {
        self.glass
    }

    /// Vidro pedido e material concedido neste frame.
    pub fn material(&self) -> bool {
        self.glass && crate::backdrop::active()
    }

    /// Véu do painel lateral / do cliente. `#262627B3` sobre Mica.
    pub fn surface_veil(&self) -> Color32 {
        if self.material() {
            rgba(0x0c, 0x0b, 0x0a, 0xd9)
        } else {
            self.panel
        }
    }

    /// Véu dos cartões e linhas elevadas. `#323234CC` sobre Mica.
    pub fn elevated_veil(&self) -> Color32 {
        if self.material() {
            rgba(0x17, 0x15, 0x13, 0xe6)
        } else {
            self.surface
        }
    }

    /// Véu de linha sob o cursor e de botão secundário preenchido.
    pub fn pressed_veil(&self) -> Color32 {
        if self.material() {
            rgba(0x24, 0x20, 0x1d, 0xe6)
        } else {
            self.surface_hover
        }
    }

    /// Borda fraca, para hot groups e cartões.
    pub fn soft_outline(&self) -> Color32 {
        let [r, g, b, _] = self.outline.to_srgba_unmultiplied();
        rgba(r, g, b, 0x8c)
    }

    /// Fundo da coluna lateral.
    pub fn sidebar(&self) -> Color32 {
        if self.material() {
            Color32::TRANSPARENT
        } else {
            self.panel
        }
    }

    /// Fundo do trilho de ícones: um tom mais escuro sem material.
    pub fn rail(&self) -> Color32 {
        if self.material() {
            return Color32::TRANSPARENT;
        }
        let sidebar = self.sidebar();
        let shade = if self.dark { 0.22 } else { 0.05 };
        let keep = 1.0 - shade;
        let channel = |value: u8| (f32::from(value) * keep).round() as u8;
        Color32::from_rgba_premultiplied(
            channel(sidebar.r()),
            channel(sidebar.g()),
            channel(sidebar.b()),
            (f32::from(sidebar.a()) + (255.0 - f32::from(sidebar.a())) * shade).round() as u8,
        )
    }

    /// Fundo do conteúdo: o próprio material quando há vidro.
    pub fn vibrant_chat(&self, color: Color32) -> Color32 {
        if self.material() {
            Color32::TRANSPARENT
        } else {
            color.gamma_multiply(CHAT_TINT)
        }
    }

    /// Véu de cabeçalho quando o desfoque não está disponível.
    pub fn vibrant_header(&self, color: Color32) -> Color32 {
        color.gamma_multiply(if self.dark { HEADER_TINT } else { LIGHT_HEADER_TINT })
    }

    /// Pílula de vidro: densa o bastante para sustentar texto.
    pub fn vibrant_pill(&self, color: Color32) -> Color32 {
        color.gamma_multiply(if self.dark { PILL_TINT } else { LIGHT_PILL_TINT })
    }

    /// Tinta da cor do texto, para hover, seleção e cartão sobre vidro.
    pub fn tint(&self, strength: f32) -> Color32 {
        let [r, g, b, _] = self.text.to_srgba_unmultiplied();
        rgba(r, g, b, (strength * 255.0).round().clamp(0.0, 255.0) as u8)
    }

    /// Tinta do acento: Selected, ativo e progresso.
    pub fn accent_tint(&self, strength: f32) -> Color32 {
        let [r, g, b, _] = self.accent.to_srgba_unmultiplied();
        rgba(r, g, b, (strength * 255.0).round().clamp(0.0, 255.0) as u8)
    }

    /// Vidro dos menus e do compositor.
    pub fn glass(&self) -> Color32 {
        self.vibrant_pill(self.chat)
    }

    /// O fio de 1 ponto em volta do vidro.
    pub fn glass_edge(&self) -> Stroke {
        Stroke::new(1.0, self.tint(0.08))
    }

    /// Sombra controlada do cartão levantado.
    pub fn bubble_shadow(&self) -> egui::epaint::Shadow {
        egui::epaint::Shadow {
            offset: [0, 2],
            blur: 6,
            spread: 0,
            color: denser(self.lift_shadow(), SHADOW_DENSITY),
        }
    }

    /// Sombra de menu, toast e popup.
    pub fn float_shadow(&self) -> egui::epaint::Shadow {
        egui::epaint::Shadow {
            offset: [0, 6],
            blur: 20,
            spread: 0,
            color: self.shadow,
        }
    }

    /// Sombra de diálogo e visualizador.
    pub fn modal_shadow(&self) -> egui::epaint::Shadow {
        egui::epaint::Shadow {
            offset: [0, 12],
            blur: 40,
            spread: 0,
            color: self.shadow,
        }
    }

    pub fn lift_shadow(&self) -> Color32 {
        let [r, g, b, a] = self.shadow.to_srgba_unmultiplied();
        rgba(r, g, b, a.min(LIGHT_SHADOW_ALPHA))
    }

    /// A linha clara de um ponto no topo de uma superfície levantada.
    pub fn raised_edge(&self, fill: Color32) -> Color32 {
        if self.dark {
            fill.lerp_to_gamma(self.text, DARK_EDGE_TINT)
        } else {
            fill.lerp_to_gamma(Color32::WHITE, LIGHT_EDGE_TINT)
        }
    }

    pub fn sender(&self, hue: f32) -> Color32 {
        if self.dark {
            hsl(hue, 0.6, 0.68)
        } else {
            hsl(hue, 0.65, 0.38)
        }
    }

    pub fn avatar(&self, hue: f32) -> Color32 {
        let (saturation, lightness) = if self.dark { (0.38, 0.42) } else { (0.45, 0.62) };
        hsl(hue, saturation, lightness)
    }

    /// Paleta adaptada para texto sobre uma bolha colorida.
    pub fn on_bubble(&self, own: bool) -> Self {
        let fill = if own { self.bubble_out } else { self.bubble_in };
        if own {
            let escuro = rgb(0x0c, 0x0b, 0x0a);
            return Self {
                text: escuro,
                secondary: escuro,
                dim: escuro,
                read: escuro,
                link: escuro,
                ..*self
            };
        }
        Self {
            secondary: readable_on(fill, self.secondary, self.text, 4.5),
            dim: readable_on(fill, self.dim, self.text, 4.5),
            read: readable_on(fill, self.read, self.text, 3.0),
            link: self.link,
            ..*self
        }
    }
}
fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn denser(color: Color32, factor: f32) -> Color32 {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    rgba(r, g, b, (f32::from(a) * factor).round().clamp(0.0, 255.0) as u8)
}

pub fn hsl_rgb(hue: f32, saturation: f32, lightness: f32) -> [u8; 3] {
    let color = hsl(hue, saturation, lightness);
    [color.r(), color.g(), color.b()]
}

fn hsl(hue: f32, saturation: f32, lightness: f32) -> Color32 {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let sector = hue / 60.0;
    let x = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (r, g, b) = match sector as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    let channel = |value: f32| ((value + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(channel(r), channel(g), channel(b))
}

pub fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    rgba(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()), mix(a.a(), b.a()))
}

pub fn contrast(a: Color32, b: Color32) -> f32 {
    fn luminance(color: Color32) -> f32 {
        let channel = |value: u8| {
            let value = f32::from(value) / 255.0;
            if value <= 0.040_45 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    }
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn readable_on(background: Color32, color: Color32, toward: Color32, target: f32) -> Color32 {
    let mut step = 0.0;
    loop {
        let candidate = blend(color, toward, step);
        if step >= 1.0 || contrast(candidate, background) >= target {
            return candidate;
        }
        step = (step + 0.05_f32).min(1.0);
    }
}

// ------------------------------------------------------------------ geometria

/// Cartão e superfície levantada.
pub const CARD_RADIUS: u8 = 16;
/// Grupo de linhas e painel.
pub const GROUP_RADIUS: u8 = 14;
/// Linha dentro de um cartão.
pub const ROW_RADIUS: u8 = 10;
/// Controle comum.
pub const RADIUS: u8 = 8;
/// Caixa de marcação e selo pequeno.
pub const RADIUS_SMALL: u8 = 6;
pub const FOCUS_STROKE_WIDTH: f32 = 1.0;
pub const TOP_BAR_HEIGHT: f32 = 64.0;
pub const RAIL_WIDTH: f32 = 184.0;
pub const CONTENT_PAD: f32 = 28.0;
pub const ROW_HEIGHT: f32 = 60.0;
pub const RAISED_EDGE: f32 = 1.0;

pub const TINT_FIELD: f32 = 0.08;
pub const TINT_HOVER: f32 = 0.06;
pub const TINT_SELECTED: f32 = 0.14;

pub const BUBBLE_GRADIENT: [Color32; 2] = [
    Color32::from_rgb(0xff, 0x85, 0x4a),
    Color32::from_rgb(0xff, 0x6b, 0x2b),
];

const HEADER_TINT: f32 = 0.3;
const LIGHT_HEADER_TINT: f32 = 0.2;
const PILL_TINT: f32 = 0.72;
const LIGHT_PILL_TINT: f32 = 0.5;
const CHAT_TINT: f32 = 0.30;
const SHADOW_DENSITY: f32 = 1.04;
const DARK_EDGE_TINT: f32 = 0.128;
const LIGHT_SHADOW_ALPHA: u8 = 50;
const LIGHT_EDGE_TINT: f32 = 0.48;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_veils_match_the_reference_family() {
        let palette = Palette::dark();
        assert_eq!(palette.accent, rgb(0xff, 0x6b, 0x2b));
        assert_eq!(palette.warning, rgb(0xff, 0xb8, 0x4a));
        assert_eq!(palette.text, rgb(0xf2, 0xed, 0xe9));
    }

    #[test]
    fn the_raised_edge_moves_toward_the_text_in_a_dark_palette() {
        let palette = Palette::dark();
        let edge = palette.raised_edge(palette.surface);
        assert_ne!(edge, palette.surface);
        assert!(contrast(edge, palette.surface) > 1.0);
    }

    #[test]
    fn every_shadow_has_its_own_reach() {
        let palette = Palette::dark();
        assert_eq!(palette.bubble_shadow().blur, 6);
        assert_eq!(palette.float_shadow().blur, 20);
        assert_eq!(palette.modal_shadow().blur, 40);
    }
}
