//! Pantalla de acceso, bloqueo y cambio de contraseña; gestión de usuarios.

use crate::app::App;

use crate::theme::*;
use crate::users::*;
use egui::{Color32, CornerRadius, RichText, Sense, Stroke, Ui, vec2};

#[derive(Default)]
pub struct LoginState {
    pub selected: Option<u32>,
    pub pin: String,
    pub error: String,
    pub old_pin: String,
    pub new_pin: String,
    pub new_pin2: String,
    pub show_change: bool,
    pub new_user: String,
    pub reset_pin: String,
    pub edit_user: Option<u32>,
    pub focus_pin: bool,
    /// Contraseña correcta de este usuario: falta el código de la app del móvil.
    pub pending_code: Option<u32>,
    pub code: String,
    /// En red: lo que da el servidor tras la contraseña correcta para pedir el código.
    pub previous: String,
    /// Activación del código del móvil en curso: (usuario, clave nueva, código escrito).
    pub enroll: Option<(u32, String, String)>,
    /// Aviso que no es un error (contraseña restablecida).
    pub notice: String,
    /// «¿Ha olvidado la contraseña?» abierto.
    pub forgot: bool,
    /// Dentro de él, ha perdido también el código: los pasos para restablecerla.
    pub no_code: bool,
    /// Código de recuperación escrito en la entrada.
    pub rec_code: String,
    /// Código de recuperación recién creado, para apuntarlo, y quién había
    /// entrado (nadie: en la pantalla de entrada). Solo lo ve quien lo creó.
    pub recovery_code: Option<(Option<u32>, String)>,
    /// Dirección ha entrado y no tiene código de recuperación: se le ofrece,
    /// una vez cada vez que se abre el programa.
    pub offer_recovery: bool,
    pub recovery_offered: bool,
    /// Primera entrada de Dirección, con los datos de ejemplo: cómo empezar.
    pub welcome: Option<Welcome>,
}

/// La clínica con la que se empieza, según se escribe.
#[derive(Default)]
pub struct Welcome {
    /// Quién ha entrado: solo se le pregunta a esa persona.
    who: Option<u32>,
    pub name: String,
    pub nif: String,
    pub phone: String,
    pub address: String,
    /// Avisar de las versiones nuevas (hay que marcarlo).
    pub notice: bool,
}

impl Welcome {
    pub fn of(who: Option<u32>) -> Self {
        Welcome { who, ..Default::default() }
    }
}

impl LoginState {
    /// Deja la entrada en la contraseña (al elegir otro usuario o volver atrás).
    fn back_to_password(&mut self) {
        self.pin.clear();
        self.pending_code = None;
        self.code.clear();
        self.error.clear();
        self.notice.clear();
        self.forgot = false;
        self.no_code = false;
        self.rec_code.clear();
        self.new_pin.clear();
        self.new_pin2.clear();
        self.focus_pin = true;
    }
}

fn finish_login(app: &mut App, id: u32, time: f64, second_factor: bool) {
    app.user_id = Some(id);
    app.second_factor = second_factor;
    app.login.back_to_password();
    app.last_activity = time;
    app.login.show_change = app.db.user(id).map(|u| u.must_change).unwrap_or(false);
    app.login.offer_recovery = !app.login.show_change && !app.login.recovery_offered && app.save_error.is_none() && needs_recovery_code(app, id);
    app.login.recovery_offered |= app.login.offer_recovery;
    local_changed(app);
}

/// ¿Es de Dirección y no tiene código de recuperación?
fn needs_recovery_code(app: &App, id: u32) -> bool {
    app.db.user(id).is_some_and(|u| u.profile == Profile::Direccion && u.recovery_hash.is_empty())
}

/// Sin servidor, la entrada y los fallos (registro de accesos, cuenta de
/// fallos) están en los datos de este ordenador y hay que guardarlos; en red
/// ya los ha anotado el servidor.
fn local_changed(app: &mut App) {
    if app.remote.is_none() {
        app.changed();
    }
}

fn try_login(app: &mut App, time: f64) {
    let Some(id) = app.login.selected else {
        app.login.error = "Elija primero su usuario.".into();
        return;
    };
    let pin = std::mem::take(&mut app.login.pin);
    app.login.notice.clear();
    match app.check_login(id, &pin) {
        Ok(LoginStep::Done) => finish_login(app, id, time, false),
        Ok(LoginStep::NeedCode) => {
            app.login.pending_code = Some(id);
            app.login.code.clear();
            app.login.error.clear();
            app.login.focus_pin = true;
        }
        Err(e) => {
            app.login.error = e;
            app.login.focus_pin = true;
            local_changed(app);
        }
    }
}

fn try_code(app: &mut App, time: f64) {
    let Some(id) = app.login.pending_code else { return };
    let code = std::mem::take(&mut app.login.code);
    match app.check_login_code(id, &code) {
        Ok(()) => finish_login(app, id, time, true),
        Err(e) => {
            app.login.error = e;
            app.login.focus_pin = true;
            // bloqueado: se vuelve a la contraseña
            if app.db.user(id).is_some_and(|u| !u.active) {
                app.login.pending_code = None;
            }
            local_changed(app);
        }
    }
}

pub fn login_screen(app: &mut App, ui: &mut Ui) {
    let time = ui.input(|i| i.time);
    let users: Vec<User> = app.db.users.iter().filter(|u| u.active || u.profile == Profile::Direccion).cloned().collect();
    if app.login.selected.is_none() {
        app.login.selected = users.iter().find(|u| u.name == app.db.config.current_user).or(users.first()).map(|u| u.id);
        app.login.focus_pin = true;
    }
    let card_w = 600.0f32.min(ui.available_width() - 40.0);
    let top = ((ui.available_height() - 700.0) / 2.0).max(16.0);
    egui::ScrollArea::vertical().id_salt("login_scroll").auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(top);
        ui.vertical_centered(|ui| {
            egui::Frame::new().fill(CARD).corner_radius(CornerRadius::same(22)).inner_margin(egui::Margin::symmetric(36, 32)).shadow(egui::Shadow { offset: [0, 18], blur: 48, spread: 0, color: Color32::from_rgba_unmultiplied(0, 0, 0, 70) }).show(
                ui,
                |ui| {
                    ui.set_width(card_w - 72.0);
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(46.0, 46.0), Sense::hover());
                            ui.painter().rect_filled(r, CornerRadius::same(13), ACCENT_SOFT);
                            crate::screens::odontograma::draw_logo(ui.painter(), r.shrink(7.0));
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(RichText::new("VeodarDental").font(crate::theme::df(22.0)).color(HEADING));
                                ui.label(RichText::new(&app.db.config.name).font(mdf(13.0)).color(MUTED()));
                            });
                        });
                        ui.add_space(if app.login.forgot { 18.0 } else { 26.0 });
                        // (con la contraseña olvidada, el sitio es para los pasos: que quepan en un portátil)
                        if !app.login.forgot {
                            ui.label(RichText::new("Bienvenido de nuevo").font(crate::theme::df(27.0)).color(HEADING));
                            ui.add_space(2.0);
                            ui.label(RichText::new("Elija su usuario e introduzca la contraseña para entrar.").font(mdf(14.0)).color(MUTED()));
                            ui.add_space(18.0);
                        }
                        // que no se guarda nada se dice antes de entrar, no al perderlo
                        if let Some(e) = &app.save_error {
                            ui.label(RichText::new(format!("⚠ {e}")).font(mdf(14.0)).color(DANGER));
                            ui.add_space(12.0);
                        }
                        let cols = 3usize;
                        let gap = 10.0;
                        let tile_w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                        for row in users.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = vec2(gap, gap);
                                for u in row {
                                    if user_tile(ui, app, u, tile_w) {
                                        app.login.selected = Some(u.id);
                                        app.login.back_to_password();
                                    }
                                }
                            });
                            ui.add_space(gap - ui.spacing().item_spacing.y);
                        }
                        ui.add_space(14.0);
                        if app.login.forgot {
                            forgot_panel(app, ui);
                            return;
                        }
                        let who = app.login.selected.and_then(|id| app.db.user(id)).map(|u| u.name.clone()).unwrap_or_default();
                        // segundo paso: el código de 6 cifras de la app del móvil
                        let coding = app.login.pending_code.is_some();
                        if coding {
                            ui.label(RichText::new(format!("Código del móvil de {who}")).font(mdf(13.0)).color(MUTED()));
                            ui.label(RichText::new("Abra la app de autenticación del móvil y escriba el código de 6 cifras de VeodarDental.").font(mdf(12.5)).color(SUBTLE()));
                        } else {
                            ui.label(RichText::new(format!("Contraseña de {who}")).font(mdf(13.0)).color(MUTED()));
                        }
                        ui.add_space(2.0);
                        let r = if coding {
                            ui.add_sized([ui.available_width(), 46.0], egui::TextEdit::singleline(&mut app.login.code).id_salt("login_code").char_limit(6).hint_text("000000").font(sbf(18.0)).margin(vec2(14.0, 11.0)))
                        } else {
                            ui.add_sized([ui.available_width(), 46.0], egui::TextEdit::singleline(&mut app.login.pin).id_salt("login_pin").password(true).hint_text("••••").font(sbf(18.0)).margin(vec2(14.0, 11.0)))
                        };
                        if app.login.focus_pin {
                            r.request_focus();
                            app.login.focus_pin = false;
                        }
                        let enter = (r.has_focus() || r.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if !app.login.notice.is_empty() {
                            ui.add_space(4.0);
                            ui.label(RichText::new(&app.login.notice).font(mdf(13.5)).color(ACCENT_DARK));
                        }
                        if !app.login.error.is_empty() {
                            ui.add_space(4.0);
                            ui.label(RichText::new(&app.login.error).font(mdf(13.5)).color(DANGER));
                        }
                        ui.add_space(12.0);
                        // teclado numérico en pantalla (sirve también en pantallas táctiles)
                        let mut entrar = false;
                        let keys = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "⌫"];
                        let kgap = 6.0;
                        let kw = ((ui.available_width() - kgap * (keys.len() as f32 - 1.0)) / keys.len() as f32).floor();
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(kgap, kgap);
                            for k in keys {
                                let b = egui::Button::new(RichText::new(k).font(sbf(16.0)).color(TEXT)).fill(crate::theme::WASH).stroke(Stroke::new(1.0, HAIRLINE())).min_size(vec2(kw, 42.0)).corner_radius(CornerRadius::same(10));
                                if ui.add(b).clicked() {
                                    let (t, max) = if coding { (&mut app.login.code, 6) } else { (&mut app.login.pin, 32) };
                                    if k == "⌫" {
                                        t.pop();
                                    } else if t.chars().count() < max {
                                        t.push_str(k);
                                    }
                                }
                            }
                        });
                        ui.add_space(16.0);
                        let er = ui.add_sized([ui.available_width(), 48.0], egui::Button::new(RichText::new("Entrar").font(sbf(16.0)).color(Color32::WHITE)).fill(ACCENT).stroke(Stroke::NONE).corner_radius(CornerRadius::same(12)));
                        if er.hovered() {
                            ui.painter().rect_filled(er.rect, CornerRadius::same(12), Color32::from_rgba_unmultiplied(0, 0, 0, 18));
                        }
                        if er.clicked() {
                            entrar = true;
                        }
                        if entrar || enter {
                            if coding {
                                try_code(app, time);
                            } else {
                                try_login(app, time);
                            }
                        }
                        ui.add_space(14.0);
                        if coding {
                            if ui.link(BACK).clicked() {
                                app.login.back_to_password();
                            }
                        } else {
                            // de este usuario, no de todos: quien cree que ya la cambió ve que no
                            if app.login.selected.and_then(|id| app.db.user(id)).is_some_and(|u| u.must_change) {
                                ui.label(RichText::new(format!("{who} todavía tiene la contraseña inicial: 0000, o la que le asignó Dirección. Se pedirá cambiarla al entrar.")).font(mdf(12.5)).color(SUBTLE()));
                                ui.add_space(4.0);
                            }
                            if ui.link("¿Ha olvidado la contraseña?").clicked() {
                                app.login.back_to_password();
                                app.login.forgot = true;
                            }
                            if ui.link("Ayuda").on_hover_text("Guías para entrar, instalar y recuperar copias (F1)").clicked() {
                                app.help.show(crate::screens::ayuda::Page::Guia);
                            }
                        }
                    });
                },
            );
        });
    });
    let ctx = ui.ctx().clone();
    recovery_dialogs(app, &ctx);
}

const BACK: &str = "← Volver a la contraseña";

/// «¿Ha olvidado la contraseña?»: Dirección pone otra con su código de
/// recuperación; sin él, y a los demás, se les dice quién puede hacerlo.
fn forgot_panel(app: &mut App, ui: &mut Ui) {
    let Some(u) = app.login.selected.and_then(|id| app.db.user(id)).cloned() else {
        app.login.forgot = false;
        return;
    };
    let text = |ui: &mut Ui, t: &str| {
        ui.label(RichText::new(t).font(mdf(14.0)).color(TEXT));
        ui.add_space(8.0);
    };
    if ui.link(BACK).clicked() {
        app.login.back_to_password();
        return;
    }
    ui.add_space(8.0);
    ui.label(RichText::new(format!("{} ha olvidado la contraseña", u.name)).font(sbf(16.0)).color(HEADING));
    ui.add_space(6.0);
    if u.profile != Profile::Direccion {
        text(ui, "Pida a Dirección que le asigne otra: Configuración › Usuarios › «Asignar contraseña». Tendrá que cambiarla al entrar.");
    } else if u.recovery_hash.is_empty() {
        if u.must_change {
            text(ui, "Este usuario todavía no ha elegido su contraseña. Pruebe primero con 0000, la inicial.");
        }
        text(ui, "No tiene código de recuperación: la contraseña se restablece con una orden.");
        reset_help(app, ui);
    } else if app.login.no_code {
        reset_help(app, ui);
        if ui.link("Tengo el código").clicked() {
            app.login.no_code = false;
        }
    } else {
        text(ui, "Escriba el código de recuperación que apuntó al crearlo y elija otra contraseña.");
        let field = |ui: &mut Ui, label: &str, edit: egui::TextEdit<'_>| {
            let l = ui.label(RichText::new(label).font(mdf(13.0)).color(MUTED()));
            ui.add_sized([ui.available_width(), 40.0], edit.font(sbf(16.0)).margin(vec2(12.0, 9.0))).labelled_by(l.id);
            ui.add_space(4.0);
        };
        field(ui, "Código de recuperación", egui::TextEdit::singleline(&mut app.login.rec_code).id_salt("rec_code").char_limit(40).hint_text("XXXX-XXXX-XXXX-XXXX"));
        field(ui, "Nueva contraseña", egui::TextEdit::singleline(&mut app.login.new_pin).id_salt("rec_new").password(true));
        field(ui, "Repita la nueva contraseña", egui::TextEdit::singleline(&mut app.login.new_pin2).id_salt("rec_new2").password(true));
        if !app.login.error.is_empty() {
            ui.label(RichText::new(&app.login.error).font(mdf(13.5)).color(DANGER));
        }
        ui.add_space(8.0);
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        // con el código nuevo ya en pantalla, Intro no lo repite
        if (primary(ui, "Cambiar la contraseña").clicked() || enter) && app.login.recovery_code.is_none() {
            if app.login.new_pin != app.login.new_pin2 {
                app.login.error = "Las contraseñas no coinciden.".into();
            } else {
                let (code, new) = (app.login.rec_code.clone(), app.login.new_pin.clone());
                match app.recover_password(u.id, &code, &new) {
                    Ok(next) => {
                        app.login.back_to_password();
                        app.login.notice = "Contraseña cambiada: entre con la nueva.".into();
                        app.login.recovery_code = Some((None, next));
                    }
                    Err(e) => {
                        app.login.error = e;
                        local_changed(app);
                    }
                }
            }
        }
        ui.add_space(10.0);
        if ui.link("No tengo el código").clicked() {
            app.login.no_code = true;
            app.login.error.clear();
        }
    }
}

/// Cómo se restablece Dirección sin el código: los pasos y, si los datos están
/// en este ordenador, la orden. `server`: el del puesto, si trabaja en red.
pub fn reset_steps(server: Option<&str>, exe: &std::path::Path) -> (Vec<String>, Option<String>) {
    if server.is_some_and(|s| !crate::server::is_local(s)) {
        return (vec!["Se hace en el servidor de la clínica, no en este ordenador: abra allí VeodarDental y pulse «¿Ha olvidado la contraseña?».".into()], None);
    }
    let mut steps = vec!["Copie la orden de abajo.".to_string(), "Cierre VeodarDental.".into()];
    let run = if cfg!(windows) { "Pulse las teclas Windows y R, pegue la orden y pulse Aceptar." } else { "Abra una terminal, pegue la orden y pulse Intro." };
    if server.is_some() {
        steps.push("Este ordenador es el servidor de la clínica: párelo con esa misma orden, cambiando --restablecer-direccion por --parar-servidor.".into());
    }
    steps.push(run.into());
    steps.push("Entre en Dirección con 0000 y elija otra contraseña.".into());
    (steps, Some(format!("\"{}\" --restablecer-direccion", exe.display())))
}

fn reset_help(app: &mut App, ui: &mut Ui) {
    // en un AppImage, el fichero que se abrió (lo de dentro está en una carpeta temporal)
    let exe = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from).or_else(|| std::env::current_exe().ok()).unwrap_or_else(|| "veodardental".into());
    let (steps, order) = reset_steps(app.remote.as_ref().map(|r| r.address()), &exe);
    for (i, s) in steps.iter().enumerate() {
        let n = if steps.len() > 1 { format!("{}. ", i + 1) } else { String::new() };
        ui.label(RichText::new(format!("{n}{s}")).font(mdf(14.0)).color(TEXT));
        ui.add_space(2.0);
    }
    ui.add_space(6.0);
    if let Some(order) = order {
        egui::Frame::new().fill(ROW_ALT).stroke(Stroke::new(1.0, HAIRLINE())).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(&order).monospace().size(13.0).color(HEADING));
        });
        ui.add_space(6.0);
        if secondary(ui, "Copiar la orden").clicked() {
            ui.ctx().copy_text(order);
            app.notify("Orden copiada.");
        }
        ui.add_space(6.0);
    }
    ui.label(RichText::new("No reinstale el programa ni borre nada: los datos de la clínica siguen ahí.").font(mdf(14.0)).color(TEXT));
    ui.add_space(8.0);
}

/// El código de recuperación recién creado, para apuntarlo, y el aviso a
/// Dirección de que no tiene.
pub fn recovery_dialogs(app: &mut App, ctx: &egui::Context) {
    if app.login.show_change {
        return;
    }
    if let Some((who, code)) = app.login.recovery_code.clone() {
        // con la pantalla bloqueada, o si ha entrado otro, no se enseña
        if who != app.user_id {
            return;
        }
        crate::theme::modal("reccode").show(ctx, |ui| {
            ui.set_width(440.0);
            title(ui, "Código de recuperación", "Si Dirección olvida la contraseña, con este código podrá elegir otra desde la pantalla de entrada.");
            ui.add_space(6.0);
            egui::Frame::new().fill(ACCENT_SOFT).corner_radius(CornerRadius::same(12)).inner_margin(egui::Margin::symmetric(16, 14)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| ui.label(RichText::new(&code).monospace().size(23.0).color(HEADING)));
            });
            ui.add_space(8.0);
            ui.label(
                RichText::new("Apúntelo en papel y guárdelo fuera de este ordenador, donde solo llegue Dirección. No se volverá a mostrar. Sirve una sola vez, y al cambiar la contraseña deja de valer: en los dos casos se le dará otro.").color(TEXT),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if primary(ui, "Ya lo he apuntado").clicked() {
                    app.login.recovery_code = None;
                }
                if secondary(ui, "Copiar").clicked() {
                    ui.ctx().copy_text(code.clone());
                }
            });
        });
    } else if app.login.offer_recovery && app.user_id.is_some() {
        crate::theme::modal("recoffer").show(ctx, |ui| {
            ui.set_width(440.0);
            title(ui, "Dirección no tiene código de recuperación", "Si olvida la contraseña, nadie de la clínica podrá asignarle otra. Con el código podrá elegir una nueva desde la pantalla de entrada.");
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if primary(ui, "Crear el código").clicked() {
                    app.login.offer_recovery = false;
                    create_recovery_code(app);
                }
                if secondary(ui, "Más tarde").clicked() {
                    app.login.offer_recovery = false;
                    app.notify("Puede crearlo cuando quiera en Configuración › Usuarios.");
                }
            });
        });
    } else {
        welcome_dialog(app, ctx);
    }
}

/// La primera vez que entra Dirección: conocer el programa con la clínica de
/// ejemplo, o empezar ya con la suya.
fn welcome_dialog(app: &mut App, ctx: &egui::Context) {
    if app.login.welcome.as_ref().is_none_or(|w| w.who != app.user_id) {
        return;
    }
    let Some(mut w) = app.login.welcome.take() else { return };
    let (mut look, mut join, mut start, mut import) = (false, false, false, false);
    crate::theme::modal("bienvenida").show(ctx, |ui| {
        ui.set_width(560.0);
        title(ui, "¿Cómo quiere empezar?", "El programa trae una clínica de ejemplo, con pacientes inventados, para que lo conozca sin miedo a estropear nada.");
        ui.add_space(6.0);
        if secondary(ui, "Conocer el programa con los datos de ejemplo").clicked() {
            look = true;
        }
        muted(ui, "Cuando quiera trabajar de verdad: Configuración › Puesta en marcha.");
        ui.add_space(4.0);
        if secondary(ui, "Conectar este ordenador con el principal de la clínica").clicked() {
            join = true;
        }
        muted(ui, "Si en otro ordenador de la clínica ya se trabaja con VeodarDental: se busca solo en la red.");
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);
        section(ui, "O empezar ya con su clínica");
        let row = |ui: &mut Ui, label: &str, v: &mut String, width: f32| {
            ui.vertical(|ui| {
                let l = ui.label(RichText::new(label).font(mdf(13.0)).color(MUTED()));
                ui.add_sized([width, 34.0], egui::TextEdit::singleline(v)).labelled_by(l.id);
            });
        };
        ui.horizontal(|ui| {
            row(ui, "Nombre de la clínica", &mut w.name, 340.0);
            row(ui, "NIF/CIF", &mut w.nif, 180.0);
        });
        ui.horizontal(|ui| {
            row(ui, "Dirección postal", &mut w.address, 340.0);
            row(ui, "Teléfono", &mut w.phone, 180.0);
        });
        let bad_nif = !w.nif.trim().is_empty() && !crate::golive::nif_ok(&w.nif);
        if bad_nif {
            ui.label(RichText::new("El NIF no es válido: revise la letra o el número final.").font(mdf(13.5)).color(WARN));
        }
        muted(ui, "Se quitan los pacientes, las citas, las facturas, los gastos y los demás movimientos de ejemplo. Se quedan los tratamientos, para que ponga sus precios. Lo que deje en blanco se puede poner después.");
        ui.add_space(4.0);
        ui.checkbox(&mut w.notice, "Avisarme cuando haya una versión nueva").on_hover_text("Una consulta al día a la página donde se publica el programa, sin datos de la clínica");
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let ok = !w.name.trim().is_empty() && !bad_nif;
            if ui.add_enabled(ok, egui::Button::new(RichText::new("Empezar con mi clínica").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                start = true;
            }
            if ui.add_enabled(ok, egui::Button::new("Empezar y traer mis datos de otro programa")).clicked() {
                import = true;
            }
        });
    });
    if look {
        // el aviso no depende de con qué datos se empiece
        if w.notice {
            app.db.config.update_notice = true;
            app.changed();
        }
        return;
    }
    if join {
        crate::screens::puestos::join(app, ctx);
        return;
    }
    if (start || import) && crate::screens::marcha::start_empty(app) {
        let c = &mut app.db.config;
        // lo que no se ha puesto queda vacío: mejor que falte a que salga lo de ejemplo
        (c.name, c.nif, c.phone, c.address) = (w.name.trim().into(), w.nif.trim().to_uppercase(), w.phone.trim().into(), w.address.trim().into());
        c.email.clear();
        c.update_notice = w.notice;
        app.changed();
        crate::screens::config::open(app, if import { crate::screens::config::CfgTab::Importar } else { crate::screens::config::CfgTab::Marcha });
        return;
    }
    app.login.welcome = Some(w);
}

fn create_recovery_code(app: &mut App) {
    match app.new_recovery_code() {
        Ok(code) => app.login.recovery_code = Some((app.user_id, code)),
        Err(e) => app.warn(format!("No se ha creado el código de recuperación. {e}")),
    }
}

/// Tarjeta de un usuario en la pantalla de acceso: avatar con iniciales,
/// nombre y perfil. Devuelve si se ha pulsado.
fn user_tile(ui: &mut Ui, app: &App, u: &User, w: f32) -> bool {
    let sel = app.login.selected == Some(u.id);
    let (r, resp) = ui.allocate_exact_size(vec2(w, 62.0), Sense::click());
    let label = format!("{} — {}", u.name, if u.active { u.profile.label() } else { "Bloqueado" });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    let color = u.doctor_id.and_then(|d| app.db.doctor(d)).map(|d| rgb(d.color)).unwrap_or(match u.profile {
        Profile::Direccion => VIOLET,
        Profile::Recepcion => INFO,
        _ => ACCENT,
    });
    let p = ui.painter();
    let (fill, stroke) = if sel {
        (ACCENT_SOFT, Stroke::new(1.5, ACCENT))
    } else if resp.hovered() {
        (crate::theme::WASH, Stroke::new(1.0, mix(BORDER(), ACCENT, 0.35)))
    } else {
        (CARD, Stroke::new(1.0, BORDER()))
    };
    p.rect(r, CornerRadius::same(14), fill, stroke, egui::StrokeKind::Inside);
    avatar(p, r.left_center() + vec2(29.0, 0.0), 17.0, &u.name, if u.active { color } else { SUBTLE() });
    let x = r.left() + 56.0;
    let max_w = r.right() - x - if sel { 28.0 } else { 10.0 };
    let one_line = |text: &str, font: egui::FontId, color: Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
        p.layout_job(job)
    };
    let name = one_line(&u.name, sbf(14.5), if sel { ACCENT_DARK } else { HEADING });
    p.galley(egui::pos2(x, r.center().y - name.size().y + 1.0), name, HEADING);
    let sub = if u.active { u.profile.label() } else { "Bloqueado" };
    let sub = one_line(sub, mdf(12.3), if u.active { MUTED() } else { DANGER });
    p.galley(egui::pos2(x, r.center().y + 2.0), sub, MUTED());
    if sel {
        let c = egui::pos2(r.right() - 17.0, r.center().y);
        p.circle_filled(c, 8.0, ACCENT);
        p.line_segment([c + vec2(-3.6, 0.2), c + vec2(-1.0, 2.8)], Stroke::new(1.8, Color32::WHITE));
        p.line_segment([c + vec2(-1.0, 2.8), c + vec2(3.8, -2.6)], Stroke::new(1.8, Color32::WHITE));
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// Diálogo de cambio de contraseña (obligatorio la primera vez).
pub fn change_pin_dialog(app: &mut App, ctx: &egui::Context) {
    if !app.login.show_change {
        return;
    }
    let Some(uid) = app.user_id else { return };
    let must = app.db.user(uid).map(|u| u.must_change).unwrap_or(false);
    crate::theme::modal("chpin").show(ctx, |ui| {
        ui.set_width(420.0);
        title(ui, "Cambiar contraseña", if must { "Está usando la contraseña inicial. Elija una propia para proteger los datos de los pacientes." } else { "" });
        if !must {
            ui.label(RichText::new("Contraseña actual").color(MUTED()));
            ui.add_sized([380.0, 36.0], egui::TextEdit::singleline(&mut app.login.old_pin).password(true));
        }
        ui.label(RichText::new("Nueva contraseña").color(MUTED()));
        ui.add_sized([380.0, 36.0], egui::TextEdit::singleline(&mut app.login.new_pin).password(true));
        ui.label(RichText::new("Repita la nueva contraseña").color(MUTED()));
        ui.add_sized([380.0, 36.0], egui::TextEdit::singleline(&mut app.login.new_pin2).password(true));
        if !app.login.error.is_empty() {
            ui.label(RichText::new(&app.login.error).color(DANGER));
        }
        ui.add_space(8.0);
        // Intro también guarda: si no, parece guardada y no lo está
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter)) && !app.login.new_pin2.is_empty();
        ui.horizontal(|ui| {
            if primary(ui, "Guardar").clicked() || enter {
                if app.login.new_pin != app.login.new_pin2 {
                    app.login.error = "Las contraseñas no coinciden.".into();
                } else {
                    let (old, new) = (app.login.old_pin.clone(), app.login.new_pin.clone());
                    match app.set_user_pin(uid, (!must).then_some(old.as_str()), &new, false) {
                        Ok(()) => {
                            app.login.show_change = false;
                            app.login.error.clear();
                            app.login.old_pin.clear();
                            app.login.new_pin.clear();
                            app.login.new_pin2.clear();
                            app.notify("Contraseña cambiada.");
                            // el código anterior ya no vale: Dirección sale de aquí con otro
                            if app.db.user(uid).is_some_and(|u| u.profile == Profile::Direccion) {
                                create_recovery_code(app);
                                // la primera vez, si no hay más que lo de ejemplo y no es que
                                // los datos de la clínica no se hayan podido abrir
                                if must && app.remote.is_none() && !app.unopened() && crate::golive::untouched(&app.db) {
                                    app.login.welcome = Some(Welcome::of(Some(uid)));
                                }
                            }
                        }
                        Err(e) => app.login.error = e,
                    }
                }
            }
            if ui.button(if must { "Ahora no" } else { "Cancelar" }).clicked() {
                app.login.show_change = false;
                app.login.error.clear();
                app.login.old_pin.clear();
                app.login.new_pin.clear();
                app.login.new_pin2.clear();
                if must {
                    app.warn("La contraseña no se ha cambiado: sigue siendo la inicial (0000, o la que le asignó Dirección).");
                }
            }
        });
    });
}

/// Activación del código del móvil: código QR para la app, la clave para
/// escribirla a mano y un código de prueba para confirmar que la app la tiene.
fn enroll_card(app: &mut App, ui: &mut Ui, id: u32) {
    let Some((_, secret, _)) = app.login.enroll.clone() else { return };
    let name = app.db.user(id).map(|u| u.name.clone()).unwrap_or_default();
    let uri = crate::totp::uri(&secret, &format!("{name} ({})", app.db.config.name), "VeodarDental");
    let (mut confirm, mut cancel) = (false, false);
    ui.add_space(6.0);
    egui::Frame::new().fill(ROW_ALT).stroke(Stroke::new(1.0, HAIRLINE())).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            let _ = crate::screens::verifactu::draw_qr(ui, &uri, 176.0);
            ui.add_space(14.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.label(RichText::new(format!("Activar el código del móvil de {name}")).family(sb()).size(15.5).color(HEADING));
                muted(ui, "1. Instale en el móvil una app de autenticación: Google Authenticator, Microsoft Authenticator, FreeOTP…");
                muted(ui, "2. En la app, añada una cuenta escaneando este código QR (o escriba la clave a mano).");
                muted(ui, "3. Escriba aquí el código de 6 cifras que muestra la app para confirmarlo.");
                ui.label(RichText::new(format!("Clave: {}", crate::totp::grouped(&secret))).monospace().size(13.5).color(TEXT));
                ui.horizontal(|ui| {
                    if let Some(e) = app.login.enroll.as_mut() {
                        ui.add_sized([130.0, 34.0], egui::TextEdit::singleline(&mut e.2).id_salt("totp_enroll").char_limit(6).hint_text("000000"));
                    }
                    if primary(ui, "Confirmar y activar").clicked() {
                        confirm = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        cancel = true;
                    }
                });
            });
        });
    });
    if cancel {
        app.login.enroll = None;
    }
    if confirm {
        let code = app.login.enroll.as_ref().map(|e| e.2.clone()).unwrap_or_default();
        match app.enable_user_totp(id, &secret, &code) {
            Ok(()) => {
                app.login.enroll = None;
                // quien lo acaba de activar para sí mismo ya ha demostrado tener el móvil
                if app.user_id == Some(id) {
                    app.second_factor = true;
                }
                app.notify(format!("Código del móvil activado: desde ahora {name} entrará con su contraseña y el código de la app."));
            }
            Err(e) => app.warn(e),
        }
    }
}

/// Gestión de usuarios y registro de accesos (Configuración).
pub fn users_admin(app: &mut App, ui: &mut Ui) {
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            section(ui, "Usuarios y permisos");
            right_aligned(ui, |ui| {
                if ui.button("＋ Nuevo usuario").clicked() {
                    let id = app.db.new_id();
                    let name = if app.login.new_user.trim().is_empty() { format!("Usuario {id}") } else { std::mem::take(&mut app.login.new_user).trim().to_string() };
                    app.db.users.push(new_user(id, &name, Profile::Recepcion, None, "0000"));
                    app.login.edit_user = Some(id);
                    app.changed();
                }
                ui.add_sized([180.0, 34.0], egui::TextEdit::singleline(&mut app.login.new_user).hint_text("Nombre"));
            });
        });
        let docs: Vec<(u32, String)> = app.db.collaborators.iter().map(|c| (c.id, c.alias.clone())).collect();
        let me = app.user_id;
        let list = app.db.users.clone();
        for u in &list {
            ui.horizontal(|ui| {
                let sel = app.login.edit_user == Some(u.id);
                if ui.selectable_label(sel, RichText::new(&u.name).family(sb())).clicked() {
                    app.login.edit_user = Some(u.id);
                }
                pill(ui, u.profile.label(), INFO);
                if !u.active {
                    pill(ui, "Bloqueado", DANGER);
                }
                if u.must_change {
                    pill(ui, "Contraseña inicial", WARN);
                }
                if !u.totp_secret.is_empty() {
                    pill(ui, "Código del móvil", OK);
                }
            });
        }
        let centers: Vec<(u32, String)> = if app.db.multi_center() { app.db.centers.iter().filter(|c| c.active).map(|c| (c.id, c.name.clone())).collect() } else { vec![] };
        if let Some(id) = app.login.edit_user {
            ui.separator();
            let mut reset = false;
            let (mut totp_on, mut totp_off) = (false, false);
            let mut new_code = false;
            if let Some(u) = app.db.users.iter_mut().find(|u| u.id == id) {
                let before = serde_json::to_string(u).unwrap_or_default();
                ui.horizontal(|ui| {
                    field(ui, "Nombre", &mut u.name, 200.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Perfil").size(13.5).color(MUTED()));
                        crate::theme::combo("u_prof").width(210.0).selected_text(u.profile.label()).show_ui(ui, |ui| {
                            for p in Profile::ALL {
                                ui.selectable_value(&mut u.profile, p, p.label());
                            }
                        });
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Colaborador").size(13.5).color(MUTED()));
                        let cur = u.doctor_id.and_then(|d| docs.iter().find(|x| x.0 == d)).map(|x| x.1.clone()).unwrap_or_else(|| "—".into());
                        crate::theme::combo("u_doc").width(150.0).selected_text(cur).show_ui(ui, |ui| {
                            ui.selectable_value(&mut u.doctor_id, None, "—");
                            for (d, n) in &docs {
                                ui.selectable_value(&mut u.doctor_id, Some(*d), n);
                            }
                        });
                    });
                });
                ui.horizontal(|ui| {
                    if Some(u.id) != me && ui.checkbox(&mut u.active, "Activo").changed() && u.active {
                        // al reactivarlo, sus fallos anteriores ya no cuentan
                        u.failed_logins = 0;
                        u.last_failed = None;
                    }
                    ui.add_sized([160.0, 34.0], egui::TextEdit::singleline(&mut app.login.reset_pin).password(true).hint_text("Nueva contraseña"));
                    if ui.button("Asignar contraseña").clicked() {
                        reset = true;
                    }
                });
                // centros en los que trabaja: en los demás no da citas, no cobra
                // ni lleva la caja (lo comprueba el servidor)
                if !centers.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Centros").family(sb()));
                        let mut all = u.centers.is_empty();
                        if ui.checkbox(&mut all, "Todos").changed() {
                            u.centers = if all { vec![] } else { vec![centers[0].0] };
                        }
                        if !all {
                            for (cid, name) in &centers {
                                let mut on = u.centers.contains(cid);
                                if ui.checkbox(&mut on, name).changed() {
                                    if on {
                                        u.centers.push(*cid);
                                    } else if u.centers.len() > 1 {
                                        u.centers.retain(|x| x != cid);
                                    }
                                }
                            }
                        }
                    });
                    if !u.centers.is_empty() {
                        muted(ui, "En los demás centros no da citas, no cobra ni lleva la caja, y no ve sus cajas. Los pacientes y su historia son de toda la clínica.");
                    }
                }
                // segundo factor: el código de 6 cifras de una app del móvil
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Código del móvil al entrar").family(sb()));
                    if u.totp_secret.is_empty() {
                        pill(ui, "Sin activar", SUBTLE());
                        if ui.button("Activar el código del móvil").on_hover_text("Además de la contraseña, al entrar pedirá el código de 6 cifras de una app de autenticación del móvil").clicked() {
                            totp_on = true;
                        }
                    } else {
                        pill(ui, "Activado", OK);
                        if ui.button("Quitar el código del móvil").on_hover_text("Por ejemplo, si ha perdido el teléfono; después se puede activar de nuevo").clicked() {
                            totp_off = true;
                        }
                    }
                });
                // contraseña olvidada: Dirección la cambia con su código (a los demás se la asigna ella)
                if u.profile == Profile::Direccion {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Código de recuperación").family(sb()));
                        let has = !u.recovery_hash.is_empty();
                        pill(ui, if has { "Creado" } else { "Sin crear" }, if has { OK } else { WARN });
                        if Some(u.id) != me {
                            muted(ui, "Lo crea este usuario cuando entra.");
                        } else if ui.button(if has { "Crear otro código" } else { "Crear código de recuperación" }).on_hover_text("Para elegir otra contraseña desde la pantalla de entrada si la olvida. El anterior deja de valer.").clicked() {
                            new_code = true;
                        }
                    });
                }
                let perms: Vec<&str> = [
                    (Perm::Economia, "cobros y presupuestos"),
                    (Perm::Caja, "caja"),
                    (Perm::Facturacion, "facturas"),
                    (Perm::Informes, "informes"),
                    (Perm::Gastos, "gastos"),
                    (Perm::Almacen, "almacén"),
                    (Perm::Configuracion, "configuración y usuarios"),
                ]
                .iter()
                .filter(|(p, _)| u.profile.can(*p))
                .map(|(_, n)| *n)
                .collect();
                muted(ui, format!("Puede acceder a: agenda, pacientes, historia clínica{}{}", if perms.is_empty() { "" } else { ", " }, perms.join(", ")));
                if serde_json::to_string(u).unwrap_or_default() != before {
                    app.dirty = true;
                }
            }
            if new_code {
                create_recovery_code(app);
            }
            if totp_off {
                app.login.enroll = None;
                match app.disable_user_totp(id) {
                    Ok(()) => app.notify("Código del móvil quitado: al entrar solo se pedirá la contraseña."),
                    Err(e) => app.warn(e),
                }
            }
            if totp_on {
                match crate::totp::new_secret() {
                    Ok(s) => app.login.enroll = Some((id, s, String::new())),
                    Err(e) => app.warn(e),
                }
            }
            if app.login.enroll.as_ref().is_some_and(|e| e.0 == id) {
                enroll_card(app, ui, id);
            }
            if reset {
                let pin = std::mem::take(&mut app.login.reset_pin);
                match app.set_user_pin(id, None, &pin, Some(id) != me) {
                    Ok(()) if Some(id) == me => {
                        app.notify("Contraseña cambiada.");
                        if app.db.user(id).is_some_and(|u| u.profile == Profile::Direccion) {
                            create_recovery_code(app);
                        }
                    }
                    Ok(()) => {
                        app.notify("Contraseña asignada. El usuario deberá cambiarla al entrar.");
                    }
                    Err(e) => app.warn(e),
                }
            }
        }
    });
    ui.add_space(10.0);
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        section(ui, "Registro de accesos");
        let tbl = Table::new("acc", vec![("Fecha", 160.0), ("Usuario", 180.0), ("Evento", 360.0)]);
        tbl.header(ui);
        let mut list = app.db.access_log.clone();
        list.reverse();
        if list.is_empty() {
            empty_state(ui, "Sin registros.");
        }
        for (i, l) in list.iter().take(25).enumerate() {
            tbl.row(ui, i, false, &[cell(l.when.format("%d/%m/%Y %H:%M:%S").to_string()), cell(&l.user), cellc(&l.event, if l.ok { TEXT } else { DANGER })]);
        }
    });
}
