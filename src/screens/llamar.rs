//! «A quién llamar»: la lista del día y el cuadro de cada llamada (ver `llamar`).

use crate::app::{App, Dialog, PatTab, Screen};
use crate::llamar::*;
use crate::model::*;
use crate::theme::*;
use egui::{RichText, Ui};

/// Filas que se enseñan: las demás van detrás, y nadie llama a más en un día.
const SHOWN: usize = 150;

#[derive(Default)]
pub struct CallsState {
    pub filter: Option<Kind>,
    /// Las llamadas ya hechas hoy, en vez de las que faltan.
    pub done: bool,
    /// Se le está dando cita o abriendo el presupuesto desde la llamada: al
    /// cerrar ese cuadro se ve en qué ha quedado (ver [`settle`]).
    pub giving: Option<Giving>,
}

pub struct Giving {
    draft: CallDraft,
    known: Vec<u32>,
}

/// La llamada que se está haciendo.
#[derive(Clone)]
pub struct CallDraft {
    pub pid: u32,
    pub reasons: Vec<Reason>,
    /// De cuáles se ha hablado.
    pub picked: Vec<bool>,
    pub note: String,
    pub again: chrono::NaiveDate,
}

impl CallDraft {
    pub fn new(app: &App, x: &ToCall) -> Self {
        CallDraft { pid: x.patient_id, picked: vec![true; x.reasons.len()], reasons: x.reasons.clone(), note: String::new(), again: app.db.next_working_day(app.today + chrono::Duration::days(6)) }
    }

    fn about(&self) -> Vec<Reason> {
        self.reasons.iter().zip(&self.picked).filter(|(_, p)| **p).map(|(r, _)| r.clone()).collect()
    }
}

fn me(app: &App) -> String {
    app.user_id.and_then(|u| app.db.user(u)).map(|u| u.name.clone()).unwrap_or_else(|| app.db.config.current_user.clone())
}

fn sees_money(app: &App) -> bool {
    app.can(crate::users::Perm::Economia)
}

/// Desde Inicio o el buscador: la lista entera.
pub fn open(app: &mut App) {
    (app.calls.filter, app.calls.done) = (None, false);
    app.screen = Screen::Llamar;
}

pub fn show(app: &mut App, ui: &mut Ui) {
    use chrono::Datelike;
    let eco = sees_money(app);
    let list = app.call_list();
    let today = app.today;
    let month = today.with_day(1).unwrap_or(today);
    let got = app.recovered(month);
    let made = app.db.logged_calls(today, today, eco).len();
    title(ui, "A quién llamar", if eco { "Pacientes con algo pendiente, primero lo de más importe" } else { "Pacientes que no acudieron o a los que ya les toca la revisión" });
    let w = kpi_w(ui, if eco { 4 } else { 2 });
    ui.horizontal(|ui| {
        kpi(ui, w, "Por llamar", &list.len().to_string(), &if made == 1 { "1 llamada hecha hoy".to_string() } else { format!("{made} llamadas hechas hoy") }, WARN);
        ui.add_space(4.0);
        if eco {
            kpi(ui, w, "En juego", &money(list.iter().map(|x| x.amount).sum()), "aceptado sin cita y por responder", INFO);
            ui.add_space(4.0);
            ui.scope(|ui| kpi(ui, w, "Recuperado este mes", &money(got.amount), &format!("con {}", plural(got.budgets, "presupuesto", "presupuestos")), OK)).response.on_hover_text(CRITERION);
            ui.add_space(4.0);
        }
        kpi(ui, w, "Citas conseguidas", &got.cited.to_string(), &format!("este mes, con {}", plural(got.calls, "llamada", "llamadas")), ACCENT);
    });
    ui.add_space(8.0);
    card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(app.calls.filter.is_none() && !app.calls.done, format!("Todos ({})", list.len())).clicked() {
                (app.calls.filter, app.calls.done) = (None, false);
            }
            for k in Kind::ALL.into_iter().filter(|k| eco || !k.money()) {
                let n = list.iter().filter(|x| x.has(k)).count();
                if ui.selectable_label(app.calls.filter == Some(k) && !app.calls.done, format!("{} ({n})", k.label())).clicked() {
                    (app.calls.filter, app.calls.done) = (Some(k), false);
                }
            }
            ui.separator();
            if ui.selectable_label(app.calls.done, format!("Hechas hoy ({made})")).clicked() {
                app.calls.done = true;
            }
        });
        ui.add_space(6.0);
        if app.calls.done {
            done_today(app, ui);
        } else {
            pending(app, ui, &list, eco);
        }
    });
    if eco {
        ui.add_space(6.0);
        muted(ui, format!("Cómo se cuenta lo recuperado. {CRITERION}"));
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn phone_of(p: &Patient) -> String {
    crate::phone::pretty(if p.mobile.trim().is_empty() { &p.phone } else { &p.mobile })
}

fn last_call(x: &ToCall) -> String {
    match x.last {
        Some((d, Outcome::NoContesta)) if x.tries > 1 => format!("{}: no contesta ({} veces)", fmt_date(d), x.tries),
        Some((d, o)) => format!("{}: {}", fmt_date(d), o.label()),
        None => String::new(),
    }
}

fn pending(app: &mut App, ui: &mut Ui, list: &[ToCall], eco: bool) {
    let rows: Vec<&ToCall> = list.iter().filter(|x| app.calls.filter.is_none_or(|k| x.has(k))).collect();
    let mut cols = vec![("Paciente", 200.0), ("Teléfono", 120.0), ("Por qué", 400.0), ("Última llamada", 190.0)];
    if eco {
        cols.push(("Importe", 110.0));
    }
    let tbl = Table::new(if eco { "llamar" } else { "llamar_sin" }, cols);
    tbl.header(ui);
    if rows.is_empty() {
        empty_state(ui, if list.is_empty() { "No queda nadie a quien llamar hoy" } else { "Nadie por este motivo" });
        return;
    }
    let mut open = None;
    let mut file = None;
    for (i, x) in rows.iter().take(SHOWN).enumerate() {
        let p = app.db.patient(x.patient_id).cloned().unwrap_or_default();
        let phone = phone_of(&p);
        // el motivo por el que se filtra, el primero
        let mut why: Vec<&Reason> = x.reasons.iter().collect();
        why.sort_by_key(|r| app.calls.filter.is_some_and(|k| r.kind != k));
        let mut cells = vec![cell(p.full_name()), if phone.is_empty() { cellc("Sin teléfono", DANGER) } else { cell(phone) }, cell(why.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" · ")), cellc(last_call(x), MUTED())];
        if eco {
            cells.push(cell(if x.amount > 0.0 { money(x.amount) } else { "—".into() }));
        }
        let r = tbl.row(ui, i, false, &cells);
        r.context_menu(|ui| {
            if ui.button("📞 Apuntar la llamada").clicked() {
                open = Some(i);
                ui.close();
            }
            if ui.button("👤 Abrir ficha").clicked() {
                file = Some(x.patient_id);
                ui.close();
            }
        });
        if r.clicked() {
            open = Some(i);
        }
    }
    let more = rows.len().saturating_sub(SHOWN);
    muted(ui, format!("Clic para ver el teléfono y apuntar en qué queda · clic derecho para abrir la ficha.{}", if more > 0 { format!(" Hay {more} más detrás de estos.") } else { String::new() }));
    if let Some(pid) = file {
        app.open_patient(pid, PatTab::Resumen);
    } else if let Some(i) = open {
        app.dialog = Dialog::Call(Box::new(CallDraft::new(app, rows[i])));
    }
}

/// Las de hoy, para repasarlas y quitar la que se haya apuntado por error.
fn done_today(app: &mut App, ui: &mut Ui) {
    let list: Vec<crate::tasks::Task> = app.db.logged_calls(app.today, app.today, sees_money(app)).into_iter().cloned().collect();
    if list.is_empty() {
        empty_state(ui, "Hoy no se ha apuntado ninguna llamada");
        return;
    }
    let (mut undo, mut file) = (None, None);
    for t in &list {
        ui.push_id(t.id, |ui| {
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 560.0).max(200.0);
                let pid = t.patient_id.unwrap_or(0);
                if lab(ui, 230.0, RichText::new(app.db.patient_name(pid)).family(sb())).interact(egui::Sense::click()).on_hover_text("Abrir ficha").clicked() {
                    file = Some(pid);
                }
                lab(ui, w, RichText::new(&t.text)).on_hover_text(&t.text);
                lab(ui, 180.0, RichText::new(&t.done_by).color(MUTED()));
                if small(ui, "Deshacer").on_hover_text("Quita la anotación y el paciente vuelve a la lista. La cita, si se le dio, no se toca.").clicked() {
                    undo = Some(t.id);
                }
            });
        });
        ui.separator();
    }
    if let Some(pid) = file {
        app.open_patient(pid, PatTab::Resumen);
    }
    let eco = sees_money(app);
    if let Some(id) = undo
        && app.db.undo_call(id, eco)
    {
        app.changed();
        app.notify("Anotación quitada.");
    }
}

enum Act {
    Cita,
    Presupuesto(u32),
    Ficha,
    Fin(Outcome, Option<chrono::NaiveDate>),
    Cerrar,
}

/// El cuadro de una llamada: a quién, por qué y en qué queda.
pub fn dialog(app: &mut App, ctx: &egui::Context, mut d: Box<CallDraft>) -> Dialog {
    let p = app.db.patient(d.pid).cloned().unwrap_or_default();
    let next = app.db.next_working_day(app.today);
    let eco = sees_money(app);
    let before: Vec<(chrono::NaiveDate, String, String)> = {
        let mut v: Vec<&crate::tasks::Task> = app.db.tasks.iter().filter(|t| t.patient_id == Some(d.pid) && t.call.as_ref().is_some_and(|c| eco || !c.about_money())).collect();
        v.sort_by_key(|t| std::cmp::Reverse((t.done_on, t.id)));
        v.iter().take(3).map(|t| (t.created, t.text.clone(), t.done_by.clone())).collect()
    };
    let mut act = None;
    crate::theme::modal("llamada").show(ctx, |ui| {
        ui.set_width(640.0);
        let top = ui.cursor().top();
        title(ui, &p.full_name(), &format!("Nº {}{}", p.history_no, p.age(app.today).map(|a| format!(" · {a} años")).unwrap_or_default()));
        let (_, body) = modal_body(ui, "llamada_body", top, |ui| {
            let phone = phone_of(&p);
            ui.horizontal(|ui| {
                if phone.is_empty() {
                    ui.label(RichText::new("No tiene teléfono en la ficha").color(DANGER));
                } else {
                    ui.label(RichText::new(format!("📞 {phone}")).family(sb()).size(24.0).color(HEADING));
                    if small(ui, "Copiar").clicked() {
                        ui.ctx().copy_text(phone.clone());
                    }
                    let other = crate::phone::pretty(&p.phone);
                    if !p.mobile.trim().is_empty() && !other.is_empty() && other != phone {
                        muted(ui, format!("o {other}"));
                    }
                }
            });
            if p.age(app.today).is_some_and(|a| a < 18) {
                let who = p.payer.name.trim();
                ui.label(RichText::new(if who.is_empty() { "Es menor: hable con su padre, su madre o su tutor.".to_string() } else { format!("Es menor: hable con {who}.") }).color(WARN));
            }
            if let Some(x) = app.db.next_appt(d.pid, app.today) {
                muted(ui, format!("Próxima cita: {} a las {}", fmt_date(x.date), x.start.format("%H:%M")));
            }
            // pidió que no se le escriba de esto: se le llama, pero sin insistir
            let quiet = |k: Kind| match k {
                Kind::Revision => p.no_messages.contains(&crate::comms::MsgKind::Recall),
                Kind::Presupuesto => p.no_messages.contains(&crate::comms::MsgKind::PresupuestoPendiente),
                _ => false,
            };
            if d.reasons.iter().any(|r| quiet(r.kind)) {
                ui.label(RichText::new("Pidió no recibir mensajes sobre esto: no insista si no quiere hablar de ello.").color(WARN));
            }
            ui.add_space(8.0);
            section(ui, if d.reasons.len() > 1 { "Por qué llamarle (marque de qué hablan)" } else { "Por qué llamarle" });
            for (r, on) in d.reasons.iter().zip(d.picked.iter_mut()) {
                let text = if r.amount > 0.0 { format!("{} · {}", r.text, money(r.amount)) } else { r.text.clone() };
                if d.reasons.len() > 1 {
                    ui.checkbox(on, text);
                } else {
                    ui.label(text);
                }
            }
            if !before.is_empty() {
                ui.add_space(8.0);
                section(ui, "Llamadas anteriores");
                for (when, text, by) in &before {
                    muted(ui, format!("{} · {text} ({by})", fmt_date(*when)));
                }
            }
            ui.add_space(8.0);
            let l = ui.label(RichText::new("Nota (si hace falta)").font(mdf(13.0)).color(MUTED()));
            ui.add(egui::TextEdit::singleline(&mut d.note).desired_width(f32::INFINITY).char_limit(200)).labelled_by(l.id);
        });
        ui.add_space(8.0);
        section(ui, "¿En qué queda?");
        ui.horizontal_wrapped(|ui| {
            if primary(ui, "📅 Dar cita").clicked() {
                act = Some(Act::Cita);
            }
            for r in d.reasons.iter().filter(|r| r.kind == Kind::Presupuesto) {
                if ui.button("📋 Abrir el presupuesto").on_hover_text("Para verlo con el paciente y aceptarlo").clicked() {
                    act = Some(Act::Presupuesto(r.id));
                }
            }
            if ui.button("No contesta").on_hover_text(format!("Vuelve a salir el {}", fmt_date(next))).clicked() {
                act = Some(Act::Fin(Outcome::NoContesta, Some(next)));
            }
            let what = if d.reasons.iter().zip(&d.picked).any(|(r, p)| *p && r.kind == Kind::Presupuesto) { "El presupuesto queda rechazado y no se le vuelve a llamar por esto" } else { "No se le vuelve a llamar por esto" };
            if danger(ui, "No le interesa").on_hover_text(what).clicked() {
                act = Some(Act::Fin(Outcome::NoQuiere, None));
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Volver a llamar el");
            crate::screens::date_picker(ui, "call_again", &mut d.again);
            if ui.button("Apuntar").clicked() {
                act = Some(Act::Fin(Outcome::Volver, Some(d.again)));
            }
            right_aligned(ui, |ui| {
                if ui.button("Cerrar").clicked() {
                    act = Some(Act::Cerrar);
                }
                if ui.button("👤 Abrir ficha").clicked() {
                    act = Some(Act::Ficha);
                }
            });
        });
        body.end(ui);
    });
    let Some(act) = act else { return Dialog::Call(d) };
    if !matches!(act, Act::Cerrar | Act::Ficha) && !d.picked.iter().any(|p| *p) {
        app.warn("Marque al menos uno de los motivos.");
        return Dialog::Call(d);
    }
    match act {
        Act::Cerrar => Dialog::None,
        Act::Ficha => {
            app.open_patient(d.pid, PatTab::Resumen);
            Dialog::None
        }
        Act::Cita => {
            let draft = appointment(app, &d);
            app.calls.giving = Some(Giving { known: app.db.standing_appts(d.pid, app.today), draft: *d });
            Dialog::Appointment(draft)
        }
        Act::Presupuesto(id) => {
            app.calls.giving = Some(Giving { known: app.db.standing_appts(d.pid, app.today), draft: *d });
            Dialog::Budget(id)
        }
        Act::Fin(o, Some(day)) if day <= app.today => {
            debug_assert_eq!(o, Outcome::Volver);
            app.warn("Elija un día a partir de mañana.");
            Dialog::Call(d)
        }
        Act::Fin(o, again) => {
            let who = me(app);
            let known = app.db.standing_appts(d.pid, app.today);
            app.db.log_outcome(app.today, &who, d.pid, &d.about(), o, again, &d.note, known);
            app.changed();
            app.notify(match again {
                Some(x) => format!("Apuntado. Volverá a salir el {}.", fmt_date(x)),
                None => "Apuntado. No se le volverá a llamar por esto.".into(),
            });
            Dialog::None
        }
    }
}

/// La cita que se propone según de qué se habla: seguir con lo aceptado, la
/// revisión que toca o repetir la que perdió.
fn appointment(app: &mut App, d: &CallDraft) -> crate::screens::agenda::ApptDraft {
    use crate::screens::{agenda::ApptDraft, presupuestos, recalls};
    let about = d.about();
    let first = about.iter().find(|r| r.kind != Kind::Presupuesto).or(about.first());
    match first.map(|r| (r.kind, r.id)) {
        Some((Kind::Aceptado, _)) => {
            if let Some(x) = app.no_appt().iter().find(|x| x.patient_id == d.pid).cloned() {
                let (a, found) = presupuestos::appointment_for(app, &x);
                if !found {
                    app.warn(presupuestos::no_gap(app, a.a.doctor_id));
                }
                return a;
            }
        }
        Some((Kind::Revision, id)) => {
            if let Some(r) = app.db.recalls.iter().find(|r| r.id == id).cloned() {
                return recalls::appointment_for(app, &r);
            }
        }
        Some((Kind::Falta, id)) => {
            if let Some(old) = app.db.appointments.iter().find(|a| a.id == id).cloned() {
                let from = app.today + chrono::Duration::days(1);
                let gap = app.db.find_gaps(old.doctor_id, from, old.minutes, app.db.config.open_time, app.db.config.close_time, 60).into_iter().next();
                let mut a = ApptDraft::new_at(app, gap.map_or(from, |g| g.0), gap.map(|g| (g.1, old.doctor_id)), Some(d.pid));
                (a.a.doctor_id, a.a.reason, a.a.treatment_code, a.a.minutes) = (old.doctor_id, old.reason, old.treatment_code, old.minutes);
                return a;
            }
        }
        _ => {}
    }
    ApptDraft::new_at(app, app.today, None, Some(d.pid))
}

/// Al cerrarse el cuadro de la cita o del presupuesto que se abrió desde una
/// llamada: si hay cita nueva o lo ha aceptado, se apunta; si no, se vuelve a la
/// llamada, que sigue sin apuntar.
pub fn settle(app: &mut App) {
    if app.calls.giving.is_none() || !matches!(app.dialog, Dialog::None) {
        return;
    }
    let Some(g) = app.calls.giving.take() else { return };
    let (pid, about) = (g.draft.pid, g.draft.about());
    let who = me(app);
    if app.db.standing_appts(pid, app.today).iter().any(|a| !g.known.contains(a)) {
        app.db.log_outcome(app.today, &who, pid, &about, Outcome::Cita, None, &g.draft.note, g.known);
        app.changed();
        return;
    }
    let yes: Vec<Reason> =
        about.into_iter().filter(|r| r.kind == Kind::Presupuesto && app.db.plan_alternatives(r.id).iter().map(|b| b.id).chain([r.id]).any(|id| app.db.budgets.iter().any(|b| b.id == id && b.state == BudgetState::Aceptado))).collect();
    if !yes.is_empty() {
        app.db.log_outcome(app.today, &who, pid, &yes, Outcome::Acepta, None, &g.draft.note, g.known);
        app.changed();
        // lo que toca ahora es darle la cita
        if let Some(x) = app.call_list().iter().find(|x| x.patient_id == pid) {
            app.dialog = Dialog::Call(Box::new(CallDraft::new(app, x)));
        }
        return;
    }
    if app.screen == Screen::Llamar {
        app.dialog = Dialog::Call(Box::new(g.draft));
    }
}
