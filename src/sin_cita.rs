//! Tratamientos aceptados que nadie ha citado: el paciente dijo que sí a un
//! presupuesto, le queda algo por hacer y no tiene ninguna cita. Es trabajo ya
//! vendido que se pierde si no se le llama.

use crate::model::*;
use chrono::NaiveDate;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq)]
pub struct NoAppt {
    pub patient_id: u32,
    /// El presupuesto aceptado más antiguo de los que le quedan por hacer.
    pub budget_id: u32,
    pub accepted: NaiveDate,
    /// Lo que le queda, sin repetir y por orden.
    pub what: Vec<String>,
    /// Con qué se le da la cita: el primer tratamiento que le queda.
    pub code: String,
    pub doctor_id: u32,
    /// Importe de lo que le queda por hacer.
    pub amount: f64,
    /// Está en la lista de espera: ya se le está buscando hueco.
    pub waiting: bool,
}

impl Db {
    /// Los pacientes con tratamiento aceptado y sin cita, el de más importe primero.
    pub fn accepted_without_appt(&self, today: NaiveDate) -> Vec<NoAppt> {
        // (con miles de fichas no se puede buscar en todas las listas por cada una)
        let accepted_budgets: HashMap<u32, &Budget> = self.budgets.iter().filter(|b| b.state == BudgetState::Aceptado).map(|b| (b.id, b)).collect();
        let cited: HashSet<u32> = self.appointments.iter().filter(|a| a.is_ahead(today)).filter_map(|a| a.patient_id).collect();
        let active: HashSet<u32> = self.patients.iter().filter(|p| p.active).map(|p| p.id).collect();
        let waiting: HashSet<u32> = self.waitlist.iter().map(|w| w.patient_id).collect();
        let mut at: HashMap<u32, usize> = HashMap::new();
        let mut out: Vec<NoAppt> = vec![];
        for e in self.entries.iter().filter(|e| e.state == TxState::Previsto) {
            // aceptado es lo que está en un presupuesto aceptado; lo demás previsto
            // del odontograma todavía no lo ha aceptado nadie
            let Some(b) = e.budget_id.and_then(|id| accepted_budgets.get(&id)) else { continue };
            if cited.contains(&e.patient_id) || !active.contains(&e.patient_id) {
                continue;
            }
            let accepted = b.accepted_on.unwrap_or(b.date);
            match at.get(&e.patient_id) {
                Some(i) => {
                    let x = &mut out[*i];
                    x.amount = round2(x.amount + e.amount());
                    if !x.what.contains(&e.description) {
                        x.what.push(e.description.clone());
                    }
                    if accepted < x.accepted {
                        (x.accepted, x.budget_id, x.code, x.doctor_id) = (accepted, b.id, e.code.clone(), e.doctor_id);
                    }
                }
                None => {
                    at.insert(e.patient_id, out.len());
                    out.push(NoAppt { patient_id: e.patient_id, budget_id: b.id, accepted, what: vec![e.description.clone()], code: e.code.clone(), doctor_id: e.doctor_id, amount: e.amount(), waiting: waiting.contains(&e.patient_id) })
                }
            }
        }
        out.sort_by(|a, b| b.amount.total_cmp(&a.amount).then(a.accepted.cmp(&b.accepted)));
        out
    }

    /// Presupuestos aceptados de los que no se sabe qué queda por hacer: los que
    /// vienen de otro programa no traen sus tratamientos previstos.
    pub fn accepted_without_plan(&self) -> usize {
        let planned: HashSet<u32> = self.entries.iter().filter_map(|e| e.budget_id).collect();
        self.budgets.iter().filter(|b| b.state == BudgetState::Aceptado && !planned.contains(&b.id)).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 30).unwrap()
    }

    /// Un paciente sin citas ni tratamientos, con un presupuesto de dos líneas.
    fn setup() -> (Db, u32, u32) {
        let mut db = Db::sample(day());
        db.appointments.clear();
        db.entries.clear();
        db.budgets.clear();
        db.waitlist.clear();
        let pid = db.patients.iter().find(|p| p.active).unwrap().id;
        let bid = budget(&mut db, pid, &[("Corona", 400.0), ("Endodoncia", 180.0)]);
        (db, pid, bid)
    }

    fn budget(db: &mut Db, pid: u32, lines: &[(&str, f64)]) -> u32 {
        let id = db.new_id();
        let mut b = Db::sample(day()).budgets[0].clone();
        (b.id, b.patient_id, b.state, b.accepted_on, b.plan, b.tp) = (id, pid, BudgetState::Pendiente, None, None, Default::default());
        let line = b.lines[0].clone();
        b.lines = lines
            .iter()
            .map(|(d, p)| {
                let mut l = line.clone();
                (l.description, l.price, l.units, l.discount_pct) = (d.to_string(), *p, 1, 0.0);
                l
            })
            .collect();
        db.budgets.push(b);
        id
    }

    #[test]
    fn who_accepted_and_has_no_appointment_is_listed_once() {
        let (mut db, pid, bid) = setup();
        assert!(db.accepted_without_appt(day()).is_empty(), "sin aceptar no se le llama para citarle");
        db.accept_budget(bid, day() - Duration::days(20));
        let l = db.accepted_without_appt(day());
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].patient_id, l[0].budget_id, l[0].amount, l[0].waiting), (pid, bid, 580.0, false));
        assert_eq!((l[0].accepted, l[0].what.as_slice()), (day() - Duration::days(20), ["Corona".to_string(), "Endodoncia".to_string()].as_slice()));
        // otro presupuesto del mismo paciente: una sola fila, con la suma
        let b2 = budget(&mut db, pid, &[("Implante", 900.0)]);
        db.accept_budget(b2, day());
        let l = db.accepted_without_appt(day());
        assert_eq!((l.len(), l[0].amount, l[0].budget_id), (1, 1480.0, bid));
        // hecho lo que quedaba, ya no sale
        for e in db.entries.iter_mut() {
            e.state = TxState::Realizado;
        }
        assert!(db.accepted_without_appt(day()).is_empty());
    }

    #[test]
    fn an_appointment_takes_the_patient_off_the_list() {
        let (mut db, pid, bid) = setup();
        db.accept_budget(bid, day());
        let mut a = Db::sample(day()).appointments[0].clone();
        (a.id, a.patient_id, a.date, a.state) = (db.new_id(), Some(pid), day() + Duration::days(3), ApptState::Planificada);
        db.appointments.push(a);
        assert!(db.accepted_without_appt(day()).is_empty());
        // la anula: hay que volver a llamarle
        db.appointments[0].state = ApptState::Anulada;
        assert_eq!(db.accepted_without_appt(day()).len(), 1);
        // una cita pasada tampoco cuenta
        (db.appointments[0].state, db.appointments[0].date) = (ApptState::Finalizada, day() - Duration::days(3));
        assert_eq!(db.accepted_without_appt(day()).len(), 1);
        db.waitlist.push(WaitItem { id: 1, patient_id: pid, doctor_id: 1, reason: String::new(), since: day(), preference: String::new() });
        assert!(db.accepted_without_appt(day())[0].waiting);
        // de baja, no se le llama
        db.patients.iter_mut().find(|p| p.id == pid).unwrap().active = false;
        assert!(db.accepted_without_appt(day()).is_empty());
    }

    /// En una clínica grande no puede notarse al dibujar la pantalla.
    #[test]
    fn a_big_clinic_does_not_slow_it_down() {
        let mut db = crate::rendimiento::big_clinic(1.0);
        for b in db.budgets.iter_mut() {
            b.state = BudgetState::Aceptado;
        }
        let ids: Vec<u32> = db.budgets.iter().map(|b| b.id).collect();
        let people: Vec<u32> = db.patients.iter().map(|p| p.id).collect();
        for (k, e) in db.entries.iter_mut().enumerate() {
            (e.state, e.budget_id, e.patient_id) = (TxState::Previsto, Some(ids[k % ids.len()]), people[k % people.len()]);
        }
        let t = std::time::Instant::now();
        let l = db.accepted_without_appt(day() + Duration::days(4000));
        let took = t.elapsed();
        assert!(l.len() > 1000 && took.as_millis() < 1500, "{} en {took:?}", l.len());
    }

    #[test]
    fn a_budget_from_another_program_has_no_plan() {
        let (mut db, _, bid) = setup();
        assert_eq!(db.accepted_without_plan(), 0);
        db.budgets.iter_mut().for_each(|b| b.state = BudgetState::Aceptado);
        assert_eq!(db.accepted_without_plan(), 1);
        db.budgets.iter_mut().for_each(|b| b.state = BudgetState::Pendiente);
        db.accept_budget(bid, day());
        assert_eq!(db.accepted_without_plan(), 0);
    }

    #[test]
    fn the_biggest_amount_goes_first() {
        let (mut db, _, bid) = setup();
        db.accept_budget(bid, day());
        let other = db.patients.iter().filter(|p| p.active).nth(1).unwrap().id;
        let b = budget(&mut db, other, &[("Implante", 900.0)]);
        db.accept_budget(b, day());
        assert_eq!(db.accepted_without_appt(day()).iter().map(|x| x.amount).collect::<Vec<_>>(), [900.0, 580.0]);
    }
}
