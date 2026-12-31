//! Papelera: lo que se borra (una cita, un presupuesto, un documento sin
//! firmar…) se guarda 30 días y se recupera con un clic.
//!
//! La lleva quien guarda los datos: el servidor o, sin red, este ordenador. Se
//! llena al guardar, mirando qué registros han desaparecido, así que da igual
//! desde qué pantalla (o desde qué versión de un puesto) se borre. Va en su
//! propio fichero, junto a los datos y cifrada como ellos; no viaja con los
//! datos de la clínica ni cambia su versión.

use crate::model::*;
use crate::sync::Change;
use chrono::{Duration, NaiveDateTime};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Días que se guarda lo borrado.
pub const DAYS: i64 = 30;
/// Las listas de las que se guarda lo borrado, y cómo se llama cada cosa.
const LISTS: [(&str, &str); 6] = [("appointments", "Cita"), ("budgets", "Presupuesto"), ("documents", "Documento"), ("prescriptions", "Receta"), ("expenses", "Gasto"), ("contacts", "Contacto")];
/// Más de esto de una vez no es un descuido: es vaciar la clínica o restaurar
/// una copia, que ya dejan una copia de seguridad.
const BULK: usize = 40;
const MAX: usize = 1000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Lista y clave: de cada registro solo se guarda la última vez que se borró.
    pub list: String,
    pub key: String,
    /// El registro entero, como estaba.
    pub json: String,
    /// De un presupuesto, los tratamientos del historial que eran suyos.
    #[serde(default)]
    pub entries: Vec<u32>,
    pub when: NaiveDateTime,
    pub user: String,
}

impl Item {
    pub fn kind(&self) -> &'static str {
        LISTS.iter().find(|l| l.0 == self.list).map(|l| l.1).unwrap_or("Registro")
    }

    /// Qué es, para reconocerlo en la lista.
    pub fn describe(&self, db: &Db) -> String {
        let v: Value = serde_json::from_str(&self.json).unwrap_or_default();
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let patient = || v["patient_id"].as_u64().map(|p| db.patient_name(p as u32)).unwrap_or_else(|| s("free_name"));
        let day = |k: &str| s(k).parse::<chrono::NaiveDate>().map(fmt_date).unwrap_or_default();
        let parts = match self.list.as_str() {
            "appointments" => vec![patient(), format!("{} a las {}", day("date"), s("start").chars().take(5).collect::<String>()), s("reason")],
            "budgets" => {
                let total = serde_json::from_str::<Budget>(&self.json).map(|b| money(b.total())).unwrap_or_default();
                vec![patient(), s("title"), day("date"), total]
            }
            "documents" => vec![patient(), s("title")],
            "prescriptions" => vec![patient(), day("date")],
            "expenses" => vec![s("supplier"), s("concept"), day("date")],
            _ => vec![s("name"), s("phone")],
        };
        parts.into_iter().filter(|p| !p.trim().is_empty()).collect::<Vec<_>>().join(" · ")
    }
}

/// El fichero de la papelera de unos datos.
pub fn path_of(data: &Path) -> PathBuf {
    data.with_file_name("papelera.json")
}

/// Lo que hay, sin lo de hace más de [`DAYS`] días; lo último, primero.
pub fn read(data: &Path, now: NaiveDateTime) -> Result<Vec<Item>, String> {
    let bytes = match std::fs::read(path_of(data)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(format!("No se puede leer la papelera: {e}")),
    };
    // (la de antes de empezar a cifrar los datos también se lee)
    let plain = crate::datos_cifrados::from_disk_backup(bytes)?;
    let mut v: Vec<Item> = serde_json::from_slice(&plain).map_err(|e| format!("La papelera está dañada: {e}"))?;
    v.retain(|i| now - i.when < Duration::days(DAYS));
    v.sort_by_key(|i| std::cmp::Reverse(i.when));
    Ok(v)
}

/// El número más alto que usa algo de la papelera (0: nada).
pub fn highest_id(data: &Path, now: NaiveDateTime) -> u32 {
    let ids = |i: &Item| [i.key.parse().ok(), serde_json::from_str::<Value>(&i.json).ok().and_then(|v| v["patient_id"].as_u64()?.try_into().ok())];
    read(data, now).unwrap_or_default().iter().flat_map(ids).flatten().max().unwrap_or(0)
}

fn write(data: &Path, items: &[Item]) -> Result<(), String> {
    let p = path_of(data);
    let txt = serde_json::to_string(items).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("tmp");
    crate::paths::write_private(&tmp, &crate::datos_cifrados::to_disk(txt.as_bytes())?).and_then(|_| std::fs::rename(&tmp, &p)).map_err(|e| format!("No se puede escribir la papelera: {e}"))
}

/// Lo borrado en unos cambios. `before` tiene que ser el registro entero.
fn removed(changes: &[Change], user: &str, now: NaiveDateTime) -> Vec<Item> {
    let mut out: Vec<Item> = changes
        .iter()
        .filter(|c| c.after.is_none() && LISTS.iter().any(|l| l.0 == c.field))
        .filter_map(|c| Some(Item { list: c.field.clone(), key: c.key.clone()?, json: c.before.clone()?, entries: vec![], when: now, user: user.to_string() }))
        .collect();
    if out.len() > BULK {
        return vec![];
    }
    // al borrar un presupuesto, sus tratamientos se quedan en el historial sin él
    if out.iter().any(|i| i.list == "budgets") {
        let of = |j: &Option<String>| j.as_deref().and_then(|j| serde_json::from_str::<Value>(j).ok()).unwrap_or_default();
        for c in changes.iter().filter(|c| c.field == "entries" && c.after.is_some()) {
            let (was, is) = (of(&c.before), of(&c.after));
            if is["budget_id"].is_null()
                && let (Some(b), Some(e)) = (was["budget_id"].as_u64(), was["id"].as_u64())
                && let Some(i) = out.iter_mut().find(|i| i.list == "budgets" && i.key == b.to_string())
            {
                i.entries.push(e as u32);
            }
        }
    }
    out
}

/// Apunta lo que se ha borrado. Un fallo aquí no impide guardar los datos: se
/// devuelve para avisar.
pub fn note(data: &Path, changes: &[Change], user: &str, now: NaiveDateTime) -> Result<(), String> {
    let new = removed(changes, user, now);
    if new.is_empty() {
        return Ok(());
    }
    let mut all = match read(data, now) {
        Ok(v) => v,
        // dañada: se aparta y se empieza otra
        Err(_) => {
            std::fs::rename(path_of(data), path_of(data).with_extension("dañada")).map_err(|e| e.to_string())?;
            vec![]
        }
    };
    all.retain(|o| !new.iter().any(|n| n.list == o.list && n.key == o.key));
    all.splice(0..0, new);
    all.truncate(MAX);
    write(data, &all)
}

/// Lo borrado respecto a lo último guardado, con los datos en una carpeta
/// compartida (ahí no hay cambios sueltos: se guardan enteros).
pub fn changes_since(base: &Value, db: &Db) -> Vec<Change> {
    // (por números y no por cuántos hay: se puede borrar una cita y dar otra)
    let gone = |list: &str, now: HashSet<u32>| -> Vec<Change> {
        let old = base[list].as_array().map(|a| a.as_slice()).unwrap_or_default();
        old.iter()
            .filter_map(|r| Some((r["id"].as_u64()?, r)))
            .filter(|(k, _)| !u32::try_from(*k).is_ok_and(|k| now.contains(&k)))
            .map(|(k, r)| Change { field: list.into(), key: Some(k.to_string()), before: Some(r.to_string()), after: None })
            .collect()
    };
    let mut out = [
        gone("appointments", db.appointments.iter().map(|x| x.id).collect()),
        gone("budgets", db.budgets.iter().map(|x| x.id).collect()),
        gone("documents", db.documents.iter().map(|x| x.id).collect()),
        gone("prescriptions", db.prescriptions.iter().map(|x| x.id).collect()),
        gone("expenses", db.expenses.iter().map(|x| x.id).collect()),
        gone("contacts", db.contacts.iter().map(|x| x.id).collect()),
    ]
    .concat();
    let budgets: Vec<String> = out.iter().filter(|c| c.field == "budgets").filter_map(|c| c.key.clone()).collect();
    if !budgets.is_empty() {
        for e in base["entries"].as_array().into_iter().flatten().filter(|e| e["budget_id"].as_u64().is_some_and(|b| budgets.contains(&b.to_string()))) {
            let after = e["id"].as_u64().and_then(|id| db.entries.iter().find(|x| x.id as u64 == id)).and_then(|x| serde_json::to_string(x).ok());
            out.push(Change { field: "entries".into(), key: Some(e["id"].to_string()), before: Some(e.to_string()), after });
        }
    }
    out
}

/// Vuelve a escribirla: al cambiar el cifrado de los datos, para que siga como ellos.
pub fn rewrite(data: &Path, now: NaiveDateTime) -> Result<(), String> {
    if path_of(data).exists() { write(data, &read(data, now)?) } else { Ok(()) }
}

/// Lo que se puede recuperar: lo que sigue sin estar en los datos.
pub fn missing(items: Vec<Item>, here: impl Fn(&str, &str) -> bool) -> Vec<Item> {
    items.into_iter().filter(|i| !here(&i.list, &i.key)).collect()
}

/// ¿Está este registro en los datos?
pub fn in_db(db: &Db, list: &str, key: &str) -> bool {
    let k: u32 = key.parse().unwrap_or(0);
    match list {
        "appointments" => db.appointments.iter().any(|x| x.id == k),
        "budgets" => db.budgets.iter().any(|x| x.id == k),
        "documents" => db.documents.iter().any(|x| x.id == k),
        "prescriptions" => db.prescriptions.iter().any(|x| x.id == k),
        "expenses" => db.expenses.iter().any(|x| x.id == k),
        "contacts" => db.contacts.iter().any(|x| x.id == k),
        _ => true,
    }
}

/// Lo pone otra vez en los datos, como estaba. Devuelve algo que conviene
/// mirar, si lo hay.
pub fn put_back(db: &mut Db, i: &Item) -> Result<Option<String>, String> {
    if in_db(db, &i.list, &i.key) {
        return Err("Ya está recuperado.".into());
    }
    let v: Value = serde_json::from_str(&i.json).map_err(|e| e.to_string())?;
    if let Some(p) = v["patient_id"].as_u64()
        && db.patient(p as u32).is_none()
    {
        return Err("La ficha de su paciente ya no existe (puede que se uniera a otra): no se puede recuperar.".into());
    }
    let bad = |e: serde_json::Error| format!("No se puede recuperar: {e}");
    let mut note = None;
    match i.list.as_str() {
        "appointments" => {
            let a: Appointment = serde_json::from_str(&i.json).map_err(bad)?;
            if !a.state.is_cancelled() && db.overlaps(a.doctor_id, a.date, a.start, a.end(), Some(a.id)) {
                note = Some("Ese hueco ya tiene otra cita: mire la agenda y cambie una de las dos.".to_string());
            }
            db.appointments.push(a);
        }
        "budgets" => {
            let b: Budget = serde_json::from_str(&i.json).map_err(bad)?;
            for e in db.entries.iter_mut().filter(|e| i.entries.contains(&e.id) && e.budget_id.is_none() && e.patient_id == b.patient_id) {
                e.budget_id = Some(b.id);
            }
            db.budgets.push(b);
        }
        "documents" => db.documents.push(serde_json::from_str(&i.json).map_err(bad)?),
        "prescriptions" => db.prescriptions.push(serde_json::from_str(&i.json).map_err(bad)?),
        "expenses" => db.expenses.push(serde_json::from_str(&i.json).map_err(bad)?),
        "contacts" => db.contacts.push(serde_json::from_str(&i.json).map_err(bad)?),
        _ => return Err("No se puede recuperar.".into()),
    }
    db.audit("Recuperar de la papelera", &format!("{} #{}", i.kind().to_lowercase(), i.key));
    Ok(note)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::LocalStore;

    /// Se borra una cita y se da otra antes de guardar: hay las mismas, pero una falta.
    #[test]
    fn a_deleted_visit_is_noticed_even_if_another_one_is_given() {
        let mut db = Db::sample(today());
        let base = serde_json::to_value(&db).unwrap();
        let gone = db.appointments.remove(0);
        let mut other = gone.clone();
        other.id = db.new_id();
        db.appointments.push(other);
        let c = changes_since(&base, &db);
        assert!(c.len() == 1 && c[0].key == Some(gone.id.to_string()), "{}", c.len());
        assert!(changes_since(&serde_json::to_value(&db).unwrap(), &db).is_empty());
        let d = dir("numeros").join("datos.json");
        note(&d, &c, "Ana", now()).unwrap();
        assert_eq!(highest_id(&d, now()), gone.id.max(gone.patient_id.unwrap_or(0)));
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vd_papelera_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn store(name: &str) -> (PathBuf, LocalStore, Db) {
        let p = dir(name).join("clinica.json");
        let mut db = Db::sample(chrono::NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        let s = LocalStore::new(p.clone(), crate::local::lock(&p).unwrap(), &mut db).unwrap();
        (p, s, db)
    }

    /// Lo borrado vuelve tal como estaba, el presupuesto con sus tratamientos, y
    /// lo recuperado ya no sale en la lista.
    #[test]
    fn what_was_deleted_comes_back_as_it_was() {
        let (p, mut s, mut db) = store("vuelve");
        let (a, b) = (db.appointments[3].clone(), db.budgets.iter().find(|b| db.entries.iter().any(|e| e.budget_id == Some(b.id))).unwrap().clone());
        let its: Vec<u32> = db.entries.iter().filter(|e| e.budget_id == Some(b.id)).map(|e| e.id).collect();
        db.appointments.retain(|x| x.id != a.id);
        db.budgets.retain(|x| x.id != b.id);
        for e in db.entries.iter_mut().filter(|e| e.budget_id == Some(b.id)) {
            e.budget_id = None;
        }
        s.save(&mut db).unwrap();
        let items = read(&p, now()).unwrap();
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|i| i.user == db.config.current_user));
        let cita = items.iter().find(|i| i.list == "appointments").unwrap();
        assert!(cita.describe(&db).contains(&fmt_date(a.date)), "{}", cita.describe(&db));
        for i in &items {
            put_back(&mut db, i).unwrap();
        }
        let same = |x: &dyn Fn(&Db) -> String, y: String| assert_eq!(x(&db), y);
        same(&|d| serde_json::to_string(d.appointments.iter().find(|x| x.id == a.id).unwrap()).unwrap(), serde_json::to_string(&a).unwrap());
        same(&|d| serde_json::to_string(d.budgets.iter().find(|x| x.id == b.id).unwrap()).unwrap(), serde_json::to_string(&b).unwrap());
        assert_eq!(db.entries.iter().filter(|e| e.budget_id == Some(b.id)).map(|e| e.id).collect::<Vec<_>>(), its);
        assert!(s.save(&mut db).unwrap() > 0, "recuperarlo se guarda");
        assert!(missing(read(&p, now()).unwrap(), |l, k| in_db(&db, l, k)).is_empty());
        assert!(put_back(&mut db, &items[0]).is_err(), "no se duplica");
    }

    #[test]
    fn it_lasts_thirty_days_and_not_what_is_emptied_at_once() {
        let (p, mut s, mut db) = store("dias");
        db.appointments.remove(0);
        s.save(&mut db).unwrap();
        assert_eq!(read(&p, now() + Duration::days(DAYS - 1)).unwrap().len(), 1);
        assert!(read(&p, now() + Duration::days(DAYS)).unwrap().is_empty());
        // vaciar la clínica no llena la papelera (ya hay copia de antes)
        while db.appointments.len() <= BULK {
            let mut a = db.appointments[0].clone();
            a.id = db.new_id();
            db.appointments.push(a);
        }
        s.save(&mut db).unwrap();
        db.appointments.clear();
        s.save(&mut db).unwrap();
        assert_eq!(read(&p, now()).unwrap().len(), 1);
    }

    /// Una cita recuperada sobre otra lo dice; sin la ficha de su paciente, no se
    /// recupera nada.
    #[test]
    fn it_says_when_the_slot_is_taken_or_the_patient_is_gone() {
        let (p, mut s, mut db) = store("hueco");
        let a = db.appointments.iter().find(|a| a.is_ahead(a.date) && a.patient_id.is_some()).unwrap().clone();
        db.appointments.retain(|x| x.id != a.id);
        s.save(&mut db).unwrap();
        let mut other = a.clone();
        other.id = db.new_id();
        db.appointments.push(other);
        let i = read(&p, now()).unwrap().remove(0);
        assert!(put_back(&mut db, &i).unwrap().is_some_and(|n| n.contains("ya tiene otra cita")));
        db.appointments.retain(|x| x.id != a.id);
        db.patients.retain(|x| Some(x.id) != a.patient_id);
        assert!(put_back(&mut db, &i).unwrap_err().contains("ya no existe"));
    }

    /// Una papelera que no se puede leer se aparta: ni se pierde ni impide borrar.
    #[test]
    fn a_damaged_bin_is_set_aside() {
        let (p, mut s, mut db) = store("rota");
        std::fs::write(path_of(&p), "{{{").unwrap();
        assert!(read(&p, now()).is_err());
        db.appointments.remove(0);
        s.save(&mut db).unwrap();
        assert_eq!(read(&p, now()).unwrap().len(), 1);
        assert!(path_of(&p).with_extension("dañada").exists());
    }
}
