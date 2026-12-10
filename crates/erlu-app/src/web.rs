use crate::app::{ErluApp, SharedEngine};
use eframe::egui;
use erlu_core::*;
use serde_json::{Value, json};
use std::{cell::RefCell, rc::Rc};
use std::sync::{Arc, Mutex};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace=erluRuntime,js_name=checkpoint)]
    fn js_checkpoint(json: &str);
    #[wasm_bindgen(js_namespace=erluRuntime,js_name=configureAI)]
    fn configure_ai(enabled: bool, origin: &str);
    #[wasm_bindgen(js_namespace=erluRuntime,js_name=loadPlugin)]
    fn js_load_plugin();
    #[wasm_bindgen(js_namespace=erluRuntime,js_name=invokePluginUI)]
    fn js_invoke_plugin(id: &str, action: &str, args: &str, context: &str);
    #[wasm_bindgen(js_namespace=erluRuntime,js_name=pluginMenus)]
    fn js_plugin_menus() -> String;
    #[wasm_bindgen(js_namespace=erluRuntime,js_name=invokeRegistered)]
    fn js_invoke_registered(name: &str, args: &str, revision: f64);
    #[wasm_bindgen(js_namespace=erluRuntime,js_name=pollResults)]
    fn js_poll_results() -> String;
    #[wasm_bindgen(js_namespace=erluRuntime,js_name=onState)]
    fn on_state(json: &str);
    #[wasm_bindgen(js_namespace=erluRuntime,js_name=setDirty)]
    fn set_dirty(dirty: bool);
    #[wasm_bindgen(js_namespace=erluRuntime,js_name=_mouseClickDuration)]
    fn mouse_click_duration() -> Option<f64>;
    #[wasm_bindgen(js_namespace=erluRuntime,js_name=_beginUiFrame)]
    fn begin_ui_frame();
    #[wasm_bindgen(js_namespace=erluRuntime,js_name=_recordUiTarget)]
    fn record_ui_target(json: &str);
    #[wasm_bindgen(js_namespace=erluRuntime,js_name=_languageState)]
    pub fn language_state(language: &str) -> i32;
    #[wasm_bindgen(js_namespace=erluRuntime,js_name=_downloadLanguage)]
    pub fn download_language(language: &str, activate: bool);
    #[wasm_bindgen(js_namespace=erluRuntime,js_name=ensureDocumentFonts)]
    fn document_fonts() -> js_sys::Promise;
}
#[derive(Default)]
pub struct WebEvents {
    last_state: String,
    click_duration_limit: Option<f64>,
    pub context: Option<egui::Context>,
}
pub async fn ensure_document_fonts() -> std::result::Result<u64, String> {
    let revision = wasm_bindgen_futures::JsFuture::from(document_fonts())
        .await
        .map_err(|error| {
            error.as_string()
                .or_else(|| js_sys::Reflect::get(&error, &"message".into()).ok()?.as_string())
                .unwrap_or_else(|| "Could not download the required fonts".into())
        })?;
    u64::try_from(js_sys::BigInt::from(revision)).map_err(|_| "Invalid document revision".into())
}
impl WebEvents {
    pub fn adjust_mouse_click_duration(&mut self, ctx: &egui::Context) {
        let duration = mouse_click_duration();
        self.restore_click_duration(ctx);
        if let Some(duration) = duration {
            ctx.options_mut(|options| {
                let limit = &mut options.input_options.max_click_duration;
                // egui measures the time between passes. Keep its click candidate
                // alive until pointerup, then classify the hold using DOM timestamps.
                // egui still handles hit testing, movement and drag distances.
                self.click_duration_limit = Some(*limit);
                *limit = if duration <= *limit {
                    f64::INFINITY
                } else {
                    f64::NEG_INFINITY
                };
            });
        }
    }

    pub fn restore_click_duration(&mut self, ctx: &egui::Context) {
        if let Some(limit) = self.click_duration_limit.take() {
            ctx.options_mut(|options| options.input_options.max_click_duration = limit);
        }
    }

    pub fn revoke(&self) {
        configure_ai(false, "");
    }
}
pub fn ui_frame() {
    begin_ui_frame();
}
pub fn ui_target(id: &str, response: &eframe::egui::Response, value: Option<&str>) {
    let zoom = response.ctx.zoom_factor();
    let rect = response.rect;
    record_ui_target(&json!({"id":id,"x":rect.min.x*zoom,"y":rect.min.y*zoom,
        "width":rect.width()*zoom,"height":rect.height()*zoom,"enabled":response.enabled(),"value":value}).to_string());
}
pub fn load_plugin() {
    js_load_plugin();
}
pub fn invoke_plugin(id: &str, action: &str, args: Value, state: &Engine) {
    js_invoke_plugin(id,action,&args.to_string(),&json!({"api_version":1,"document":state.document,"view":state.view,"revision":state.revision}).to_string());
}
pub fn plugin_menus() -> Vec<crate::app::PluginMenu> {
    serde_json::from_str(&js_plugin_menus()).unwrap_or_default()
}
pub fn invoke_registered(name: &str, args: Value, revision: u64) {
    js_invoke_registered(name, &args.to_string(), revision as f64);
}
pub fn checkpoint(state: &Engine) {
    js_checkpoint(&state.recovery_json());
}
pub fn pump(app: &mut ErluApp, _ctx: &eframe::egui::Context) {
    configure_ai(app.ai_enabled, &app.ai_origin);
    if let Ok(results) = serde_json::from_str::<Vec<Value>>(&js_poll_results()) {
        for result in results {
            app.show_plugin_result(result);
        }
    }
    let state = app.shared.lock().unwrap();
    set_dirty(state.dirty());
    let summary =
        json!({"revision":state.revision,"dirty":state.dirty(),"view":state.view}).to_string();
    drop(state);
    if summary != app.web_events.last_state {
        app.web_events.last_state = summary.clone();
        on_state(&summary);
    }
}
pub fn download(name: &str, bytes: &[u8], mime: &str) -> std::result::Result<(), JsValue> {
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(mime);
    let data = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::new();
    parts.push(&data.buffer());
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)?;
    let document = web_sys::window().unwrap().document().unwrap();
    let a = document
        .create_element("a")?
        .dyn_into::<web_sys::HtmlAnchorElement>()?;
    a.set_href(&url);
    a.set_download(name.rsplit(['/', '\\']).next().unwrap_or(name));
    document.body().unwrap().append_child(&a)?;
    a.click();
    a.remove();
    let revoke = Closure::once_into_js(move || {
        let _ = web_sys::Url::revoke_object_url(&url);
    });
    web_sys::window()
        .unwrap()
        .set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 30000)?;
    Ok(())
}

#[wasm_bindgen]
pub struct WebHandle {
    runner: eframe::WebRunner,
    shared: SharedEngine,
    context: Rc<RefCell<Option<egui::Context>>>,
}
#[wasm_bindgen]
impl WebHandle {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            runner: eframe::WebRunner::new(),
            shared: Arc::new(Mutex::new(Engine::default())),
            context: Default::default(),
        }
    }
    pub async fn start(
        &self,
        canvas: web_sys::HtmlCanvasElement,
    ) -> std::result::Result<(), JsValue> {
        let shared = self.shared.clone();
        let context = self.context.clone();
        self.runner
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(move |cc| {
                    *context.borrow_mut() = Some(cc.egui_ctx.clone());
                    let mut app = ErluApp::new(cc, shared, true);
                    app.web_events.context = Some(cc.egui_ctx.clone());
                    Ok(Box::new(app))
                }),
            )
            .await
    }
    pub fn repaint(&self) {
        if let Some(context) = self.context.borrow().as_ref() {
            context.request_repaint();
        }
    }
    pub fn install_catalog(&self, language: &str, json: &str) -> bool {
        localization::install_catalog(language, json)
    }
    pub fn install_font(&self, name: &str, bytes: Vec<u8>) -> bool {
        if !render::install_font(name, bytes) {
            return false;
        }
        if let Some(context) = self.context.borrow().as_ref() {
            use egui::{FontInsert, FontPriority, InsertFontFamily};
            context.add_font(FontInsert {
                name: name.into(),
                data: egui::FontData::from_static(render::fallback_font(name).unwrap()),
                families: [egui::FontFamily::Proportional, egui::FontFamily::Monospace]
                    .into_iter()
                    .map(|family| InsertFontFamily {
                        family,
                        priority: FontPriority::Lowest,
                    })
                    .collect(),
            });
            context.request_repaint();
        }
        true
    }
    pub fn translate(&self, text: &str) -> String {
        localization::translate(&self.shared.lock().unwrap().view.language, text)
    }
    pub fn actions(&self) -> String {
        let mut specs = action_specs();
        specs.extend(host_action_specs());
        serde_json::to_string(&specs).unwrap()
    }
    pub fn document_revision(&self) -> u64 {
        self.shared.lock().unwrap().revision
    }
    pub fn call(&self, name: &str, args: &str, expected: Option<u64>) -> String {
        let result = serde_json::from_str(args)
            .map_err(|e| error("invalid_arguments", e.to_string()))
            .and_then(|args| self.shared.lock().unwrap().call(name, args, expected));
        match result {
            Ok(r) => json!({"ok":true,"response":r}).to_string(),
            Err(e) => json!({"ok":false,"error":e}).to_string(),
        }
    }
    pub fn plugin_apply(&self, commands: &str, expected: u64) -> String {
        let result = serde_json::from_str::<Vec<Command>>(commands)
            .map_err(|e| error("plugin_output", e.to_string()))
            .and_then(|commands| {
                self.shared
                    .lock()
                    .unwrap()
                    .dispatch(Command::Transaction { commands }, Some(expected))
            });
        match result {
            Ok(r) => json!({"ok":true,"response":r}).to_string(),
            Err(e) => json!({"ok":false,"error":e}).to_string(),
        }
    }
    pub fn restore(&self, json: &str) -> String {
        let mut state = self.shared.lock().unwrap();
        match state.restore_recovery(json) {
            Ok(()) => json!({"ok":true}).to_string(),
            Err(e) => json!({"ok":false,"error":e}).to_string(),
        }
    }
}
