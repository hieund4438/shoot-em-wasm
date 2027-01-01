//! Small helpers for browser features that differ between browsers or lack typed bindings.

use js_sys::{Array, Function, Promise, Reflect};
use leptos::prelude::{document, window};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;

/// Property `key`, or `undefined` when it or its owner does not exist.
pub fn get(target: &JsValue, key: &str) -> JsValue {
    Reflect::get(target, &key.into()).unwrap_or(JsValue::UNDEFINED)
}

/// A numeric property, keeping the fraction that the typed bindings drop.
pub fn num(target: &JsValue, key: &str) -> Option<f64> {
    get(target, key).as_f64()
}

/// Call a method that may be missing; `Err` covers both that and an exception.
pub fn call(target: &JsValue, method: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let f: Function = get(target, method).dyn_into()?;
    f.apply(target, &args.iter().collect::<Array>())
}

/// Await a promise, or pass a plain value through.
pub async fn settle(value: JsValue) -> Result<JsValue, JsValue> {
    JsFuture::from(Promise::resolve(&value)).await
}

/// Let a promise run without anyone waiting for it, so that a refusal is not reported as an error.
pub fn ignore(value: Result<JsValue, JsValue>) {
    if let Ok(v) = value {
        wasm_bindgen_futures::spawn_local(async move {
            let _ = settle(v).await;
        });
    }
}

/// Listen for as long as the page lives.
pub fn listen(target: &JsValue, event: &str, f: impl FnMut(web_sys::Event) + 'static) {
    let f = Closure::<dyn FnMut(web_sys::Event)>::new(f);
    let _ = target.unchecked_ref::<web_sys::EventTarget>().add_event_listener_with_callback(event, f.as_ref().unchecked_ref());
    f.forget();
}

pub fn now() -> f64 {
    window().performance().map_or(0.0, |p| p.now())
}

pub fn vibrate(ms: u32) {
    let _ = call(&window().navigator(), "vibrate", &[ms.into()]);
}

/// Play a one-off animation on the element `id`; `frames` is JSON.
pub fn animate(id: &str, frames: &str, ms: f64) {
    if let (Some(e), Ok(frames)) = (document().get_element_by_id(id), js_sys::JSON::parse(frames)) {
        let _ = call(&e, "animate", &[frames, ms.into()]);
    }
}
