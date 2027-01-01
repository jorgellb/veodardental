//! Lo que la clínica pasa a su gestoría cada mes, para que ella haga las
//! facturas (D-44): los tratamientos hechos, los cobros y las liquidaciones a
//! las mutuas.
//!
//! El programa no hace facturas, y esto tampoco lo es: un listado por fechas,
//! sin números de factura ni totales por paciente. Lleva a nombre de quién va
//! cada tratamiento, con su NIF y su dirección, y si ya estaba en una factura de
//! una versión anterior, para no hacerla dos veces. No lleva diagnósticos,
//! piezas, notas ni nada más de la historia.

use crate::cents::Cents;
use crate::libros::{book, col_name, esc};
use crate::model::{Db, MedEntry, Patient, Payment, cid, month_es, sheet_cell};
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Lo que se contesta a un puesto con una versión hasta la 0.2.3 que pide una
/// factura al servidor.
pub const NO_INVOICES: &str = "VeodarDental ya no hace facturas: las hace su gestoría con el listado de cada mes. Actualice el programa en este ordenador.";

/// Acción del registro de cambios al guardar el listado.
pub const ACTION: &str = "Listado para la gestoría";

/// Paso de la puesta en marcha: quién hace las facturas, hablado con la gestoría.
pub const STEP: &str = "gestoria";
/// Visto y hablado con la gestoría lo que no consta en la AEAT.
pub const AEAT_DONE: &str = "aeat_hablado";

/// Lo que se pone en vez del nombre del tratamiento si la clínica no lo quiere dar.
pub(crate) const GENERIC: &str = "Servicios de odontología";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Month {
    pub year: i32,
    pub month: u32,
}

impl Month {
    pub fn of(d: NaiveDate) -> Month {
        Month { year: d.year(), month: d.month() }
    }
    pub fn first(self) -> NaiveDate {
        NaiveDate::from_ymd_opt(self.year, self.month, 1).unwrap_or_default()
    }
    pub fn next(self) -> Month {
        if self.month == 12 { Month { year: self.year + 1, month: 1 } } else { Month { month: self.month + 1, ..self } }
    }
    pub fn prev(self) -> Month {
        if self.month == 1 { Month { year: self.year - 1, month: 12 } } else { Month { month: self.month - 1, ..self } }
    }
    pub fn has(self, d: NaiveDate) -> bool {
        Month::of(d) == self
    }
    /// «diciembre de 2026».
    pub fn label(self) -> String {
        format!("{} de {}", month_es(self.month), self.year)
    }
    /// «2026-12».
    pub fn key(self) -> String {
        format!("{}-{:02}", self.year, self.month)
    }
}

/// A nombre de quién va la factura: el paciente, o quien paga si es otra persona.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Who {
    pub name: String,
    pub nif: String,
    pub address: String,
    /// El paciente, si no es él.
    pub patient: String,
}

impl Who {
    fn of(p: Option<&Patient>) -> Who {
        let Some(p) = p else { return Who::default() };
        let street = [p.address.trim(), &format!("{} {}", p.zip.trim(), p.city.trim())].iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        let own = Who { name: p.full_name(), nif: p.nif.trim().to_uppercase(), address: street, patient: String::new() };
        if p.payer.is_empty() {
            return own;
        }
        let x = &p.payer;
        Who { name: x.name.trim().into(), nif: x.nif.trim().to_uppercase(), address: if x.address.trim().is_empty() { own.address } else { x.address.trim().into() }, patient: own.name }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Act {
    pub patient_id: u32,
    pub date: NaiveDate,
    pub who: Who,
    pub concept: String,
    pub units: u32,
    pub amount: Cents,
    pub center: String,
    /// Factura de una versión anterior en la que ya está.
    pub invoice: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Paid {
    pub patient_id: u32,
    pub date: NaiveDate,
    pub receipt: String,
    pub who: Who,
    pub concept: String,
    pub method: String,
    pub amount: Cents,
    pub center: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToInsurer {
    pub date: NaiveDate,
    pub number: String,
    pub company: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub acts: usize,
    pub amount: Cents,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Listing {
    pub month: Month,
    pub acts: Vec<Act>,
    pub paid: Vec<Paid>,
    pub insurers: Vec<ToInsurer>,
}

impl Listing {
    /// Lo del mes. `names`: con el nombre de cada tratamiento (es un dato de salud).
    pub fn of(db: &Db, month: Month, names: bool) -> Listing {
        let patients: HashMap<u32, &Patient> = db.patients.iter().map(|p| (p.id, p)).collect();
        let who = |id: u32| Who::of(patients.get(&id).copied());
        let center = |id: u32| db.center_name(cid(id));
        let concept = |s: &str| if names && !s.trim().is_empty() { s.trim().to_string() } else { GENERIC.to_string() };
        let mut acts: Vec<&MedEntry> = db.entries.iter().filter(|e| month.has(e.date) && e.billable()).collect();
        acts.sort_by_key(|e| (e.date, e.id));
        let mut paid: Vec<&Payment> = db.payments.iter().filter(|p| month.has(p.date.date())).collect();
        paid.sort_by_key(|p| (p.date, p.id));
        let mut claims: Vec<&crate::insurer::Claim> = db.claims.iter().filter(|c| month.has(c.date) && c.cancelled.is_none()).collect();
        claims.sort_by_key(|c| (c.date, c.id));
        Listing {
            month,
            acts: acts
                .iter()
                .map(|e| Act {
                    patient_id: e.patient_id,
                    date: e.date,
                    who: who(e.patient_id),
                    concept: concept(&e.description),
                    units: e.units,
                    amount: Cents::from_eur(e.amount()),
                    center: center(e.center_id),
                    invoice: e.invoice_id.map(|i| db.invoice(i).map_or_else(|| format!("#{i}"), |f| f.code())).unwrap_or_default(),
                })
                .collect(),
            paid: paid
                .iter()
                .map(|p| Paid {
                    patient_id: p.patient_id,
                    date: p.date.date(),
                    receipt: p.receipt_no.clone(),
                    who: who(p.patient_id),
                    concept: concept(&p.concept),
                    method: p.method.clone(),
                    amount: Cents::from_eur(p.amount),
                    center: center(p.center_id),
                })
                .collect(),
            // sin lo que la compañía ha rechazado: se corrige y va en otra liquidación
            insurers: claims
                .iter()
                .map(|c| ToInsurer { date: c.date, number: c.number.clone(), company: db.tariff_name(c.tariff_id), from: c.from, to: c.to, acts: c.lines.iter().filter(|l| l.rejected.is_none()).count(), amount: Cents::from_eur(c.expected()) })
                .filter(|c| c.acts > 0)
                .collect(),
        }
    }
    /// Todo lo hecho en el mes.
    pub fn done(&self) -> Cents {
        self.acts.iter().map(|a| a.amount).sum()
    }
    /// Lo que falta por facturar (sin lo que ya está en una factura de antes).
    pub fn to_invoice(&self) -> Cents {
        self.acts.iter().filter(|a| a.invoice.is_empty()).map(|a| a.amount).sum()
    }
    pub fn collected(&self) -> Cents {
        self.paid.iter().map(|p| p.amount).sum()
    }
    /// Personas sin NIF con algo por facturar (su paciente, para abrir la ficha).
    pub fn without_nif(&self) -> Vec<(u32, String)> {
        let mut v: Vec<(u32, String)> = vec![];
        for a in self.acts.iter().filter(|a| a.invoice.is_empty() && a.who.nif.is_empty()) {
            if !v.iter().any(|(id, _)| *id == a.patient_id) {
                v.push((a.patient_id, a.who.name.clone()));
            }
        }
        v
    }
    pub fn is_empty(&self) -> bool {
        self.acts.is_empty() && self.paid.is_empty() && self.insurers.is_empty()
    }
    /// Lo que se apunta al entregarlo: si después cambia algo, no coincide.
    pub fn summary(&self) -> String {
        let claimed: Cents = self.insurers.iter().map(|c| c.amount).sum();
        format!("{} · {} tratamientos, {} (por facturar, {}) · {} cobros, {} · {} liquidaciones, {claimed}", self.month.key(), self.acts.len(), self.done(), self.to_invoice(), self.paid.len(), self.collected(), self.insurers.len())
    }
    /// El Excel: un resumen y una hoja con cada cosa. `multi`: hay varios centros.
    pub fn xlsx(&self, clinic: &str, nif: &str, multi: bool, today: NaiveDate) -> Result<Vec<u8>, String> {
        use V::*;
        let before = self.acts.iter().any(|a| !a.invoice.is_empty());
        let mut rows = vec![
            vec![B(format!("Listado para la gestoría: {}", self.month.label()))],
            vec![],
            vec![T("Clínica".into()), T(clinic.into())],
            vec![T("NIF".into()), T(nif.into())],
            vec![T("Hecho el".into()), D(today)],
            vec![],
            vec![B(String::new()), B("Cuántos".into()), B("Importe".into())],
            vec![T("Tratamientos realizados".into()), N(self.acts.len() as f64), E(self.done())],
        ];
        if before {
            let n = self.acts.iter().filter(|a| a.invoice.is_empty()).count();
            rows.push(vec![T("De ellos, por facturar".into()), N(n as f64), E(self.to_invoice())]);
        }
        rows.push(vec![T("Cobros".into()), N(self.paid.len() as f64), E(self.collected())]);
        if !self.insurers.is_empty() {
            rows.push(vec![T("Liquidaciones a mutuas".into()), N(self.insurers.len() as f64), E(self.insurers.iter().map(|c| c.amount).sum())]);
        }
        rows.push(vec![]);
        for t in NOTES {
            rows.push(vec![T(t.into())]);
        }
        let mut sheets = vec![("Resumen", sheet(&[34, 24, 16], &rows))];

        let mut head = vec!["Fecha", "A nombre de", "NIF", "Dirección", "Paciente, si es otro", "Concepto", "Unidades", "Importe"];
        let mut width = vec![12, 30, 13, 40, 30, 40, 10, 12];
        if multi {
            head.push("Centro");
            width.push(20);
        }
        if before {
            head.push("Ya facturado");
            width.push(16);
        }
        let mut rows = vec![head.iter().map(|h| B((*h).into())).collect::<Vec<_>>()];
        for a in &self.acts {
            let mut r = vec![D(a.date), t(&a.who.name), t(&a.who.nif), t(&a.who.address), t(&a.who.patient), t(&a.concept), N(a.units as f64), E(a.amount)];
            if multi {
                r.push(t(&a.center));
            }
            if before {
                r.push(t(&a.invoice));
            }
            rows.push(r);
        }
        rows.push(total(7, self.done()));
        sheets.push(("Tratamientos", sheet(&width, &rows)));

        let mut head = vec!["Fecha", "Recibo", "A nombre de", "NIF", "Paciente, si es otro", "Concepto", "Forma de pago", "Importe"];
        let mut width = vec![12, 14, 30, 13, 30, 40, 16, 12];
        if multi {
            head.push("Centro");
            width.push(20);
        }
        let mut rows = vec![head.iter().map(|h| B((*h).into())).collect::<Vec<_>>()];
        for p in &self.paid {
            let mut r = vec![D(p.date), t(&p.receipt), t(&p.who.name), t(&p.who.nif), t(&p.who.patient), t(&p.concept), t(&p.method), E(p.amount)];
            if multi {
                r.push(t(&p.center));
            }
            rows.push(r);
        }
        rows.push(total(7, self.collected()));
        sheets.push(("Cobros", sheet(&width, &rows)));

        if !self.insurers.is_empty() {
            let mut rows = vec![["Fecha", "Liquidación", "Compañía", "Desde", "Hasta", "Actos", "Importe"].iter().map(|h| B((*h).into())).collect::<Vec<_>>()];
            rows.extend(self.insurers.iter().map(|c| vec![D(c.date), t(&c.number), t(&c.company), D(c.from), D(c.to), N(c.acts as f64), E(c.amount)]));
            rows.push(total(6, self.insurers.iter().map(|c| c.amount).sum()));
            sheets.push(("Mutuas", sheet(&[12, 18, 30, 12, 12, 8, 12], &rows)));
        }
        book(&sheets, Some(STYLES))
    }
}

/// Lo que dice el resumen, para quien lo recibe (líneas cortas: caben al imprimir).
const NOTES: [&str; 6] = [
    "Es un listado de trabajo: no es una factura ni un borrador de factura.",
    "Las facturas las hace la gestoría, con su propia numeración.",
    "Los cobros pueden ser de tratamientos de otros meses o por adelantado:",
    "su total no tiene por qué coincidir con el de los tratamientos.",
    "Lleva datos personales y de salud: guárdelo y envíelo solo",
    "por un medio seguro.",
];

/// Una casilla: texto, texto en negrita, fecha, número o importe (en negrita, el total).
pub(crate) enum V {
    T(String),
    B(String),
    D(NaiveDate),
    N(f64),
    E(Cents),
    Total(Cents),
}

/// Lo que ha escrito una persona, siempre como texto (nunca como fórmula).
fn t(s: &str) -> V {
    V::T(sheet_cell(s.trim(), '\t'))
}

/// La última fila: el total, en la columna `at`.
fn total(at: usize, v: Cents) -> Vec<V> {
    let mut r: Vec<V> = (0..at).map(|_| V::T(String::new())).collect();
    r[at - 1] = V::B("Total".into());
    r.push(V::Total(v));
    r
}

/// Estilos de la hoja: 0 normal, 1 fecha, 2 importe, 3 negrita, 4 importe en negrita.
pub(crate) const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="1"><numFmt numFmtId="164" formatCode="dd/mm/yyyy"/></numFmts><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="5"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/><xf numFmtId="4" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/><xf numFmtId="4" fontId="1" fillId="0" borderId="0" xfId="0" applyNumberFormat="1" applyFont="1"/></cellXfs></styleSheet>"#;

pub(crate) fn sheet(widths: &[u32], rows: &[Vec<V>]) -> String {
    let mut x = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetPr><pageSetUpPr fitToPage="1"/></sheetPr><cols>"#);
    for (i, w) in widths.iter().enumerate() {
        x += &format!(r#"<col min="{0}" max="{0}" width="{w}" customWidth="1"/>"#, i + 1);
    }
    x += "</cols><sheetData>";
    for (i, r) in rows.iter().enumerate() {
        let n = i + 1;
        x += &format!(r#"<row r="{n}">"#);
        for (c, v) in r.iter().enumerate() {
            let at = format!("{}{n}", col_name(c));
            let text = |s: &str, style: u8| if s.is_empty() { String::new() } else { format!(r#"<c r="{at}" s="{style}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#, esc(s)) };
            let num = |v: f64, style: u8| format!(r#"<c r="{at}" s="{style}"><v>{v}</v></c>"#);
            x += &match v {
                V::T(s) => text(s, 0),
                V::B(s) => text(s, 3),
                // días desde el 30/12/1899, como los cuenta Excel
                V::D(d) => num((*d - NaiveDate::from_ymd_opt(1899, 12, 30).unwrap_or_default()).num_days() as f64, 1),
                V::N(n) => num(*n, 0),
                V::E(c) => num(c.eur(), 2),
                V::Total(c) => num(c.eur(), 4),
            };
        }
        x += "</row>";
    }
    x + r#"</sheetData><pageSetup paperSize="9" orientation="landscape" fitToWidth="1" fitToHeight="0"/></worksheet>"#
}

/// La última vez que se guardó el listado de ese mes.
#[derive(Clone, Debug, PartialEq)]
pub struct Delivered {
    pub when: NaiveDateTime,
    pub user: String,
    /// Desde entonces ha cambiado algo del mes.
    pub changed: bool,
}

pub fn delivered(db: &Db, l: &Listing) -> Option<Delivered> {
    let month = format!("{} ·", l.month.key());
    let a = db.audit_log.iter().rev().find(|a| a.action == ACTION && a.detail.starts_with(&month))?;
    Some(Delivered { when: a.when, user: a.user.clone(), changed: a.detail != l.summary() })
}

/// Guarda el listado en `dir` y lo apunta en el registro de cambios.
pub fn save(db: &mut Db, l: &Listing, dir: &Path, today: NaiveDate) -> Result<PathBuf, String> {
    let bytes = l.xlsx(&db.config.name, &db.config.nif, db.multi_center(), today)?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("gestoria_{}.xlsx", l.month.key()));
    crate::paths::write_private(&path, &bytes).map_err(|e| format!("No se pudo guardar (¿está abierto en Excel?): {e}"))?;
    db.audit(ACTION, &l.summary());
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TxState;
    use calamine::{Data, Reader};

    fn day(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }
    const DEC: Month = Month { year: 2026, month: 12 };

    /// Una clínica sin movimientos, para contar solo lo de cada prueba.
    fn db() -> Db {
        let mut db = Db::sample(day(12, 31));
        db.entries.clear();
        db.payments.clear();
        db.claims.clear();
        db
    }

    fn act(db: &mut Db, pid: u32, d: NaiveDate, price: f64) -> u32 {
        let id = db.add_entry(pid, "0101", vec![36], vec![], TxState::Realizado, 1, d);
        let e = db.entries.iter_mut().find(|e| e.id == id).unwrap();
        (e.price, e.units, e.discount_pct, e.description) = (price, 1, 0.0, "Endodoncia".into());
        id
    }

    fn pay(db: &mut Db, pid: u32, d: NaiveDate, amount: f64) -> u32 {
        db.add_payment(pid, amount, "Tarjeta", "Implante 36");
        let p = db.payments.last_mut().unwrap();
        p.date = d.and_hms_opt(10, 0, 0).unwrap();
        p.id
    }

    #[test]
    fn months_go_back_and_forth_across_the_year() {
        let jan = Month { year: 2027, month: 1 };
        assert_eq!((DEC.next(), jan.prev()), (jan, DEC));
        assert_eq!((DEC.label().as_str(), DEC.key().as_str(), DEC.first()), ("diciembre de 2026", "2026-12", day(12, 1)));
        assert!(DEC.has(day(12, 31)) && !DEC.has(day(11, 30)));
    }

    /// Solo lo hecho en el mes, por fecha: lo previsto, lo de otro mes, lo que no
    /// se cobra, lo que se facturó en el programa anterior y los ajustes de
    /// saldo no salen.
    #[test]
    fn it_lists_what_was_done_that_month_and_nothing_else() {
        let mut db = db();
        act(&mut db, 102, day(12, 20), 80.0);
        act(&mut db, 101, day(12, 1), 120.5);
        act(&mut db, 101, day(11, 30), 1.0);
        act(&mut db, 101, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), 2.0);
        act(&mut db, 101, day(12, 2), 0.0);
        let (planned, old, adjust) = (act(&mut db, 101, day(12, 3), 3.0), act(&mut db, 101, day(12, 3), 4.0), act(&mut db, 101, day(12, 3), 5.0));
        for e in db.entries.iter_mut() {
            match e.id {
                x if x == planned => e.state = TxState::Previsto,
                x if x == old => e.settled_elsewhere = true,
                x if x == adjust => e.code = crate::migracion::ADJUST_CODE.into(),
                _ => {}
            }
        }
        let l = Listing::of(&db, DEC, true);
        assert_eq!(l.acts.iter().map(|a| (a.date, a.patient_id, a.amount.0)).collect::<Vec<_>>(), [(day(12, 1), 101, 12_050), (day(12, 20), 102, 8_000)]);
        assert_eq!((l.done().0, l.to_invoice().0), (20_050, 20_050));
        assert_eq!(l.acts[0].concept, "Endodoncia");
        assert!(Listing::of(&db, Month { year: 2025, month: 3 }, true).is_empty());
    }

    /// Un menor: la factura va a nombre de quien paga, con su NIF y su dirección.
    #[test]
    fn it_goes_to_whoever_pays() {
        let mut db = db();
        act(&mut db, 101, day(12, 1), 50.0);
        let p = db.patients.iter_mut().find(|p| p.id == 101).unwrap();
        (p.address, p.zip, p.city) = ("C/ Mayor, 7".into(), "28023".into(), "Alcobendas".into());
        let own = Listing::of(&db, DEC, true).acts[0].who.clone();
        let p = db.patient(101).unwrap().clone();
        assert_eq!(own, Who { name: p.full_name(), nif: p.nif.clone(), address: "C/ Mayor, 7, 28023 Alcobendas".into(), patient: String::new() });
        db.patients.iter_mut().find(|p| p.id == 101).unwrap().payer = crate::model::Payer { name: " Ana Sanz ".into(), nif: "12345678z".into(), address: String::new(), relation: "Madre".into() };
        let w = Listing::of(&db, DEC, true).acts[0].who.clone();
        assert_eq!(w, Who { name: "Ana Sanz".into(), nif: "12345678Z".into(), address: own.address, patient: p.full_name() });
        db.patients.iter_mut().find(|p| p.id == 101).unwrap().payer.address = "C/ Otra, 1".into();
        assert_eq!(Listing::of(&db, DEC, true).acts[0].who.address, "C/ Otra, 1");
    }

    /// Lo que ya facturó una versión anterior se dice, y no suma en lo que falta:
    /// si no, la gestoría haría la factura dos veces. Rectificada o anulada, sí falta.
    #[test]
    fn what_an_earlier_version_invoiced_is_not_invoiced_twice() {
        let mut db = db();
        let (a, _) = (act(&mut db, 101, day(12, 1), 50.0), act(&mut db, 101, day(12, 2), 30.0));
        let inv = crate::facturas_antiguas::invoice(&mut db, 101, &[a], day(12, 3));
        let l = Listing::of(&db, DEC, true);
        assert_eq!(l.acts.iter().map(|a| a.invoice.as_str()).collect::<Vec<_>>(), ["F2026-00001", ""]);
        assert_eq!((l.done().0, l.to_invoice().0), (8_000, 3_000));
        crate::facturas_antiguas::rectification(&mut db, inv, "Error");
        assert_eq!(Listing::of(&db, DEC, true).to_invoice().0, 8_000);
    }

    /// Quién no tiene NIF: cada persona una vez, y solo si falta hacerle factura.
    #[test]
    fn who_is_missing_a_tax_number_is_told_once() {
        let mut db = db();
        for p in db.patients.iter_mut().filter(|p| [101, 102, 104].contains(&p.id)) {
            p.nif.clear();
            p.payer = Default::default();
        }
        db.patients.iter_mut().find(|p| p.id == 104).unwrap().payer = crate::model::Payer { name: "Ana Sanz".into(), nif: "12345678Z".into(), ..Default::default() };
        act(&mut db, 101, day(12, 1), 50.0);
        act(&mut db, 101, day(12, 2), 50.0);
        act(&mut db, 104, day(12, 2), 50.0);
        let done = act(&mut db, 102, day(12, 2), 50.0);
        crate::facturas_antiguas::invoice(&mut db, 102, &[done], day(12, 3));
        assert_eq!(Listing::of(&db, DEC, true).without_nif(), [(101, db.patient_name(101))]);
    }

    /// Los cobros del mes, con las anulaciones y devoluciones restando.
    #[test]
    fn it_lists_what_was_collected() {
        let mut db = db();
        pay(&mut db, 101, day(12, 9), 100.0);
        pay(&mut db, 101, day(12, 2), 40.25);
        pay(&mut db, 101, day(11, 2), 7.0);
        let back = pay(&mut db, 101, day(12, 10), 1.0);
        db.payments.iter_mut().find(|p| p.id == back).unwrap().amount = -40.25;
        let l = Listing::of(&db, DEC, true);
        assert_eq!(l.paid.iter().map(|p| p.amount.0).collect::<Vec<_>>(), [4_025, 10_000, -4_025]);
        assert_eq!(l.collected().0, 10_000);
        assert!(l.paid.iter().all(|p| p.method == "Tarjeta" && !p.receipt.is_empty() && p.concept == "Implante 36"));
    }

    /// Sin los nombres de los tratamientos no queda ninguno: ni en lo hecho ni en
    /// el concepto de los cobros.
    #[test]
    fn the_treatment_names_can_be_left_out() {
        let mut db = db();
        act(&mut db, 101, day(12, 1), 50.0);
        pay(&mut db, 101, day(12, 9), 100.0);
        let l = Listing::of(&db, DEC, false);
        let all = format!("{l:?}");
        assert!(!all.contains("Endodoncia") && !all.contains("Implante"), "{all}");
        assert_eq!((l.acts[0].concept.as_str(), l.paid[0].concept.as_str()), (GENERIC, GENERIC));
    }

    /// Lo que se liquida a una mutua también se factura: sale con la compañía, y
    /// sin las anuladas.
    #[test]
    fn what_is_claimed_to_insurers_is_listed_without_the_cancelled() {
        let mut db = Db::sample(day(12, 31));
        let t = db.tariffs.iter().find(|t| t.is_insurer && !db.claimable(t.id, day(1, 1), day(12, 31)).is_empty()).unwrap().clone();
        let id = db.create_claim(t.id, day(1, 1), day(12, 31), day(12, 31)).unwrap();
        let l = Listing::of(&db, DEC, true);
        let c = db.claims.iter().find(|c| c.id == id).unwrap().clone();
        assert_eq!(l.insurers, [ToInsurer { date: day(12, 31), number: c.number.clone(), company: t.name, from: day(1, 1), to: day(12, 31), acts: c.lines.len(), amount: Cents::from_eur(c.total) }]);
        db.claims.iter_mut().find(|c| c.id == id).unwrap().cancelled = Some((day(12, 31), "Error".into()));
        assert!(Listing::of(&db, DEC, true).insurers.is_empty());
    }

    /// Lo que la mutua rechaza se corrige y se vuelve a liquidar: contado en las
    /// dos, se facturaría dos veces.
    #[test]
    fn what_an_insurer_rejects_counts_only_when_claimed_again() {
        let mut db = Db::sample(day(12, 31));
        let t = db.tariffs.iter().find(|t| t.is_insurer && !db.claimable(t.id, day(1, 1), day(12, 31)).is_empty()).unwrap().id;
        let first = db.create_claim(t, day(1, 1), day(12, 31), day(12, 30)).unwrap();
        let whole = Listing::of(&db, DEC, true).insurers[0].clone();
        let line = &mut db.claims.iter_mut().find(|c| c.id == first).unwrap().lines[0];
        line.rejected = Some("Falta la autorización".into());
        let fee = Cents::from_eur(line.fee);
        let l = Listing::of(&db, DEC, true);
        assert_eq!((l.insurers[0].acts, l.insurers[0].amount), (whole.acts - 1, whole.amount - fee));
        db.create_claim(t, day(1, 1), day(12, 31), day(12, 31)).unwrap();
        let l = Listing::of(&db, DEC, true);
        assert_eq!((l.insurers.iter().map(|c| c.acts).sum::<usize>(), l.insurers.iter().map(|c| c.amount).sum::<Cents>()), (whole.acts, whole.amount));
    }

    /// El Excel: se lee, cada hoja lleva su cabecera, sus filas y su total, dice
    /// que no es una factura, y lo escrito por otra persona es texto.
    #[test]
    fn the_spreadsheet_is_a_list_and_says_it_is_not_an_invoice() {
        let mut db = db();
        act(&mut db, 101, day(12, 1), 50.0);
        act(&mut db, 102, day(12, 2), 30.5);
        pay(&mut db, 101, day(12, 9), 100.0);
        db.entries[0].description = "=1+1 <b>&".into();
        let l = Listing::of(&db, DEC, true);
        let bytes = l.xlsx("Clínica Sonrisa", "B12345674", false, day(12, 31)).unwrap();
        let mut wb: calamine::Xlsx<_> = calamine::Xlsx::new(std::io::Cursor::new(bytes)).unwrap();
        assert_eq!(wb.sheet_names(), ["Resumen", "Tratamientos", "Cobros"]);
        let sheet = |wb: &mut calamine::Xlsx<_>, n: &str| wb.worksheet_range(n).unwrap();
        let text = |r: &calamine::Range<Data>| r.cells().map(|c| c.2.to_string()).collect::<Vec<_>>().join("|");
        let sum = text(&sheet(&mut wb, "Resumen"));
        assert!(sum.contains("no es una factura ni un borrador de factura") && sum.contains("Clínica Sonrisa") && sum.contains("diciembre de 2026"), "{sum}");
        let t = sheet(&mut wb, "Tratamientos");
        assert_eq!(t.height(), 4, "cabecera, dos filas y el total");
        let at = |r: u32, c: u32| t.get_value((r, c)).cloned().unwrap_or(Data::Empty);
        let head: Vec<String> = (0..8).map(|c| at(0, c).to_string()).collect();
        assert_eq!(head, ["Fecha", "A nombre de", "NIF", "Dirección", "Paciente, si es otro", "Concepto", "Unidades", "Importe"]);
        assert!(at(1, 5).to_string().contains("=1+1 <b>&") && matches!(at(1, 5), Data::String(_)));
        assert!(matches!(&at(1, 0), Data::DateTime(d) if d.as_f64() == 46357.0), "{:?}", at(1, 0));
        assert_eq!((at(1, 7), at(3, 7)), (Data::Float(50.0), Data::Float(80.5)));
        // las notas caben en el ancho de la hoja
        assert!(NOTES.iter().all(|n| n.chars().count() <= 74), "{NOTES:?}");
        // ni aspecto de factura: sin IVA, sin base y sin número
        for n in ["Resumen", "Tratamientos", "Cobros"] {
            let s = text(&sheet(&mut wb, n)).to_lowercase();
            assert!(!s.split(|c: char| !c.is_alphanumeric()).any(|w| ["iva", "imponible", "proforma", "prefactura"].contains(&w)), "{n}: {s}");
        }
        // con varios centros y una mutua, su columna y su hoja
        let mut l = l;
        l.insurers.push(ToInsurer { date: day(12, 31), number: "L-1".into(), company: "Adeslas".into(), from: day(12, 1), to: day(12, 31), acts: 2, amount: Cents(5_000) });
        l.acts[0].invoice = "F2026-00001".into();
        let bytes = l.xlsx("C", "B", true, day(12, 31)).unwrap();
        let mut wb: calamine::Xlsx<_> = calamine::Xlsx::new(std::io::Cursor::new(bytes)).unwrap();
        assert_eq!(wb.sheet_names(), ["Resumen", "Tratamientos", "Cobros", "Mutuas"]);
        let s = text(&sheet(&mut wb, "Tratamientos"));
        assert!(s.contains("Centro") && s.contains("Ya facturado") && s.contains("F2026-00001"), "{s}");
    }

    /// Al guardarlo queda apuntado, y se sabe si el mes ha cambiado después.
    #[test]
    fn a_change_after_handing_it_over_shows() {
        let mut db = db();
        act(&mut db, 101, day(12, 1), 50.0);
        let dir = std::env::temp_dir().join(format!("vd_gestoria_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let l = Listing::of(&db, DEC, true);
        assert_eq!(delivered(&db, &l), None);
        let path = save(&mut db, &l, &dir, day(12, 31)).unwrap();
        assert!(path.ends_with("gestoria_2026-12.xlsx") && path.exists());
        let d = delivered(&db, &l).unwrap();
        assert!(!d.changed && d.user == db.config.current_user);
        // sin los nombres es el mismo mes; con un tratamiento más, no
        assert!(!delivered(&db, &Listing::of(&db, DEC, false)).unwrap().changed);
        assert_eq!(delivered(&db, &Listing::of(&db, DEC.prev(), true)), None);
        act(&mut db, 101, day(12, 30), 20.0);
        assert!(delivered(&db, &Listing::of(&db, DEC, true)).unwrap().changed);
        // vale la última entrega
        let l = Listing::of(&db, DEC, true);
        save(&mut db, &l, &dir, day(12, 31)).unwrap();
        assert!(!delivered(&db, &l).unwrap().changed);
        let _ = std::fs::remove_dir_all(dir);
    }
}
