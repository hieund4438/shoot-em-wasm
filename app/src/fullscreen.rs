//! Fullscreen, with the prefixed names that older phones still use.

use leptos::prelude::{document, window};
use wasm_bindgen::JsValue;

use crate::js;

pub fn active() -> bool {
    let d = document();
    ["fullscreenElement", "webkitFullscreenElement"].iter().any(|k| js::get(&d, k).is_object())
}

/// Must start inside a tap. Returns whether the page is fullscreen afterwards.
pub fn enter(touch: bool) -> impl Future<Output = bool> {
    // Ask right away: browsers refuse once the tap is over.
    let asked = (!active()).then(|| {
        let root = document().document_element().map_or(JsValue::NULL, Into::into);
        let options = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&options, &"navigationUI".into(), &"hide".into());
        js::call(&root, "requestFullscreen", &[options.into()]).or_else(|_| js::call(&root, "webkitRequestFullscreen", &[]))
    });
    async move {
        match asked {
            None => return true,
            Some(Err(_)) => return false,
            Some(Ok(promise)) => {
                if js::settle(promise).await.is_err() {
                    return false;
                }
            }
        }
        if touch {
            // Phones only, and only allowed while fullscreen; elsewhere this is refused.
            js::ignore(js::call(&js::get(&js::get(&window(), "screen"), "orientation"), "lock", &["landscape".into()]));
        }
        true
    }
}

pub fn leave() {
    let d = document();
    js::ignore(js::call(&d, "exitFullscreen", &[]).or_else(|_| js::call(&d, "webkitExitFullscreen", &[])));
}
