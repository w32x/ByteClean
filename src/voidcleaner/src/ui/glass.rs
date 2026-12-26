#![allow(dead_code)]
// idioma: Rust 2024, arquivo: glass.rs, runtime: desktop (eframe/glow), alvo: qualquer app VOIDCHAIN
//
// Vidro fosco sob o cabeçalho. O que o egui já desenhou sob o retângulo é
// desfocado no lugar, como o macOS faz com o conteúdo que rola sob uma
// toolbar. O egui não tem desfoque próprio, então isto é um paint callback
// OpenGL que roda um instante antes de o cabeçalho ser pintado por cima.
//
// A região é copiada duas vezes: nítida em tamanho cheio e pela metade, onde
// passes gaussianos separáveis a desfocam levemente, como o macOS: as letras
// sob uma toolbar continuam vagamente legíveis. O último passe escreve de
// volta, desfocado no topo e cedendo ao nítido ao longo dos últimos `fade`
// pontos, para as mensagens não terminarem numa linha reta. Quem chama mantém
// o retângulo dentro do cabeçalho.
//
// Depende de: eframe (feature glow), glow, log. Copie para `src/ui/glass.rs`.

use std::sync::{Arc, Mutex};

use eframe::egui_glow;
use eframe::glow::{self, HasContext};

/// Quanto menor a cópia desfocada é que a região.
const DOWNSCALE: i32 = 2;
/// Passes horizontais e verticais sobre a cópia pequena. Cada um alarga o
/// desfoque.
const PASSES: usize = 1;
/// Quanto mais saturado o desfoque é que o que ele cobre, como vidro que
/// junta a cor de trás.
const SATURATION: f32 = 1.3;

/// Um paint callback que enfrosta `rect`, os últimos `fade` pontos cedendo de
/// desfocado para nítido.
pub fn shape(rect: egui::Rect, fade: f32) -> egui::Shape {
    egui::Shape::Callback(egui::PaintCallback {
        rect,
        callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
            let fade = (fade * info.pixels_per_point).round() as i32;
            let gl = painter.gl();
            let mut glass = GLASS.lock().unwrap_or_else(|p| p.into_inner());
            // Uma janela recriada tem um contexto novo; o antigo levou os
            // objetos com ele. Um contexto que não sabe enforcerar é
            // perguntado uma vez só.
            if is_stale(glass.as_ref().map(|(made_for, _)| made_for), gl) {
                // SAFETY: chamado na thread de pintura, com o contexto atual.
                *glass = Some((Arc::clone(gl), unsafe { Glass::new(gl) }));
            }
            if let Some((_, Some(glass))) = glass.as_mut() {
                // SAFETY: como acima.
                unsafe { glass.frost(gl, &info, fade) };
            }
        })),
    })
}

/// Se os objetos feitos para `made_for` não servem em `context`. O `Arc` é
/// comparado, não o endereço: segurá-lo impede que o contexto de uma janela
/// fechada seja substituído no mesmo endereço, o que reusou framebuffers
/// mortos numa janela reaberta pela bandeja.
fn is_stale<T>(made_for: Option<&Arc<T>>, context: &Arc<T>) -> bool {
    made_for.is_none_or(|made_for| !Arc::ptr_eq(made_for, context))
}

/// Os objetos do contexto atual, guardados com ele, ou nada onde ele não
/// consegue rodá-los.
static GLASS: Mutex<Option<(Arc<glow::Context>, Option<Glass>)>> = Mutex::new(None);

/// Dois alvos pequenos e um em tamanho cheio, e os dois programas.
struct Glass {
    blur: glow::Program,
    compose: glow::Program,
    vao: glow::VertexArray,
    sharp: Target,
    small: [Target; 2],
}

struct Target {
    texture: glow::Texture,
    framebuffer: glow::Framebuffer,
    size: (i32, i32),
}

const VERTEX: &str = r"
out vec2 v_uv;
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    v_uv = p;
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
";

/// Nove amostras dobradas em cinco lineares.
const BLUR: &str = r"
uniform sampler2D u_texture;
uniform vec2 u_step;
in vec2 v_uv;
out vec4 o_color;
void main() {
    vec2 near = u_step * 1.3846153846;
    vec2 far = u_step * 3.2307692308;
    o_color = texture(u_texture, v_uv) * 0.2270270270
        + (texture(u_texture, v_uv + near) + texture(u_texture, v_uv - near)) * 0.3162162162
        + (texture(u_texture, v_uv + far) + texture(u_texture, v_uv - far)) * 0.0702702703;
}
";

const COMPOSE: &str = r"
uniform sampler2D u_sharp;
uniform sampler2D u_blur;
uniform float u_fade;
uniform float u_saturation;
in vec2 v_uv;
out vec4 o_color;
void main() {
    vec4 blur = texture(u_blur, v_uv);
    float luma = dot(blur.rgb, vec3(0.2126, 0.7152, 0.0722));
    // A cor é pré-multiplicada, então ela fica dentro do próprio alfa.
    blur.rgb = clamp(mix(vec3(luma), blur.rgb, u_saturation), 0.0, blur.a);
    float frost = u_fade > 0.0 ? smoothstep(0.0, u_fade, v_uv.y) : 1.0;
    o_color = mix(texture(u_sharp, v_uv), blur, frost);
}
";

impl Glass {
    /// Os programas e um vertex array vazio, ou nada onde o contexto não os
    /// roda; o cabeçalho então vai sem o desfoque.
    unsafe fn new(gl: &glow::Context) -> Option<Self> {
        let version = egui_glow::ShaderVersion::get(gl);
        if !version.is_new_shader_interface() {
            log::info!("frosted header unavailable: {version:?} shaders");
            return None;
        }
        let header = version.version_declaration();
        unsafe {
            let blur = program(gl, header, BLUR)?;
            let compose = program(gl, header, COMPOSE)?;
            let vao = gl.create_vertex_array().ok()?;
            Some(Self {
                blur,
                compose,
                vao,
                sharp: Target::new(gl)?,
                small: [Target::new(gl)?, Target::new(gl)?],
            })
        }
    }

    /// Desfoca a região do framebuffer ligado sob o retângulo de `info`.
    unsafe fn frost(&mut self, gl: &glow::Context, info: &egui::PaintCallbackInfo, fade: i32) {
        let region = info.viewport_in_pixels();
        let clip = info.clip_rect_in_pixels();
        let (x, y, w, h) = (
            region.left_px,
            region.from_bottom_px,
            region.width_px,
            region.height_px,
        );
        if w <= 0 || h <= 0 {
            return;
        }
        let small = ((w / DOWNSCALE).max(1), (h / DOWNSCALE).max(1));
        unsafe {
            let screen = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
            self.sharp.resize(gl, (w, h));
            for target in &mut self.small {
                target.resize(gl, small);
            }
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            // A cópia nítida, e a pequena para desfocar.
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, screen);
            for (target, filter) in [(&self.sharp, glow::NEAREST), (&self.small[0], glow::LINEAR)] {
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(target.framebuffer));
                gl.blit_framebuffer(
                    x,
                    y,
                    x + w,
                    y + h,
                    0,
                    0,
                    target.size.0,
                    target.size.1,
                    glow::COLOR_BUFFER_BIT,
                    filter,
                );
            }
            gl.bind_vertex_array(Some(self.vao));
            gl.use_program(Some(self.blur));
            gl.active_texture(glow::TEXTURE0);
            gl.uniform_1_i32(gl.get_uniform_location(self.blur, "u_texture").as_ref(), 0);
            let step = gl.get_uniform_location(self.blur, "u_step");
            gl.viewport(0, 0, small.0, small.1);
            for _ in 0..PASSES {
                for (from, to, direction) in [(0, 1, (1.0, 0.0)), (1, 0, (0.0, 1.0))] {
                    gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(self.small[to].framebuffer));
                    gl.bind_texture(glow::TEXTURE_2D, Some(self.small[from].texture));
                    gl.uniform_2_f32(
                        step.as_ref(),
                        direction.0 / small.0 as f32,
                        direction.1 / small.1 as f32,
                    );
                    gl.draw_arrays(glow::TRIANGLES, 0, 3);
                }
            }
            // De volta à tela, dentro do clip.
            gl.bind_framebuffer(glow::FRAMEBUFFER, screen);
            gl.viewport(x, y, w, h);
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(
                clip.left_px,
                clip.from_bottom_px,
                clip.width_px,
                clip.height_px,
            );
            gl.use_program(Some(self.compose));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.sharp.texture));
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.small[0].texture));
            let uniform = |name| gl.get_uniform_location(self.compose, name);
            gl.uniform_1_i32(uniform("u_sharp").as_ref(), 0);
            gl.uniform_1_i32(uniform("u_blur").as_ref(), 1);
            gl.uniform_1_f32(uniform("u_fade").as_ref(), fade as f32 / h as f32);
            gl.uniform_1_f32(uniform("u_saturation").as_ref(), SATURATION);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, None);
            // O egui restaura o resto do estado depois de um callback.
        }
    }
}

impl Target {
    unsafe fn new(gl: &glow::Context) -> Option<Self> {
        unsafe {
            let texture = gl.create_texture().ok()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for (parameter, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, value as i32);
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
            let framebuffer = gl.create_framebuffer().ok()?;
            Some(Self {
                texture,
                framebuffer,
                size: (0, 0),
            })
        }
    }

    /// Dá `size` pixels à textura, quando ela tem outro tamanho.
    unsafe fn resize(&mut self, gl: &glow::Context, size: (i32, i32)) {
        if self.size == size {
            return;
        }
        self.size = size;
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                size.0,
                size.1,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(self.framebuffer));
            gl.framebuffer_texture_2d(
                glow::DRAW_FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(self.texture),
                0,
            );
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
    }
}

/// Compila e liga o vertex shader comum com `fragment`.
unsafe fn program(gl: &glow::Context, header: &str, fragment: &str) -> Option<glow::Program> {
    unsafe {
        let program = gl.create_program().ok()?;
        let mut shaders = Vec::new();
        for (kind, source) in [
            (glow::VERTEX_SHADER, VERTEX),
            (glow::FRAGMENT_SHADER, fragment),
        ] {
            let shader = gl.create_shader(kind).ok()?;
            gl.shader_source(shader, &format!("{header}{source}"));
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                log::warn!("frosted header shader: {}", gl.get_shader_info_log(shader));
                return None;
            }
            gl.attach_shader(program, shader);
            shaders.push(shader);
        }
        gl.link_program(program);
        for shader in shaders {
            gl.detach_shader(program, shader);
            gl.delete_shader(shader);
        }
        if !gl.get_program_link_status(program) {
            log::warn!(
                "frosted header program: {}",
                gl.get_program_info_log(program)
            );
            return None;
        }
        Some(program)
    }
}

/// Como usar, dentro do cabeçalho:
///
/// ```ignore
/// let glass = ui.painter().add(egui::Shape::Noop);
/// header(app, ui, &chat);                        // desenha o conteúdo
/// let bar = ui.min_rect();
/// let frosted = bar.with_max_y(bar.bottom() + HEADER_TAIL);   // 24.0
/// let ease = HEADER_TAIL + bar.height() * HEADER_EASE;        // 0.35
/// ui.painter().set(glass, super::glass::shape(frosted, ease));
/// ```
///
/// O `Shape::Noop` é reservado antes do conteúdo para o callback cair na
/// ordem de pintura certa: ele lê o que já foi desenhado sob o retângulo.
#[cfg(test)]
mod context_tests {
    use super::*;

    #[test]
    fn objects_stay_with_the_context_they_were_made_for() {
        let first = Arc::new(1);
        assert!(is_stale(None, &first));
        assert!(!is_stale(Some(&first), &first));
        assert!(!is_stale(Some(&first), &Arc::clone(&first)));
        // Um contexto novo, igual ou não, é outro.
        assert!(is_stale(Some(&first), &Arc::new(1)));
    }
}
