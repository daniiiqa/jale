//! El arranque de los menús, primo del de la ficha de cacha: al abrir, el marco
//! se traza desde su esquina y los renglones se escriben en cascada con un
//! bloque al frente. Es corto (los menús se abren a cada rato) y cualquier
//! tecla o clic lo completa. Solo en los looks retro; los demás abren como siempre.
//! El mismo archivo va en jale y en machaca.

use disco::look::Look;
use ratatui::buffer::Buffer;

/// Todo, en milisegundos.
pub const DURA: u64 = 500;
const MARCO: u64 = 310; // lo que tarda el marco en cerrarse
const TEXTO: u64 = 60; // cuándo empieza el primer renglón
const TECLEO: u64 = 155; // lo que tarda cada renglón
const CASCADA: u64 = DURA - TEXTO - TECLEO; // del primer renglón al último

/// Los looks que abren así.
const LOOKS: [&str; 2] = ["retro", "retro-glass"];

/// ¿Le toca al look de ahora? (LookSwitch.sh lo apunta en looks/.current)
pub fn toca() -> bool {
    let cfg = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    std::fs::read_to_string(cfg.join("hypr/looks/.current")).is_ok_and(|l| LOOKS.contains(&l.trim()))
}

fn avance(ms: u64, desde: u64, dura: u64) -> f32 {
    (ms.saturating_sub(desde) as f32 / dura as f32).min(1.0)
}

/// Cuándo empieza el renglón `y` de un panel de `h`.
fn turno(y: u16, h: u16) -> u64 {
    TEXTO + CASCADA * u64::from(y) / u64::from(h.max(2) - 1)
}

/// ¿Ya se escribió hasta la celda (x, y)? Para los íconos y las fotos, que
/// van encima de las celdas.
pub fn llego((x, y): (u16, u16), (w, h): (u16, u16), ms: u64) -> bool {
    ms >= turno(y, h) && avance(ms, turno(y, h), TECLEO) * f32::from(w) >= f32::from(x)
}

/// Deja en `buf` (el panel ya completo) lo que se ve a los `ms`. Lo que falta
/// queda en blanco y con la letra del color del fondo.
pub fn cuadro(buf: &mut Buffer, look: &Look, ms: u64) {
    let a = buf.area;
    if ms >= DURA || a.width < 3 || a.height < 3 {
        return;
    }
    let base = look.theme.base;
    // las dos puntas del marco salen de arriba a la izquierda y se encuentran
    // abajo a la derecha; un renglón mide como dos columnas
    let punta = avance(ms, 0, MARCO) * f32::from(a.width - 1 + 2 * (a.height - 1));
    for y in 0..a.height {
        let empieza = turno(y, a.height);
        let tecleo = avance(ms, empieza, TECLEO);
        // hasta dónde hay algo escrito
        let fin = (1..a.width - 1).rev().find(|&x| buf[(a.x + x, a.y + y)].symbol() != " " || buf[(a.x + x, a.y + y)].bg != base);
        let cabeza = fin.map(|f| 1 + (tecleo * f32::from(f)) as u16);
        for x in 0..a.width {
            let orilla = x == 0 || y == 0 || x == a.width - 1 || y == a.height - 1;
            let se_ve = if orilla { f32::from(x + 2 * y) <= punta } else { ms >= empieza && (tecleo >= 1.0 || cabeza.is_some_and(|c| x < c)) };
            if se_ve {
                continue;
            }
            let c = &mut buf[(a.x + x, a.y + y)];
            c.reset();
            c.set_bg(base);
            if !orilla && ms >= empieza && cabeza == Some(x) {
                c.set_symbol("█").set_fg(look.theme.fg);
            } else {
                c.set_fg(base);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;
    use ratatui::style::Style;
    use ratatui::widgets::Widget;

    fn panel(look: &Look) -> Buffer {
        let r = Rect::new(0, 0, 40, 12);
        let mut b = Buffer::empty(r);
        b.set_style(r, Style::new().bg(look.theme.base).fg(look.theme.fg));
        look.block(false).title(" menú ").render(r, &mut b);
        for y in 1..11 {
            b.set_string(2, y, format!("renglón {y} 日本"), Style::new());
        }
        b
    }

    #[test]
    fn de_la_pura_esquina_a_completo() {
        let look = Look::load("prueba");
        let todo = panel(&look);
        let mut b = todo.clone();
        cuadro(&mut b, &look, 0);
        assert_eq!(b.content.iter().filter(|c| c.symbol() != " ").count(), usize::from(todo[(0, 0)].symbol() != " "));
        let mut b = todo.clone();
        cuadro(&mut b, &look, DURA);
        assert_eq!(b, todo);
    }

    #[test]
    fn lo_escrito_no_se_borra() {
        let look = Look::load("prueba");
        let todo = panel(&look);
        let mut antes = 0;
        for ms in (0..=DURA).step_by(8) {
            let mut b = todo.clone();
            cuadro(&mut b, &look, ms);
            let iguales = b.content.iter().zip(&todo.content).filter(|(a, b)| a == b).count();
            assert!(iguales >= antes, "{ms} ms");
            antes = iguales;
        }
    }
}
