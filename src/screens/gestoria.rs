//! Gestoría: el listado de cada mes para que ella haga las facturas, las
//! liquidaciones a las mutuas y, si las hay, las facturas de versiones
//! anteriores.

use crate::app::{App, PatTab};
use crate::gestoria::{Listing, delivered, save};
use crate::model::*;
use crate::theme::*;
use egui::{RichText, Ui};

pub fn folder() -> std::path::PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join(format!("vd_gestoria_pantalla_{}", std::process::id()));
    }
    crate::paths::documents().join(crate::brand::DIR).join("gestoria")
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let old = !app.db.invoices.is_empty();
    if !old && app.lists.fact_tab == 2 {
        app.lists.fact_tab = 0;
    }
    ui.horizontal(|ui| {
        for (k, label) in [(3, "Enviar a la gestoría"), (0, "Listado del mes"), (1, "Liquidaciones a mutuas"), (2, "Facturas anteriores")] {
            if (k != 2 || old) && ui.selectable_label(app.lists.fact_tab == k, label).clicked() {
                app.lists.fact_tab = k;
            }
        }
    });
    match app.lists.fact_tab {
        1 => crate::screens::mutuas::show(app, ui),
        2 => crate::screens::facturas::show(app, ui),
        3 => crate::screens::albaranes::show(app, ui),
        _ => listing(app, ui),
    }
}

/// El mes del que se habla, con sus flechas.
pub(super) fn month_picker(app: &mut App, ui: &mut Ui) {
    let month = app.lists.gest_month;
    if arrow_button(ui, true, "Mes anterior").clicked() {
        app.lists.gest_month = month.prev();
    }
    ui.add_sized([180.0, 34.0], egui::Label::new(RichText::new(capital(&month.label())).font(sbf(15.5)).color(HEADING)));
    if ui.add_enabled_ui(month.next().first() <= app.today, |ui| arrow_button(ui, false, "Mes siguiente")).inner.clicked() {
        app.lists.gest_month = month.next();
    }
}

pub(super) fn warning(ui: &mut Ui, t: impl Into<String>) {
    ui.label(RichText::new(t).font(mdf(13.5)).color(WARN));
}

/// A quién le falta el NIF, con el acceso a su ficha.
pub(super) fn no_nif(app: &mut App, ui: &mut Ui, missing: &[(u32, String)]) {
    let n = missing.len();
    if n == 0 {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        warning(ui, if n == 1 { "⚠ A una persona le falta el NIF:".into() } else { format!("⚠ A {n} personas les falta el NIF:") });
        for (id, name) in missing.iter().take(8) {
            if ui.link(name).on_hover_text("Abrir su ficha").clicked() {
                app.open_patient(*id, PatTab::Filiacion);
            }
        }
        if n > 8 {
            muted(ui, format!("y {} más", n - 8));
        }
    });
}

fn listing(app: &mut App, ui: &mut Ui) {
    let month = app.lists.gest_month;
    let l = Listing::of(&app.db, month, app.lists.gest_names);
    ui.horizontal(|ui| {
        title(ui, "Listado para la gestoría", "Los tratamientos y cobros del mes, para que su gestoría haga las facturas");
        right_aligned(ui, |ui| {
            if ui.add_enabled_ui(!l.is_empty(), |ui| primary(ui, "⬇ Guardar en Excel")).inner.clicked() {
                match save(&mut app.db, &l, &folder(), app.today) {
                    Ok(p) => {
                        app.notify(format!("Guardado en {}", p.display()));
                        app.lists.gest_saved = Some(p);
                        app.changed();
                    }
                    Err(e) => app.warn(e),
                }
            }
            if app.lists.gest_saved.is_some()
                && ui.button("📂 Abrir la carpeta").clicked()
                && let Err(e) = crate::screens::imagenes::open_folder(&folder())
            {
                app.warn(e);
            }
        });
    });
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            month_picker(app, ui);
            ui.separator();
            ui.checkbox(&mut app.lists.gest_names, "Con el nombre de cada tratamiento").on_hover_text("Es un dato de salud. Sin marcar, pone «Servicios de odontología». Pregunte a su gestoría si lo necesita");
        });
        notices(app, ui, &l);
    });
    ui.add_space(8.0);
    let billed = l.done() - l.to_invoice();
    let w = kpi_w(ui, 3);
    ui.horizontal(|ui| {
        let sub = if billed.is_zero() { format!("{} en el mes", l.acts.len()) } else { format!("{billed} ya estaban en una factura anterior") };
        kpi(ui, w, "Tratamientos realizados", &l.done().to_string(), &sub, ACCENT);
        ui.add_space(4.0);
        kpi(ui, w, "Cobrado", &l.collected().to_string(), &format!("{} cobros", l.paid.len()), OK);
        ui.add_space(4.0);
        let n = l.insurers.len();
        kpi(ui, w, "Liquidado a mutuas", &l.insurers.iter().map(|c| c.amount).sum::<crate::cents::Cents>().to_string(), &format!("{n} {}", if n == 1 { "liquidación" } else { "liquidaciones" }), INFO);
    });
    ui.add_space(8.0);
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            for (k, label) in [(0, "Tratamientos"), (1, "Cobros")] {
                if ui.selectable_label(app.lists.gest_list == k, label).clicked() {
                    app.lists.gest_list = k;
                }
            }
            muted(ui, "No es una factura ni un borrador de factura.");
        });
        if app.lists.gest_list == 1 { payments(app, ui, &l) } else { acts(app, ui, &l) }
    });
}

/// Lo que hay que saber antes de entregarlo.
fn notices(app: &mut App, ui: &mut Ui, l: &Listing) {
    if app.sees_some_centers() {
        warning(ui, "⚠ Solo salen los centros que usted puede ver. El de toda la clínica lo saca Dirección.");
    }
    if l.month.has(app.today) {
        muted(ui, "El mes no ha terminado, pero ya puede guardarlo, y otra vez cuando haya más. Pregunte a su gestoría cada cuánto lo necesita: las facturas tienen plazo.");
    }
    if let Some(d) = delivered(&app.db, l) {
        let who = if d.user.is_empty() { String::new() } else { format!(" por {}", d.user) };
        muted(ui, format!("Guardado el {}{who}.", d.when.format("%d/%m/%Y a las %H:%M")));
        if d.changed {
            warning(ui, "⚠ El mes ha cambiado desde entonces: guárdelo otra vez y avise a su gestoría.");
        }
    }
    no_nif(app, ui, &l.without_nif());
}

fn acts(app: &mut App, ui: &mut Ui, l: &Listing) {
    // las columnas que no llevan nada en todo el mes no se enseñan
    let (other, before) = (l.acts.iter().any(|a| !a.who.patient.is_empty()), l.acts.iter().any(|a| !a.invoice.is_empty()));
    let mut cols = vec![("Fecha", 96.0), ("A nombre de", 220.0), ("NIF", 110.0), ("Concepto", 280.0), ("Importe", 110.0)];
    if other {
        cols.push(("Paciente", 190.0));
    }
    if before {
        cols.push(("Ya facturado", 120.0));
    }
    let tbl = Table::new(["gest_acts", "gest_acts_o", "gest_acts_b", "gest_acts_ob"][other as usize + 2 * before as usize], cols);
    tbl.header(ui);
    let mut open = None;
    egui::ScrollArea::vertical().id_salt("gest_acts_l").auto_shrink([false, false]).show(ui, |ui| {
        if l.acts.is_empty() {
            empty_state(ui, "Sin tratamientos realizados en este mes.");
        }
        for (i, a) in l.acts.iter().enumerate() {
            let mut cells = vec![cell(fmt_date(a.date)), cell(&a.who.name), cell(&a.who.nif), cell(&a.concept), cell(a.amount.to_string())];
            if other {
                cells.push(cell(&a.who.patient));
            }
            if before {
                cells.push(cellc(&a.invoice, MUTED()));
            }
            if tbl.row(ui, i, false, &cells).clicked() {
                open = Some(a.patient_id);
            }
        }
    });
    if let Some(id) = open {
        app.open_patient(id, PatTab::Cuenta);
    }
}

fn payments(app: &mut App, ui: &mut Ui, l: &Listing) {
    let other = l.paid.iter().any(|p| !p.who.patient.is_empty());
    let mut cols = vec![("Fecha", 96.0), ("Recibo", 110.0), ("A nombre de", 220.0), ("Concepto", 280.0), ("Forma de pago", 120.0), ("Importe", 110.0)];
    if other {
        cols.push(("Paciente", 190.0));
    }
    let tbl = Table::new(if other { "gest_paid_o" } else { "gest_paid" }, cols);
    tbl.header(ui);
    let mut open = None;
    egui::ScrollArea::vertical().id_salt("gest_paid_l").auto_shrink([false, false]).show(ui, |ui| {
        if l.paid.is_empty() {
            empty_state(ui, "Sin cobros en este mes.");
        }
        for (i, p) in l.paid.iter().enumerate() {
            let c = if p.amount.0 < 0 { DANGER } else { TEXT };
            let mut cells = vec![cell(fmt_date(p.date)), cell(&p.receipt), cell(&p.who.name), cell(&p.concept), cell(&p.method), cellc(p.amount.to_string(), c)];
            if other {
                cells.push(cell(&p.who.patient));
            }
            if tbl.row(ui, i, false, &cells).clicked() {
                open = Some(p.patient_id);
            }
        }
    });
    if let Some(id) = open {
        app.open_patient(id, PatTab::Cuenta);
    }
}

/// «diciembre de 2026» al principio de una línea.
pub(super) fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}
