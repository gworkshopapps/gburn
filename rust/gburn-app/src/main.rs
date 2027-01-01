// "Thy word is a lamp unto my feet, and a light unto my path." Psalms 119:105 (KJV)
//! GBurn entry: native window (Windows, macOS, Linux) or the browser canvas (wasm32). Same App either way.

mod app;
#[cfg(target_os = "macos")]
mod cam_native;
mod fonts;
mod galvo_link;
mod i18n;
mod k40_link;
mod laser;
mod look;
#[cfg(not(target_arch = "wasm32"))]
mod m1_link;
mod machines;
mod menu;
#[cfg(target_os = "macos")]
mod native;
mod ruida_link;
#[cfg(target_arch = "wasm32")]
mod webcam;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    gcarve_ui::store::set_app("GBurn");
    gcarve_ui::help::init("gworkshopapps/gburn", env!("CARGO_PKG_VERSION")); // before anything can report, so errors carry GBurn's version
    gcarve_ui::help::set_self_install(true); // Install update puts the new version in place and restarts
    #[cfg(target_os = "macos")]
    native::catch_launch_files();
    std::panic::set_hook(Box::new(|info| {
        eprintln!("{info}");
        gcarve_ui::store::save("crash.txt", &format!("v{} {}: {info}", env!("CARGO_PKG_VERSION"), std::env::consts::OS));
    }));
    let size = std::env::var("GBURN_SIZE").ok().and_then(|v| {
        let (w, h) = v.split_once('x')?;
        Some([w.parse().ok()?, h.parse().ok()?])
    });
    let viewport = eframe::egui::ViewportBuilder::default().with_title("GBurn").with_app_id("gburn").with_inner_size(size.unwrap_or([1440.0, 900.0])).with_min_inner_size(if std::env::var_os("GBURN_SHOT").is_some() {
        [200.0, 200.0]
    } else {
        [720.0, 480.0]
    });
    // app id = gburn.desktop's name: Linux docks and taskbars match the window to its icon by it
    // the rounded icon with clear corners (the web's square picture showed a white square in the Dock)
    let viewport = viewport.with_icon(window_icon());
    let run = |multisampling| {
        let options = eframe::NativeOptions { viewport: viewport.clone(), multisampling, ..Default::default() };
        eframe::run_native("GBurn", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
    };
    // ponytail: no multisampling on Windows (software GL has no 4× config and eframe then opens no window)
    let r = run(if cfg!(target_os = "windows") { 0 } else { 4 });
    // Linux without a graphics driver: Mesa 25.2's software renderer has no 4× config either (Ubuntu 24.04)
    #[cfg(target_os = "linux")]
    let r = if matches!(r, Err(eframe::Error::NoGlutinConfigs(..))) { run(0) } else { r };
    #[cfg(windows)]
    if let Err(e) = &r {
        return software_gl(e);
    }
    r
}

/// No usable OpenGL (a PC or VM without a graphics driver, Remote Desktop: Windows' own GL is 1.1): start again on the
/// bundled Mesa software renderer (gcarve-ui's softgl, as GCarve does). GBurn's own copy of that code didn't tell the
/// updater where the real program lives, so an update replaced only the running copy and was gone at the next start.
/// If that fails too, say so in a box instead of closing silently (a GUI exe has no console for the error).
#[cfg(windows)]
fn software_gl(e: &eframe::Error) -> eframe::Result {
    if gcarve_ui::softgl::relaunch() {
        return Ok(());
    }
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let text = format!(
        "GBurn couldn't open its window: this PC's graphics don't offer OpenGL 2.\n\n\
         Update the graphics driver (Intel, AMD or NVIDIA). On a Windows ARM PC, install Microsoft's \
         \"OpenCL, OpenGL, and Vulkan Compatibility Pack\" from the Microsoft Store.\n\n({e})"
    );
    unsafe { MessageBoxW(0, wide(&text).as_ptr(), wide("GBurn").as_ptr(), 0x10) };
    Err(eframe::Error::AppCreation(e.to_string().into()))
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast;
    gcarve_ui::store::set_app("GBurn");
    gcarve_ui::help::init("gworkshopapps/gburn", env!("CARGO_PKG_VERSION")); // before anything can report, so errors carry GBurn's version
    std::panic::set_hook(Box::new(|info| {
        let stopped = laser::stop_on_crash(); // first of all: nothing feeds or stops the laser from here on
        let msg = info.to_string();
        web_sys::console::error_1(&msg.clone().into());
        gcarve_ui::cloud::report_panic(&msg); // the site's error log (admin overview): the panic text, app, version
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            if doc.get_element_by_id("gburn-crash").is_none() {
                if let Ok(el) = doc.create_element("div") {
                    el.set_id("gburn-crash");
                    let _ = el.set_attribute("style", "position:fixed;left:50%;top:16px;transform:translateX(-50%);z-index:9999;background:#3a1f1a;color:#fff;border:1px solid #e0603c;border-radius:8px;padding:12px 16px;font:14px system-ui,sans-serif;max-width:90vw");
                    let laser = if stopped { "<b>Check the laser now.</b> It was told to stop; if it hasn't, use its own Stop button. " } else { "" };
                    el.set_inner_html(&format!("GBurn hit a problem and stopped. {laser}<a href=\"\" style=\"color:#8ec5ff\">Reload</a> to continue: your design from a few seconds ago is offered back."));
                    if let Some(body) = doc.body() {
                        let _ = body.append_child(&el);
                    }
                }
            }
        }
    }));
    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window().unwrap().document().unwrap();
        let canvas = document.get_element_by_id("gburn").unwrap().dyn_into::<web_sys::HtmlCanvasElement>().unwrap();
        gcarve_ui::recover::ready().await; // the safety copy is read from the browser's database before the app asks for it
        let result = eframe::WebRunner::new().start(canvas, eframe::WebOptions::default(), Box::new(|cc| Ok(Box::new(app::App::new(cc))))).await;
        if let Some(loading) = document.get_element_by_id("loading") {
            match result {
                Ok(_) => loading.remove(),
                Err(e) => {
                    gcarve_ui::cloud::report_panic(&format!("GBurn couldn't start: {e:?}"));
                    let msg = format!("{e:?}");
                    loading.set_inner_html(&if msg.contains("WebGL") {
                        // the browser's 3D drawing is off (hardware acceleration, blocked graphics driver, some VMs)
                        "GBurn needs WebGL, and this browser has it turned off. Turn on <b>hardware acceleration</b> in the browser's settings \
                         (Chrome / Edge / Brave: Settings › System), restart the browser and reload, or try another browser. \
                         Or use the <a href=\"/download/\">desktop app</a>, which doesn't need it.".to_string()
                    } else {
                        format!("GBurn couldn't start in this browser: {msg}")
                    })
                }
            }
        }
    });
}

/// The window / taskbar icon (Windows, Linux). On macOS an empty one: the Dock keeps the bundle's GBurn.icns, which is
/// drawn smaller (824 of 1024, Apple's grid; this one fills 902).
#[cfg(not(target_arch = "wasm32"))]
fn window_icon() -> std::sync::Arc<eframe::egui::IconData> {
    if cfg!(target_os = "macos") {
        return Default::default();
    }
    let (width, height, rgba) = gcarve_ui::shot::png_rgba(include_bytes!("../icon-512.png")).unwrap_or((1, 1, vec![0; 4]));
    std::sync::Arc::new(eframe::egui::IconData { rgba, width, height })
}
