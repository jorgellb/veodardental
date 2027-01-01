pub mod agenda;
pub mod albaranes;
pub mod alertas;
pub mod almacen;
pub mod autorizaciones;
pub mod avisos;
pub mod ayuda;
pub mod bancos;
pub mod caja;
pub mod campanas;
pub mod centros;
pub mod cita_online;
pub mod cobros;
pub mod comunicaciones;
pub mod config;
pub mod correo;
pub mod datafono;
pub mod derechos;
pub mod documentos;
pub mod encuestas;
pub mod esterilizacion;
pub mod evolucion;
pub mod facturas;
pub mod fichas;
pub mod gastos;
pub mod gestoria;
pub mod grupo;
pub mod herramientas;
pub mod ia;
pub mod imagenes;
pub mod importar;
pub mod informes;
pub mod inicio;
pub mod jornada;
pub mod laboratorio;
pub mod llamadas;
pub mod llamar;
pub mod login;
pub mod marcha;
pub mod mi_espacio;
pub mod migrar;
pub mod mutuas;
pub mod odg_paint;
pub mod odontograma;
pub mod ortodoncia;
pub mod pacientes;
pub mod pagos;
pub mod papelera;
pub mod pedir_ayuda;
pub mod perio;
pub mod presupuestos;
pub mod puestos;
pub mod recalls;
pub mod recetas;
pub mod remesas;
pub mod salud;
pub mod soporte;
pub mod tareas;
pub mod tarifas;
pub mod teeth;
pub mod visor3d;
pub mod whatsapp;

use crate::app::{App, ConfirmAction, Dialog};
use crate::theme::*;
use chrono::NaiveDate;
use egui::RichText;

/// Estado de filtros y selecciones de las pantallas de listado.
pub struct ListsState {
    pub patient_list_open: bool,
    pub patient_filter: String,
    pub patient_only_debt: bool,
    pub budget_filter: Option<crate::model::BudgetState>,
    pub budget_text: String,
    /// En Presupuestos, la lista de aceptados sin cita en vez del libro.
    pub budget_no_appt: bool,
    pub recall_filter: Option<crate::model::RecallState>,
    pub recall_until_today: bool,
    pub report_from: NaiveDate,
    pub report_to: NaiveDate,
    pub report_tab: usize,
    /// Filtros de los informes (ninguno = todos).
    pub report_center: Option<u32>,
    pub report_doctor: Option<u32>,
    /// Fecha a la que se calcula la deuda de los pacientes.
    pub report_debt_at: NaiveDate,
    pub tariff_sel: u32,
    pub treat_filter: String,
    pub treat_sel: Option<String>,
    pub collab_sel: Option<u32>,
    pub cash_counts: [u32; 15],
    pub cash_move_amount: f64,
    pub cash_move_text: String,
    pub cash_opening: f64,
    /// Se ha pedido cerrar una caja que no cuadra.
    pub cash_confirm: bool,
    /// Cobro de una liquidación que se está apuntando (cuál y cuánto).
    pub claim_pay: Option<(u32, f64)>,
    /// Caja que se ve si hay más de una abierta (dos puestos la abrieron a la vez).
    pub cash_view: Option<u32>,
    pub pay_from: NaiveDate,
    pub pay_to: NaiveDate,
    pub pay_method: Option<String>,
    pub history_filter: Option<crate::model::TxState>,
    pub reject_reason: String,
    pub inv_from: NaiveDate,
    pub inv_to: NaiveDate,
    /// Fechas de «Facturas anteriores» (las de arriba son las de las liquidaciones).
    pub old_from: NaiveDate,
    pub old_to: NaiveDate,
    pub inv_text: String,
    pub fact_tab: u8,
    pub claim_tariff: u32,
    /// Listado para la gestoría: el mes, qué lista se ve, si lleva el nombre de
    /// los tratamientos y dónde se guardó la última vez.
    pub gest_month: crate::gestoria::Month,
    pub gest_list: u8,
    pub gest_names: bool,
    pub gest_saved: Option<std::path::PathBuf>,
    /// Se ven los códigos que da la gestoría (ver `albaranes`) o las columnas de su
    /// plantilla, y el fichero de la que se acaba de elegir.
    pub gest_codes: bool,
    pub gest_template: String,
    /// Cuestionario de salud que se está escribiendo (sus avisos pasan a la
    /// ficha al terminar).
    pub health_edit: Option<crate::health::HealthForm>,
    pub perio_sel: Option<u32>,
    pub perio_tooth: Option<u8>,
    /// Desplazamiento inicial de la ficha del paciente (para capturas de pantalla).
    pub scroll_to: Option<f32>,
    /// Apartado abierto en Configuración.
    pub cfg_tab: crate::screens::config::CfgTab,
    /// Libros registro (Configuración › Facturación): año y último resultado.
    pub books_year: i32,
    pub books_result: Option<Result<(std::path::PathBuf, Vec<String>), String>>,
}

impl Default for ListsState {
    fn default() -> Self {
        let t = crate::model::today();
        Self {
            books_year: chrono::Datelike::year(&t),
            books_result: None,
            patient_list_open: false,
            patient_filter: String::new(),
            patient_only_debt: false,
            budget_filter: None,
            budget_text: String::new(),
            budget_no_appt: false,
            recall_filter: Some(crate::model::RecallState::Pendiente),
            recall_until_today: false,
            report_from: t - chrono::Duration::days(90),
            report_to: t,
            report_tab: 0,
            report_center: None,
            report_doctor: None,
            report_debt_at: t,
            tariff_sel: 2,
            treat_filter: String::new(),
            treat_sel: None,
            collab_sel: Some(1),
            cash_counts: [0; 15],
            cash_move_amount: 0.0,
            cash_move_text: String::new(),
            cash_opening: 150.0,
            cash_confirm: false,
            claim_pay: None,
            cash_view: None,
            pay_from: t - chrono::Duration::days(30),
            pay_to: t,
            pay_method: None,
            history_filter: None,
            reject_reason: String::new(),
            inv_from: chrono::NaiveDate::from_ymd_opt(chrono::Datelike::year(&t), 1, 1).unwrap_or(t),
            inv_to: t,
            // el programa se publicó en 2026: desde ahí están todas
            old_from: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap_or(t),
            old_to: t,
            inv_text: String::new(),
            fact_tab: 3,
            claim_tariff: 2,
            // el último mes completo, que es el que se entrega
            gest_month: crate::gestoria::Month::of(t).prev(),
            gest_list: 0,
            gest_names: true,
            gest_saved: None,
            gest_codes: false,
            gest_template: String::new(),
            health_edit: None,
            perio_sel: None,
            perio_tooth: None,
            scroll_to: None,
            cfg_tab: Default::default(),
        }
    }
}

/// Dibuja un código QR (con su margen blanco) de `size` puntos de lado.
pub fn draw_qr(ui: &mut egui::Ui, text: &str, size: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, egui::CornerRadius::same(6), egui::Color32::WHITE);
    if let Some((w, bits)) = crate::verifactu::qr_matrix(text) {
        let n = (w + 4) as f32;
        let m = size / n;
        for (i, dark) in bits.iter().enumerate() {
            if *dark {
                let x = rect.min.x + ((i % w) as f32 + 2.0) * m;
                let y = rect.min.y + ((i / w) as f32 + 2.0) * m;
                p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(m + 0.3, m + 0.3)), 0.0, egui::Color32::BLACK);
            }
        }
    }
    p.rect_stroke(rect, egui::CornerRadius::same(6), egui::Stroke::new(1.0, crate::theme::BORDER()), egui::StrokeKind::Inside);
    resp
}

/// Selector de fecha compacto: día anterior / siguiente / hoy y edición dd/mm/aaaa.
/// En la ficha de algo, `id` lleva su número: lo que se escribe es de esa ficha.
pub fn date_picker(ui: &mut egui::Ui, id: &str, d: &mut NaiveDate) -> bool {
    let mut changed = false;
    ui.push_id(id, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if crate::theme::arrow_button(ui, true, "Día anterior").clicked() {
                *d -= chrono::Duration::days(1);
                changed = true;
            }
            let key = ui.scope_id().with("txt");
            // lo escrito, la fecha que se veía entonces y el último fotograma con la casilla
            type Typed = (String, NaiveDate, u64);
            let pass = ui.ctx().cumulative_pass_nr();
            let typed: Option<Typed> = ui.data_mut(|m| m.get_temp(key));
            let mut txt = typed.as_ref().map_or_else(|| crate::model::fmt_date(*d), |t| t.0.clone());
            let r = ui.add_sized([112.0, 34.0], egui::TextEdit::singleline(&mut txt).align(egui::Align2::CENTER_TOP));
            if r.changed() {
                // vale según se escribe, salvo «19» y «20», que pueden ser el
                // principio de 1985 o de 2026: esos, al salir de la casilla
                let year = txt.trim().rsplit(['/', '-', '.', ' ']).next().unwrap_or("");
                if (year.len() == 4 || (year.len() == 2 && !matches!(year, "19" | "20")))
                    && let Some(nd) = crate::model::parse_day(&txt)
                {
                    *d = nd;
                    changed = true;
                }
                ui.data_mut(|m| m.insert_temp::<Typed>(key, (txt, *d, pass)));
            } else if let Some((t, was, seen)) = typed {
                if r.has_focus() {
                    ui.data_mut(|m| m.insert_temp::<Typed>(key, (t, was, pass)));
                } else {
                    ui.data_mut(|m| m.remove_temp::<Typed>(key));
                    // si la casilla se dejó de ver, o la fecha ya es otra, puede
                    // ser la de otra ficha: lo que quedó a medias no vale
                    if seen + 1 >= pass
                        && was == *d
                        && let Some(nd) = crate::model::parse_day(&t)
                        && nd != *d
                    {
                        *d = nd;
                        changed = true;
                    }
                }
            }
            if crate::theme::arrow_button(ui, false, "Día siguiente").clicked() {
                *d += chrono::Duration::days(1);
                changed = true;
            }
        });
    });
    changed
}

/// Selector de tratamiento con buscador. Con un catálogo real (el de GESDEN
/// tiene cientos de actos) una lista sin buscar es imposible de usar: se
/// escribe parte del nombre, del código o del grupo y se elige. Solo ofrece
/// los tratamientos de la tarifa del paciente. Devuelve si cambió.
#[allow(clippy::too_many_arguments)]
pub fn treatment_picker(ui: &mut egui::Ui, id: &str, db: &crate::model::Db, tariff_id: u32, code: &mut String, width: f32, keep: impl Fn(&crate::model::Treatment) -> bool, show: impl Fn(&crate::model::Treatment) -> String) -> bool {
    use crate::model::fold;
    let mut changed = false;
    let cur = db.treatment(code).filter(|t| db.treatment_offered(t, tariff_id)).map(&show).unwrap_or_else(|| "Elegir tratamiento…".into());
    let qkey = egui::Id::unique(("tpick_q", id));
    crate::theme::combo(("tpick", id)).width(width).height(440.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).selected_text(cur).show_ui(ui, |ui| {
        let mut q: String = ui.data_mut(|d| d.get_temp(qkey)).unwrap_or_default();
        let r = ui.add(egui::TextEdit::singleline(&mut q).hint_text("🔍 Buscar por nombre, código o grupo").desired_width(width.max(280.0)));
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(qkey, q.clone()));
        }
        if q.is_empty() && !r.has_focus() {
            r.request_focus();
        }
        let f = fold(q.trim());
        let mut last = String::new();
        let mut n = 0;
        for t in db.treatments_for(tariff_id).filter(|t| keep(t)) {
            if !f.is_empty() && !(fold(&t.description).contains(&f) || fold(&t.group).contains(&f) || fold(&t.code).contains(&f)) {
                continue;
            }
            if t.group != last {
                ui.label(RichText::new(&t.group).size(12.5).color(MUTED()));
                last = t.group.clone();
            }
            if ui.selectable_label(*code == t.code, show(t)).clicked() {
                *code = t.code.clone();
                changed = true;
                ui.data_mut(|d| d.remove::<String>(qkey));
                ui.close();
            }
            n += 1;
        }
        if n == 0 {
            ui.label(RichText::new("Ningún tratamiento coincide con la búsqueda").color(MUTED()));
        }
    });
    changed
}

pub fn dialogs(app: &mut App, ctx: &egui::Context) {
    if app.tasks.open && matches!(app.dialog, Dialog::None) {
        tareas::window(app, ctx);
    }
    let dialog = std::mem::replace(&mut app.dialog, Dialog::None);
    app.dialog = match dialog {
        Dialog::None => Dialog::None,
        Dialog::Appointment(d) => agenda::appt_dialog(app, ctx, d),
        Dialog::Payment(d) => cobros::pay_dialog(app, ctx, d),
        Dialog::NewPatient(p) => pacientes::new_dialog(app, ctx, p),
        Dialog::Budget(id) => presupuestos::edit_dialog(app, ctx, id),
        Dialog::Invoice(id) => facturas::invoice_dialog(app, ctx, id),
        Dialog::Call(d) => llamar::dialog(app, ctx, d),
        Dialog::Confirm { text, action } => {
            let mut keep = true;
            crate::theme::modal("confirm").show(ctx, |ui| {
                ui.set_width(360.0);
                section(ui, "Confirmar");
                ui.label(&text);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if danger(ui, "Sí, continuar").clicked() {
                        run_confirm(app, action.clone());
                        keep = false;
                    }
                    if ui.button("Cancelar").clicked() {
                        keep = false;
                    }
                });
            });
            if keep { Dialog::Confirm { text, action } } else { app.dialog_take_or_none() }
        }
    };
}

impl App {
    /// Tras cerrar un diálogo, conserva cualquier otro que se haya abierto mientras tanto.
    pub fn dialog_take_or_none(&mut self) -> Dialog {
        std::mem::replace(&mut self.dialog, Dialog::None)
    }
}

/// Pregunta antes de borrar un tratamiento del historial (o avisa de por qué
/// no se puede: está facturado o liquidado a la mutua).
pub fn ask_delete_entry(app: &mut App, id: u32) {
    if let Err(e) = app.db.can_delete_entry(id) {
        app.warn(e);
        return;
    }
    let returns = app.db.stock_moves.iter().any(|m| m.entry_id == Some(id));
    let text = if returns { "¿Borrar este tratamiento del historial? El material que gastó vuelve al almacén." } else { "¿Borrar este tratamiento del historial?" };
    app.dialog = Dialog::Confirm { text: text.into(), action: ConfirmAction::DeleteEntry(id) };
}

fn run_confirm(app: &mut App, action: ConfirmAction) {
    match action {
        ConfirmAction::DeleteAppointment(id) => {
            app.db.audit("Borrar cita", &format!("cita #{id}"));
            // con señal pagada: hay que devolverla (sin la cita, nadie se acordaría)
            let done = app.db.appointments.iter().any(|a| a.id == id && a.state == crate::model::ApptState::Finalizada);
            let deposit = if done { None } else { app.db.deposit_on_cancel(id, false, crate::model::now()) };
            app.db.appointments.retain(|a| a.id != id);
            app.db.refresh_recalls(app.today);
            app.notify(deposit.map_or("Cita eliminada. Está en la papelera 30 días.".to_string(), |m| format!("Cita eliminada (está en la papelera). {m}")));
        }
        ConfirmAction::DeleteEntry(id) => {
            if let Err(e) = app.db.delete_entry(id) {
                app.warn(e);
                return;
            }
            app.notify("Tratamiento borrado del historial.");
        }
        ConfirmAction::DeleteBudget(id) => {
            if let Some(why) = app.db.plan_locked(id) {
                app.warn(format!("No se puede borrar: {why}."));
                return;
            }
            app.db.audit("Borrar presupuesto", &format!("presupuesto #{id}"));
            app.db.budgets.retain(|b| b.id != id);
            for e in app.db.entries.iter_mut() {
                if e.budget_id == Some(id) {
                    e.budget_id = None;
                }
            }
            app.notify("Presupuesto borrado. Está en la papelera 30 días.");
        }
        ConfirmAction::ResetSample => {
            app.db = crate::model::Db::sample(app.today);
            app.patient = app.db.patients.first().map(|p| p.id);
            app.notify("Datos de ejemplo restaurados.");
        }
        ConfirmAction::StartEmpty => {
            if !marcha::start_empty(app) {
                return;
            }
        }
    }
    app.changed();
}
