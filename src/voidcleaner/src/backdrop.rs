// idioma: Rust 2024, arquivo: backdrop.rs, runtime: desktop (eframe/glow), alvo: VOIDCHAIN no Windows
//
// O material atrás da janela é o acrílico escuro do VoidZap: a mesma
// AcrylicBackdrop.dll 1.1.0, carregada ao lado do executável. A DLL aplica a
// política de acento ACCENT_ENABLE_ACRYLICBLURBEHIND (tint #1C1C1E, alpha 0x60),
// que continua borrando o desktop com a janela sem foco, zera o backdrop de
// sistema, estende a moldura, arredonda os cantos e remove a borda no Windows 11.
// Sem a DLL, a mesma receita é aplicada por chamadas diretas a user32/dwmapi.
//
// O tema desenha o próprio vidro, as tintas e as pílulas em toda parte; o que
// este módulo decide é só se o desktop aparece pela janela, uma vez por frame, e
// `active()` conta o resto da interface.

use std::sync::atomic::{AtomicBool, Ordering};

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Se o desktop aparece pela janela neste frame: o tema está em vidro e a
/// plataforma deu material à janela.
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// Se a janela deve nascer transparente. No Windows o vidro pede a janela
/// translúcida na criação; no macOS/Linux um tema com alfa na cor da janela
/// (`see_through`) também precisa. Transparência não pode ser acrescentada
/// depois.
pub fn transparent_window(messages: bool, see_through: bool) -> bool {
    (messages && platform::may_show_through())
        || (see_through && cfg!(any(target_os = "macos", target_os = "linux")))
}

/// Se a janela na tela nasceu transparente, para um frame poder limpar com
/// uma cor de alfa. O `main` grava isto ao criar cada janela.
static WINDOW_TRANSPARENT: AtomicBool = AtomicBool::new(false);

/// Grava se a janela recém-criada é transparente.
pub fn set_window_transparent(transparent: bool) {
    WINDOW_TRANSPARENT.store(transparent, Ordering::Relaxed);
}

/// A cor com que o frame limpa: `window`, tornada opaca numa janela opaca,
/// onde o alfa deixaria os pixels do frame anterior.
pub fn clear_color(window: eframe::egui::Color32) -> eframe::egui::Color32 {
    if WINDOW_TRANSPARENT.load(Ordering::Relaxed) {
        window
    } else {
        eframe::egui::Color32::from_rgb(window.r(), window.g(), window.b())
    }
}

/// Aplica o acrílico pelo handle nativo que o eframe entrega no frame.
pub fn apply_frame(frame: &eframe::Frame, wanted: bool) -> bool {
    let accepted = platform::apply_frame(frame, wanted);
    ACTIVE.store(accepted, Ordering::Relaxed);
    accepted
}

/// Dá material à janela enquanto `palette` quer um, tira quando não, e grava
/// qual dos dois para [`active`]. Barato o bastante para chamar todo frame.
pub fn apply(frame: &eframe::Frame, palette: &crate::theme::Palette, transparent: bool) {
    let wanted = palette.vibrant() && transparent;
    apply_frame(frame, wanted);
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::{Mutex, OnceLock};

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    type Hwnd = isize;
    type Bool = i32;

    const TINT_DARK: u32 = 0x601E_1C1C;

    // ---- ABI da AcrylicBackdrop.dll 1.1.0 (C, cdecl) ----

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct AcrylicOptions {
        size: u32,
        material: u32,
        tint: u32,
        flags: u32,
    }

    type FnOptionsInit = unsafe extern "C" fn(*mut AcrylicOptions, Bool);
    type FnApply = unsafe extern "C" fn(Hwnd, *const AcrylicOptions) -> Bool;
    type FnInstallAuto = unsafe extern "C" fn(Hwnd) -> Bool;
    type FnClear = unsafe extern "C" fn(Hwnd) -> Bool;

    struct Api {
        options_init: FnOptionsInit,
        apply: FnApply,
        install_auto: FnInstallAuto,
        clear: FnClear,
    }

    // SAFETY: os ponteiros de função da DLL valem pelo processo inteiro e a
    // própria DLL serializa o estado numa seção crítica.
    unsafe impl Send for Api {}
    unsafe impl Sync for Api {}

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *const c_void;
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn IsWindow(hwnd: Hwnd) -> Bool;
        fn IsIconic(hwnd: Hwnd) -> Bool;
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: Hwnd,
            attribute: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: Hwnd, margins: *const Margins) -> i32;
        fn DwmEnableBlurBehindWindow(hwnd: Hwnd, data: *const DwmBlurBehind) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> *mut c_void;
        fn DeleteObject(object: *mut c_void) -> i32;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn symbol(module: *mut c_void, name: &[u8]) -> Option<*const c_void> {
        let raw = unsafe { GetProcAddress(module, name.as_ptr()) };
        if raw.is_null() { None } else { Some(raw) }
    }

    fn load_api() -> Option<&'static Api> {
        static API: OnceLock<Option<Api>> = OnceLock::new();
        API.get_or_init(|| unsafe {
            let mut module = std::ptr::null_mut();
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    let dll = dir.join("AcrylicBackdrop.dll");
                    let name: Vec<u16> = dll
                        .as_os_str()
                        .encode_wide()
                        .chain(std::iter::once(0))
                        .collect();
                    module = LoadLibraryW(name.as_ptr());
                }
            }
            if module.is_null() {
                let name = wide("AcrylicBackdrop.dll");
                module = LoadLibraryW(name.as_ptr());
            }
            if module.is_null() {
                return None;
            }
            let options_init: FnOptionsInit =
                std::mem::transmute(symbol(module, b"acrylic_options_init\0")?);
            let apply: FnApply = std::mem::transmute(symbol(module, b"acrylic_apply\0")?);
            let install_auto: FnInstallAuto =
                std::mem::transmute(symbol(module, b"acrylic_install_auto\0")?);
            let clear: FnClear = std::mem::transmute(symbol(module, b"acrylic_clear\0")?);
            Some(Api {
                options_init,
                apply,
                install_auto,
                clear,
            })
        })
        .as_ref()
    }

    // ---- receita interna (fallback quando a DLL não está presente) ----

    #[repr(C)]
    struct AccentPolicy {
        state: i32,
        flags: i32,
        gradient: u32,
        animation: i32,
    }

    #[repr(C)]
    struct WcaData {
        attrib: i32,
        data: *mut c_void,
        size: usize,
    }

    #[repr(C)]
    struct Margins {
        left: i32,
        right: i32,
        top: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct DwmBlurBehind {
        flags: u32,
        enable: i32,
        rgn: *mut c_void,
        transition: i32,
    }

    type FnSetComposition = unsafe extern "system" fn(Hwnd, *mut WcaData) -> Bool;

    fn set_accent(hwnd: Hwnd, state: i32, gradient: u32, flags: i32) -> bool {
        static PROC: OnceLock<Option<FnSetComposition>> = OnceLock::new();
        let proc = *PROC.get_or_init(|| {
            let user32 = unsafe { GetModuleHandleW(wide("user32.dll").as_ptr()) };
            if user32.is_null() {
                return None;
            }
            let raw = symbol(user32, b"SetWindowCompositionAttribute\0")?;
            Some(unsafe { std::mem::transmute::<*const c_void, FnSetComposition>(raw) })
        });
        let Some(proc) = proc else { return false };
        let mut policy = AccentPolicy {
            state,
            flags,
            gradient,
            animation: 0,
        };
        let mut data = WcaData {
            attrib: 0x13,
            data: (&raw mut policy).cast(),
            size: std::mem::size_of::<AccentPolicy>(),
        };
        unsafe { proc(hwnd, &mut data) != 0 }
    }

    fn dwm_set<T: Copy>(hwnd: Hwnd, attribute: u32, value: T) -> bool {
        // SAFETY: `value` é um atributo escalar do tamanho que o DWM espera.
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                attribute,
                (&raw const value).cast(),
                std::mem::size_of::<T>() as u32,
            ) == 0
        }
    }

    fn fallback_apply(hwnd: Hwnd, wanted: bool) -> bool {
        let _ = dwm_set(hwnd, 20, 1i32); // DWMWA_USE_IMMERSIVE_DARK_MODE
        let _ = dwm_set(hwnd, 3, 1i32); // DWMWA_TRANSITIONS_FORCEDISABLED
        let _ = dwm_set(hwnd, 33, 2i32); // DWMWA_WINDOW_CORNER_PREFERENCE = ROUND
        let _ = dwm_set(hwnd, 34, 0xFFFF_FFFEu32); // DWMWA_BORDER_COLOR = NONE
        if wanted {
            let _ = dwm_set(hwnd, 38, 1i32); // DWMWA_SYSTEMBACKDROP_TYPE = NONE
            let rgn = unsafe { CreateRectRgn(0, 0, -1, -1) };
            let bb = DwmBlurBehind {
                flags: 1 | if rgn.is_null() { 0 } else { 2 },
                enable: 1,
                rgn,
                transition: 0,
            };
            unsafe {
                let _ = DwmEnableBlurBehindWindow(hwnd, &bb);
                if !rgn.is_null() {
                    DeleteObject(rgn);
                }
            }
            let margins = Margins {
                left: -1,
                right: -1,
                top: -1,
                bottom: -1,
            };
            unsafe {
                let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
            }
            if set_accent(hwnd, 4, TINT_DARK, 0) {
                return true;
            }
            // Sem SetWindowCompositionAttribute: backdrop nativo como último recurso.
            dwm_set(hwnd, 38, 3i32)
        } else {
            let _ = dwm_set(hwnd, 38, 1i32);
            let zero = Margins {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
            };
            unsafe {
                let _ = DwmExtendFrameIntoClientArea(hwnd, &zero);
            }
            let _ = set_accent(hwnd, 0, TINT_DARK, 2);
            let bb = DwmBlurBehind {
                flags: 1,
                enable: 0,
                rgn: std::ptr::null_mut(),
                transition: 0,
            };
            unsafe {
                let _ = DwmEnableBlurBehindWindow(hwnd, &bb);
            }
            false
        }
    }

    #[derive(Clone, Copy)]
    struct Applied {
        hwnd: Hwnd,
        wanted: bool,
        accepted: bool,
    }

    static APPLIED: Mutex<Option<Applied>> = Mutex::new(None);
    static AUTO: Mutex<Option<Hwnd>> = Mutex::new(None);

    pub fn may_show_through() -> bool {
        true
    }

    pub fn hwnd_of(frame: &eframe::Frame) -> Option<Hwnd> {
        let handle = frame.window_handle().ok()?;
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            return None;
        };
        Some(handle.hwnd.get() as Hwnd)
    }

    pub fn apply_frame(frame: &eframe::Frame, wanted: bool) -> bool {
        match hwnd_of(frame) {
            Some(hwnd) => apply_hwnd(hwnd, wanted),
            None => false,
        }
    }

    pub fn apply_hwnd(hwnd: Hwnd, wanted: bool) -> bool {
        if hwnd == 0 || unsafe { IsWindow(hwnd) } == 0 {
            return false;
        }
        let mut applied = APPLIED.lock().unwrap_or_else(|p| p.into_inner());
        // Minimizar e restaurar faz o DWM descartar a política de acento; ao
        // voltar, esquecemos o cache para reaplicar no primeiro frame.
        if unsafe { IsIconic(hwnd) } != 0 {
            *applied = None;
            return wanted;
        }
        if let Some(prev) = *applied {
            if prev.hwnd == hwnd && prev.wanted == wanted {
                return prev.accepted;
            }
        }
        let accepted = if wanted {
            let via_dll = match load_api() {
                Some(api) => {
                    // acrylic_options_init(..., TRUE): material AUTO (accent
                    // policy primeiro), tint 0x601E1C1C e flags padrão com
                    // titlebar acrílica, cantos redondos, sem borda, blur
                    // behind vazio e sem transições.
                    let ok = unsafe {
                        let mut options = AcrylicOptions::default();
                        (api.options_init)(&mut options, 1);
                        (api.apply)(hwnd, &options) != 0
                    };
                    if ok {
                        let mut auto = AUTO.lock().unwrap_or_else(|p| p.into_inner());
                        if *auto != Some(hwnd) && unsafe { (api.install_auto)(hwnd) != 0 } {
                            *auto = Some(hwnd);
                        }
                    }
                    ok
                }
                None => false,
            };
            if via_dll {
                true
            } else {
                fallback_apply(hwnd, true)
            }
        } else {
            let cleared = match load_api() {
                Some(api) => unsafe { (api.clear)(hwnd) != 0 },
                None => false,
            };
            if !cleared {
                fallback_apply(hwnd, false);
            }
            false
        };
        *applied = Some(Applied {
            hwnd,
            wanted,
            accepted,
        });
        accepted
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn may_show_through() -> bool {
        false
    }

    pub fn hwnd_of(_frame: &eframe::Frame) -> Option<isize> {
        None
    }

    pub fn apply_frame(_frame: &eframe::Frame, _wanted: bool) -> bool {
        false
    }

    pub fn apply_hwnd(_hwnd: isize, _wanted: bool) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uma janela opaca continua opaca, e o tema de vidro só pede transparência
    /// onde ela consegue aparecer.
    #[test]
    fn opaque_themes_use_an_opaque_window() {
        assert!(!transparent_window(false, false));
        assert_eq!(
            transparent_window(true, false),
            platform::may_show_through()
        );
    }

    /// Um tema cuja cor de janela tem alfa ganha janela transparente no Linux,
    /// e janela opaca nunca limpa com alfa.
    #[test]
    fn a_see_through_theme_gets_a_transparent_window_on_linux() {
        assert_eq!(
            transparent_window(false, true),
            cfg!(any(target_os = "macos", target_os = "linux"))
        );
        let glass = eframe::egui::Color32::from_rgba_premultiplied(0, 0, 0, 0);
        set_window_transparent(false);
        assert_eq!(clear_color(glass).a(), 255);
        set_window_transparent(true);
        assert_eq!(clear_color(glass), glass);
        set_window_transparent(false);
    }
}
