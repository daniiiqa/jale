//! Dónde sale el menú: lo dice la forma de uso de discada (barra, anillos,
//! mesa…), no el look. `Uso.sh` escribe `~/.config/jale/uso.json`
//! (`{"donde": "abajo"}`); `JALE_DONDE` lo cambia para una sola vez.
//!
//!   centro   en medio de la pantalla (lo de siempre)
//!   arriba   arriba, centrado (respeta la barra)
//!   abajo    abajo, centrado, como un cajón
//!   cursor   donde está el mouse (sin salirse de la pantalla)

use smithay_client_toolkit::shell::wlr_layer::{Anchor, LayerSurface};
use std::process::Command;

/// lo que se separa de la orilla de la pantalla
const ORILLA: i32 = 18;

#[derive(Clone, Copy, Debug)]
pub enum Donde {
    Centro,
    Arriba,
    Abajo,
    /// el mouse y el tamaño del monitor (lógicos, en el monitor)
    Cursor((f32, f32), (f32, f32)),
}

fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

fn hypr(que: &str) -> Option<serde_json::Value> {
    let o = Command::new("hyprctl").args([que, "-j"]).output().ok()?;
    serde_json::from_slice(&o.stdout).ok()
}

/// El mouse respecto al monitor donde está, y el tamaño de ese monitor.
fn cursor() -> Option<Donde> {
    let c = hypr("cursorpos")?;
    let (x, y) = (c["x"].as_f64()? as f32, c["y"].as_f64()? as f32);
    let mons = hypr("monitors")?;
    let m = mons.as_array()?.iter().find(|m| {
        let (mx, my) = (m["x"].as_f64().unwrap_or(0.0) as f32, m["y"].as_f64().unwrap_or(0.0) as f32);
        let sc = m["scale"].as_f64().unwrap_or(1.0) as f32;
        let (mw, mh) = (m["width"].as_f64().unwrap_or(0.0) as f32 / sc, m["height"].as_f64().unwrap_or(0.0) as f32 / sc);
        x >= mx && y >= my && x < mx + mw && y < my + mh
    })?;
    let sc = m["scale"].as_f64().unwrap_or(1.0) as f32;
    let (mx, my) = (m["x"].as_f64()? as f32, m["y"].as_f64()? as f32);
    Some(Donde::Cursor((x - mx, y - my), (m["width"].as_f64()? as f32 / sc, m["height"].as_f64()? as f32 / sc)))
}

pub fn leer() -> Donde {
    let v = std::env::var("JALE_DONDE").ok().or_else(|| {
        let t = std::fs::read_to_string(format!("{}/.config/jale/uso.json", home())).ok()?;
        serde_json::from_str::<serde_json::Value>(&t).ok()?["donde"].as_str().map(String::from)
    });
    match v.as_deref() {
        Some("arriba") => Donde::Arriba,
        Some("abajo") => Donde::Abajo,
        Some("cursor") => cursor().unwrap_or(Donde::Centro),
        _ => Donde::Centro,
    }
}

/// Pone la superficie en su lugar, para un menú de `w`×`h`.
pub fn pon(layer: &LayerSurface, donde: Donde, (w, h): (u32, u32)) {
    match donde {
        Donde::Centro => layer.set_anchor(Anchor::empty()),
        Donde::Arriba => {
            layer.set_anchor(Anchor::TOP);
            layer.set_margin(ORILLA, 0, 0, 0);
        }
        Donde::Abajo => {
            layer.set_anchor(Anchor::BOTTOM);
            layer.set_margin(0, 0, ORILLA, 0);
        }
        Donde::Cursor((cx, cy), (mw, mh)) => {
            // centrado en el mouse, sin salirse
            let (w, h) = (w as f32, h as f32);
            let o = ORILLA as f32;
            let x = (cx - w / 2.0).clamp(o, (mw - w - o).max(o));
            let y = (cy - h / 2.0).clamp(o, (mh - h - o).max(o));
            layer.set_anchor(Anchor::TOP | Anchor::LEFT);
            layer.set_margin(y.round() as i32, 0, 0, x.round() as i32);
        }
    }
}
