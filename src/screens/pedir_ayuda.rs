//! «Que me ayude Veodar»: en las tareas que cuestan (traer los datos, montar la
//! red, ponerse en marcha), un mensaje ya escrito para pedir que lo haga Veodar.
//!
//! El programa no manda nada: abre el correo de la clínica o copia el texto, y lo
//! envía la persona después de leerlo. No lleva datos de pacientes.

use crate::app::App;
use crate::declaracion::CONTACT;
use crate::theme::*;
use egui::{RichText, Ui};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Topic {
    Datos,
    Red,
    Marcha,
    Otro,
}

impl Topic {
    pub const ALL: [Topic; 4] = [Topic::Datos, Topic::Red, Topic::Marcha, Topic::Otro];

    pub fn label(self) -> &'static str {
        match self {
            Topic::Datos => "Pasar los datos desde otro programa",
            Topic::Red => "Conectar los ordenadores o el servidor",
            Topic::Marcha => "Instalar y dejar todo configurado",
            Topic::Otro => "Otra cosa",
        }
    }

    /// Lo que Veodar necesita saber para contestar a la primera.
    fn questions(self) -> &'static str {
        match self {
            Topic::Datos => "Programa que usamos ahora: \nPacientes que tenemos, más o menos: ",
            Topic::Red => "Ordenadores que tenemos: \nQué pasa o qué necesitamos: ",
            Topic::Marcha => "Ordenadores que tenemos: \nCuándo querríamos empezar: ",
            Topic::Otro => "Qué necesitamos: ",
        }
    }
}

pub struct Ask {
    pub topic: Topic,
    pub text: String,
}

/// El mensaje, para completarlo. De la clínica va solo el nombre, si ya lo ha puesto.
fn draft(app: &App, t: Topic) -> String {
    let c = &app.db.config;
    let real = !crate::golive::untouched(&app.db) && !c.name.trim().is_empty();
    let who = if real { format!("Somos {} y usamos", c.name.trim()) } else { "Usamos".into() };
    format!("Hola. {who} VeodarDental {} en {}. Nos gustaría que nos ayudaran con esto: {}.\n\n{}\nTeléfono y mejor hora para llamarnos: \n\nGracias.", env!("CARGO_PKG_VERSION"), system(), t.label().to_lowercase(), t.questions())
}

fn system() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        _ => "Linux",
    }
}

fn mail_url(a: &Ask) -> String {
    let enc = crate::screens::comunicaciones::enc_pub;
    format!("mailto:{CONTACT}?subject={}&body={}", enc(&format!("VeodarDental: {}", a.topic.label().to_lowercase())), enc(&a.text))
}

/// Abre el mensaje para pedir ayuda con eso.
pub fn open(app: &mut App, t: Topic) {
    app.ask = Some(Ask { topic: t, text: draft(app, t) });
}

/// Una línea, encima de una tarea que cuesta: la pregunta y el botón.
pub fn offer(app: &mut App, ui: &mut Ui, question: &str, t: Topic) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(question).color(MUTED()));
        button(app, ui, t);
    });
    ui.add_space(8.0);
}

pub fn button(app: &mut App, ui: &mut Ui, t: Topic) {
    if ui.button("🤝 Que me ayude Veodar").on_hover_text("Un mensaje ya preparado para pedir que lo haga Veodar. No se envía nada hasta que usted lo mande.").clicked() {
        open(app, t);
    }
}

pub fn window(app: &mut App, ctx: &egui::Context) {
    let Some(mut a) = app.ask.take() else { return };
    let mut close = false;
    let mut change = None;
    crate::theme::modal("pedir_ayuda").show(ctx, |ui| {
        ui.set_width(600.0);
        let top = ui.cursor().top();
        title(ui, "Que me ayude Veodar", "El programa es gratis y puede hacerlo usted. Si prefiere que lo hagamos nosotros, eso sí se paga: le decimos antes el precio, por escrito.");
        let (_, body) = modal_body(ui, "pedir_ayuda_body", top, |ui| {
            ui.horizontal_wrapped(|ui| {
                for t in Topic::ALL {
                    if ui.selectable_label(a.topic == t, t.label()).clicked() && a.topic != t {
                        change = Some(t);
                    }
                }
            });
            ui.add_space(6.0);
            let l = ui.label(RichText::new("Complete el mensaje").font(mdf(13.0)).color(MUTED()));
            ui.add(egui::TextEdit::multiline(&mut a.text).desired_width(f32::INFINITY).desired_rows(10)).labelled_by(l.id);
            ui.label(RichText::new("No escriba datos de pacientes ni contraseñas.").color(WARN));
            muted(ui, format!("El programa no envía nada: lo manda usted desde su correo a {CONTACT}. Si no se abre el correo, copie el mensaje."));
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if primary(ui, "✉ Abrir mi correo").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(mail_url(&a)));
                app.notify("Se abre su programa de correo con el mensaje preparado.");
            }
            if secondary(ui, "Copiar el mensaje").clicked() {
                ui.ctx().copy_text(a.text.clone());
                app.notify(format!("Copiado. Envíelo a {CONTACT}."));
            }
            if secondary(ui, "Copiar la dirección").clicked() {
                ui.ctx().copy_text(CONTACT.into());
                app.notify("Dirección copiada.");
            }
            if ui.button("Cerrar").clicked() {
                close = true;
            }
        });
        body.end(ui);
    });
    if let Some(t) = change {
        // lo que ya se haya escrito no se pierde
        if a.text == draft(app, a.topic) {
            a.text = draft(app, t);
        }
        a.topic = t;
    }
    if !close {
        app.ask = Some(a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mail_goes_to_veodar_with_the_message_inside() {
        let url = mail_url(&Ask { topic: Topic::Datos, text: "Hola & adiós\n¿Sí?".into() });
        assert!(url.starts_with("mailto:info@veodar.com?subject="), "{url}");
        assert_eq!(url.matches('&').count(), 1, "el texto no añade campos: {url}");
        assert!(!url.contains('\n') && !url.contains(' ') && url.contains("%0A"), "{url}");
    }
}
