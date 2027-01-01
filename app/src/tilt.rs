//! Aiming by tilting the phone: swipes turn fast, tilting trims the aim.

use std::cell::{Cell, RefCell};

use js_sys::Array;
use leptos::prelude::window;
use wasm_bindgen::JsValue;

use crate::js;

/// Device-to-world rotation, by rows.
type Attitude = [[f64; 3]; 3];

/// The rotation of a `deviceorientation` reading in degrees, as the W3C spec defines it.
fn attitude(alpha: f64, beta: f64, gamma: f64) -> Attitude {
    let [(sa, ca), (sb, cb), (sg, cg)] = [alpha, beta, gamma].map(|d| d.to_radians().sin_cos());
    [
        [ca * cg - sa * sb * sg, -sa * cb, ca * sg + sa * sb * cg],
        [sa * cg + ca * sb * sg, ca * cb, sa * sg - ca * sb * cg],
        [-cb * sg, sb, cb * cg],
    ]
}

/// Turn between two readings as (left, up) in radians, for a screen rotated by `angle` degrees.
fn turn_between(a: &Attitude, b: &Attitude, angle: f64) -> (f64, f64) {
    // Small rotation a^T * b, in the phone's own axes; no gimbal lock and no compass needed.
    let m = |i: usize, j: usize| (0..3).map(|k| a[k][i] * b[k][j]).sum::<f64>();
    let (x, y) = ((m(2, 1) - m(1, 2)) / 2.0, (m(0, 2) - m(2, 0)) / 2.0);
    let (s, c) = angle.to_radians().sin_cos();
    (x * s + y * c, x * c - y * s)
}

thread_local! {
    static LAST: Cell<Option<Attitude>> = const { Cell::new(None) };
    static SEEN: Cell<bool> = const { Cell::new(false) };
    /// claude.ai's permission prompt, when the page runs there.
    static PERMISSIONS: RefCell<JsValue> = const { RefCell::new(JsValue::UNDEFINED) };
}

/// Look up what the host page offers, ahead of the tap that needs it.
pub fn prepare() {
    if let Ok(asked) = js::call(&js::get(&window(), "claude"), "use", &["permissions".into()]) {
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok(p) = js::settle(asked).await {
                PERMISSIONS.set(p);
            }
        });
    }
}

/// Ask for the sensor. Must start inside a tap, because iPhones only ask then.
pub async fn allowed() -> bool {
    LAST.set(None);
    SEEN.set(false);
    let host = PERMISSIONS.with_borrow(Clone::clone);
    if host.is_object() {
        // The viewer is asked once, and allowing it reloads the page.
        let Ok(asked) = js::call(&host, "request", &[Array::of1(&"motion".into()).into()]) else { return false };
        if js::settle(asked).await.is_err() {
            return false;
        }
    }
    let sensor = js::get(&window(), "DeviceOrientationEvent");
    if !js::get(&sensor, "requestPermission").is_function() {
        return true;
    }
    match js::call(&sensor, "requestPermission", &[]) {
        Ok(asked) => js::settle(asked).await.is_ok_and(|a| a.as_string().as_deref() != Some("denied")),
        Err(_) => false,
    }
}

/// Whether any reading has arrived since [`allowed`].
pub fn seen() -> bool {
    SEEN.get()
}

/// Turn as (left, up) in radians since the previous reading.
pub fn read(e: &web_sys::Event) -> Option<(f64, f64)> {
    let now = attitude(js::num(e, "alpha")?, js::num(e, "beta")?, js::num(e, "gamma")?);
    SEEN.set(true);
    let was = LAST.replace(Some(now))?;
    let w = window();
    let angle = js::num(&js::get(&js::get(&w, "screen"), "orientation"), "angle").or_else(|| js::num(&w, "orientation"));
    let (left, up) = turn_between(&was, &now, angle.unwrap_or(0.0));
    let size = left.hypot(up);
    // A larger jump comes from the sensor, not from a hand; hand tremor fades out.
    (size <= 0.4).then(|| {
        let k = (size / 0.0015).min(1.0);
        (left * k, up * k)
    })
}
