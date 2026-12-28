//! jale como TUI, la identidad de discada: el menú en celdas, como rola, vato o
//! machaca, que disco pinta con el estilo del look (bordes ╭─╮ ┌─┐ ═ ━ o
//! ninguno, cómo se marca lo elegido, mayúsculas, la fuente de kitty y sus
//! colores). Del .rasi de cada menú solo se toma la forma: el ancho de la
//! ventana, los renglones, las columnas, si lleva íconos y si tiene lista.
//!
//!   ╭─ prompt ───────────────────── 12/140 ╮
//!   │ › lo que escribes█                   │
//!   ├──────────────────────────────────────┤
//!   │ el mensaje (-mesg)                   │
//!   │▌ firefox          navegador          │
//!   │  kitty            terminal           │
//!   ╰──────────────────────────────────────╯
//!
//! Con fotos (los wallpapers) es una cuadrícula de tarjetas con su nombre.

use crate::arranque;
use crate::rasi::{self, Theme};
use crate::help;
use crate::thumbs;
use crate::view::{Laid, Rect, State, View};
use disco::icon::Icons;
use disco::look::Look;
use disco::paint::Painter;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect as Cells;
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::widgets::Widget;
use std::collections::HashMap;
use std::path::Path;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

/// Con qué se dibuja: el theme de rofi tal cual, o como TUI (lo normal).
pub enum Pinta {
    Rasi(Box<View>),
    Tui(Box<Tui>),
}

impl Pinta {
    pub fn new(config: &Path, extra: Option<&str>, apps: bool) -> Pinta {
        // JALE_ESTILO=rasi: como antes, con el theme de rofi del look
        if std::env::var("JALE_ESTILO").is_ok_and(|v| v == "rasi") {
            Pinta::Rasi(Box::new(View::new(config, extra, apps)))
        } else {
            Pinta::Tui(Box::new(Tui::new(config, extra, apps)))
        }
    }

    pub fn theme(&self) -> &Theme {
        match self {
            Pinta::Rasi(v) => &v.theme,
            Pinta::Tui(t) => &t.theme,
        }
    }

    pub fn tui(&self) -> bool {
        matches!(self, Pinta::Tui(_))
    }

    pub fn put_thumb(&mut self, name: String, pix: Option<Pixmap>) {
        match self {
            Pinta::Rasi(v) => v.put_thumb(name, pix),
            Pinta::Tui(t) => {
                t.thumbs.insert(name, pix);
            }
        }
    }

    pub fn layout(&mut self, st: &State, mon_w: f32, pix: Option<&mut Pixmap>, s: f32) -> Laid {
        match self {
            Pinta::Rasi(v) => v.layout(st, mon_w, pix, s),
            Pinta::Tui(t) => t.layout(st, mon_w, pix, s),
        }
    }
}

pub struct Tui {
    pub theme: Theme,
    look: Look,
    painter: Painter,
    icons: Icons,
    thumbs: HashMap<String, Option<Pixmap>>,
    show_icons: bool,
    es: bool,
    /// lo que pide el .rasi: ancho (px, o % del monitor), renglones, columnas
    ancho: (f32, bool),
    lines: usize,
    columns: usize,
    lista: bool,
    placeholder: String,
}

const W_MIN: u16 = 34;

const KEYS: &[(&str, &str, &str)] = &[
    ("escribir|type", "filtrar la lista", "filter the list"),
    ("↑ ↓  tab", "elegir (en las fotos, también ← →)", "pick (with photos, ← → too)"),
    ("re av pág|pgup pgdn", "lo que se ve · inicio y fin, a los extremos", "what shows · home and end, to the ends"),
    ("enter", "abrir lo elegido (o clic)", "open what's picked (or click)"),
    ("shift+enter", "mandar lo escrito tal cual", "send what you typed as is"),
    ("ctrl+u", "borrar lo escrito · ctrl+w, la última palabra", "clear what you typed · ctrl+w, the last word"),
    ("F1", "esta ayuda", "this help"),
    ("esc", "cerrar (o clic derecho)", "close (or right click)"),
];

impl Tui {
    pub fn new(config: &Path, extra: Option<&str>, apps: bool) -> Tui {
        let mut theme = Theme::load(config);
        if let Some(e) = extra {
            theme.add(e);
        }
        let show_icons = theme.config("show-icons").map_or(apps, |v| rasi::boolean(&v));
        let get = |path: &[&str], prop: &str| theme.get(path, None, prop);
        let ancho = match get(&["window"], "width") {
            Some(v) if v.trim().ends_with('%') => (v.trim().trim_end_matches('%').trim().parse().unwrap_or(50.0), true),
            Some(v) => (rasi::dist(&v, 13.0, 1920.0), false),
            None => (560.0, false),
        };
        let lines = get(&["window", "mainbox", "listview"], "lines").and_then(|v| v.trim().parse().ok()).unwrap_or(10usize).clamp(1, 40);
        let columns = get(&["window", "mainbox", "listview"], "columns").and_then(|v| v.trim().parse().ok()).unwrap_or(1usize).clamp(1, 12);
        let lista = get(&["window", "mainbox"], "children").is_none_or(|c| c.contains("listview") || c.contains("listbox"));
        let placeholder = get(&["window", "mainbox", "inputbar", "entry"], "placeholder").map(|p| rasi::string(&p)).unwrap_or_default();
        Tui {
            theme,
            look: Look::load("jale"),
            painter: Painter::new(),
            icons: Icons::new(),
            thumbs: HashMap::new(),
            show_icons,
            es: crate::apps::lang().is_some_and(|l| l.starts_with("es")),
            ancho,
            lines,
            columns,
            lista,
            placeholder: if placeholder == "Search" { String::new() } else { placeholder },
        }
    }

    fn celda(&self) -> (f32, f32) {
        let (a, b) = self.painter.size(100, 100);
        (a as f32 / 100.0, b as f32 / 100.0)
    }

    pub fn layout(&mut self, st: &State, mon_w: f32, pix: Option<&mut Pixmap>, s: f32) -> Laid {
        let (cw, ch) = self.celda();
        let px = if self.ancho.1 { mon_w * self.ancho.0 / 100.0 } else { self.ancho.0 };
        let max_cols = ((mon_w - 40.0) / cw).max(W_MIN as f32) as u16;
        let w = ((px / cw).round() as u16).clamp(W_MIN, max_cols);

        // ¿cuadrícula de fotos? (los wallpapers: casi todos traen una foto)
        let fotos = self.show_icons && st.items.iter().take(8).filter(|it| it.icon.as_deref().is_some_and(thumbs::is_photo)).count() * 2 > st.items.len().min(8);
        let cols = if fotos { self.columns.max(2) } else { self.columns };
        let lines = st.lines.unwrap_or(self.lines);
        let (tile_w, img_h) = if fotos {
            let tw = (w - 4 - (cols as u16 - 1)) / cols as u16;
            let ih = ((tw as f32 * cw * 9.0 / 16.0) / ch).round().clamp(3.0, 10.0) as u16;
            (tw, ih)
        } else {
            (0, 0)
        };
        let mesg: Vec<String> = st.mesg.map(|m| m.lines().take(4).map(str::to_string).collect()).unwrap_or_default();
        let alto_lista = if !self.lista {
            0
        } else if fotos {
            lines as u16 * (img_h + 2)
        } else {
            lines as u16
        };
        // borde, entrada, línea, mensaje, lista, borde
        let cuerpo = mesg.len() as u16 + alto_lista + u16::from(!self.lista);
        // la ayuda va en lugar del mensaje y la lista; si no cabe, crece
        let teclas = if st.help.open { help::rows(KEYS, self.es) } else { Vec::new() };
        let cuerpo = cuerpo.max(help::fit(&teclas, w - 4, 40).1);
        let h = 1 + 1 + 1 + cuerpo + 1;
        let (lw, lh) = self.painter.size(w, h);
        let mut laid = Laid { w: lw as f32, h: lh as f32, hits: Vec::new(), columns: cols, lines };
        let Some(pix) = pix else { return laid };

        let t = self.look.theme;
        let area = Cells::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        buf.set_style(area, Style::new().bg(t.base).fg(t.fg));
        let total = st.matches.len();
        let mut bloque = self.look.block(false);
        if st.help.open {
            bloque = bloque.title(format!(" {} ", self.look.tx(if self.es { "teclas" } else { "keys" })).fg(t.accent).add_modifier(Modifier::BOLD));
        } else if !st.prompt.is_empty() {
            bloque = bloque.title(format!(" {} ", self.look.tx(st.prompt)).fg(t.accent).add_modifier(Modifier::BOLD));
        }
        if self.lista && !st.help.open {
            bloque = bloque.title(ratatui::text::Line::from(format!(" {}/{} ", if total == 0 { 0 } else { st.sel + 1 }, total).fg(t.muted)).right_aligned());
        }
        if let Some(m) = st.mode {
            bloque = bloque.title_bottom(format!(" {} ", self.look.tx(m)).fg(t.muted));
        }
        let aviso = match (st.help.open, self.es) {
            (true, true) => "esc cerrar",
            (true, false) => "esc close",
            (false, true) => "F1 ayuda",
            (false, false) => "F1 help",
        };
        bloque = bloque.title_bottom(ratatui::text::Line::from(format!(" {aviso} ").fg(t.muted)).right_aligned());
        bloque.render(area, &mut buf);

        // la entrada
        let y_in = 1;
        put(&mut buf, 2, y_in, "›", Style::new().fg(t.primary).add_modifier(Modifier::BOLD));
        let max_q = (w - 6) as usize;
        let q: String = {
            let n = st.query.chars().count();
            st.query.chars().skip(n.saturating_sub(max_q)).collect()
        };
        let nx = if q.is_empty() && !self.placeholder.is_empty() {
            // el texto de ejemplo, después del cursor (que no le tape la primera letra)
            put(&mut buf, 5, y_in, &trunc(&self.placeholder, max_q - 1), Style::new().fg(t.muted));
            4
        } else {
            put(&mut buf, 4, y_in, &q, Style::new().fg(t.fg))
        };
        if st.cursor_on {
            put(&mut buf, nx, y_in, " ", Style::new().bg(t.primary));
        }
        linea(&mut buf, &self.look, 2);

        let mut y = 3;
        if st.help.open {
            let ink = help::Ink { key: Style::new().fg(t.primary).add_modifier(Modifier::BOLD), text: Style::new().fg(t.fg) };
            st.help.paint(&mut buf, Cells::new(2, y, w - 4, cuerpo), &teclas, ink);
            pintar(&mut self.painter, pix, &buf, &self.look, (cw * s, ch * s), s);
            return laid;
        }
        for m in &mesg {
            put(&mut buf, 2, y, &trunc(m, (w - 4) as usize), Style::new().fg(t.muted));
            y += 1;
        }

        let (sel_st, marca) = self.look.sel(true);
        let mut fotos_a_pintar: Vec<(Cells, String)> = Vec::new();
        let mut iconos: Vec<(Cells, String)> = Vec::new();
        if self.lista {
            let first = st.top * cols;
            if fotos {
                for (k, &i) in st.matches.iter().enumerate().skip(first).take(lines * cols) {
                    let it = &st.items[i];
                    let (c, r) = ((k - first) % cols, (k - first) / cols);
                    let x = 2 + c as u16 * (tile_w + 1);
                    let yy = y + r as u16 * (img_h + 2);
                    let caja = Cells::new(x, yy, tile_w, img_h + 2);
                    let elegido = k == st.sel;
                    let nombre = trunc(&it.text, tile_w.saturating_sub(4) as usize);
                    let nst = if elegido { Style::new().fg(t.primary).add_modifier(Modifier::BOLD) } else { Style::new().fg(t.muted) };
                    self.look.block(elegido).title_bottom(ratatui::text::Line::styled(format!(" {nombre} "), nst).centered()).render(caja, &mut buf);
                    if let Some(icon) = &it.icon {
                        fotos_a_pintar.push((Cells::new(x + 1, yy + 1, tile_w - 2, img_h), icon.clone()));
                    }
                    laid.hits.push((cells_px(caja, cw, ch), k));
                }
            } else {
                let col_w = (w - 2 - (cols as u16 - 1)) / cols as u16;
                let icono = self.show_icons && st.items.iter().any(|it| it.icon.is_some());
                for (k, &i) in st.matches.iter().enumerate().skip(first).take(lines * cols) {
                    let it = &st.items[i];
                    let (c, r) = ((k - first) % cols, (k - first) / cols);
                    let x = 1 + c as u16 * (col_w + 1);
                    let yy = y + r as u16;
                    let fila = Cells::new(x, yy, col_w, 1);
                    let elegido = k == st.sel;
                    let mut st_txt = Style::new().fg(if it.urgent {
                        t.red
                    } else if it.active {
                        t.accent
                    } else {
                        t.fg
                    });
                    if elegido {
                        buf.set_style(fila, sel_st);
                        st_txt = sel_st;
                        put(&mut buf, x, yy, marca, sel_st);
                    }
                    let mut tx = x + 2;
                    if icono {
                        if let Some(name) = &it.icon {
                            iconos.push((Cells::new(tx, yy, 2, 1), name.clone()));
                        }
                        tx += 3;
                    }
                    let espacio = (x + col_w).saturating_sub(tx + 1) as usize;
                    let nx = put(&mut buf, tx, yy, &trunc(&it.text, espacio), st_txt);
                    if !it.sub.is_empty() && (nx as usize) + 3 < (x + col_w) as usize {
                        let resto = (x + col_w).saturating_sub(nx + 3) as usize;
                        put(&mut buf, nx + 2, yy, &trunc(&it.sub, resto), if elegido { sel_st } else { Style::new().fg(t.muted) });
                    }
                    laid.hits.push((cells_px(fila, cw, ch), k));
                }
                if total == 0 {
                    put(&mut buf, 3, y, if st.query.is_empty() { "—" } else { "∅" }, Style::new().fg(t.muted));
                }
            }
        }

        if let Some(ms) = st.arranque {
            arranque::cuadro(&mut buf, &self.look, ms);
            iconos.retain(|(c, _)| arranque::llego((c.x, c.y), (w, h), ms));
            fotos_a_pintar.retain(|(c, _)| arranque::llego((c.x, c.y), (w, h), ms));
        }
        pintar(&mut self.painter, pix, &buf, &self.look, (cw * s, ch * s), s);
        for (c, name) in iconos {
            if let Some(icon) = self.icons.get(&name) {
                self.painter.icon(pix, &icon, c, &self.look, t.fg, false, 0.0, 0.0, s);
            }
        }
        let redondo = self.look.border_set().top_left == "╭";
        for (c, name) in fotos_a_pintar {
            if let Some(Some(img)) = self.thumbs.get(&name) {
                let r = (c.x as f32 * cw * s, c.y as f32 * ch * s, c.width as f32 * cw * s, c.height as f32 * ch * s);
                cubrir(pix, img, r, if redondo { 4.0 * s } else { 0.0 });
            }
        }
        laid
    }
}

fn cells_px(c: Cells, cw: f32, ch: f32) -> Rect {
    Rect { x: c.x as f32 * cw, y: c.y as f32 * ch, w: c.width as f32 * cw, h: c.height as f32 * ch }
}

fn trunc(s: &str, w: usize) -> String {
    let n = s.chars().count();
    if n <= w {
        s.to_string()
    } else if w == 0 {
        String::new()
    } else {
        format!("{}…", s.chars().take(w - 1).collect::<String>())
    }
}

fn put(buf: &mut Buffer, x: u16, y: u16, s: &str, st: Style) -> u16 {
    let (nx, _) = buf.set_stringn(x, y, s, buf.area.right().saturating_sub(x + 1) as usize, st);
    nx
}

/// Una línea de lado a lado, unida al borde si el look tiene.
fn linea(buf: &mut Buffer, look: &Look, y: u16) {
    let set = look.border_set();
    let w = buf.area.width;
    let st = Style::new().fg(look.theme.border);
    buf.set_string(1, y, set.horizontal_top.repeat((w - 2) as usize), st);
    if !set.vertical_left.trim().is_empty() {
        let (izq, der) = match set.vertical_left {
            "┃" => ("┣", "┫"),
            "║" => ("╠", "╣"),
            _ => ("├", "┤"),
        };
        buf.set_string(0, y, izq, st);
        buf.set_string(w - 1, y, der, st);
    }
}

/// El menú en tres pasadas, para que los fondos de color (lo elegido) sean un
/// rectángulo liso y no celdas con costuras: fondo y bordes, luego los fondos
/// de color, y encima el texto. Si el look es translúcido y Hyprland no
/// difumina, va opaco (si no, se lee lo de atrás).
fn pintar(painter: &mut Painter, pix: &mut Pixmap, buf: &Buffer, look: &Look, (cw, ch): (f32, f32), s: f32) {
    let base = look.theme.base;
    let a = buf.area;
    let caja = "─━═┄┆│┃║╭╮╰╯┌┐└┘┏┓┗┛╔╗╚╝├┤┣┫╠╣";
    let es_borde = |x: u16, y: u16| buf[(x, y)].symbol().chars().next().is_some_and(|c| caja.contains(c));
    let mut fondo = buf.clone();
    let mut texto = buf.clone();
    let mut tiras: Vec<(u16, u16, u16, Color)> = Vec::new();
    for y in 0..a.height {
        let mut x = 0;
        while x < a.width {
            let bg = buf[(x, y)].bg;
            if bg != base {
                let x0 = x;
                while x < a.width && buf[(x, y)].bg == bg {
                    texto[(x, y)].set_bg(base);
                    fondo[(x, y)].set_bg(base);
                    fondo[(x, y)].set_symbol(" ");
                    x += 1;
                }
                tiras.push((x0, y, x - x0, bg));
                continue;
            }
            // lo que el arranque todavía no traza (letra del color del fondo), nada
            // el título va sobre el borde, donde el fondo solo llega a media
            // celda: con su propio fondo completo, si no se ve lo de atrás
            if (y == 0 || y == a.height - 1) && !es_borde(x, y) && buf[(x, y)].fg != base && x > 0 && x < a.width - 1 {
                tiras.push((x, y, 1, base));
            }
            // los recuadros van con el fondo (así quedan debajo de lo demás)
            if es_borde(x, y) {
                texto[(x, y)].set_symbol(" ");
            } else {
                fondo[(x, y)].set_symbol(" ");
            }
            x += 1;
        }
    }
    let redondo = look.border_set().top_left == "╭";
    if look.alpha() < 1.0 && !blur_prendido() {
        let (x, y) = ((cw / 2.0).floor(), (ch / 2.0).floor());
        let (w, h) = ((a.width - 1) as f32 * cw, (a.height - 1) as f32 * ch);
        disco::paint::rounded(pix, x, y, w, h, if redondo { cw / 2.0 } else { 0.0 }, base, 1.0);
    }
    painter.card(pix, &fondo, look, 0.0, 0.0, s);
    for (x, y, w, c) in tiras {
        let (x0, x1) = ((x as f32 * cw).round(), ((x + w) as f32 * cw).round());
        let (y0, y1) = ((y as f32 * ch).round(), ((y + 1) as f32 * ch).round());
        disco::paint::rounded(pix, x0, y0, x1 - x0, y1 - y0, if redondo && w > 1 { 3.0 * s } else { 0.0 }, c, 1.0);
    }
    painter.cells(pix, &texto, look, 0.0, 0.0, s);
}

/// ¿Hyprland difumina lo de atrás? (cada look lo prende o lo apaga)
fn blur_prendido() -> bool {
    use std::sync::OnceLock;
    static B: OnceLock<bool> = OnceLock::new();
    *B.get_or_init(|| {
        std::process::Command::new("hyprctl")
            .args(["getoption", "decoration:blur:enabled", "-j"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .is_some_and(|s| s.contains("\"bool\": true") || s.contains("\"int\": 1"))
    })
}

/// Una foto llenando `r` sin deformarse (recortada al centro), con esquinas.
fn cubrir(dst: &mut Pixmap, src: &Pixmap, r: (f32, f32, f32, f32), radio: f32) {
    let (x, y, w, h) = r;
    let k = (w / src.width() as f32).max(h / src.height() as f32);
    let (dw, dh) = (src.width() as f32 * k, src.height() as f32 * k);
    let (ox, oy) = (x + (w - dw) / 2.0, y + (h - dh) / 2.0);
    let mut mask = tiny_skia::Mask::new(dst.width(), dst.height());
    if let Some(m) = &mut mask {
        let rr = radio.min(w / 2.0).min(h / 2.0);
        let mut pb = tiny_skia::PathBuilder::new();
        pb.move_to(x + rr, y);
        pb.line_to(x + w - rr, y);
        pb.quad_to(x + w, y, x + w, y + rr);
        pb.line_to(x + w, y + h - rr);
        pb.quad_to(x + w, y + h, x + w - rr, y + h);
        pb.line_to(x + rr, y + h);
        pb.quad_to(x, y + h, x, y + h - rr);
        pb.line_to(x, y + rr);
        pb.quad_to(x, y, x + rr, y);
        pb.close();
        if let Some(p) = pb.finish() {
            m.fill_path(&p, tiny_skia::FillRule::Winding, true, Transform::identity());
        }
    }
    let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
    dst.draw_pixmap(0, 0, src.as_ref(), &paint, Transform::from_row(k, 0.0, 0.0, k, ox, oy), mask.as_ref());
}
