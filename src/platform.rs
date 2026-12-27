//! What Windows and Android do differently: file pickers, pictures, sounds and screen edges.
use crate::data::Msg;
use std::sync::mpsc::Sender;

pub const EXPORT_NAME: &str = "HChart-settings.json";

#[cfg(not(target_os = "android"))]
mod imp {
    use super::*;

    /// Ask where to save the settings file, then write it.
    pub fn export(text: String, tx: Sender<Msg>, ctx: eframe::egui::Context) {
        std::thread::spawn(move || {
            let pick = rfd::FileDialog::new().set_title("Export HChart settings").set_file_name(EXPORT_NAME).add_filter("HChart settings", &["json"]);
            if let Some(p) = pick.save_file() {
                let _ = tx.send(Msg::Note(match std::fs::write(&p, text) {
                    Ok(()) => format!("Exported to {}", p.display()),
                    Err(e) => format!("Could not export: {e}"),
                }));
                ctx.request_repaint();
            }
        });
    }

    pub fn import(tx: Sender<Msg>, ctx: eframe::egui::Context) {
        std::thread::spawn(move || {
            let pick = rfd::FileDialog::new().set_title("Import HChart settings").add_filter("HChart settings", &["json"]);
            if let Some(p) = pick.pick_file() {
                let _ = tx.send(Msg::Import(std::fs::read_to_string(p).map_err(|e| e.to_string())));
                ctx.request_repaint();
            }
        });
    }

    pub fn save_picture(png: &[u8], name: &str) -> Result<String, String> {
        let home = std::env::var_os("USERPROFILE").or(std::env::var_os("HOME")).unwrap_or_default();
        let dir = std::path::PathBuf::from(home).join("Pictures").join("HChart");
        let path = dir.join(name);
        std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, png)).map_err(|e| e.to_string())?;
        Ok(format!("Picture saved to {}", path.display()))
    }

    pub fn alert_sound() {
        #[cfg(windows)]
        // SAFETY: plain Win32 call that only takes a sound number.
        unsafe {
            windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(0x40);
        }
    }

    /// Match the system bars to the theme.
    pub fn bars(_dark: bool) {}

    /// Space taken by system bars at the left, top, right and bottom, in pixels.
    pub fn edges() -> [f32; 4] {
        [0.0; 4]
    }

    /// The Back button with nothing left to close.
    pub fn leave() {}

    /// Whether the phone is in dark mode; elsewhere the window knows it.
    pub fn night() -> Option<bool> {
        None
    }

    pub fn take_open() -> Option<[String; 3]> {
        None
    }

    pub fn lists_changed() {}

    /// The short vibration of a long press.
    pub fn buzz() {}

    /// Show or put away the on-screen keyboard.
    pub fn keyboard(_on: bool) {}

    pub fn add_widget(_: Sender<Msg>, _: eframe::egui::Context) {}
}

#[cfg(target_os = "android")]
mod imp {
    use super::*;
    use eframe::egui;
    use jni::objects::{JByteArray, JClass, JObject, JString, JValue};
    use jni::{JNIEnv, JavaVM};
    use std::sync::{Mutex, OnceLock};
    use winit::platform::android::activity::AndroidApp;

    static APP: OnceLock<AndroidApp> = OnceLock::new();
    /// What was tapped in the widget: symbol, name and list.
    static OPEN: Mutex<Option<[String; 3]>> = Mutex::new(None);
    static REPLY: Mutex<Option<(Sender<Msg>, egui::Context)>> = Mutex::new(None);

    pub fn init(app: AndroidApp) {
        let _ = APP.set(app);
    }

    pub fn data_dir() -> std::path::PathBuf {
        APP.get().and_then(|a| a.internal_data_path()).unwrap_or_else(|| ".".into())
    }

    pub fn edges() -> [f32; 4] {
        let Some(app) = APP.get() else { return [0.0; 4] };
        let r = app.content_rect();
        let (w, h) = app.native_window().map_or((0, 0), |w| (w.width(), w.height()));
        if r.bottom <= r.top || r.right <= r.left || w == 0 || h == 0 {
            return [0.0; 4];
        }
        [r.left, r.top, w - r.right, h - r.bottom].map(|x| x.max(0) as f32)
    }

    pub fn leave() {
        let _ = java(|env, a| env.call_method(a, "moveTaskToBack", "(Z)Z", &[JValue::Bool(1)]).map(|_| ()));
    }

    pub fn night() -> Option<bool> {
        use winit::platform::android::activity::ndk::configuration::UiModeNight;
        APP.get().map(|a| a.config().ui_mode_night() == UiModeNight::Yes)
    }

    pub fn take_open() -> Option<[String; 3]> {
        OPEN.lock().unwrap().take()
    }

    /// Let the widgets show the lists as they are now.
    pub fn lists_changed() {
        let _ = java(|env, a| env.call_method(a, "listsChanged", "()V", &[]).map(|_| ()));
    }

    pub fn buzz() {
        let _ = java(|env, a| env.call_method(a, "buzz", "()V", &[]).map(|_| ()));
    }

    pub fn keyboard(on: bool) {
        let _ = java(|env, a| env.call_method(a, "keyboard", "(Z)V", &[JValue::Bool(on as u8)]).map(|_| ()));
    }

    pub fn add_widget(tx: Sender<Msg>, ctx: egui::Context) {
        *REPLY.lock().unwrap() = Some((tx, ctx));
        let _ = java(|env, a| env.call_method(a, "addWidget", "()V", &[]).map(|_| ()));
    }

    /// Call a method of MainActivity.java.
    fn java<T>(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>) -> Result<T, String> {
        let app = APP.get().ok_or("the app is not ready")?;
        // SAFETY: both pointers come from the running activity and stay valid while it lives.
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }.map_err(|e| e.to_string())?;
        let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
        let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
        let r = f(&mut env, &activity);
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        r.map_err(|e| e.to_string())
    }

    pub fn export(text: String, tx: Sender<Msg>, ctx: egui::Context) {
        *REPLY.lock().unwrap() = Some((tx.clone(), ctx));
        let r = java(|env, a| {
            let (t, n) = (env.new_string(text)?, env.new_string(EXPORT_NAME)?);
            env.call_method(a, "exportFile", "(Ljava/lang/String;Ljava/lang/String;)V", &[JValue::Object(&t), JValue::Object(&n)]).map(|_| ())
        });
        if let Err(e) = r {
            let _ = tx.send(Msg::Note(format!("Could not export: {e}")));
        }
    }

    pub fn import(tx: Sender<Msg>, ctx: egui::Context) {
        *REPLY.lock().unwrap() = Some((tx.clone(), ctx));
        if let Err(e) = java(|env, a| env.call_method(a, "importFile", "()V", &[]).map(|_| ())) {
            let _ = tx.send(Msg::Note(format!("Could not import: {e}")));
        }
    }

    pub fn save_picture(png: &[u8], name: &str) -> Result<String, String> {
        let ok = java(|env, a| {
            let (b, n): (JByteArray, JString) = (env.byte_array_from_slice(png)?, env.new_string(name)?);
            env.call_method(a, "savePicture", "([BLjava/lang/String;)Z", &[JValue::Object(&b), JValue::Object(&n)])?.z()
        })?;
        if ok {
            Ok("Picture saved to Pictures/HChart".into())
        } else {
            Err("the gallery did not accept it".into())
        }
    }

    pub fn alert_sound() {
        let _ = java(|env, a| env.call_method(a, "alertSound", "()V", &[]).map(|_| ()));
    }

    pub fn bars(dark: bool) {
        let _ = java(|env, a| env.call_method(a, "setBars", "(Z)V", &[JValue::Bool(dark as u8)]).map(|_| ()));
    }

    fn text(env: &mut JNIEnv, s: &JString) -> String {
        env.get_string(s).map(String::from).unwrap_or_default()
    }

    /// A row or the title of a widget was tapped.
    #[no_mangle]
    pub extern "system" fn Java_io_github_hadid90_hchart_MainActivity_open(mut env: JNIEnv, _: JClass, symbol: JString, name: JString, list: JString) {
        *OPEN.lock().unwrap() = Some([symbol, name, list].map(|s| text(&mut env, &s)));
        if let Some((_, ctx)) = REPLY.lock().unwrap().as_ref() {
            ctx.request_repaint();
        }
    }

    #[no_mangle]
    pub extern "system" fn Java_io_github_hadid90_hchart_ListWidget_describe<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, symbols: JString<'a>) -> JString<'a> {
        let s = text(&mut env, &symbols);
        env.new_string(crate::widget::describe(&s)).unwrap_or_default()
    }

    #[no_mangle]
    pub extern "system" fn Java_io_github_hadid90_hchart_ListWidget_arrange<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, items: JString<'a>, mode: jni::sys::jint) -> JString<'a> {
        let s = text(&mut env, &items);
        env.new_string(crate::widget::arrange(&s, mode)).unwrap_or_default()
    }

    #[no_mangle]
    pub extern "system" fn Java_io_github_hadid90_hchart_ListWidget_quotes<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, symbols: JString<'a>) -> JString<'a> {
        let s = text(&mut env, &symbols);
        env.new_string(crate::widget::quotes(&s)).unwrap_or_default()
    }

    #[no_mangle]
    pub extern "system" fn Java_io_github_hadid90_hchart_ListWidget_logos<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, symbols: JString<'a>, dir: JString<'a>) -> jni::sys::jboolean {
        let (s, dir) = (text(&mut env, &symbols), text(&mut env, &dir));
        crate::widget::logos(&s, &dir) as jni::sys::jboolean
    }

    /// Called by MainActivity.java with the picked file's text, or with a message for the user.
    #[no_mangle]
    pub extern "system" fn Java_io_github_hadid90_hchart_MainActivity_reply(mut env: JNIEnv, _: JClass, file: jni::sys::jboolean, text: JString) {
        let Ok(text) = env.get_string(&text).map(String::from) else { return };
        if let Some((tx, ctx)) = REPLY.lock().unwrap().as_ref() {
            let _ = tx.send(if file != 0 { Msg::Import(Ok(text)) } else { Msg::Note(text) });
            ctx.request_repaint();
        }
    }
}

pub use imp::*;
