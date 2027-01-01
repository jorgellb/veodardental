//! Configuración › Trabajo en red: servidor de la clínica, puestos que se
//! conectan a él y, como alternativa sin servidor, carpeta compartida.

use crate::app::App;
use crate::server::{self, Remote};
use crate::shared::*;
use crate::theme::*;
use egui::{RichText, Ui};

pub struct PuestoForm {
    pub st: Station,
    /// Estado del servidor en este ordenador (se comprueba al pedirlo).
    pub server_up: Option<bool>,
    /// La clave que se escribe en «Sin conexión». Empieza vacía: esa pantalla se
    /// ve sin haber entrado y no puede enseñar la que ya tiene el puesto.
    pub new_key: String,
    /// La que tenía el puesto, si han cambiado a la vez el servidor y la clave.
    pub old_key: String,
    /// El ordenador principal, buscado en la red (ver `encontrar`).
    pub search: crate::encontrar::Search,
    /// En qué quedó la búsqueda hecha en «Sin conexión».
    pub search_note: String,
    /// Encontrado el servidor, solo falta la clave: el cursor, a su casilla.
    key_focus: bool,
}

impl Default for PuestoForm {
    fn default() -> Self {
        let mut st = station().clone();
        if st.number == 0 {
            st.number = 1;
        }
        if st.name.trim().is_empty() {
            st.name = machine_name();
        }
        Self { st, server_up: None, new_key: String::new(), old_key: String::new(), search: Default::default(), search_note: String::new(), key_focus: false }
    }
}

fn mode_text(app: &App) -> (String, egui::Color32) {
    if app.remote.is_some() && app.persist {
        (format!("Este puesto está conectado al servidor {} como puesto {}.", station().server, app.db.station), OK)
    } else if shared() {
        (format!("Este ordenador usa la carpeta compartida {} ({}).", station().data_dir, station_label()), INFO)
    } else {
        ("Los datos están solo en este ordenador.".to_string(), MUTED())
    }
}

pub fn panel(app: &mut App, ui: &mut Ui) {
    super::pedir_ayuda::offer(app, ui, "¿Prefiere que conectemos nosotros los ordenadores o montemos el servidor?", super::pedir_ayuda::Topic::Red);
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        section(ui, "Trabajo en red: servidor y puestos");
        let (t, c) = mode_text(app);
        ui.label(RichText::new(t).color(c).family(sb()));
        muted(
            ui,
            "Lo recomendado: un ordenador hace de servidor (guarda todos los datos y las copias de seguridad) y los ordenadores de recepción y gabinetes se conectan a él. Cada puesto ve al momento lo que hacen los demás. Úselo dentro de la red de la clínica (o con VPN entre centros).",
        );
        ui.add_space(8.0);
        ui.columns(2, |cols| {
            // ── servidor en este ordenador ──
            let left = egui::Layout::top_down(egui::Align::Min);
            cols[0].with_layout(left, |ui| {
                ui.label(RichText::new("1 · Servidor (en el ordenador principal)").family(sb()).size(16.0));
                if app.tools.puesto.server_up.is_none() {
                    app.tools.puesto.server_up = Some(server::local_server_running());
                }
                let cfg = server::server_config();
                let addr = format!("{}:{}", server::local_ip().unwrap_or_else(|| "IP-de-este-ordenador".into()), cfg.port);
                if app.tools.puesto.server_up == Some(true) {
                    ui.label(RichText::new("✔ Este ordenador es el servidor de la clínica").color(OK));
                    ui.horizontal(|ui| {
                        ui.label("Dirección para los puestos:");
                        ui.label(RichText::new(&addr).family(sb()));
                        if crate::theme::small(ui, "Copiar").clicked() {
                            ui.ctx().copy_text(addr.clone());
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Clave de la clínica:");
                        ui.label(RichText::new(&cfg.key).family(sb()));
                        if crate::theme::small(ui, "Copiar").clicked() {
                            ui.ctx().copy_text(cfg.key.clone());
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Huella del servidor:");
                        ui.label(RichText::new(server::fingerprint(&cfg.pin())).monospace());
                    })
                    .response
                    .on_hover_text("Al conectar un puesto, compruebe que ve esta misma huella: así sabe que habla con este servidor.");
                    muted(ui, "Este ordenador debe estar encendido, con VeodarDental abierto, mientras se trabaje en los demás puestos.");
                    muted(ui, format!("Si un puesto no conecta, permita VeodarDental (puerto {}) en el cortafuegos de este ordenador.", cfg.port));
                    if ui.button("Detener el servidor").clicked() {
                        let _ = server::local_remote(&cfg).stop();
                        app.tools.puesto.server_up = None;
                        app.notify("Servidor detenido. Los puestos no podrán guardar hasta que vuelva a arrancarse.");
                    }
                } else {
                    muted(ui, "Use la opción en el ordenador que vaya a guardar los datos (el más fiable, siempre encendido). El servidor empieza con los datos que tiene ahora este ordenador.");
                    if primary(ui, "Hacer de este ordenador el servidor").clicked() {
                        // si este ordenador estaba en una carpeta compartida o era cliente, avisar
                        if remote_mode() && !server::is_local(&station().server) {
                            app.warn("Este puesto está conectado a otro servidor: desconéctelo primero.");
                        } else if app.unopened() {
                            app.warn("Los datos de este ordenador no se han podido abrir: ábralos o restaure una copia antes de hacerlo servidor.");
                        } else {
                            let had = app.local.is_some();
                            // el servidor abre los datos de este ordenador: esta ventana los
                            // deja guardados (con la anotación) y los suelta
                            app.db.audit("Servidor de datos activado", &addr);
                            app.changed();
                            match app.release_local().and_then(|_| server::ensure_server_config()).and_then(|cfg| server::start_local_server(&cfg).map(|up| (cfg, up))) {
                                Ok((cfg, up)) => {
                                    let st = Station { server: format!("127.0.0.1:{}", cfg.port), key: cfg.key.clone(), data_dir: String::new(), number: 0, name: app.tools.puesto.st.name.clone(), server_pin: cfg.pin() };
                                    match save_station(&st) {
                                        Ok(()) => {
                                            app.tools.puesto.server_up = None;
                                            app.restart = Some(vec![
                                                if up {
                                                    "Este ordenador es ya el servidor de la clínica, y está en marcha.".into()
                                                } else {
                                                    "Este ordenador es ya el servidor de la clínica. Está arrancando: con muchos datos tarda un poco.".into()
                                                },
                                                "Al volver a entrar, en Configuración › Trabajo en red están la dirección y la clave para conectar los demás ordenadores.".into(),
                                                format!("Si alguno no conecta, permita VeodarDental (puerto {}) en el cortafuegos de este ordenador.", cfg.port),
                                            ]);
                                        }
                                        Err(e) => {
                                            // sin el ajuste, esta ventana no usaría el servidor: se deshace
                                            let _ = server::local_remote(&cfg).stop();
                                            app.reopen_local(had);
                                            app.warn(format!("No se pudo guardar el ajuste: {e}"));
                                        }
                                    }
                                }
                                Err(e) => {
                                    app.reopen_local(had);
                                    app.db.audit("No se pudo arrancar el servidor de datos", &e);
                                    app.changed();
                                    app.warn(format!("No se pudo arrancar el servidor: {e}"));
                                }
                            }
                        }
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("Comprobar de nuevo").clicked() {
                        app.tools.puesto.server_up = None;
                    }
                });
            });

            // ── puesto cliente ──
            cols[1].with_layout(left, |ui| {
                ui.label(RichText::new("2 · Puestos (recepción, gabinetes…)").family(sb()).size(16.0));
                find_server(app, ui);
                let f = &mut app.tools.puesto;
                field(ui, "Dirección del servidor (p. ej. 192.168.1.10:8899)", &mut f.st.server, 300.0);
                let key = field(ui, "Clave de la clínica", &mut f.st.key, 200.0);
                if std::mem::take(&mut f.key_focus) {
                    key.request_focus();
                    key.scroll_to_me(None);
                }
                field(ui, "Nombre de este puesto", &mut f.st.name, 200.0);
                let form = f.st.clone();
                ui.horizontal(|ui| {
                    if primary(ui, "Conectar este puesto").clicked() {
                        if form.server.trim().is_empty() || form.key.trim().is_empty() {
                            app.warn("Indique la dirección del servidor y la clave de la clínica.");
                        } else {
                            let r = Remote::new(&form.server, &form.key, 0);
                            match r.register(form.name.trim()) {
                                Ok(n) => {
                                    let st = Station { data_dir: String::new(), number: n, server_pin: r.pinned(), ..form.clone() };
                                    let print = server::fingerprint(&st.server_pin);
                                    let had = app.local.is_some();
                                    match app.release_local().and_then(|_| save_station(&st)) {
                                        Ok(()) => {
                                            app.restart = Some(vec![
                                                format!("Conexión correcta: este ordenador será el puesto {n}."),
                                                format!("Huella del servidor: {print}"),
                                                "Compruebe que es la misma que enseña el ordenador servidor en Configuración › Trabajo en red.".into(),
                                                "Al volver a abrirlo, trabajará con los datos del servidor.".into(),
                                            ])
                                        }
                                        Err(e) => {
                                            app.reopen_local(had);
                                            app.warn(format!("No se pudo guardar el ajuste: {e}"))
                                        }
                                    }
                                }
                                Err(e) => app.warn(e),
                            }
                        }
                    }
                    if (remote_mode() || shared()) && ui.button("Desconectar (datos solo en este ordenador)").clicked() {
                        let st = Station { server: String::new(), key: String::new(), data_dir: String::new(), server_pin: String::new(), ..station().clone() };
                        match save_station(&st) {
                            Ok(()) => app.restart = Some(vec!["Al volver a abrirlo, este ordenador usará solo sus propios datos.".into()]),
                            Err(e) => app.warn(format!("No se pudo guardar el ajuste: {e}")),
                        }
                    }
                });
            });
        });
        if !app.db.stations.is_empty() {
            ui.add_space(6.0);
            let mut list = app.db.stations.clone();
            list.sort_by_key(|s| s.id);
            muted(ui, format!("Puestos registrados: {}", list.iter().map(|s| format!("{} · {} (visto {})", s.id, s.name, s.last_seen.format("%d/%m %H:%M"))).collect::<Vec<_>>().join("   ")));
        }
        ui.add_space(6.0);
        // carpeta compartida (T-F4-05): ya no para puestos nuevos; los que la usan pasan al servidor
        if shared() {
            ui.add_space(6.0);
            let dir = std::path::PathBuf::from(station().data_dir.trim());
            match crate::shared::migrated(&dir) {
                Some(m) => {
                    ui.label(RichText::new(format!("{} {m}", crate::shared::MOVED)).color(DANGER));
                }
                None => {
                    ui.label(
                        RichText::new(
                            "Este puesto usa una carpeta compartida: es un modo desaconsejado (reparte el fichero entero, con las contraseñas y las claves, a cualquiera que pueda abrir la carpeta) y se retira. Pase los datos a un servidor.",
                        )
                        .color(WARN),
                    );
                    if ui.button("Pasar los datos al servidor (este ordenador hará de servidor)").clicked() {
                        match crate::shared::move_to_server(&dir, &crate::model::Db::local_path(), &machine_name()) {
                            Ok(n) => {
                                let st = Station { data_dir: String::new(), ..station().clone() };
                                match save_station(&st) {
                                    Ok(()) => {
                                        app.db.audit("Carpeta compartida pasada al servidor", &format!("{n} pacientes desde {}", dir.display()));
                                        app.restart = Some(vec![format!("{n} pacientes pasados a este ordenador."), "Al volver a abrirlo, pulse «Hacer de este ordenador el servidor» y conecte los demás puestos.".into()]);
                                    }
                                    Err(e) => app.warn(format!("Datos pasados, pero no se pudo cambiar el ajuste de este puesto: {e}")),
                                }
                            }
                            Err(e) => app.warn(e),
                        }
                    }
                }
            }
        } else {
            ui.add_space(6.0);
            muted(ui, crate::shared::NO_NEW_SHARED);
        }
    });
    ui.add_space(8.0);
    crate::screens::grupo::keys_card(app, ui);
}

/// Qué mirar si no aparece nadie.
const NOT_FOUND: &str = "No se ha encontrado. Mire que el ordenador principal esté encendido, con VeodarDental abierto (versión 0.2.5 o posterior), que los dos estén en la misma red y que su cortafuegos deje pasar a VeodarDental. También puede escribir la dirección: se ve en ese ordenador, en Configuración › Trabajo en red.";

/// Buscar el ordenador principal en la red de la clínica, para no escribir su
/// dirección. La clave sí se escribe: es lo que demuestra que es el de la clínica.
fn find_server(app: &mut App, ui: &mut Ui) {
    let f = &mut app.tools.puesto;
    if f.search.poll()
        && let Some(list) = &mut f.search.found
    {
        // este mismo ordenador también contesta si es un servidor
        let own = server::server_config().pin();
        list.retain(|x| own.is_empty() || x.pin != own);
        if let [one] = &list[..] {
            f.st.server = one.address.clone();
            f.key_focus = true;
        }
    }
    if f.search.running() {
        ui.horizontal(|ui| {
            ui.spinner();
            muted(ui, "Buscando en la red de la clínica…");
        });
    } else if secondary(ui, "🔍 Buscar el ordenador principal").on_hover_text("Lo busca en la red de la clínica, para no tener que escribir su dirección").clicked() {
        f.search.start(ui.ctx());
    }
    match f.search.found.as_deref() {
        Some([]) => {
            ui.label(RichText::new(NOT_FOUND).color(WARN));
        }
        Some(list) => {
            let mut pick = None;
            for x in list {
                ui.horizontal_wrapped(|ui| {
                    let sel = f.st.server == x.address;
                    if ui.selectable_label(sel, format!("{}{}", if sel { "✔ " } else { "" }, x.name)).clicked() {
                        pick = Some(x.address.clone());
                    }
                    muted(ui, format!("{} · huella {}", x.address, server::fingerprint(&x.pin)));
                });
            }
            if let Some(a) = pick {
                f.st.server = a;
                f.key_focus = true;
            }
            muted(
                ui,
                if list.len() > 1 {
                    "Hay más de uno: elija el de la clínica. Ahora escriba la clave, que se ve en ese ordenador, en Configuración › Trabajo en red."
                } else {
                    "Encontrado. Ahora escriba la clave de la clínica: se ve en ese ordenador, en Configuración › Trabajo en red."
                },
            );
        }
        None => {}
    }
    ui.add_space(4.0);
}

/// Desde la primera entrada: este ordenador es un puesto más.
pub fn join(app: &mut App, ctx: &egui::Context) {
    crate::screens::config::open(app, crate::screens::config::CfgTab::Red);
    app.tools.puesto.search.start(ctx);
}

/// En «Sin conexión»: ¿está el servidor de siempre en otra dirección? (El router
/// las reparte, y cambian.) Se le reconoce por su huella.
fn find_again(app: &mut App, ui: &mut Ui) {
    if app.tools.puesto.search.poll() {
        let pin = app.remote.as_ref().map(|r| r.pinned()).unwrap_or_default();
        let here = app.remote.as_ref().map(|r| r.address().to_string()).unwrap_or_default();
        let found = app.tools.puesto.search.found.take().unwrap_or_default();
        app.tools.puesto.search_note = match found.into_iter().find(|x| !pin.is_empty() && x.pin == pin) {
            None => NOT_FOUND.into(),
            Some(x) if x.address == here => "El servidor contesta en su dirección de siempre: pulse «Reintentar». Si sigue sin conectar, mire el cortafuegos de ese ordenador.".into(),
            Some(x) if app.follow_server(&x.address) => String::new(),
            Some(x) => format!("En {} contesta un servidor, pero no ha demostrado ser el de la clínica. No se ha cambiado nada.", x.address),
        };
    }
    let f = &mut app.tools.puesto;
    if f.search.running() {
        ui.spinner();
        muted(ui, "Buscando en la red de la clínica…");
    } else if secondary(ui, "🔍 Buscar el servidor en la red").on_hover_text("Por si ahora tiene otra dirección").clicked() {
        f.search_note.clear();
        f.search.start(ui.ctx());
    }
}

/// Pantalla cuando el puesto no puede conectar con el servidor.
pub fn offline_screen(app: &mut App, ui: &mut Ui) {
    let msg = app.offline.clone().unwrap_or_default();
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.18);
        egui::Frame::new().fill(CARD).corner_radius(egui::CornerRadius::same(16)).inner_margin(egui::Margin::same(28)).show(ui, |ui| {
            ui.set_width(560.0);
            ui.label(RichText::new("Sin conexión con el servidor de la clínica").size(24.0).family(sb()));
            ui.add_space(6.0);
            ui.label(RichText::new(&msg).color(DANGER));
            ui.add_space(6.0);
            muted(ui, format!("Servidor: {}", app.remote.as_ref().map(|r| r.address().to_string()).unwrap_or_else(|| station().server.clone())));
            muted(ui, "Compruebe que el ordenador servidor está encendido, con VeodarDental abierto, que este ordenador está en la misma red y que el cortafuegos del servidor deja pasar a VeodarDental (puerto 8899). Para no perder datos, este puesto no deja trabajar sin conexión.");
            // el servidor tiene otra huella: se enseña para compararla con la que muestra el servidor
            let changed = msg == server::SERVER_CHANGED;
            let seen = app.remote.as_ref().map(|r| r.server_pin()).unwrap_or_default();
            if changed && !seen.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new(format!("Huella que conocía este puesto: {}", server::fingerprint(&app.remote.as_ref().map(|r| r.pinned()).unwrap_or_default()))).monospace());
                ui.label(RichText::new(format!("Huella del servidor ahora:      {}", server::fingerprint(&seen))).monospace().color(WARN));
                muted(ui, "En el ordenador servidor, la huella aparece en Configuración › Trabajo en red (o al arrancarlo). Si coincide con la de ahora, puede confiar en él.");
                if app.remote.as_ref().is_some_and(|r| r.key() != crate::shared::load_station().key.trim()) {
                    ui.add_space(6.0);
                    let l = ui.label(RichText::new("También ha cambiado la clave: escriba la que tenía antes este puesto").color(WARN));
                    ui.add_sized([220.0, 36.0], egui::TextEdit::singleline(&mut app.tools.puesto.old_key).password(true).margin(egui::vec2(10.0, 8.0))).labelled_by(l.id);
                }
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if primary(ui, "Reintentar").clicked() {
                    app.reconnect();
                }
                find_again(app, ui);
                if changed && !seen.is_empty() && ui.button("La huella coincide: confiar en este servidor").clicked() {
                    let old = std::mem::take(&mut app.tools.puesto.old_key);
                    app.trust_server(&seen, &old);
                }
            });
            if !app.tools.puesto.search_note.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new(&app.tools.puesto.search_note).color(WARN));
            }
            // el servidor ha cambiado de dirección (el router la reparte) o de clave
            ui.add_space(10.0);
            ui.collapsing("El servidor tiene otra dirección u otra clave", |ui| {
                let f = &mut app.tools.puesto;
                field(ui, "Dirección del servidor (p. ej. 192.168.1.10:8899)", &mut f.st.server, 300.0);
                let l = ui.label(RichText::new("Clave de la clínica, solo si ha cambiado").size(12.8).color(MUTED()));
                ui.add_sized([220.0, 36.0], egui::TextEdit::singleline(&mut f.new_key).password(true).margin(egui::vec2(10.0, 8.0))).labelled_by(l.id);
                let server = f.st.server.clone();
                muted(ui, "Las dos se ven en el ordenador servidor, en Configuración › Trabajo en red.");
                if ui.button("Guardar y reintentar").clicked() && !server.trim().is_empty() {
                    let key = std::mem::take(&mut app.tools.puesto.new_key);
                    app.change_server(&server, &key);
                }
            });
        });
    });
}

/// Tras cambiar dónde están los datos: hay que cerrar y volver a abrir.
pub fn restart_screen(app: &mut App, ui: &mut Ui) {
    let lines = app.restart.clone().unwrap_or_default();
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.2);
        egui::Frame::new().fill(CARD).corner_radius(egui::CornerRadius::same(16)).inner_margin(egui::Margin::same(28)).show(ui, |ui| {
            ui.set_width(560.0);
            ui.label(RichText::new("Cierre VeodarDental y vuelva a abrirlo").size(24.0).family(sb()));
            ui.add_space(8.0);
            for l in &lines {
                ui.label(RichText::new(l).size(15.0));
                ui.add_space(4.0);
            }
            ui.add_space(10.0);
            if primary(ui, "Cerrar VeodarDental").clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    });
}
