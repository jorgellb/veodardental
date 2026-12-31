//! Ventana de la papelera: lo borrado en los últimos 30 días y «Recuperar».

use crate::app::{App, Screen};
use crate::model::{Db, now};
use crate::papelera::{self as bin, Item};
use crate::theme::*;
use egui::{RichText, Ui, vec2};

#[derive(Default)]
pub struct Trash {
    pub open: bool,
    /// Lo que hay, o por qué no se puede ver.
    items: Option<Result<Vec<Item>, String>>,
}

impl Trash {
    /// Para las capturas: una cita y un presupuesto recién borrados.
    pub fn sample(db: &Db) -> Trash {
        let gone =
            |list: &str, key: u32, json: Result<String, serde_json::Error>, h: i64| Item {
                list: list.into(), key: key.to_string(), json: json.unwrap_or_default(), entries: vec![], when: now() - chrono::Duration::hours(h), user: "Recepción".into()
            };
        let items = db.appointments.iter().rev().take(2).map(|a| gone("appointments", a.id, serde_json::to_string(a), 1)).chain(db.budgets.iter().take(1).map(|b| gone("budgets", b.id, serde_json::to_string(b), 26)));
        Trash { open: true, items: Some(Ok(items.collect())) }
    }
}

/// La pantalla en la que se ve cada cosa: quien no la abre, no la recupera.
fn screen_of(list: &str) -> Screen {
    match list {
        "appointments" => Screen::Agenda,
        "budgets" => Screen::Presupuestos,
        "expenses" => Screen::Gastos,
        "contacts" => Screen::Listin,
        "prescriptions" => Screen::Imagenes,
        _ => Screen::Pacientes,
    }
}

pub fn open(app: &mut App) {
    app.trash = Trash { open: true, items: None };
}

/// Lo borrado que puede recuperar quien ha entrado.
pub fn list(app: &mut App) -> Result<Vec<Item>, String> {
    // lo que se acabe de borrar, también
    if app.dirty && app.data_ready() && (app.persist || app.remote.is_some()) {
        app.save_now()?;
        app.dirty = false;
    }
    let all = match &app.remote {
        Some(r) => r.bin()?,
        None if app.persist => bin::missing(bin::read(&crate::model::Db::path(), crate::model::now())?, |l, k| bin::in_db(&app.db, l, k)),
        None => return Err("Con los datos de ejemplo no se guarda nada, tampoco lo borrado.".into()),
    };
    Ok(all.into_iter().filter(|i| app.allowed(screen_of(&i.list))).collect())
}

pub fn put_back(app: &mut App, i: &Item) -> Result<Option<String>, String> {
    let note = match app.remote.clone() {
        Some(r) => {
            let n = r.bin_put_back(&i.list, &i.key)?;
            app.sync_with_server();
            n
        }
        None => bin::put_back(&mut app.db, i)?,
    };
    app.db.refresh_recalls(app.today);
    app.changed();
    Ok(note)
}

pub fn window(app: &mut App, ctx: &egui::Context) {
    if !app.trash.open {
        return;
    }
    if app.trash.items.is_none() {
        let l = list(app);
        app.trash.items = Some(l);
    }
    let screen = ctx.content_rect().size();
    let width = (screen.x - 160.0).clamp(620.0, 900.0);
    let mut back: Option<Item> = None;
    let shown = modal("papelera").show(ctx, |ui| {
        ui.set_width(width);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Papelera").font(df(24.0)).color(HEADING));
            right_aligned(ui, |ui| {
                if ui.button("Cerrar").clicked() {
                    app.trash.open = false;
                }
            });
        });
        muted(ui, format!("Lo borrado se guarda {} días. Al recuperarlo vuelve a su sitio, como estaba.", bin::DAYS));
        ui.add_space(8.0);
        match app.trash.items.as_ref() {
            Some(Err(e)) => {
                ui.label(RichText::new(e).color(WARN));
            }
            Some(Ok(v)) if v.is_empty() => empty_state(ui, "No hay nada borrado en los últimos 30 días."),
            Some(Ok(v)) => {
                egui::ScrollArea::vertical().max_height((screen.y - 260.0).clamp(200.0, 520.0)).auto_shrink([false, true]).show(ui, |ui| {
                    for i in v {
                        if row(ui, i, &app.db) {
                            back = Some(i.clone());
                        }
                    }
                });
            }
            None => {}
        }
    });
    if shown.should_close() {
        app.trash.open = false;
    }
    if let Some(i) = back {
        match put_back(app, &i) {
            Ok(None) => app.notify(format!("{} de vuelta en su sitio.", i.kind())),
            Ok(Some(n)) => app.warn(format!("{} de vuelta en su sitio. {n}", i.kind())),
            Err(e) => app.warn(e),
        }
        app.trash.items = None;
    }
}

/// Una fila; devuelve si se ha pulsado «Recuperar».
fn row(ui: &mut Ui, i: &Item, db: &Db) -> bool {
    let mut hit = false;
    ui.horizontal(|ui| {
        ui.set_min_height(46.0);
        ui.set_width(ui.available_width() - 10.0);
        right_aligned(ui, |ui| {
            hit = ui.button("Recuperar").clicked();
            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
                ui.add(egui::Label::new(RichText::new(format!("{}: {}", i.kind(), i.describe(db))).font(sbf(14.5)).color(TEXT)).truncate());
                let by = if i.user.is_empty() { String::new() } else { format!(" por {}", i.user) };
                muted(ui, format!("Borrado el {}{by}", i.when.format("%d/%m/%Y a las %H:%M")));
            });
        });
    });
    ui.separator();
    hit
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_tests::{laptop, steps};
    use egui_kittest::kittest::Queryable;

    /// Desde la agenda se abre la papelera y «Recuperar» devuelve la cita.
    #[test]
    fn a_deleted_appointment_is_put_back_with_one_click() {
        let mut h = laptop();
        h.state_mut().screen = Screen::Agenda;
        steps(&mut h, 3);
        h.get_by_label("🗑 Papelera").click();
        steps(&mut h, 3);
        assert!(h.query_by_label_contains("tampoco lo borrado").is_some(), "con los de ejemplo lo dice");
        let a = h.state().db.appointments[1].clone();
        h.state_mut().db.appointments.retain(|x| x.id != a.id);
        let item = Item { list: "appointments".into(), key: a.id.to_string(), json: serde_json::to_string(&a).unwrap(), entries: vec![], when: crate::model::now(), user: "Recepción".into() };
        h.state_mut().trash.items = Some(Ok(vec![item]));
        steps(&mut h, 3);
        assert!(h.query_by_label_contains("por Recepción").is_some());
        h.get_by_label("Recuperar").click();
        steps(&mut h, 3);
        assert!(h.state().db.appointments.iter().any(|x| x.id == a.id));
    }
}
