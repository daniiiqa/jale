//! La ayuda (`?`, o F1 donde se escribe) y el contador de las listas: iguales
//! en todas las apps de discada. Este archivo es el mismo en cada una; solo
//! cambian los pedazos que esa app no usa.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use smithay_client_toolkit::seat::keyboard::Keysym;
use std::cell::Cell;

/// (la tecla, lo que hace)
pub type Keys = [(String, String)];

/// La tabla de una app, (tecla, español, inglés), en su idioma; la tecla puede
/// ir en los dos: «ratón|mouse».
pub fn rows(keys: &[(&str, &str, &str)], es: bool) -> Vec<(String, String)> {
    let word = |k: &str| match k.split_once('|') {
        Some((a, b)) => if es { a } else { b }.to_string(),
        None => k.to_string(),
    };
    keys.iter().map(|(k, a, b)| (word(k), if es { a } else { b }.to_string())).collect()
}

fn wrap(s: &str, w: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in s.split(' ') {
        let last = out.last_mut().expect("siempre hay un renglón");
        let n = last.chars().count();
        if n > 0 && n + 1 + word.chars().count() > w {
            out.push(word.to_string());
        } else {
            if n > 0 {
                last.push(' ');
            }
            last.push_str(word);
        }
    }
    out
}

/// El ancho de la columna de las teclas, y los renglones: lo que no cabe en
/// `w` sigue abajo, alineado.
fn lines(keys: &Keys, w: u16) -> (usize, Vec<(&str, String)>) {
    let kw = keys.iter().map(|k| k.0.chars().count()).max().unwrap_or(0);
    let room = (w as usize).saturating_sub(kw + 2).max(8);
    let rows = keys.iter().flat_map(|(k, d)| wrap(d, room).into_iter().enumerate().map(move |(i, l)| (if i == 0 { k.as_str() } else { "" }, l)));
    (kw, rows.collect())
}

/// Lo que ocupa la tabla, si hay `w` × `h` para ella.
pub fn fit(keys: &Keys, w: u16, h: u16) -> (u16, u16) {
    let (kw, _) = lines(keys, w);
    let dw = keys.iter().map(|k| k.1.chars().count()).max().unwrap_or(0);
    let w = w.min((kw + 2 + dw) as u16);
    (w, h.min(lines(keys, w).1.len() as u16))
}

/// Los colores: la tecla y lo que hace.
#[derive(Clone, Copy)]
pub struct Ink {
    pub key: Style,
    pub text: Style,
}

#[derive(Default)]
pub struct Help {
    pub open: bool,
    top: Cell<usize>,
    /// hasta dónde se puede recorrer (0: cabe entera) y cuánto se ve, del
    /// último dibujo
    max: Cell<usize>,
    page: Cell<usize>,
}

impl Help {
    pub fn show(&mut self) {
        self.open = true;
        self.top.set(0);
    }

    fn by(&self, d: isize) {
        self.top.set(self.top.get().saturating_add_signed(d).min(self.max.get()));
    }

    /// Una tecla con la ayuda abierta: si no cabe, las de moverse la
    /// recorren (`d`); cualquier otra la cierra.
    fn press(&mut self, d: Option<isize>) {
        match d {
            Some(d) if self.max.get() > 0 => self.by(d),
            _ => self.open = false,
        }
    }

    /// Las teclas en `r`. Regresa hasta cuál se ve y cuántos renglones son.
    pub fn paint(&self, buf: &mut Buffer, r: Rect, keys: &Keys, ink: Ink) -> (usize, usize) {
        let (kw, rows) = lines(keys, r.width);
        let h = r.height as usize;
        self.page.set(h.max(1));
        self.max.set(rows.len().saturating_sub(h));
        let top = self.top.get().min(self.max.get());
        self.top.set(top);
        for (i, (k, d)) in rows.iter().skip(top).take(h).enumerate() {
            let y = r.y + i as u16;
            buf.set_stringn(r.x, y, format!("{k:<kw$}"), r.width as usize, ink.key);
            let x = r.x + kw as u16 + 2;
            buf.set_stringn(x, y, d, r.right().saturating_sub(x) as usize, ink.text);
        }
        ((top + h).min(rows.len()), rows.len())
    }

    pub fn sym(&mut self, k: Keysym) {
        // soltar o apretar Shift no es una tecla
        if k.is_modifier_key() {
            return;
        }
        let page = self.page.get() as isize;
        self.press(match k {
            Keysym::Down | Keysym::j => Some(1),
            Keysym::Up | Keysym::k => Some(-1),
            Keysym::Page_Down => Some(page),
            Keysym::Page_Up => Some(-page),
            Keysym::Home | Keysym::g => Some(isize::MIN),
            Keysym::End | Keysym::G => Some(isize::MAX),
            _ => None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn se_parte_se_recorre_y_se_cierra() {
        let keys = rows(&[("a", "uno dos tres cuatro", ""), ("bb", "cinco", "")], true);
        assert_eq!(fit(&keys, 80, 40), (23, 2));
        // angosta: «uno dos» / «tres» / «cuatro» / «cinco»
        assert_eq!(fit(&keys, 12, 40), (12, 4));
        let ink = Ink { key: Style::new(), text: Style::new() };
        let r = Rect::new(0, 0, 12, 2);
        let mut buf = Buffer::empty(r);
        let mut h = Help::default();
        h.show();
        assert_eq!(h.paint(&mut buf, r, &keys, ink), (2, 4));
        h.press(Some(isize::MAX));
        assert_eq!(h.paint(&mut buf, r, &keys, ink), (4, 4));
        assert!(h.open && buf[(4, 1)].symbol() == "c");
        h.press(None);
        assert!(!h.open);
        // si cabe entera, cualquier tecla la cierra
        h.show();
        let r = Rect::new(0, 0, 12, 4);
        h.paint(&mut Buffer::empty(r), r, &keys, ink);
        h.press(Some(1));
        assert!(!h.open);
    }
}
