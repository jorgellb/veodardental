//! A quién llamar hoy: una sola lista con lo que se pierde si nadie llama.
//!
//! - **De dónde sale:** tratamientos aceptados sin cita (ver `sin_cita`),
//!   presupuestos sin respuesta, citas a las que no se acudió y revisiones que
//!   ya tocan. Un paciente sale una vez, con todos sus motivos.
//! - **Orden:** primero lo de más importe. Las revisiones y las faltas no llevan
//!   importe: el programa no lo sabe y no se lo inventa.
//! - **Cada llamada se apunta** como una tarea hecha ([`Call`] dentro de
//!   [`Task`]): así viaja a los demás puestos sin cambiar la versión de los
//!   datos, y un programa anterior la ve como lo que es, una tarea hecha.
//! - **Lo recuperado** sigue un criterio escrito ([`CRITERION`]).
//! - No sale quien está de baja, ni quien tiene los datos limitados o
//!   bloqueados (RGPD).

use crate::model::*;
use crate::tasks::Task;
use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const CRITERION: &str = "De las llamadas contestadas que se han apuntado en el mes: se suma un presupuesto si se aceptó ese día o después, y un tratamiento ya aceptado si el paciente tiene desde entonces una cita que antes no tenía. Cada presupuesto cuenta una vez. Es una asociación, no una prueba de que se deba a la llamada.";

/// Días que se dejan pasar antes de llamar por un presupuesto (como las tareas).
const WAIT_DAYS: i64 = 15;
/// Caducado hace más que esto, ya no se insiste.
const EXPIRED_DAYS: i64 = 60;
/// Faltas de hace más que esto las recoge ya la revisión.
const MISSED_DAYS: i64 = 30;
/// Quien viene antes de esto no sale por un presupuesto: se le habla en la cita.
const SOON_DAYS: i64 = 7;
/// Motivo con el que queda rechazado lo que no quiere.
pub const NOT_WANTED: &str = "No le interesa (por teléfono)";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Aceptado,
    Presupuesto,
    Falta,
    Revision,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Aceptado, Kind::Presupuesto, Kind::Falta, Kind::Revision];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Aceptado => "Aceptados sin cita",
            Kind::Presupuesto => "Presupuestos sin respuesta",
            Kind::Falta => "No acudieron",
            Kind::Revision => "Revisiones",
        }
    }

    /// ¿Es dinero? Solo lo ve quien ve la economía.
    pub fn money(self) -> bool {
        matches!(self, Kind::Aceptado | Kind::Presupuesto)
    }
}

/// Un motivo para llamar.
#[derive(Clone, Debug, PartialEq)]
pub struct Reason {
    pub kind: Kind,
    /// El presupuesto, la cita o el recall.
    pub id: u32,
    pub text: String,
    /// 0: no se sabe cuánto.
    pub amount: f64,
    pub since: NaiveDate,
}

impl Reason {
    /// Con qué se apunta. Las de presupuestos y faltas son las de las tareas
    /// automáticas, para llevarlas a la par.
    pub fn key(&self) -> String {
        let p = match self.kind {
            Kind::Aceptado => "acep",
            Kind::Presupuesto => "presu",
            Kind::Falta => "noacude",
            Kind::Revision => "recall",
        };
        format!("{p}:{}", self.id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    NoContesta,
    Volver,
    Cita,
    Acepta,
    NoQuiere,
}

impl Outcome {
    pub fn label(self) -> &'static str {
        match self {
            Outcome::NoContesta => "no contesta",
            Outcome::Volver => "volver a llamar",
            Outcome::Cita => "cita dada",
            Outcome::Acepta => "acepta el presupuesto",
            Outcome::NoQuiere => "no le interesa",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct About {
    pub key: String,
    #[serde(default)]
    pub amount: f64,
}

/// Lo que se apunta de una llamada, dentro de su tarea ya hecha.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Call {
    pub outcome: Outcome,
    pub about: Vec<About>,
    /// No volver a sacarlo hasta ese día.
    #[serde(default)]
    pub again: Option<NaiveDate>,
    /// Citas que ya tenía: las demás son posteriores a la llamada.
    #[serde(default)]
    pub known: Vec<u32>,
    /// Presupuestos rechazados y los tratamientos previstos que tenían, para
    /// poder deshacerlo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub untied: Vec<(u32, u32)>,
}

impl Call {
    /// ¿Habla de un presupuesto? Solo la ve y la deshace quien ve la economía.
    pub fn about_money(&self) -> bool {
        self.outcome == Outcome::Acepta || self.about.iter().any(|a| a.key.starts_with("presu:") || a.key.starts_with("acep:"))
    }
}

/// Un paciente al que llamar.
#[derive(Clone, Debug, PartialEq)]
pub struct ToCall {
    pub patient_id: u32,
    pub reasons: Vec<Reason>,
    pub amount: f64,
    /// La última llamada: cuándo y qué pasó.
    pub last: Option<(NaiveDate, Outcome)>,
    /// Veces seguidas que no ha contestado.
    pub tries: usize,
}

impl ToCall {
    pub fn has(&self, k: Kind) -> bool {
        self.reasons.iter().any(|r| r.kind == k)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recovered {
    pub calls: usize,
    /// Pacientes con una cita que no tenían al llamarles.
    pub cited: usize,
    /// Presupuestos en marcha y su importe ([`CRITERION`]).
    pub budgets: usize,
    pub amount: f64,
}

/// Una cita que sigue en pie (ni anulada, ni aplazada, ni faltó).
fn stands(a: &Appointment) -> bool {
    !a.state.is_cancelled()
}

impl Db {
    /// A quién llamar. Sin `money`, solo revisiones y faltas.
    pub fn to_call(&self, today: NaiveDate, money: bool) -> Vec<ToCall> {
        let reachable: HashSet<u32> = self.patients.iter().filter(|p| p.active && p.restricted.is_none() && p.blocked.is_none()).map(|p| p.id).collect();
        let cited: HashSet<u32> = self.appointments.iter().filter(|a| a.is_ahead(today)).filter_map(|a| a.patient_id).collect();
        // la última llamada por cada motivo y por cada paciente
        let mut calls: Vec<(&Task, &Call, NaiveDate)> = self.tasks.iter().filter_map(|t| Some((t, t.call.as_ref()?, t.done_on?))).collect();
        calls.sort_by_key(|(t, _, d)| (*d, t.id));
        let mut by_key: HashMap<&str, (&Call, NaiveDate)> = HashMap::new();
        let mut by_patient: HashMap<u32, ((NaiveDate, Outcome), usize)> = HashMap::new();
        for (t, c, d) in &calls {
            for a in &c.about {
                by_key.insert(&a.key, (c, *d));
            }
            if let Some(pid) = t.patient_id.filter(|_| money || !c.about_money()) {
                let tries = if c.outcome == Outcome::NoContesta { by_patient.get(&pid).map_or(0, |x| x.1) + 1 } else { 0 };
                by_patient.insert(pid, ((*d, c.outcome), tries));
            }
        }
        let mut out: HashMap<u32, Vec<Reason>> = HashMap::new();
        let mut add = |pid: u32, r: Reason| {
            if !reachable.contains(&pid) {
                return;
            }
            let quiet = by_key.get(r.key().as_str()).is_some_and(|(c, on)| match c.outcome {
                // (si lo aceptó otra vez después de decir que no, sí)
                Outcome::NoQuiere => r.since <= *on,
                Outcome::NoContesta | Outcome::Volver => c.again.is_some_and(|d| d > today),
                // se habla con él en la cita que se le ha dado
                Outcome::Cita => cited.contains(&pid),
                Outcome::Acepta => false,
            });
            if !quiet {
                out.entry(pid).or_default().push(r);
            }
        };

        if money {
            for x in self.accepted_without_appt(today) {
                add(x.patient_id, Reason { kind: Kind::Aceptado, id: x.budget_id, text: format!("Aceptó el {} y no tiene cita: {}", fmt_date(x.accepted), x.what.join(", ")), amount: x.amount, since: x.accepted });
            }
            let soon: HashSet<u32> = self.appointments.iter().filter(|a| a.is_ahead(today) && a.date <= today + Duration::days(SOON_DAYS)).filter_map(|a| a.patient_id).collect();
            // de las alternativas de un mismo plan solo hará una: cuenta la de más importe
            let mut plans: HashMap<(u32, u32), (&Budget, usize)> = HashMap::new();
            for b in self.budgets.iter().filter(|b| {
                b.state == BudgetState::Pendiente && !soon.contains(&b.patient_id) && b.tp.replaced_by.is_none() && b.tp.discarded_for.is_none() && b.date + Duration::days(WAIT_DAYS) <= today && b.expires() + Duration::days(EXPIRED_DAYS) >= today
            }) {
                plans
                    .entry((b.patient_id, b.tp.group.unwrap_or(b.id)))
                    .and_modify(|(top, n)| {
                        *n += 1;
                        if b.total() > top.total() {
                            *top = b;
                        }
                    })
                    .or_insert((b, 1));
            }
            for (b, n) in plans.into_values() {
                let alts = if n > 1 { format!(" ({n} alternativas)") } else { String::new() };
                let old = if b.expires() < today { format!(", caducó el {}", fmt_date(b.expires())) } else { String::new() };
                add(b.patient_id, Reason { kind: Kind::Presupuesto, id: b.id, text: format!("Presupuesto «{}»{alts} del {} sin respuesta{old}", b.title, fmt_date(b.date)), amount: b.total(), since: b.date });
            }
        }

        // la última falta de cada uno, si no ha vuelto ni tiene otra cita
        let mut missed: HashMap<u32, &Appointment> = HashMap::new();
        for a in self.appointments.iter().filter(|a| a.state == ApptState::NoAcude && a.date <= today && a.date >= today - Duration::days(MISSED_DAYS)) {
            let Some(pid) = a.patient_id else { continue };
            let m = missed.entry(pid).or_insert(a);
            if (a.date, a.start) > (m.date, m.start) {
                *m = a;
            }
        }
        for a in self.appointments.iter().filter(|a| a.date >= today - Duration::days(MISSED_DAYS) && stands(a)) {
            if let Some(pid) = a.patient_id.filter(|p| missed.get(p).is_some_and(|m| a.date >= m.date)) {
                missed.remove(&pid);
            }
        }
        for (pid, a) in missed {
            let what = if a.reason.trim().is_empty() { String::new() } else { format!(" ({})", a.reason.trim()) };
            add(pid, Reason { kind: Kind::Falta, id: a.id, text: format!("No acudió el {}{what}", fmt_date(a.date)), amount: 0.0, since: a.date });
        }
        for r in self.recalls.iter().filter(|r| r.state == RecallState::Pendiente && r.date <= today && !cited.contains(&r.patient_id)) {
            add(r.patient_id, Reason { kind: Kind::Revision, id: r.id, text: format!("{}: tocaba el {}", r.reason, fmt_date(r.date)), amount: 0.0, since: r.date });
        }

        let mut list: Vec<ToCall> = out
            .into_iter()
            .map(|(patient_id, mut reasons)| {
                // el recall que recuerda un presupuesto sobra si ya sale el presupuesto
                if reasons.iter().any(|r| r.kind.money()) {
                    reasons.retain(|r| r.kind != Kind::Revision || !r.text.starts_with("Seguimiento de presupuesto"));
                }
                reasons.sort_by(|a, b| a.kind.cmp(&b.kind).then(b.since.cmp(&a.since)).then(a.id.cmp(&b.id)));
                let (last, tries) = by_patient.get(&patient_id).map_or((None, 0), |x| (Some(x.0), x.1));
                ToCall { patient_id, amount: round2(reasons.iter().map(|r| r.amount).sum()), reasons, last, tries }
            })
            .collect();
        list.sort_by(|a, b| b.amount.total_cmp(&a.amount).then(a.reasons[0].kind.cmp(&b.reasons[0].kind)).then(b.reasons[0].since.cmp(&a.reasons[0].since)).then(a.patient_id.cmp(&b.patient_id)));
        list
    }

    /// El primer día laborable después de `d`.
    pub fn next_working_day(&self, d: NaiveDate) -> NaiveDate {
        (1..=30).map(|n| d + Duration::days(n)).find(|x| self.working_day(*x)).unwrap_or(d + Duration::days(1))
    }

    /// Las citas en pie de un paciente desde un día (ver [`Call::known`]).
    pub fn standing_appts(&self, pid: u32, from: NaiveDate) -> Vec<u32> {
        self.appointments.iter().filter(|a| a.patient_id == Some(pid) && a.date >= from && stands(a)).map(|a| a.id).collect()
    }

    /// Apunta una llamada y lo que se sigue de ella. Devuelve su número.
    #[allow(clippy::too_many_arguments)]
    pub fn log_outcome(&mut self, today: NaiveDate, by: &str, pid: u32, about: &[Reason], outcome: Outcome, again: Option<NaiveDate>, note: &str, known: Vec<u32>) -> u32 {
        let id = self.new_id();
        let note = note.trim();
        let mut untied = vec![];
        let text = format!("Llamada: {}{}", outcome.label(), if note.is_empty() { String::new() } else { format!(" · {note}") });
        for r in about {
            match r.kind {
                Kind::Presupuesto if outcome == Outcome::NoQuiere => {
                    // del plan no quiere ninguna alternativa
                    let all: Vec<u32> = self.plan_alternatives(r.id).iter().map(|b| b.id).chain([r.id]).collect();
                    for b in all {
                        if self.budgets.iter().any(|x| x.id == b && x.state == BudgetState::Pendiente) {
                            untied.extend(self.entries.iter().filter(|e| e.budget_id == Some(b) && e.state == TxState::Previsto).map(|e| (b, e.id)));
                            self.reject_budget(b, NOT_WANTED);
                        }
                    }
                }
                Kind::Revision => {
                    if let Some(x) = self.recalls.iter_mut().find(|x| x.id == r.id && x.state == RecallState::Pendiente) {
                        x.contacted_on = Some(today);
                        x.channel = "Teléfono".into();
                        if outcome == Outcome::NoQuiere {
                            x.state = RecallState::Rechazado;
                        }
                    }
                }
                _ => {}
            }
            // la tarea automática de lo mismo no se queda pidiendo lo que ya se ha hecho
            let key = r.key();
            for t in self.tasks.iter_mut().filter(|t| t.auto == key && t.pending()) {
                match again {
                    Some(d) => t.due = Some(d),
                    None => (t.done_on, t.done_by) = (Some(today), by.into()),
                }
            }
        }
        let about = about.iter().map(|r| About { key: r.key(), amount: r.amount }).collect();
        self.tasks.push(Task { id, created: today, by: by.into(), to: String::new(), patient_id: Some(pid), text, due: None, done_on: Some(today), done_by: by.into(), auto: String::new(), call: Some(Call { outcome, about, again, known, untied }) });
        id
    }

    /// Quita una llamada apuntada por error y deja lo demás como estaba. Sin ver la
    /// economía (`money`), no las de un presupuesto: lo volvería a poner pendiente.
    pub fn undo_call(&mut self, id: u32, money: bool) -> bool {
        let Some(i) = self.tasks.iter().position(|t| t.id == id && t.call.as_ref().is_some_and(|c| money || !c.about_money())) else { return false };
        let t = self.tasks.remove(i);
        let Some(c) = t.call else { return false };
        for a in &c.about {
            for x in self.tasks.iter_mut().filter(|x| x.auto == a.key) {
                if x.done_on == t.done_on && x.done_by == t.done_by {
                    (x.done_on, x.done_by) = (None, String::new());
                } else if x.pending() && c.again.is_some() && x.due == c.again {
                    x.due = t.done_on;
                }
            }
            let Some((kind, n)) = a.key.split_once(':').and_then(|(k, n)| Some((k, n.parse::<u32>().ok()?))) else { continue };
            match kind {
                "presu" if c.outcome == Outcome::NoQuiere => {
                    let all: Vec<u32> = self.plan_alternatives(n).iter().map(|b| b.id).chain([n]).collect();
                    for b in self.budgets.iter_mut().filter(|b| all.contains(&b.id) && b.state == BudgetState::Rechazado && b.reject_reason == NOT_WANTED) {
                        (b.state, b.rejected_on) = (BudgetState::Pendiente, None);
                        b.reject_reason.clear();
                    }
                    for e in self.entries.iter_mut().filter(|e| e.budget_id.is_none() && e.state == TxState::Previsto) {
                        e.budget_id = c.untied.iter().find(|(_, id)| *id == e.id).map(|(b, _)| *b);
                    }
                }
                "recall" => {
                    // la fecha de la llamada anterior, si la hubo
                    let before = self.tasks.iter().filter(|x| x.call.as_ref().is_some_and(|o| o.about.iter().any(|y| y.key == a.key))).filter_map(|x| x.done_on).max();
                    if let Some(r) = self.recalls.iter_mut().find(|r| r.id == n && r.contacted_on == t.done_on && matches!(r.state, RecallState::Pendiente | RecallState::Rechazado)) {
                        (r.state, r.contacted_on) = (RecallState::Pendiente, before);
                        if before.is_none() {
                            r.channel.clear();
                        }
                    }
                }
                _ => {}
            }
        }
        true
    }

    /// Las llamadas apuntadas entre dos días (incluidos), las últimas primero. Sin
    /// ver la economía (`money`), las de un presupuesto no salen.
    pub fn logged_calls(&self, from: NaiveDate, to: NaiveDate, money: bool) -> Vec<&Task> {
        let mut v: Vec<&Task> = self.tasks.iter().filter(|t| t.call.as_ref().is_some_and(|c| money || !c.about_money()) && t.done_on.is_some_and(|d| d >= from && d <= to)).collect();
        v.sort_by_key(|t| std::cmp::Reverse((t.done_on, t.id)));
        v
    }

    /// Lo conseguido con las llamadas de un periodo ([`CRITERION`]).
    pub fn recovered(&self, from: NaiveDate, to: NaiveDate) -> Recovered {
        let calls = self.logged_calls(from, to, true);
        let mut out = Recovered { calls: calls.len(), ..Default::default() };
        if calls.is_empty() {
            return out;
        }
        let who: HashSet<u32> = calls.iter().filter_map(|t| t.patient_id).collect();
        let mut appts: HashMap<u32, Vec<&Appointment>> = HashMap::new();
        for a in self.appointments.iter().filter(|a| stands(a) && a.date >= from) {
            if let Some(p) = a.patient_id.filter(|p| who.contains(p)) {
                appts.entry(p).or_default().push(a);
            }
        }
        let budgets: HashMap<u32, &Budget> = self.budgets.iter().map(|b| (b.id, b)).collect();
        let (mut cited, mut done): (HashSet<u32>, HashSet<u32>) = Default::default();
        let mut cents = 0i64;
        // de la primera a la última: cada presupuesto cuenta con lo que valía al llamar
        for t in calls.iter().rev() {
            let (Some(c), Some(on), Some(pid)) = (&t.call, t.done_on, t.patient_id) else { continue };
            if c.outcome == Outcome::NoContesta {
                continue;
            }
            let new_appt = appts.get(&pid).is_some_and(|v| v.iter().any(|a| a.date >= on && !c.known.contains(&a.id)));
            if new_appt {
                cited.insert(pid);
            }
            for a in &c.about {
                let Some((kind, id)) = a.key.split_once(':').and_then(|(k, n)| Some((k, n.parse::<u32>().ok()?))) else { continue };
                let amount = match kind {
                    "acep" if new_appt => a.amount,
                    // de un plan, la alternativa que al final aceptó
                    "presu" => {
                        let ok = |b: &Budget| matches!(b.state, BudgetState::Aceptado | BudgetState::Cerrado) && b.accepted_on.is_some_and(|d| d >= on);
                        let alts = self.plan_alternatives(id);
                        let Some(b) = budgets.get(&id).copied().filter(|b| ok(b)).or_else(|| alts.into_iter().find(|b| ok(b))) else { continue };
                        if done.insert(b.id) {
                            cents += crate::cents::Cents::from_eur(b.total()).0;
                        }
                        continue;
                    }
                    _ => continue,
                };
                if done.insert(id) {
                    cents += crate::cents::Cents::from_eur(amount).0;
                }
            }
        }
        (out.cited, out.budgets, out.amount) = (cited.len(), done.len(), crate::cents::Cents(cents).eur());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 1, 4).unwrap()
    }

    fn ago(n: i64) -> NaiveDate {
        day() - Duration::days(n)
    }

    /// La clínica de ejemplo, sin nada por lo que llamar.
    fn quiet() -> Db {
        let mut db = Db::sample(day());
        db.appointments.clear();
        db.entries.clear();
        db.budgets.clear();
        db.recalls.clear();
        db.tasks.clear();
        db.waitlist.clear();
        db
    }

    fn budget(db: &mut Db, pid: u32, date: NaiveDate, price: f64) -> u32 {
        let id = db.new_id();
        let line = BudgetLine { code: "0101".into(), description: "Corona".into(), teeth: vec![], units: 1, price, discount_pct: 0.0, ..Db::sample(day()).budgets[0].lines[0].clone() };
        db.budgets.push(Budget {
            id,
            patient_id: pid,
            title: "Corona".into(),
            date,
            state: BudgetState::Pendiente,
            lines: vec![line],
            valid_days: 90,
            accepted_on: None,
            rejected_on: None,
            reject_reason: String::new(),
            plan: None,
            tp: Default::default(),
            ..Db::sample(day()).budgets[0].clone()
        });
        id
    }

    fn appt(db: &mut Db, pid: u32, date: NaiveDate, state: ApptState) -> u32 {
        let id = db.new_id();
        db.appointments.push(Appointment { id, date, state, patient_id: Some(pid), reason: "Revisión".into(), ..Db::sample(day()).appointments[0].clone() });
        id
    }

    fn recall(db: &mut Db, pid: u32, date: NaiveDate, reason: &str) -> u32 {
        let id = db.new_id();
        db.recalls.push(Recall { id, patient_id: pid, date, reason: reason.into(), doctor_id: 1, state: RecallState::Pendiente, channel: String::new(), comment: String::new(), contacted_on: None, appt_id: None });
        id
    }

    fn ids(l: &[ToCall]) -> Vec<u32> {
        l.iter().map(|x| x.patient_id).collect()
    }

    fn call(db: &mut Db, on: NaiveDate, pid: u32, o: Outcome, again: Option<NaiveDate>) -> u32 {
        let about = db.to_call(on, true).into_iter().find(|x| x.patient_id == pid).expect("no está en la lista").reasons;
        let known = db.standing_appts(pid, on);
        db.log_outcome(on, "Recepción", pid, &about, o, again, "", known)
    }

    #[test]
    fn one_line_per_patient_with_all_the_reasons_and_the_most_money_first() {
        let mut db = quiet();
        budget(&mut db, 100, ago(20), 300.0);
        let b = budget(&mut db, 101, ago(40), 900.0);
        db.accept_budget(b, ago(30));
        recall(&mut db, 101, ago(5), "Higiene");
        recall(&mut db, 102, ago(90), "Revisión anual");
        recall(&mut db, 103, ago(3), "Revisión anual");
        appt(&mut db, 104, ago(2), ApptState::NoAcude);
        let l = db.to_call(day(), true);
        // lo que no lleva importe: primero las faltas y luego las revisiones más recientes
        assert_eq!(ids(&l), [101, 100, 104, 103, 102]);
        assert_eq!(l[0].reasons.iter().map(|r| r.kind).collect::<Vec<_>>(), [Kind::Aceptado, Kind::Revision]);
        assert_eq!((l[0].amount, l[1].amount, l[2].amount), (900.0, 300.0, 0.0));
        // quien no ve la economía no ve presupuestos ni importes
        let l = db.to_call(day(), false);
        assert_eq!(ids(&l), [104, 103, 101, 102]);
        assert!(l.iter().all(|x| x.amount == 0.0 && x.reasons.iter().all(|r| !r.kind.money())));
    }

    #[test]
    fn only_what_needs_a_call_today() {
        let mut db = quiet();
        // reciente, caducado hace mucho, y caducado hace poco
        budget(&mut db, 100, ago(14), 100.0);
        budget(&mut db, 101, ago(90 + 61), 100.0);
        budget(&mut db, 102, ago(90 + 60), 100.0);
        // faltó, pero volvió; faltó y tiene otra cita; faltó hace demasiado
        appt(&mut db, 103, ago(10), ApptState::NoAcude);
        appt(&mut db, 103, ago(3), ApptState::Finalizada);
        appt(&mut db, 104, ago(10), ApptState::NoAcude);
        appt(&mut db, 104, day() + Duration::days(3), ApptState::Planificada);
        appt(&mut db, 105, ago(31), ApptState::NoAcude);
        // la revisión todavía no toca
        recall(&mut db, 106, day() + Duration::days(1), "Higiene");
        let l = db.to_call(day(), true);
        assert_eq!(ids(&l), [102]);
        assert!(l[0].reasons[0].text.contains("caducó el"), "{}", l[0].reasons[0].text);
        // viene esta semana: se le habla en la cita; si es más tarde, se le llama
        for (days, n) in [(0, 0), (7, 0), (8, 1)] {
            let mut d = db.clone();
            appt(&mut d, 102, day() + Duration::days(days), ApptState::Planificada);
            assert_eq!(d.to_call(day(), true).len(), n, "{days}");
        }
        // de baja, con los datos limitados o bloqueados: no se le llama
        let mark = crate::rgpd::Mark { since: day().into(), reason: "Lo ha pedido".into(), by: "Dirección".into() };
        for f in [|p: &mut Patient, _: &crate::rgpd::Mark| p.active = false, |p: &mut Patient, m: &crate::rgpd::Mark| p.restricted = Some(m.clone()), |p: &mut Patient, m: &crate::rgpd::Mark| p.blocked = Some(m.clone())] {
            let mut d = db.clone();
            f(d.patients.iter_mut().find(|p| p.id == 102).unwrap(), &mark);
            assert!(d.to_call(day(), true).is_empty());
        }
    }

    #[test]
    fn the_alternatives_of_a_plan_count_once() {
        let mut db = quiet();
        let a = budget(&mut db, 100, ago(20), 300.0);
        let b = db.new_alternative(a).unwrap();
        for x in db.budgets.iter_mut().filter(|x| x.id == b) {
            x.date = ago(20);
            x.lines[0].price = 500.0;
        }
        let l = db.to_call(day(), true);
        assert_eq!((l.len(), l[0].reasons.len(), l[0].amount), (1, 1, 500.0));
        assert!(l[0].reasons[0].text.contains("2 alternativas"));
        // y si no lo quiere, no quiere ninguna
        let c = call(&mut db, day(), 100, Outcome::NoQuiere, None);
        assert!(db.budgets.iter().all(|x| x.state == BudgetState::Rechazado));
        assert!(db.undo_call(c, true));
        assert!(db.budgets.iter().all(|x| x.state == BudgetState::Pendiente && x.reject_reason.is_empty()));
        // la que acepta es la otra: cuenta esa
        call(&mut db, day(), 100, Outcome::Volver, Some(day() + Duration::days(7)));
        db.accept_plan(a, "El paciente", day() + Duration::days(1)).unwrap();
        let r = db.recovered(day(), day() + Duration::days(2));
        assert_eq!((r.budgets, r.amount), (1, 300.0));
    }

    #[test]
    fn who_does_not_answer_comes_back_another_day() {
        let mut db = quiet();
        budget(&mut db, 100, ago(20), 300.0);
        let tomorrow = db.next_working_day(day());
        call(&mut db, day(), 100, Outcome::NoContesta, Some(tomorrow));
        assert!(db.to_call(day(), true).is_empty(), "hoy ya está hecho");
        let l = db.to_call(tomorrow, true);
        assert_eq!((l[0].last, l[0].tries), (Some((day(), Outcome::NoContesta)), 1));
        call(&mut db, tomorrow, 100, Outcome::NoContesta, Some(tomorrow + Duration::days(1)));
        assert_eq!(db.to_call(tomorrow + Duration::days(1), true)[0].tries, 2);
        // un motivo nuevo no espera
        recall(&mut db, 100, tomorrow, "Higiene");
        let l = db.to_call(tomorrow, true);
        assert_eq!(l[0].reasons.iter().map(|r| r.kind).collect::<Vec<_>>(), [Kind::Revision]);
    }

    #[test]
    fn who_does_not_want_it_is_not_called_again() {
        let mut db = quiet();
        let b = budget(&mut db, 100, ago(20), 300.0);
        let e = db.add_entry(100, "0101", vec![], vec![], TxState::Previsto, 1, ago(20));
        db.entries.iter_mut().find(|x| x.id == e).unwrap().budget_id = Some(b);
        let r = recall(&mut db, 100, ago(2), "Higiene");
        let acc = budget(&mut db, 101, ago(60), 700.0);
        db.accept_budget(acc, ago(50));
        let c = call(&mut db, day(), 100, Outcome::NoQuiere, None);
        call(&mut db, day(), 101, Outcome::NoQuiere, None);
        assert_eq!(db.budgets.iter().find(|x| x.id == b).unwrap().state, BudgetState::Rechazado);
        assert_eq!(db.recalls.iter().find(|x| x.id == r).unwrap().state, RecallState::Rechazado);
        // lo ya aceptado no se toca: lo decide la clínica
        assert_eq!(db.budgets.iter().find(|x| x.id == acc).unwrap().state, BudgetState::Aceptado);
        assert!(db.to_call(day() + Duration::days(20), true).is_empty());
        // apuntado por error: vuelve a salir como estaba
        assert!(db.entries[0].budget_id.is_none());
        assert!(db.undo_call(c, true) && !db.undo_call(c, true));
        assert_eq!(db.entries[0].budget_id, Some(b), "sigue siendo de su presupuesto");
        let l = db.to_call(day(), true);
        assert_eq!((ids(&l), l[0].reasons.len(), l[0].last), (vec![100], 2, None));
    }

    /// La campana no sigue pidiendo una llamada que ya se ha hecho.
    #[test]
    fn the_automatic_task_goes_along() {
        let mut db = quiet();
        budget(&mut db, 100, ago(20), 300.0);
        assert_eq!(db.generate_tasks(day()), 1);
        let auto = |db: &Db| db.tasks.iter().find(|t| !t.auto.is_empty()).cloned().unwrap();
        let later = day() + Duration::days(7);
        let c = call(&mut db, day(), 100, Outcome::Volver, Some(later));
        assert_eq!((auto(&db).pending(), auto(&db).due), (true, Some(later)));
        db.undo_call(c, true);
        assert_eq!(auto(&db).due, Some(day()));
        let c = call(&mut db, day(), 100, Outcome::NoQuiere, None);
        assert!(!auto(&db).pending());
        db.undo_call(c, true);
        assert!(auto(&db).pending());
        assert_eq!(db.generate_tasks(day()), 0, "no se repite");
    }

    #[test]
    fn what_was_recovered_follows_the_written_criterion() {
        let mut db = quiet();
        let end = day() + Duration::days(20);
        let acc = budget(&mut db, 100, ago(60), 700.0);
        db.accept_budget(acc, ago(50));
        let b = budget(&mut db, 101, ago(20), 300.0);
        recall(&mut db, 102, ago(2), "Higiene");
        budget(&mut db, 103, ago(20), 50.0);
        // 101 ya tenía una cita cuando se le llamó
        appt(&mut db, 101, day() + Duration::days(12), ApptState::Planificada);
        for p in [100, 101, 102, 103] {
            call(&mut db, day(), p, Outcome::Volver, Some(day() + Duration::days(1)));
        }
        assert_eq!(db.recovered(day(), end), Recovered { calls: 4, ..Default::default() });
        // el ya aceptado, con cita; el otro acepta; la revisión, con cita
        let a = appt(&mut db, 100, day() + Duration::days(9), ApptState::Planificada);
        db.accept_budget(b, day() + Duration::days(1));
        appt(&mut db, 102, day() + Duration::days(5), ApptState::Planificada);
        assert_eq!(db.recovered(day(), end), Recovered { calls: 4, cited: 2, budgets: 2, amount: 1000.0 });
        // otra llamada por lo mismo no lo cuenta dos veces
        let about = [Reason { kind: Kind::Aceptado, id: acc, text: String::new(), amount: 700.0, since: ago(50) }, Reason { kind: Kind::Aceptado, id: b, text: String::new(), amount: 300.0, since: day() }];
        db.log_outcome(day() + Duration::days(2), "Recepción", 100, &about[..1], Outcome::Cita, None, "", vec![]);
        db.log_outcome(day() + Duration::days(2), "Recepción", 101, &about[1..], Outcome::Cita, None, "", vec![]);
        assert_eq!(db.recovered(day(), end).amount, 1000.0);
        // si anula la cita, deja de contar; fuera del periodo no hay nada
        db.appointments.iter_mut().find(|x| x.id == a).unwrap().state = ApptState::Anulada;
        assert_eq!(db.recovered(day(), end).amount, 300.0);
        assert_eq!(db.recovered(ago(30), ago(1)), Recovered::default());
    }

    /// Lo hablado de un presupuesto no lo ve ni lo deshace quien no ve la economía.
    #[test]
    fn a_call_about_money_is_only_for_who_sees_it() {
        let mut db = quiet();
        let b = budget(&mut db, 100, ago(20), 300.0);
        recall(&mut db, 100, ago(2), "Higiene");
        let about: Vec<Reason> = db.to_call(day(), true)[0].reasons.iter().filter(|r| r.kind == Kind::Presupuesto).cloned().collect();
        let c = db.log_outcome(day(), "Dirección", 100, &about, Outcome::NoQuiere, None, "", vec![]);
        assert_eq!((db.to_call(day(), true)[0].last, db.to_call(day(), false)[0].last), (Some((day(), Outcome::NoQuiere)), None));
        assert_eq!((db.logged_calls(day(), day(), true).len(), db.logged_calls(day(), day(), false).len()), (1, 0));
        assert!(!db.undo_call(c, false));
        assert_eq!(db.budgets.iter().find(|x| x.id == b).unwrap().state, BudgetState::Rechazado);
        assert!(db.undo_call(c, true));
        assert_eq!(db.budgets.iter().find(|x| x.id == b).unwrap().state, BudgetState::Pendiente);
    }

    /// Si nadie contestó, lo que pase después no es de la llamada.
    #[test]
    fn a_call_nobody_answered_recovers_nothing() {
        let mut db = quiet();
        let b = budget(&mut db, 100, ago(20), 300.0);
        call(&mut db, day(), 100, Outcome::NoContesta, Some(day() + Duration::days(1)));
        db.accept_budget(b, day() + Duration::days(1));
        appt(&mut db, 100, day() + Duration::days(3), ApptState::Planificada);
        assert_eq!(db.recovered(day(), day() + Duration::days(5)), Recovered { calls: 1, ..Default::default() });
    }

    /// Lo que ya se había escrito en la revisión se queda; deshacer la última
    /// llamada deja la fecha de la anterior.
    #[test]
    fn a_call_keeps_what_was_written_on_the_recall() {
        let mut db = quiet();
        let r = recall(&mut db, 100, ago(2), "Higiene");
        db.recalls.iter_mut().find(|x| x.id == r).unwrap().comment = "Solo por las tardes".into();
        let get = |db: &Db| db.recalls.iter().find(|x| x.id == r).cloned().unwrap();
        call(&mut db, day(), 100, Outcome::NoContesta, Some(day() + Duration::days(1)));
        let c = call(&mut db, day() + Duration::days(1), 100, Outcome::NoQuiere, None);
        assert_eq!((get(&db).comment.as_str(), get(&db).contacted_on, get(&db).state), ("Solo por las tardes", Some(day() + Duration::days(1)), RecallState::Rechazado));
        db.undo_call(c, true);
        assert_eq!((get(&db).comment.as_str(), get(&db).contacted_on, get(&db).state), ("Solo por las tardes", Some(day()), RecallState::Pendiente));
    }

    /// Lo aceptado antes de la llamada no es mérito de ella.
    #[test]
    fn what_was_accepted_before_the_call_does_not_count() {
        let mut db = quiet();
        let b = budget(&mut db, 100, ago(20), 300.0);
        let r = Reason { kind: Kind::Presupuesto, id: b, text: String::new(), amount: 300.0, since: ago(20) };
        db.accept_budget(b, ago(1));
        db.log_outcome(day(), "Recepción", 100, &[r], Outcome::Cita, None, "", vec![]);
        assert_eq!(db.recovered(day(), day()).budgets, 0);
    }

    /// Un programa anterior guarda y devuelve la tarea sin la llamada: no falla,
    /// y una tarea de siempre se guarda igual que antes.
    #[test]
    fn older_programs_see_a_finished_task() {
        let mut db = quiet();
        budget(&mut db, 100, ago(20), 300.0);
        db.add_task(day(), "Recepción", "", None, "Pedir guantes", None);
        call(&mut db, day(), 100, Outcome::NoContesta, Some(day() + Duration::days(1)));
        let j = serde_json::to_value(&db.tasks).unwrap();
        assert!(j[0].get("call").is_none());
        assert_eq!((j[1]["text"].as_str(), j[1]["done_by"].as_str()), (Some("Llamada: no contesta"), Some("Recepción")));
        let back: Vec<Task> = serde_json::from_value(j).unwrap();
        assert!(back.iter().eq(db.tasks.iter()));
    }

    #[test]
    fn a_big_clinic_is_fast() {
        let mut db = quiet();
        let p = db.patients[0].clone();
        db.patients = (0..30_000).map(|i| Patient { id: 1000 + i, ..p.clone() }).collect();
        let (a, r) = (Db::sample(day()).appointments[0].clone(), Db::sample(day()).recalls[0].clone());
        db.appointments = (0..120_000).map(|i| Appointment { id: 100_000 + i, patient_id: Some(1000 + i % 30_000), date: ago(i as i64 % 900), state: if i % 11 == 0 { ApptState::NoAcude } else { ApptState::Finalizada }, ..a.clone() }).collect();
        db.recalls = (0..20_000).map(|i| Recall { id: 300_000 + i, patient_id: 1000 + i, date: ago(i as i64 % 700), state: RecallState::Pendiente, ..r.clone() }).collect();
        let t = std::time::Instant::now();
        let l = db.to_call(day(), true);
        assert!(l.len() > 15_000);
        assert!(t.elapsed().as_millis() < 1500, "{:?}", t.elapsed());
    }
}
