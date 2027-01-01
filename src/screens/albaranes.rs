//! «Enviar a la gestoría»: los tratamientos del mes en el formato de su programa
//! de facturación (ver `crate::albaranes`).

use super::gestoria::{capital, folder, month_picker, no_nif, warning};
use crate::albaranes::{self, Program};
use crate::app::{App, ChainOp, PatTab};
use crate::model::*;
use crate::theme::*;
use crate::users::Perm;
use egui::Ui;

pub fn show(app: &mut App, ui: &mut Ui) {
    let month = app.lists.gest_month;
    let (waiting, done, missing) = (albaranes::pending(&app.db, month, app.lists.gest_names), albaranes::batches(&app.db, month), albaranes::missing(&app.db.config.advisor));
    let all_centers = !app.sees_some_centers();
    let (mut send, mut again) = (false, None);
    ui.horizontal(|ui| {
        title(ui, "Enviar a la gestoría", "Los tratamientos del mes en un fichero para su programa: ella los importa y hace las facturas");
        right_aligned(ui, |ui| {
            send = ui.add_enabled_ui(!waiting.is_empty() && missing.is_empty() && all_centers, |ui| primary(ui, "⬇ Preparar el envío")).inner.clicked();
            if !done.is_empty()
                && ui.button("📂 Abrir la carpeta").clicked()
                && let Err(e) = crate::screens::imagenes::open_folder(&folder())
            {
                app.warn(e);
            }
        });
    });
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            month_picker(app, ui);
            ui.separator();
            ui.label("Su programa:");
            program_picker(app, ui);
            ui.separator();
            ui.checkbox(&mut app.lists.gest_names, "Con el nombre de cada tratamiento").on_hover_text("Es un dato de salud. Sin marcar, pone «Servicios de odontología». Pregunte a su gestoría si lo necesita");
        });
        codes(app, ui);
        if !missing.is_empty() {
            warning(ui, format!("⚠ Pida a su gestoría: {}.", missing.join(", ")));
        }
        if !all_centers {
            warning(ui, "⚠ El envío es de toda la clínica: lo hace quien ve todos los centros.");
        }
        for (m, n) in albaranes::late(&app.db, month) {
            ui.horizontal(|ui| {
                warning(ui, format!("⚠ En {} {} sin enviar.", m.label(), if n == 1 { "queda un tratamiento".into() } else { format!("quedan {n} tratamientos") }));
                if ui.link("Ver ese mes").clicked() {
                    app.lists.gest_month = m;
                }
            });
        }
        changes(app, ui);
        let mut nobody: Vec<(u32, String)> = vec![];
        for n in waiting.iter().filter(|n| n.party.nif.is_empty()) {
            if !nobody.iter().any(|(id, _)| *id == n.patient_id) {
                nobody.push((n.patient_id, n.party.name.clone()));
            }
        }
        no_nif(app, ui, &nobody);
        if month.has(app.today) {
            muted(ui, "El mes no ha terminado: puede enviar ya lo hecho y, después, lo que falte. Pregunte a su gestoría cada cuánto lo necesita: las facturas tienen plazo.");
        }
        egui::ScrollArea::vertical().id_salt("gest_batches").max_height(96.0).show(ui, |ui| {
            for b in done.iter().rev() {
                ui.horizontal(|ui| {
                    let n = if b.notes == 1 { "un albarán".into() } else { format!("{} albaranes", b.notes) };
                    ui.label(format!("✔ Envío {} · {} · {n} · {}", b.number, fmt_date(b.on), b.amount));
                    if small(ui, "Sacarlo otra vez").on_hover_text("El mismo envío, con los mismos números: si se perdió el fichero o si eligió otro programa. No lo importe dos veces").clicked() {
                        again = Some(b.number);
                    }
                });
            }
        });
    });
    ui.add_space(8.0);
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        let total: crate::cents::Cents = waiting.iter().map(|n| n.total()).sum();
        ui.horizontal(|ui| {
            section(ui, if waiting.len() == 1 { "Por enviar: un albarán" } else { "Por enviar" });
            muted(ui, if waiting.len() > 1 { format!("{} albaranes, {total}. Sin número de factura: lo pone su gestoría.", waiting.len()) } else { "Sin número de factura: lo pone su gestoría.".into() });
        });
        table(app, ui, &waiting, !done.is_empty());
    });
    if send {
        // primero, que se pueda hacer el fichero: lo enviado queda marcado
        let r = albaranes::files(&app.db, &waiting).and_then(|_| app.chain_op(ChainOp::ToAdvisor { month }));
        match r {
            Ok(n) => again = Some(n),
            Err(e) => app.warn(e),
        }
    }
    if let Some(n) = again {
        match albaranes::save(&app.db, n, app.lists.gest_names, &folder()) {
            Ok(p) => app.notify(format!("Guardado en {}. Mándelo por un medio seguro: lleva datos de los pacientes.", p.display())),
            Err(e) if send => app.warn(format!("{e} El envío {n} ya está apuntado: cuando lo arregle, pulse «Sacarlo otra vez».")),
            Err(e) => app.warn(e),
        }
    }
}

/// Qué programa usa la gestoría (es un ajuste de la clínica: lo cambia Dirección).
fn program_picker(app: &mut App, ui: &mut Ui) {
    let now = app.db.config.advisor.program();
    if !app.can(Perm::Configuracion) {
        ui.label(now.label()).on_hover_text("Lo cambia Dirección");
        return;
    }
    combo("gest_program").selected_text(now.label()).width(230.0).show_ui(ui, |ui| {
        for p in Program::ALL {
            if ui.selectable_label(p == now, p.label()).clicked() && p != now {
                app.db.config.advisor.program = p.key().into();
                app.changed();
            }
        }
    });
}

/// Qué sale para ese programa y los códigos que tiene que dar la gestoría.
fn codes(app: &mut App, ui: &mut Ui) {
    let p = app.db.config.advisor.program();
    muted(ui, p.about());
    if p.codes().is_empty() || !app.can(Perm::Configuracion) {
        return;
    }
    // con lo que hace falta ya puesto, se recogen: no cambian de un mes a otro
    let lacking = !albaranes::missing(&app.db.config.advisor).is_empty();
    app.lists.gest_codes |= lacking;
    if !app.lists.gest_codes || !lacking {
        let text = if app.lists.gest_codes { "Ocultar los códigos" } else { "Códigos que le da su gestoría ›" };
        if ui.link(text).clicked() {
            app.lists.gest_codes = !app.lists.gest_codes;
        }
    }
    if !app.lists.gest_codes {
        return;
    }
    let before = app.db.config.advisor.clone();
    ui.horizontal_wrapped(|ui| {
        for (c, label, needed) in p.codes() {
            field(ui, &format!("{label}{}", if *needed { " *" } else { "" }), app.db.config.advisor.code_mut(*c), 128.0);
        }
    });
    if app.db.config.advisor != before {
        app.changed();
    }
}

/// Lo que ha cambiado después de enviarlo.
fn changes(app: &mut App, ui: &mut Ui) {
    let list = albaranes::changed(&app.db);
    if list.is_empty() {
        return;
    }
    warning(ui, "⚠ Ha cambiado después de enviarlo. Dígaselo a su gestoría, por si ya ha hecho la factura:");
    let mut told = None;
    for c in list.iter().take(6) {
        ui.horizontal(|ui| {
            let now = c.now.map_or("ya no está hecho".to_string(), |n| n.to_string());
            if ui.link(format!("Albarán {} · {}: {} → {now}", c.note, c.what, c.was)).on_hover_text("Abrir su ficha").clicked() {
                app.open_patient(c.patient_id, PatTab::Historial);
            }
            if small(ui, "Ya lo he avisado").clicked() {
                told = Some(c.entry);
            }
        });
    }
    if list.len() > 6 {
        muted(ui, format!("y {} más", list.len() - 6));
    }
    if let Some(entry) = told
        && let Err(e) = app.chain_op(ChainOp::AdvisorTold { entry })
    {
        app.warn(e);
    }
}

fn table(app: &mut App, ui: &mut Ui, notes: &[albaranes::Note], sent: bool) {
    let tbl = Table::new("gest_notes", vec![("Albarán", 80.0), ("Fecha", 96.0), ("A nombre de", 220.0), ("NIF", 110.0), ("Conceptos", 360.0), ("Importe", 110.0)]);
    tbl.header(ui);
    let mut open = None;
    egui::ScrollArea::vertical().id_salt("gest_notes_l").auto_shrink([false, false]).show(ui, |ui| {
        if notes.is_empty() {
            empty_state(ui, if sent { "Todo lo de este mes está enviado." } else { "Sin tratamientos realizados en este mes." });
        }
        for (i, n) in notes.iter().enumerate() {
            let what: Vec<&str> = n.lines.iter().map(|l| l.concept.as_str()).collect();
            let cells = [cell(n.number.to_string()), cell(fmt_date(n.date)), cell(&n.party.name), cell(&n.party.nif), cell(capital(&what.join(", "))), cell(n.total().to_string())];
            if tbl.row(ui, i, false, &cells).clicked() {
                open = Some(n.patient_id);
            }
        }
    });
    if let Some(id) = open {
        app.open_patient(id, PatTab::Cuenta);
    }
}
