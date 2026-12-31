//! Llegada del paciente con el móvil: lee el código QR del mostrador, escribe su
//! móvil y su fecha de nacimiento, y su cita pasa sola a la sala de espera. Quien
//! tiene el enlace de su cita («Mi cita») solo pulsa «He llegado».
//!
//! La página nunca dice si alguien tiene cita: contesta lo mismo se encuentre o
//! no. El código del cartel evita que se pruebe desde internet sin haber estado
//! en la clínica, y se puede cambiar.

use crate::booking::{Published, digits};
use crate::i18n::{Lang, t};
use crate::model::*;
use crate::portal::PubLink;
use chrono::{Duration, NaiveDateTime};

/// Desde cuántos minutos antes de la hora se puede avisar, y hasta cuántos después.
pub const BEFORE: i64 = 90;
pub const AFTER: i64 = 60;

/// Una cita de hoy, sin el nombre: la hora y las huellas de móvil y nacimiento.
#[derive(Clone, Debug, PartialEq)]
pub struct PubArrival {
    pub appt: u32,
    pub at: NaiveDateTime,
    pub checks: Vec<String>,
    pub arrived: bool,
}

/// ¿Está el paciente ya en la clínica?
pub fn is_here(s: ApptState) -> bool {
    matches!(s, ApptState::Recepcion | ApptState::SalaEspera | ApptState::EnConsulta)
}

fn expected(s: ApptState) -> bool {
    matches!(s, ApptState::Planificada | ApptState::Confirmada)
}

pub fn in_time(at: NaiveDateTime, now: NaiveDateTime) -> bool {
    at - Duration::minutes(BEFORE) <= now && now <= at + Duration::minutes(AFTER)
}

/// Las nueve últimas cifras (con o sin prefijo es el mismo móvil).
fn phone_key(s: &str) -> Option<String> {
    let d = digits(s);
    (9..=15).contains(&d.len()).then(|| d[d.len() - 9..].to_string())
}

pub fn publish_arrivals(db: &Db, today: chrono::NaiveDate) -> Vec<PubArrival> {
    let code = &db.booking.arrival_code;
    if !db.booking.arrival || code.is_empty() {
        return vec![];
    }
    db.appointments
        .iter()
        .filter(|a| a.date == today && (expected(a.state) || is_here(a.state)))
        .filter_map(|a| {
            let p = db.patient(a.patient_id?)?;
            let birth = p.birth?;
            let checks: Vec<String> = [&p.mobile, &p.phone, &a.phone].into_iter().filter_map(|x| phone_key(x)).map(|k| crate::rx_link::verifier(code, &k, birth)).collect();
            (!checks.is_empty()).then(|| PubArrival { appt: a.id, at: a.date.and_time(a.start), checks, arrived: is_here(a.state) })
        })
        .collect()
}

/// Lo escrito en la página: las cifras del móvil y la huella que se busca.
pub fn typed(code: &str, phone: &str, birth: &str) -> Option<(String, String)> {
    let key = phone_key(phone)?;
    let v = crate::rx_link::verifier(code, &key, crate::rx_link::parse_birth(birth)?);
    Some((key, v))
}

/// La cita que se marca: la primera de ahora con esos datos. Ninguna si el
/// paciente ya está en la clínica (avisó dos veces, o tiene otra cita después).
pub fn arriving(list: &[PubArrival], check: &str, now: NaiveDateTime) -> Option<u32> {
    let mine: Vec<&PubArrival> = list.iter().filter(|a| in_time(a.at, now) && a.checks.iter().any(|c| crate::users::ct_eq(c.as_bytes(), check.as_bytes()))).collect();
    if mine.iter().any(|a| a.arrived) {
        return None;
    }
    mine.iter().min_by_key(|a| a.at).map(|a| a.appt)
}

/// ¿Puede pulsar «He llegado» en «Mi cita»?
pub fn can_arrive(p: &Published, l: &PubLink, now: NaiveDateTime) -> bool {
    p.arrival_code.is_some() && !l.arrived && matches!(l.state, "planificada" | "confirmada") && l.date == now.date() && in_time(l.date.and_time(l.start), now)
}

impl Db {
    /// El paciente avisa de que ha llegado: a la sala de espera, si aún se le esperaba.
    pub fn portal_arrive(&mut self, appt_id: u32) -> bool {
        if !self.booking.arrival || !self.appointments.iter().any(|a| a.id == appt_id && a.date == today() && expected(a.state)) {
            return false;
        }
        crate::screens::agenda::set_state(self, appt_id, ApptState::SalaEspera);
        true
    }
}

/// La página del cartel: `answer` es lo que se contesta (y si es un error).
pub fn page(lang: Lang, clinic: &str, code: &str, answer: Option<(bool, &'static str)>) -> String {
    let e = crate::booking::esc_html;
    let title = t(lang, "He llegado");
    let form = format!(
        "<p>{}</p><form method=\"post\" action=\"/api/llegada/{}\"><input name=\"movil\" type=\"tel\" autocomplete=\"tel\" placeholder=\"{}\" required><input name=\"nacimiento\" autocomplete=\"bday\" placeholder=\"{}\" required><button>{}</button></form>",
        e(t(lang, "Escriba su móvil y su fecha de nacimiento (si viene con un menor, la fecha de nacimiento del menor).")),
        e(code),
        e(t(lang, "Móvil")),
        e(t(lang, "Fecha de nacimiento (dd/mm/aaaa)")),
        e(t(lang, "Avisar de que he llegado"))
    );
    let body = match answer {
        Some((true, m)) => format!("<p>{}</p>", e(t(lang, m))),
        Some((false, m)) => format!("<p class=\"err\">{}</p>{form}", e(t(lang, m))),
        None => form,
    };
    format!(
        "<!doctype html><html lang=\"{l}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><meta name=\"robots\" content=\"noindex\"><meta name=\"referrer\" content=\"no-referrer\"><title>{title} · {c}</title><style>{s}</style></head><body><div class=\"wrap\"><h1>{c}</h1><div class=\"card\"><h2>{title}</h2>{body}</div></div></body></html>",
        l = lang.code(),
        c = e(clinic),
        s = crate::portal_paciente::STYLE
    )
}

pub const DONE: &str = "Gracias. Si los datos son los de una cita de ahora, la clínica ya sabe que ha llegado: tome asiento y le llamaremos. Si tarda o ha escrito algo mal, avise en el mostrador.";
pub const WRONG: &str = "El móvil o la fecha no parecen correctos.";
pub const TOO_MANY: &str = "Demasiados intentos. Avise en el mostrador, por favor.";

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveTime;

    /// La clínica de ejemplo con una cita de hoy a esa hora, de un paciente con móvil y nacimiento.
    fn clinic(at: NaiveTime) -> (Db, u32) {
        let mut db = Db::sample(today());
        db.booking.enabled = true;
        db.booking.arrival = true;
        db.booking.arrival_code = crate::portal::new_token();
        let p = db.patients.iter_mut().find(|p| p.id == 101).unwrap();
        p.mobile = "+34 600 111 222".into();
        p.birth = chrono::NaiveDate::from_ymd_opt(1980, 5, 7);
        db.appointments.retain(|a| a.date != today());
        let mut a = Db::sample(today()).appointments[0].clone();
        (a.id, a.date, a.start, a.patient_id, a.state, a.arrived_at) = (db.new_id(), today(), at, Some(101), ApptState::Planificada, None);
        a.phone.clear();
        let id = a.id;
        db.appointments.push(a);
        (db, id)
    }

    #[test]
    fn only_the_right_person_at_the_right_time_arrives() {
        let ten = NaiveTime::from_hms_opt(10, 0, 0).unwrap();
        let (mut db, id) = clinic(ten);
        let code = db.booking.arrival_code.clone();
        let at = |h, m| today().and_hms_opt(h, m, 0).unwrap();
        let list = publish_arrivals(&db, today());
        let ok = typed(&code, "600111222", "07/05/1980").unwrap().1;
        assert_eq!(arriving(&list, &ok, at(9, 50)), Some(id));
        assert_eq!(arriving(&list, &ok, at(10, 40)), Some(id), "llega tarde");
        assert_eq!((arriving(&list, &ok, at(8, 0)), arriving(&list, &ok, at(12, 0))), (None, None), "ni horas antes ni después");
        for (phone, birth) in [("600111223", "07/05/1980"), ("600111222", "08/05/1980")] {
            assert_eq!(arriving(&list, &typed(&code, phone, birth).unwrap().1, at(9, 50)), None, "{phone} {birth}");
        }
        assert!(typed(&code, "6001", "07/05/1980").is_none() && typed(&code, "600111222", "ayer").is_none());
        // con otra cita seguida: se marca la primera y, avisando otra vez, ninguna
        let mut second = db.appointments.iter().find(|a| a.id == id).unwrap().clone();
        (second.id, second.start) = (db.new_id(), NaiveTime::from_hms_opt(10, 30, 0).unwrap());
        db.appointments.push(second);
        assert_eq!(arriving(&publish_arrivals(&db, today()), &ok, at(9, 50)), Some(id));
        assert!(db.portal_arrive(id));
        let a = db.appointments.iter().find(|a| a.id == id).unwrap();
        assert!(a.state == ApptState::SalaEspera && a.arrived_at.is_some());
        assert_eq!(arriving(&publish_arrivals(&db, today()), &ok, at(9, 50)), None);
        assert!(!db.portal_arrive(id), "una sola vez");
        // apagado no se publica nada
        db.booking.arrival = false;
        assert!(publish_arrivals(&db, today()).is_empty());
        assert!(crate::booking::publish(&db, today()).arrival_code.is_none());
    }

    #[test]
    fn a_cancelled_or_finished_visit_does_not_arrive() {
        let (mut db, id) = clinic(NaiveTime::from_hms_opt(10, 0, 0).unwrap());
        for s in [ApptState::Anulada, ApptState::Finalizada] {
            db.appointments.iter_mut().find(|a| a.id == id).unwrap().state = s;
            assert!(publish_arrivals(&db, today()).is_empty() && !db.portal_arrive(id), "{s:?}");
        }
    }

    /// Por la red: la página del cartel contesta lo mismo a quien tiene cita y a
    /// quien no, y solo avisa al programa de la buena.
    #[test]
    fn the_poster_page_does_not_tell_who_has_a_visit() {
        let now = chrono::Local::now().naive_local();
        let (mut db, id) = clinic(now.time());
        db.appointments.iter_mut().find(|a| a.id == id).unwrap().date = now.date();
        let token = db.appt_token(id);
        let code = db.booking.arrival_code.clone();
        let srv = crate::booking::listen(0, false, crate::booking::publish(&db, now.date()), || {}).unwrap();
        let call = |m: &str, path: &str, body: &str| {
            let r = ureq::request(m, &format!("http://127.0.0.1:{}{path}", srv.port)).set("Content-Type", "application/x-www-form-urlencoded");
            match if m == "GET" { r.call() } else { r.send_string(body) } {
                Ok(r) => (r.status(), r.into_string().unwrap()),
                Err(ureq::Error::Status(c, r)) => (c, r.into_string().unwrap()),
                Err(e) => panic!("{e}"),
            }
        };
        let (status, html) = call("GET", &format!("/llegada/{code}"), "");
        assert!(status == 200 && html.contains("He llegado") && html.contains("name=\"movil\""));
        assert_eq!(call("GET", &format!("/llegada/{}", crate::portal::new_token()), "").0, 404, "otro código no vale");
        let post = format!("/api/llegada/{code}");
        let stranger = call("POST", &post, "movil=600999888&nacimiento=01%2F01%2F1990");
        assert!(srv.rx.try_recv().is_err());
        // «Mi cita» ofrece el botón
        let mine: serde_json::Value = serde_json::from_str(&call("GET", &format!("/api/cita/{token}"), "").1).unwrap();
        assert!(mine["puede_llegar"] == true && mine["ha_llegado"] == false && mine["estado"] == "planificada", "{mine}");
        let patient = call("POST", &post, "movil=600+111+222&nacimiento=07%2F05%2F1980");
        assert_eq!(stranger, patient, "la respuesta no dice si tiene cita");
        assert!(matches!(srv.rx.try_recv(), Ok(crate::booking::WebEvent::Appt { appt, action: crate::booking::ApptAction::Arrive }) if appt == id));
        // otra vez, por cualquiera de los dos caminos: ya se sabía
        assert_eq!(call("POST", &post, "movil=600111222&nacimiento=07%2F05%2F1980"), patient);
        assert_eq!(call("POST", &format!("/api/cita/{token}/llegada"), "{}").0, 409);
        assert!(srv.rx.try_recv().is_err());
        let mine: serde_json::Value = serde_json::from_str(&call("GET", &format!("/api/cita/{token}"), "").1).unwrap();
        assert!(mine["puede_llegar"] == false && mine["ha_llegado"] == true, "{mine}");
        // probar fechas con un móvil conocido se corta, se acierte o no
        for _ in 0..3 {
            call("POST", &post, "movil=600111222&nacimiento=01%2F01%2F1980");
        }
        assert_eq!(call("POST", &post, "movil=600111222&nacimiento=02%2F01%2F1980").0, 429);
    }

    #[test]
    fn my_visit_has_its_own_button() {
        let now = chrono::Local::now().naive_local();
        let (mut db, id) = clinic(now.time());
        db.appointments.iter_mut().find(|a| a.id == id).unwrap().date = now.date();
        let token = db.appt_token(id);
        let srv = crate::booking::listen(0, false, crate::booking::publish(&db, now.date()), || {}).unwrap();
        let url = format!("http://127.0.0.1:{}/api/cita/{token}/llegada", srv.port);
        assert_eq!(ureq::post(&url).send_string("{}").unwrap().status(), 200);
        assert!(matches!(srv.rx.try_recv(), Ok(crate::booking::WebEvent::Appt { appt, action: crate::booking::ApptAction::Arrive }) if appt == id));
    }
}
