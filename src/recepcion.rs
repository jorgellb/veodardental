//! Lo que recepción necesita saber de un vistazo: quién suele faltar, quién es
//! de la misma familia, qué falta para las citas de un día, a qué horas estuvo
//! el paciente (justificante), qué pagó en un año y cómo recordarle un pago.
//!
//! No guarda nada nuevo: todo sale de lo que ya hay en la ficha.

use crate::cents::Cents;
use crate::comms::{Channel, MsgKind};
use crate::model::*;
use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use std::rc::Rc;

/// Con más fichas con el mismo teléfono, no es una familia (un número puesto
/// para salir del paso, o el de la propia clínica).
const FAMILY_MAX: usize = 8;

/// Faltas a citas de los últimos doce meses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Absences {
    pub n: usize,
    pub last: NaiveDate,
}

impl Absences {
    pub fn text(&self) -> String {
        let last = fmt_date(self.last);
        if self.n == 1 { format!("No acudió a su cita del {last}") } else { format!("No acudió a {} citas en el último año (la última, el {last})", self.n) }
    }
}

/// Las horas que se ponen en un justificante, para revisarlas antes de imprimirlo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proof {
    pub appt: u32,
    pub from: String,
    pub to: String,
    pub companion: String,
}

impl Proof {
    pub fn of(a: &Appointment) -> Self {
        let t = |x: Option<NaiveTime>| x.map(|x| x.format("%H:%M").to_string()).unwrap_or_default();
        Self { appt: a.id, from: t(a.arrived_at), to: t(a.finished_at), companion: String::new() }
    }

    /// «de 10:05 a 10:50», «desde las 10:05» o nada, si no se saben las horas.
    pub fn hours(&self) -> Result<String, String> {
        let read = |s: &str| match s.trim() {
            "" => Ok(None),
            s => NaiveTime::parse_from_str(&s.replace('.', ":"), "%H:%M").map(Some).map_err(|_| format!("«{s}» no es una hora: escríbala así, 10:30.")),
        };
        match (read(&self.from)?, read(&self.to)?) {
            (Some(a), Some(b)) if b <= a => Err("La hora de salida tiene que ser posterior a la de llegada.".into()),
            (Some(a), Some(b)) => Ok(format!("de {} a {}", a.format("%H:%M"), b.format("%H:%M"))),
            (Some(a), None) => Ok(format!("desde las {}", a.format("%H:%M"))),
            (None, Some(b)) => Ok(format!("hasta las {}", b.format("%H:%M"))),
            (None, None) => Ok(String::new()),
        }
    }
}

/// ¿Consta que el paciente ha venido? Sin eso no hay justificante.
pub fn attended(a: &Appointment) -> bool {
    matches!(a.state, ApptState::Recepcion | ApptState::SalaEspera | ApptState::EnConsulta | ApptState::Finalizada)
}

/// Cada cita con lo que le falta (ver [`Db::day_missing`]).
pub type Missing = Vec<(u32, Vec<String>)>;

/// Algo que cuesta calcular: vale unos segundos, o hasta el siguiente cambio.
pub struct Kept<K, T>(Option<(std::time::Instant, K, Rc<T>)>);

impl<K, T> Default for Kept<K, T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<K: PartialEq, T> Kept<K, T> {
    pub fn get(&mut self, key: K, make: impl FnOnce(&K) -> T) -> Rc<T> {
        if let Some((t, k, v)) = &self.0
            && *k == key
            && t.elapsed() < std::time::Duration::from_secs(3)
        {
            return v.clone();
        }
        let v = Rc::new(make(&key));
        self.0 = Some((std::time::Instant::now(), key, v.clone()));
        v
    }

    pub fn forget(&mut self) {
        self.0 = None;
    }
}

fn nif(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase()
}

impl Db {
    pub fn absences(&self, pid: u32, today: NaiveDate) -> Option<Absences> {
        let from = today - Duration::days(365);
        let days = self.appointments.iter().filter(|a| a.patient_id == Some(pid) && a.state == ApptState::NoAcude && a.date > from && a.date <= today).map(|a| a.date);
        days.fold(None, |acc: Option<Absences>, d| Some(acc.map_or(Absences { n: 1, last: d }, |x| Absences { n: x.n + 1, last: x.last.max(d) })))
    }

    /// Las demás fichas de la familia y por qué lo son: el mismo titular de los
    /// pagos, uno paga lo del otro o el mismo teléfono.
    pub fn family(&self, pid: u32) -> Vec<(u32, String)> {
        let Some(me) = self.patient(pid) else { return vec![] };
        let (mine, my_payer) = (nif(&me.nif), nif(&me.payer.nif));
        let mut out: Vec<(u32, String)> = vec![];
        let mut phone: Vec<u32> = vec![];
        for p in self.patients.iter().filter(|p| p.id != pid && p.blocked.is_none()) {
            let (theirs, payer) = (nif(&p.nif), nif(&p.payer.nif));
            if !my_payer.is_empty() && theirs == my_payer {
                let r = me.payer.relation.trim();
                out.push((p.id, if r.is_empty() { "paga sus tratamientos".into() } else { format!("{}, paga sus tratamientos", r.to_lowercase()) }));
            } else if !mine.is_empty() && payer == mine {
                out.push((p.id, "a su cargo".into()));
            } else if !my_payer.is_empty() && payer == my_payer {
                out.push((p.id, "mismo titular de los pagos".into()));
            } else if [&p.mobile, &p.phone].iter().any(|a| [&me.mobile, &me.phone].iter().any(|b| crate::booking::same_phone(a, b))) {
                phone.push(p.id);
            }
        }
        if phone.len() <= FAMILY_MAX {
            out.extend(phone.into_iter().map(|id| (id, "mismo teléfono".to_string())));
        }
        out
    }

    /// Qué falta para las citas de un día en el centro abierto, por orden de
    /// hora (solo las que tienen algo). `money`: también lo que se debe.
    pub fn day_missing(&self, day: NaiveDate, money: bool) -> Missing {
        let center = cid(self.config.current_center);
        let mut appts: Vec<&Appointment> = self.appointments.iter().filter(|a| a.date == day && cid(a.center_id) == center && !a.state.is_cancelled() && a.state != ApptState::Finalizada).collect();
        appts.sort_by_key(|a| (a.start, a.id));
        if appts.is_empty() {
            return vec![];
        }
        let owed: std::collections::HashMap<u32, Cents> = if money { self.balances_at(day).into_iter().filter(|(_, b)| b.0 > 0).collect() } else { Default::default() };
        let mut out = vec![];
        for a in appts {
            let mut v: Vec<String> = vec![];
            match a.patient_id.and_then(|pid| self.patient(pid)) {
                None => v.push("darle de alta la ficha".into()),
                Some(p) => {
                    if let Some(w) = self.pending_lab_for(p.id) {
                        v.push(format!("laboratorio sin recibir: {}", w.description));
                    }
                    if !p.accepts_gdpr {
                        v.push("firmar la protección de datos".into());
                    }
                    if let Some(s) = self.health_status(p.id, day) {
                        v.push(s.to_lowercase());
                    }
                    match self.documents.iter().filter(|d| d.patient_id == p.id && !d.signed && d.revoked_at.is_none() && d.category == "Consentimiento informado").count() {
                        0 => {}
                        1 => v.push("un consentimiento sin firmar".into()),
                        n => v.push(format!("{n} consentimientos sin firmar")),
                    }
                    if let Some(b) = owed.get(&p.id) {
                        v.push(format!("debe {b}"));
                    }
                }
            }
            if !v.is_empty() {
                out.push((a.id, v));
            }
        }
        out
    }

    /// Los cobros de un año, por fecha, con las devoluciones en negativo. Los
    /// anulados (y su anulación) no salen: no se llegaron a pagar.
    pub fn payments_in(&self, pid: u32, year: i32) -> Vec<&Payment> {
        let gone: std::collections::HashSet<u32> = self.payments.iter().filter(|p| p.patient_id == pid).filter_map(|p| p.cancels).collect();
        let mut v: Vec<&Payment> = self.payments.iter().filter(|p| p.patient_id == pid && p.date.year() == year && p.cancels.is_none() && !gone.contains(&p.id)).collect();
        v.sort_by_key(|p| (p.date, p.id));
        v
    }

    /// Los años con cobros (sin contar los anulados), del último al primero.
    pub fn payment_years(&self, pid: u32) -> Vec<i32> {
        let mine: Vec<&Payment> = self.payments.iter().filter(|p| p.patient_id == pid).collect();
        let gone: std::collections::HashSet<u32> = mine.iter().filter_map(|p| p.cancels).collect();
        let years: std::collections::BTreeSet<i32> = mine.iter().filter(|p| p.cancels.is_none() && !gone.contains(&p.id)).map(|p| p.date.year()).collect();
        years.into_iter().rev().collect()
    }

    /// Por dónde se le puede escribir y a qué dirección o número, según lo que
    /// acepta. Nada si no ha firmado la protección de datos, si pidió limitar el
    /// uso de sus datos o si no quiere mensajes. `email`: también por correo.
    pub fn channel_for(&self, pid: u32, email: bool) -> Option<(Channel, String)> {
        let p = self.patient(pid)?;
        if !p.accepts_gdpr || p.restricted.is_some() || p.blocked.is_some() || p.no_messages.contains(&MsgKind::Libre) {
            return None;
        }
        let mobile = p.mobile.trim();
        if p.accepts_whatsapp && !mobile.is_empty() {
            Some((Channel::WhatsApp, mobile.into()))
        } else if p.accepts_sms && !mobile.is_empty() {
            Some((Channel::Sms, mobile.into()))
        } else if email && p.accepts_email && p.email.contains('@') {
            Some((Channel::Email, p.email.trim().into()))
        } else {
            None
        }
    }

    /// Recordatorio de un pago, para revisarlo y enviarlo a mano. No dice de qué
    /// tratamiento es: puede leerlo otra persona.
    pub fn debt_text(&self, pid: u32) -> Option<String> {
        let bal = self.patient_balance(pid);
        if bal <= 0.005 {
            return None;
        }
        let p = self.patient(pid)?;
        let who = if p.payer.is_empty() { "Hola, [NOMBRE]: le recordamos que tiene".to_string() } else { format!("Hola, {}: le recordamos que la cuenta de [NOMBRE] tiene", p.payer.name.trim()) };
        Some(self.fill_message(&format!("{who} pendiente de pago {} en [CLINICA]. Si ya lo ha pagado o tiene alguna duda, llámenos al [TELCLINICA]. Gracias.", money(bal)), pid, &[]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 5).unwrap()
    }

    fn mark() -> crate::rgpd::Mark {
        crate::rgpd::Mark { since: day().and_hms_opt(9, 0, 0).unwrap(), reason: String::new(), by: String::new() }
    }

    fn db() -> Db {
        Db::sample(day())
    }

    fn appt(db: &mut Db, pid: Option<u32>, date: NaiveDate, state: ApptState) -> u32 {
        let mut a = db.appointments[0].clone();
        let id = db.new_id();
        (a.id, a.patient_id, a.date, a.state, a.center_id) = (id, pid, date, state, db.config.current_center);
        (a.arrived_at, a.seen_at, a.finished_at) = (None, None, None);
        db.appointments.push(a);
        id
    }

    #[test]
    fn absences_count_a_year_and_only_not_showing_up() {
        let mut db = db();
        db.appointments.retain(|a| a.patient_id != Some(110));
        assert_eq!(db.absences(110, day()), None);
        for (ago, st) in [(10, ApptState::NoAcude), (100, ApptState::NoAcude), (20, ApptState::Anulada), (5, ApptState::Finalizada), (400, ApptState::NoAcude), (-3, ApptState::NoAcude)] {
            appt(&mut db, Some(110), day() - Duration::days(ago), st);
        }
        let a = db.absences(110, day()).unwrap();
        assert_eq!(a, Absences { n: 2, last: day() - Duration::days(10) });
        assert!(a.text().contains("2 citas"), "{}", a.text());
    }

    #[test]
    fn the_family_is_who_pays_who_is_paid_for_and_who_shares_a_phone() {
        let mut db = db();
        for p in db.patients.iter_mut() {
            (p.mobile, p.phone) = (format!("6{:08}", p.id), String::new());
            p.payer = Default::default();
        }
        let set = |db: &mut Db, id: u32, f: &dyn Fn(&mut Patient)| f(db.patients.iter_mut().find(|p| p.id == id).unwrap());
        assert!(db.family(101).is_empty());
        set(&mut db, 100, &|p| p.nif = "12345678-z".into());
        for id in [101, 102] {
            set(&mut db, id, &|p| p.payer = Payer { name: "Ana".into(), nif: "12345678Z".into(), address: String::new(), relation: "Madre".into() });
        }
        set(&mut db, 103, &|p| p.phone = "+34 600 000 101".into());
        let ids = |db: &Db, id: u32| db.family(id).into_iter().map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(ids(&db, 101), [100, 102, 103]);
        assert_eq!(db.family(101)[0].1, "madre, paga sus tratamientos");
        assert_eq!(ids(&db, 100), [101, 102]);
        // quien pidió el bloqueo de sus datos no sale
        set(&mut db, 102, &|p| p.blocked = Some(mark()));
        assert_eq!(ids(&db, 100), [101]);
        // un número que tienen muchas fichas no hace familia
        for p in db.patients.iter_mut() {
            p.phone = "952 000 000".into();
        }
        assert!(db.patients.len() > FAMILY_MAX + 2);
        assert_eq!(ids(&db, 101), [100]);
    }

    #[test]
    fn what_is_missing_for_a_day() {
        let mut db = db();
        let d = day() + Duration::days(200);
        db.appointments.retain(|a| a.date != d);
        assert!(db.day_missing(d, true).is_empty());
        let (new, ok) = (appt(&mut db, None, d, ApptState::Planificada), appt(&mut db, Some(110), d, ApptState::Planificada));
        appt(&mut db, Some(111), d, ApptState::Anulada);
        db.lab_works.retain(|w| w.patient_id != 110);
        db.documents.retain(|x| x.patient_id != 110);
        db.entries.retain(|x| x.patient_id != 110);
        db.payments.retain(|x| x.patient_id != 110);
        db.patients.iter_mut().find(|p| p.id == 110).unwrap().accepts_gdpr = false;
        let e = db.add_entry(110, "0802", vec![11], vec![], TxState::Realizado, 2, day());
        db.entries.iter_mut().find(|x| x.id == e).unwrap().price = 600.0;
        db.new_lab_work(110, Some(e), 3, 7);
        let got = db.day_missing(d, true);
        assert_eq!(got.iter().map(|x| x.0).collect::<Vec<_>>(), [new, ok], "ni la anulada ni otras");
        assert_eq!(got[0].1, ["darle de alta la ficha"]);
        let text = got[1].1.join(" · ");
        for s in ["laboratorio sin recibir", "protección de datos", "cuestionario", "debe "] {
            assert!(text.contains(s), "falta «{s}»: {text}");
        }
        assert!(!db.day_missing(d, false)[1].1.join(" ").contains("debe"), "sin permiso de economía, no se dice");
    }

    #[test]
    fn the_hours_of_the_proof_are_checked() {
        let p = |a: &str, b: &str| Proof { from: a.into(), to: b.into(), ..Default::default() }.hours();
        assert_eq!(p("10:05", "10.50").unwrap(), "de 10:05 a 10:50");
        assert_eq!(p("9:05", "").unwrap(), "desde las 09:05");
        assert_eq!(p("", "").unwrap(), "");
        assert!(p("10:50", "10:05").is_err() && p("las diez", "").is_err() && p("25:00", "").is_err());
    }

    #[test]
    fn the_payments_of_a_year_leave_out_the_cancelled_ones() {
        let mut db = db();
        db.payments.retain(|p| p.patient_id != 110);
        assert!(db.payment_years(110).is_empty());
        let mut put = |amount: f64, y: i32, cancels: Option<u32>| {
            let id = db.new_id();
            let mut p = db.payments[0].clone();
            (p.id, p.patient_id, p.amount, p.cancels) = (id, 110, amount, cancels);
            p.date = NaiveDate::from_ymd_opt(y, 3, 1).unwrap().and_hms_opt(10, 0, 0).unwrap();
            db.payments.push(p);
            id
        };
        let a = put(100.0, 2026, None);
        let wrong = put(500.0, 2026, None);
        put(-500.0, 2026, Some(wrong));
        let back = put(-20.0, 2026, None);
        put(70.0, 2025, None);
        // un año con un solo cobro, y anulado: nada que enseñar
        let old = put(30.0, 2024, None);
        put(-30.0, 2024, Some(old));
        assert_eq!(db.payments_in(110, 2026).iter().map(|p| p.id).collect::<Vec<_>>(), [a, back]);
        assert_eq!(db.payment_years(110), [2026, 2025]);
    }

    #[test]
    fn nobody_is_written_to_without_permission() {
        let mut db = db();
        let set = |db: &mut Db, f: &dyn Fn(&mut Patient)| f(db.patients.iter_mut().find(|p| p.id == 110).unwrap());
        set(&mut db, &|p| {
            (p.accepts_gdpr, p.accepts_whatsapp, p.accepts_sms, p.accepts_email) = (true, true, true, true);
            (p.mobile, p.email) = ("600000110".into(), "a@b.es".into());
            (p.restricted, p.blocked) = (None, None);
        });
        assert_eq!(db.channel_for(110, true), Some((Channel::WhatsApp, "600000110".into())));
        set(&mut db, &|p| p.accepts_whatsapp = false);
        assert_eq!(db.channel_for(110, true).unwrap().0, Channel::Sms);
        set(&mut db, &|p| p.accepts_sms = false);
        assert_eq!(db.channel_for(110, true), Some((Channel::Email, "a@b.es".into())));
        assert_eq!(db.channel_for(110, false), None);
        for f in [&(|p: &mut Patient| p.restricted = Some(mark())) as &dyn Fn(&mut Patient), &|p| (p.restricted, p.blocked) = (None, Some(mark())), &|p| (p.blocked, p.accepts_gdpr) = (None, false), &|p| {
            (p.accepts_gdpr, p.no_messages) = (true, vec![MsgKind::Libre])
        }] {
            set(&mut db, f);
            assert_eq!(db.channel_for(110, true), None);
        }
    }

    #[test]
    fn the_payment_reminder_says_how_much_and_not_what_for() {
        let mut db = db();
        db.entries.retain(|x| x.patient_id != 110);
        db.payments.retain(|x| x.patient_id != 110);
        assert_eq!(db.debt_text(110), None);
        let e = db.add_entry(110, "0802", vec![11], vec![], TxState::Realizado, 2, day());
        let e = db.entries.iter_mut().find(|x| x.id == e).unwrap();
        e.price = 600.0;
        let what = e.description.clone();
        let t = db.debt_text(110).unwrap();
        assert!(t.contains(&money(db.patient_balance(110))) && t.contains(&db.patient(110).unwrap().first_name) && !t.contains(&what) && !t.contains('['), "{t}");
        db.patients.iter_mut().find(|p| p.id == 110).unwrap().payer = Payer { name: "Marta Gil".into(), nif: String::new(), address: String::new(), relation: "Madre".into() };
        assert!(db.debt_text(110).unwrap().starts_with("Hola, Marta Gil: "));
    }
}
