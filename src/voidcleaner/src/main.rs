// idioma: Rust 2024, arquivo: main.rs, runtime: desktop (eframe/glow), alvo: voidcleaner
//
// A ordem de inicialização que faz a janela ser uma superfície só: transparência
// decidida antes do primeiro frame, material da plataforma no `update`, vidro do
// cabeçalho lendo o conteúdo que rola por baixo.

// Sem console: o binário é uma janela, não um programa de terminal. O `debug`
// mantém o console para os logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod backdrop;
mod screens;
mod strings;
mod theme;
mod ui;

/// Ícone da janela (caption, Alt+Tab e barra de tarefas) a partir do mesmo
/// assets/icon.ico embutido no exe pelo build.rs: pega a maior entrada BMP
/// 32 bpp e entrega em RGBA. Sem isto o eframe instala o hexágono padrão do
/// egui na janela (WM_SETICON), por cima do recurso do executável.
fn icone_janela() -> Option<egui::IconData> {
    let bytes: &[u8] = include_bytes!("../assets/icon.ico");
    if bytes.len() < 6 {
        return None;
    }
    let le16 = |o: usize| u16::from_le_bytes([bytes[o], bytes[o + 1]]);
    let le32 = |o: usize| {
        u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]])
    };
    let total = le16(4) as usize;
    let mut melhor: Option<(u32, u32, &[u8], usize)> = None;
    for i in 0..total {
        let e = 6 + i * 16;
        if e + 16 > bytes.len() {
            break;
        }
        let w = if bytes[e] == 0 { 256u32 } else { bytes[e] as u32 };
        let h = if bytes[e + 1] == 0 { 256u32 } else { bytes[e + 1] as u32 };
        let bpp = le16(e + 6);
        let size = le32(e + 8) as usize;
        let off = le32(e + 12) as usize;
        if bpp != 32 || off + size > bytes.len() || size < 40 {
            continue;
        }
        let data = &bytes[off..off + size];
        if data.starts_with(&[0x89, b'P', b'N', b'G']) {
            continue;
        }
        let header = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
        let bw = i32::from_le_bytes([data[4], data[5], data[6], data[7]]) as u32;
        let bh = (i32::from_le_bytes([data[8], data[9], data[10], data[11]]) / 2) as u32;
        if header < 40 || bw != w || bh != h || header + (w * h * 4) as usize > data.len() {
            continue;
        }
        if melhor.is_none_or(|(mw, _, _, _)| w > mw) {
            melhor = Some((w, h, data, header));
        }
    }
    let (w, h, data, header) = melhor?;
    let largura = w as usize;
    let altura = h as usize;
    let origem = &data[header..header + largura * altura * 4];
    let mut rgba = vec![0u8; largura * altura * 4];
    for y in 0..altura {
        // O bitmap dentro do ICO é bottom-up.
        let linha = &origem[(altura - 1 - y) * largura * 4..][..largura * 4];
        for x in 0..largura {
            let p = x * 4;
            let d = (y * largura + x) * 4;
            rgba[d] = linha[p + 2];
            rgba[d + 1] = linha[p + 1];
            rgba[d + 2] = linha[p];
            rgba[d + 3] = linha[p + 3];
        }
    }
    Some(egui::IconData {
        rgba,
        width: w,
        height: h,
    })
}

fn main() -> eframe::Result<()> {
    let palette = theme::Palette::dark();
    let transparent = backdrop::transparent_window(palette.vibrant(), false);
    eframe::run_native(
        strings::APP_NAME,
        native_options(transparent),
        Box::new(move |cc| {
            // A janela existe: grava se ela nasceu transparente antes do
            // primeiro frame limpar.
            backdrop::set_window_transparent(transparent);
            theme::install(&cc.egui_ctx, fonts());
            theme::apply(&cc.egui_ctx, &palette);
            Ok(Box::new(app::App::new(palette, transparent)))
        }),
    )
}

/// A fonte do sistema, com a Inter embutida como reserva. A interface usa a
/// mesma face do Windows; a reserva garante que o app abre em qualquer máquina.
fn fonts() -> theme::FontFiles {
    let load = |file: &str, fallback: &[u8]| {
        std::fs::read(format!("C:\\Windows\\Fonts\\{file}")).unwrap_or_else(|_| fallback.to_vec())
    };
    theme::FontFiles {
        regular: load(
            "segoeui.ttf",
            include_bytes!("../assets/fonts/Inter-Regular.ttf"),
        ),
        // O Windows não tem peso médio na Segoe UI: o rótulo usa a regular.
        medium: load(
            "segoeui.ttf",
            include_bytes!("../assets/fonts/Inter-Medium.ttf"),
        ),
        semibold: load(
            "seguisb.ttf",
            include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
        ),
        bold: load(
            "segoeuib.ttf",
            include_bytes!("../assets/fonts/Inter-Bold.ttf"),
        ),
    }
}

/// A janela: moldura nativa, translúcida na criação, com o tamanho mínimo que
/// ainda cabe trilho, lista e conteúdo.
fn native_options(transparent: bool) -> eframe::NativeOptions {
    let viewport = egui::ViewportBuilder::default()
        .with_title(strings::APP_NAME)
        .with_inner_size([1180.0, 780.0])
        .with_min_inner_size([816.0, 300.0])
        .with_transparent(transparent)
        .with_decorations(true)
        .with_icon(icone_janela().unwrap_or_default());
    eframe::NativeOptions {
        viewport,
        // O glow é obrigatório: o vidro é um paint callback OpenGL.
        renderer: eframe::Renderer::Glow,
        // MSAA 4x: sem isto os cantos arredondados e as bordas de 1 px saem
        // serrilhados no framebuffer do glow.
        multisampling: 4,
        ..Default::default()
    }
}
