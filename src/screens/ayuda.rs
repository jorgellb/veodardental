//! Ayuda dentro del programa (F1 o «?»): las guías de `docs/`, los atajos de
//! teclado, la declaración responsable, la licencia y los datos de la versión.
//! Las guías van dentro del programa, así que valen sin internet y son siempre
//! las de la versión instalada.

use crate::app::App;
use crate::model::fold;
use crate::theme::*;
use egui::{RichText, Ui, vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    Guia,
    Instalar,
    Copias,
    Atajos,
    Declaracion,
    Licencia,
    Acerca,
}

impl Page {
    pub const ALL: [Page; 7] = [Page::Guia, Page::Instalar, Page::Copias, Page::Atajos, Page::Declaracion, Page::Licencia, Page::Acerca];

    pub fn label(self) -> &'static str {
        match self {
            Page::Guia => "Guía breve",
            Page::Instalar => "Instalación y red",
            Page::Copias => "Copias y restauración",
            Page::Atajos => "Atajos de teclado",
            Page::Declaracion => "Declaración responsable",
            Page::Licencia => "Licencia de uso",
            Page::Acerca => "Acerca de VeodarDental",
        }
    }

    /// El texto de la página, si es un documento.
    pub fn text(self) -> Option<&'static str> {
        match self {
            Page::Guia => Some(include_str!("../../docs/guia_breve.md")),
            Page::Instalar => Some(include_str!("../../docs/instalacion.md")),
            Page::Copias => Some(include_str!("../../docs/restauracion.md")),
            Page::Licencia => Some(include_str!("../../LICENSE")),
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct Help {
    pub open: bool,
    pub page: Page,
    pub query: String,
    /// Apartado al que se salta (su orden en la página).
    jump: Option<usize>,
}

impl Help {
    pub fn show(&mut self, page: Page) {
        *self = Help { open: true, page, query: String::new(), jump: None };
    }

    /// Abre la página en uno de sus apartados.
    pub fn show_at(&mut self, page: Page, heading: usize) {
        self.show(page);
        self.jump = Some(heading);
    }
}

// ───────────────────────────── atajos ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Ayuda,
    Buscar,
    NuevaCita,
    NuevoPaciente,
    Bloquear,
}

/// Los atajos: tecla, si lleva Ctrl (⌘ en macOS), si lleva Mayús y qué hace. Los
/// usa la ventana principal y son los que enseña la ayuda.
pub const SHORTCUTS: [(egui::Key, bool, bool, Act, &str); 5] = [
    (egui::Key::F1, false, false, Act::Ayuda, "Abrir esta ayuda"),
    (egui::Key::F, true, false, Act::Buscar, "Buscar un paciente, una pantalla o un ajuste"),
    (egui::Key::N, true, true, Act::NuevoPaciente, "Nuevo paciente"),
    (egui::Key::N, true, false, Act::NuevaCita, "Nueva cita"),
    (egui::Key::L, true, false, Act::Bloquear, "Bloquear la pantalla"),
];

/// El atajo que se acaba de pulsar.
pub fn pressed(ctx: &egui::Context) -> Option<Act> {
    ctx.input_mut(|i| {
        SHORTCUTS.iter().find_map(|(k, cmd, shift, act, _)| {
            let m = egui::Modifiers { command: *cmd, shift: *shift, ..Default::default() };
            i.consume_key(m, *k).then_some(*act)
        })
    })
}

/// Ctrl y +, − o 0: agrandar (1), reducir (-1) o volver al tamaño normal (0) la letra.
pub fn zoom_pressed(ctx: &egui::Context) -> Option<i32> {
    use egui::gui_zoom::kb_shortcuts as k;
    ctx.input_mut(|i| {
        if i.consume_shortcut(&k::ZOOM_RESET) {
            Some(0)
        } else if i.consume_shortcut(&k::ZOOM_IN) || i.consume_shortcut(&k::ZOOM_IN_SECONDARY) {
            Some(1)
        } else {
            i.consume_shortcut(&k::ZOOM_OUT).then_some(-1)
        }
    })
}

fn key_text(k: egui::Key, cmd: bool, shift: bool) -> String {
    let mut v = vec![];
    if cmd {
        v.push(if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" });
    }
    if shift {
        v.push("Mayús");
    }
    v.push(k.name());
    v.join(" + ")
}

// ───────────────────────────── el texto ─────────────────────────────

#[derive(Clone, PartialEq, Debug)]
enum Block {
    Title(String),
    Heading(String),
    /// Sangría, señal (viñeta o número) y texto.
    Item(usize, String, String),
    Para(usize, String),
}

impl Block {
    fn text(&self) -> &str {
        match self {
            Block::Title(t) | Block::Heading(t) | Block::Item(_, _, t) | Block::Para(_, t) => t,
        }
    }
}

/// Las guías están en Markdown sencillo: títulos, listas con sangría y párrafos.
fn blocks(md: &str) -> Vec<Block> {
    let mut out = vec![];
    for line in md.lines() {
        let t = line.trim_start();
        let depth = (line.len() - t.len()) / 2;
        if t.is_empty() {
            continue;
        }
        if let Some(h) = t.strip_prefix("## ") {
            out.push(Block::Heading(h.trim().into()));
        } else if let Some(h) = t.strip_prefix("# ") {
            out.push(Block::Title(h.trim().into()));
        } else if let Some(i) = t.strip_prefix("- ") {
            let (mark, text) = match i.strip_prefix("[ ] ") {
                Some(r) => ("☐", r),
                None => ("•", i),
            };
            out.push(Block::Item(depth, mark.into(), text.trim().into()));
        } else if let Some((n, r)) = t.split_once(". ").filter(|(n, _)| !n.is_empty() && n.len() < 3 && n.chars().all(|c| c.is_ascii_digit())) {
            out.push(Block::Item(depth, format!("{n}."), r.trim().into()));
        } else {
            out.push(Block::Para(depth, t.trim_end().into()));
        }
    }
    out
}

/// Un texto con sus **negritas** y su `código`.
fn job(text: &str, size: f32) -> egui::text::LayoutJob {
    let mut j = egui::text::LayoutJob::default();
    let fmt = |font: egui::FontId, color| egui::TextFormat { font_id: font, color, line_height: Some(size * 1.5), ..Default::default() };
    for (i, bold) in text.split("**").enumerate() {
        for (k, code) in bold.split('`').enumerate() {
            if k % 2 == 1 {
                j.append(code, 0.0, fmt(egui::FontId::monospace(size - 0.8), ACCENT_DARK));
            } else {
                j.append(code, 0.0, if i % 2 == 1 { fmt(sbf(size), HEADING) } else { fmt(mdf(size), TEXT) });
            }
        }
    }
    j
}

fn draw(ui: &mut Ui, list: &[Block], jump: Option<usize>) {
    let mut n = 0;
    for b in list {
        match b {
            Block::Title(t) => {
                ui.label(RichText::new(t).font(df(24.0)).color(HEADING));
                ui.add_space(4.0);
            }
            Block::Heading(t) => {
                ui.add_space(14.0);
                let r = ui.label(RichText::new(t).font(sbf(17.0)).color(HEADING));
                if jump == Some(n) {
                    r.scroll_to_me(Some(egui::Align::TOP));
                }
                n += 1;
                ui.add_space(2.0);
            }
            Block::Item(d, mark, t) => {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add_space(8.0 + 20.0 * *d as f32);
                    ui.add_sized([18.0, 20.0], egui::Label::new(RichText::new(mark).font(sbf(14.0)).color(ACCENT_DARK)));
                    ui.vertical(|ui| {
                        ui.set_max_width(ui.available_width());
                        ui.label(job(t, 14.2));
                    });
                });
            }
            Block::Para(d, t) => {
                ui.horizontal_top(|ui| {
                    ui.add_space(20.0 * *d as f32);
                    ui.vertical(|ui| {
                        ui.set_max_width(ui.available_width());
                        ui.label(job(t, 14.2));
                    });
                });
            }
        }
    }
}

/// Un apartado de la ayuda que dice lo que se busca.
#[derive(Clone, PartialEq, Debug)]
pub struct Found {
    pub page: Page,
    /// Orden del apartado en la página (`None`: antes del primero).
    pub heading: Option<usize>,
    pub title: String,
    /// La frase en la que aparece.
    pub line: String,
}

/// Un apartado de una guía, preparado para buscar en él.
struct Part {
    page: Page,
    heading: Option<usize>,
    title: String,
    /// Sus líneas: como se leen y sin acentos ni mayúsculas.
    lines: Vec<(String, String)>,
    all: String,
}

/// Todas las guías por apartados. Se prepara una vez: el buscador de arriba
/// pregunta en cada tecla.
static PARTS: std::sync::LazyLock<Vec<Part>> = std::sync::LazyLock::new(|| {
    let mut out: Vec<Part> = vec![];
    // la licencia no contesta dudas de uso
    for page in Page::ALL.into_iter().filter(|p| *p != Page::Licencia) {
        let Some(text) = page.text() else { continue };
        out.push(Part { page, heading: None, title: page.label().into(), lines: vec![], all: String::new() });
        let mut n = 0;
        for b in blocks(text) {
            if let Block::Heading(t) = b {
                out.push(Part { page, heading: Some(n), all: fold(&t), title: t, lines: vec![] });
                n += 1;
                continue;
            }
            let last = out.last_mut().expect("empieza con la página");
            let plain = b.text().replace("**", "").replace('`', "");
            let f = fold(&plain);
            last.all.push(' ');
            last.all.push_str(&f);
            last.lines.push((plain, f));
        }
    }
    out
});

/// Los apartados de las guías que tienen todas las palabras. Primero los que las
/// llevan en el título.
pub fn find(query: &str) -> Vec<Found> {
    let words: Vec<String> = fold(query).split_whitespace().map(String::from).collect();
    if words.is_empty() {
        return vec![];
    }
    // por el principio de las palabras: «ana» no es «semana»
    let has = |t: &str, w: &str| t.match_indices(w).any(|(i, _)| !t[..i].ends_with(char::is_alphanumeric));
    let count = |t: &str| words.iter().filter(|w| has(t, w)).count();
    let mut out: Vec<(bool, Found)> = PARTS
        .iter()
        .filter(|p| count(&p.all) == words.len())
        .map(|p| {
            // la primera de las líneas que más palabras tienen
            let best = p.lines.iter().map(|l| count(&l.1)).max().unwrap_or(0);
            let line = p.lines.iter().find(|l| count(&l.1) == best).map(|l| l.0.clone()).unwrap_or_default();
            (count(&fold(&p.title)) < words.len(), Found { page: p.page, heading: p.heading, title: p.title.clone(), line })
        })
        .collect();
    out.sort_by_key(|(later, _)| *later);
    out.into_iter().map(|(_, f)| f).collect()
}

// ───────────────────────────── la ventana ─────────────────────────────

pub fn window(app: &mut App, ctx: &egui::Context) {
    if !app.help.open {
        return;
    }
    let screen = ctx.content_rect().size();
    let size = vec2((screen.x - 120.0).clamp(620.0, 1000.0), (screen.y - 140.0).clamp(380.0, 680.0));
    let shown = modal("ayuda").show(ctx, |ui| {
        ui.set_width(size.x);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Ayuda").font(df(24.0)).color(HEADING));
            ui.add_space(14.0);
            let r = ui.add_sized([300.0, 34.0], egui::TextEdit::singleline(&mut app.help.query).hint_text("Buscar en la ayuda"));
            if r.changed() {
                app.help.jump = None;
            }
            right_aligned(ui, |ui| {
                if ui.button("Cerrar").clicked() {
                    app.help.open = false;
                }
            });
        });
        ui.add_space(10.0);
        ui.horizontal_top(|ui| {
            ui.set_height(size.y - 50.0);
            ui.vertical(|ui| {
                ui.set_width(210.0);
                for p in Page::ALL {
                    let sel = app.help.page == p && app.help.query.trim().is_empty();
                    let text = RichText::new(p.label()).font(if sel { sbf(14.0) } else { mdf(14.0) }).color(if sel { HEADING } else { TEXT });
                    if left_button(ui, vec2(204.0, 34.0), text, if sel { ACCENT_SOFT } else { egui::Color32::TRANSPARENT }).clicked() {
                        app.help.show(p);
                    }
                }
            });
            ui.separator();
            let results = !app.help.query.trim().is_empty();
            // dentro de una fila, la zona que se desplaza también iría en fila
            ui.vertical(|ui| {
                egui::ScrollArea::vertical().id_salt(("ayuda", app.help.page as u8, results)).auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(ui.available_width() - 14.0);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    if results { search_page(app, ui) } else { page(app, ui) }
                });
            });
        });
    });
    if shown.should_close() {
        app.help.open = false;
    }
}

fn search_page(app: &mut App, ui: &mut Ui) {
    let list = find(&app.help.query);
    if list.is_empty() {
        empty_state(ui, "No hay nada sobre eso en la ayuda.");
        muted(ui, format!("Pruebe con otra palabra o escríbanos a {}.", crate::declaracion::CONTACT));
        return;
    }
    for f in list {
        if ui.link(RichText::new(format!("{} › {}", f.page.label(), f.title)).font(sbf(15.0))).clicked() {
            match f.heading {
                Some(h) => app.help.show_at(f.page, h),
                None => app.help.show(f.page),
            }
        }
        let cut: String = f.line.chars().take(170).collect();
        muted(ui, if cut.len() < f.line.len() { format!("{cut}…") } else { cut });
        ui.add_space(4.0);
    }
}

fn page(app: &mut App, ui: &mut Ui) {
    let p = app.help.page;
    if let Some(text) = p.text() {
        draw(ui, &blocks(text), app.help.jump.take());
        return;
    }
    match p {
        Page::Atajos => {
            ui.label(RichText::new(p.label()).font(df(24.0)).color(HEADING));
            ui.add_space(6.0);
            for (k, cmd, shift, _, what) in SHORTCUTS {
                info_row(ui, &key_text(k, cmd, shift), what);
            }
            let cmd = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
            info_row(ui, &format!("{cmd} + y {cmd} −"), "Letra más grande o más pequeña en este ordenador");
            info_row(ui, &format!("{cmd} 0"), "Volver al tamaño de letra normal");
            info_row(ui, "Intro", "En el buscador, abrir el primer resultado");
            info_row(ui, "Esc", "Vaciar el buscador o cerrar esta ayuda");
        }
        Page::Declaracion => declaration(app, ui),
        _ => about(app, ui),
    }
}

fn declaration(app: &mut App, ui: &mut Ui) {
    use crate::declaracion as de;
    ui.label(RichText::new(de::TITLE).font(sbf(17.0)).color(HEADING));
    if de::signature().is_none() {
        ui.label(RichText::new("Borrador sin suscribir: no tiene validez hasta que Veodar S.L. lo suscriba para esta versión.").font(sbf(14.0)).color(WARN));
    }
    ui.horizontal(|ui| {
        if ui.button("🖨 Imprimir o guardar").on_hover_text("Se abre en el navegador, para imprimirla o guardarla en PDF").clicked() {
            match crate::screens::centros::open_html(ui.ctx(), &format!("declaracion_responsable_{}.html", de::VERSION), de::html()) {
                Ok(_) => app.notify("Declaración abierta para imprimir."),
                Err(e) => app.warn(format!("No se pudo crear el documento: {e}")),
            }
        }
    });
    let show = |ui: &mut Ui, list: Vec<(&'static str, String)>| {
        for (k, t) in list {
            ui.add_space(6.0);
            ui.label(RichText::new(k).font(sbf(13.4)).color(MUTED()));
            ui.label(RichText::new(t).font(mdf(14.2)).color(TEXT));
        }
    };
    show(ui, de::items());
    ui.add_space(12.0);
    ui.label(RichText::new("Anexo: información adicional").font(sbf(16.0)).color(HEADING));
    show(ui, de::annex());
}

fn about(app: &mut App, ui: &mut Ui) {
    use crate::declaracion as de;
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(52.0, 52.0), egui::Sense::hover());
        crate::screens::odontograma::draw_logo(ui.painter(), r);
        ui.vertical(|ui| {
            ui.label(RichText::new(de::SYSTEM).font(df(26.0)).color(HEADING));
            ui.label(RichText::new(format!("Versión {}", de::VERSION)).font(mdf(14.5)).color(MUTED()));
        });
    });
    ui.add_space(8.0);
    info_row(ui, "Productor", &format!("{} · CIF {}", de::PRODUCER, de::PRODUCER_NIF));
    info_row(ui, "Dirección", de::PRODUCER_ADDRESS);
    info_row(ui, "Soporte", de::CONTACT);
    info_row(ui, "Precio", "Gratuito, sin límite de puestos, pacientes ni tiempo");
    let place = if app.remote.is_some() {
        "Puesto conectado al servidor de la clínica"
    } else if crate::shared::shared() {
        "En red, con carpeta compartida"
    } else {
        "En este ordenador"
    };
    info_row(ui, "Datos", place);
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button("🌐 Página de VeodarDental").clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(de::WEB));
        }
        crate::screens::pedir_ayuda::button(app, ui, crate::screens::pedir_ayuda::Topic::Otro);
        if app.ask.is_some() {
            app.help.open = false;
        }
        if ui.button("📋 Copiar los datos de la versión").on_hover_text("Para pegarlos en un correo a soporte. No llevan datos de la clínica ni de pacientes").clicked() {
            ui.ctx().copy_text(version_text(place));
            app.notify("Copiado.");
        }
    });
    updates(app, ui);
}

/// La versión nueva: si la hay, si se avisa y mirarlo ahora.
fn updates(app: &mut App, ui: &mut Ui) {
    ui.add_space(12.0);
    ui.label(RichText::new("Versiones nuevas").font(sbf(16.0)).color(HEADING));
    if app.can(crate::users::Perm::Configuracion) && app.user_id.is_some() {
        if ui.checkbox(&mut app.db.config.update_notice, "Avisar cuando haya una versión nueva").changed() {
            app.changed();
        }
        muted(ui, "Una vez al día se pregunta a GitHub, donde se publica el programa, cuál es la última versión. No se envía nada de la clínica ni de los pacientes, y no se instala nada solo.");
    }
    if let Some(v) = app.news.available().map(String::from) {
        ui.label(RichText::new(format!("Hay una versión nueva: la {v}.")).font(sbf(14.5)).color(ACCENT_DARK));
        muted(ui, "Antes de instalarla, haga una copia de seguridad. En red, actualice primero el ordenador que hace de servidor.");
        if primary(ui, "Descargar la versión nueva").clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(crate::declaracion::WEB));
        }
    } else if let Some(e) = &app.news.error {
        ui.label(RichText::new(e).font(mdf(14.0)).color(WARN));
    } else if app.news.latest.is_some() {
        ui.label(RichText::new("Tiene la última versión.").font(mdf(14.0)).color(OK));
    }
    if ui.add_enabled(!app.news.busy(), egui::Button::new(if app.news.busy() { "Mirando…" } else { "Mirar ahora" })).clicked() {
        app.news.check(ui.ctx());
    }
}

/// Lo que soporte necesita saber del programa, sin nada de la clínica.
fn version_text(place: &str) -> String {
    format!("{} {} · {} {} · datos {} · {place}", crate::declaracion::SYSTEM, crate::declaracion::VERSION, std::env::consts::OS, std::env::consts::ARCH, crate::model::DATA_VERSION)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guides_are_read_as_titles_lists_and_paragraphs() {
        let b = blocks("# Guía\n\nTexto **uno**.\n\n## Entrar\n- [ ] Casilla\n  - dentro\n  3. tercero\n\n  sigue\n");
        assert_eq!(
            b,
            [
                Block::Title("Guía".into()),
                Block::Para(0, "Texto **uno**.".into()),
                Block::Heading("Entrar".into()),
                Block::Item(0, "☐".into(), "Casilla".into()),
                Block::Item(1, "•".into(), "dentro".into()),
                Block::Item(1, "3.".into(), "tercero".into()),
                Block::Para(1, "sigue".into()),
            ]
        );
        let j = job("Pulse **Guardar** o `--ayuda`.", 14.0);
        assert_eq!(j.text, "Pulse Guardar o --ayuda.", "sin las marcas");
    }

    /// Dentro del programa no se remite a ficheros del código ni a códigos
    /// internos del proyecto: quien lee la ayuda no los tiene.
    #[test]
    fn the_guides_do_not_mention_internal_things() {
        for p in Page::ALL {
            let Some(t) = p.text() else { continue };
            for bad in ["docs/", "docs_tests", "src/", "::tests", ".md", "](", "\n|"] {
                assert!(!t.contains(bad), "«{}» dice «{bad}»", p.label());
            }
            let code = t.split("B-").skip(1).any(|r| r.starts_with(|c: char| c.is_ascii_digit()));
            assert!(!code, "«{}» cita un bloqueo interno", p.label());
        }
    }

    #[test]
    fn searching_finds_the_section_that_answers() {
        let first = |q: &str| find(q).first().cloned().unwrap_or_else(|| panic!("nada sobre «{q}»"));
        assert_eq!(first("olvidado la contraseña").title, "Dirección ha olvidado la contraseña");
        let f = first("restaurar copia");
        assert_eq!((f.page, f.title.as_str()), (Page::Copias, "Restaurar una copia de los datos"));
        assert!(find("arqueo").iter().any(|f| f.page == Page::Guia && f.title == "Recepción" && f.line.contains("arqueo")));
        assert!(find("xyzzy").is_empty() && find("  ").is_empty() && find("emana").is_empty());
        // el apartado al que se salta es el que se ha encontrado
        let f = first("festivos vacaciones");
        let heads: Vec<String> = blocks(f.page.text().unwrap()).into_iter().filter_map(|b| if let Block::Heading(t) = b { Some(t) } else { None }).collect();
        assert_eq!(heads[f.heading.unwrap()], f.title);
    }

    #[test]
    fn every_shortcut_is_different() {
        for (i, a) in SHORTCUTS.iter().enumerate() {
            assert!(SHORTCUTS.iter().skip(i + 1).all(|b| (a.0, a.1, a.2) != (b.0, b.1, b.2) && a.3 != b.3));
        }
        // «Ctrl+N» también encaja con «Ctrl+Mayús+N» si se mira antes
        let pos = |act| SHORTCUTS.iter().position(|s| s.3 == act).unwrap();
        assert!(pos(Act::NuevoPaciente) < pos(Act::NuevaCita));
        assert!(!version_text("x").contains("Clínica"));
    }
}
