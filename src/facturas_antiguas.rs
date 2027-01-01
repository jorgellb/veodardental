//! Solo para las pruebas: facturas como las hacían las versiones hasta la
//! 0.2.3. El programa ya no hace facturas (D-44), pero las de esas clínicas se
//! conservan, y hay que comprobar que se leen, se imprimen y no se alteran.

use crate::model::{Db, Invoice, InvoiceLine, MedEntry, VatExemption, sha256_hex};
use crate::verifactu::{RecKind, VfRecord, last_hash, nif_norm};
use chrono::{Duration, NaiveDate};

const GEN: &str = "%Y-%m-%dT%H:%M:%S%:z";

fn seal(db: &mut Db, mut inv: Invoice) -> u32 {
    inv.number = db.invoices.iter().filter(|i| i.series == inv.series).map(|i| i.number).max().unwrap_or(0) + 1;
    inv.prev_hash = last_hash(db);
    inv.hash = sha256_hex(&inv.canonical(&db.config.nif));
    let id = inv.id;
    db.invoices.push(inv);
    id
}

/// Una factura con esos tratamientos, a nombre de quien los paga.
pub fn invoice(db: &mut Db, pid: u32, entries: &[u32], date: NaiveDate) -> u32 {
    let p = db.patient(pid).unwrap().clone();
    let list: Vec<MedEntry> = db.entries.iter().filter(|e| entries.contains(&e.id)).cloned().collect();
    assert!(!list.is_empty(), "una factura lleva algún tratamiento");
    let (name, nif) = if p.payer.is_empty() { (p.full_name(), p.nif.clone()) } else { (p.payer.name.clone(), p.payer.nif.clone()) };
    let now = chrono::Local::now();
    let inv = Invoice {
        id: db.new_id(),
        number: 0,
        series: format!("F{}", date.format("%Y")),
        date,
        created: now.naive_local(),
        patient_id: pid,
        patient_name: if p.payer.is_empty() { String::new() } else { p.full_name() },
        tipo: if nif.trim().is_empty() { "F2" } else { "F1" }.into(),
        client_name: name,
        client_nif: nif,
        client_address: format!("{}, {} {}", p.address, p.zip, p.city),
        lines: list.iter().map(|e| InvoiceLine { code: e.code.clone(), description: e.description.clone(), teeth: e.teeth.clone(), units: e.units, price: e.price, discount_pct: e.discount_pct, vat_pct: 0.0, exact: e.exact }).collect(),
        rectifies: None,
        rectified_by: None,
        reason: String::new(),
        entry_ids: list.iter().map(|e| e.id).collect(),
        prev_hash: String::new(),
        hash: String::new(),
        user: db.config.current_user.clone(),
        gen_ts: now.format(GEN).to_string(),
        issuer_nif: db.config.nif.clone(),
        aeat: Default::default(),
        exemption: Some(VatExemption::Art20Uno3),
    };
    let id = seal(db, inv);
    for e in db.entries.iter_mut().filter(|e| entries.contains(&e.id)) {
        e.invoice_id = Some(id);
    }
    id
}

/// Su rectificativa: los mismos importes en negativo, y los tratamientos libres.
pub fn rectification(db: &mut Db, id: u32, reason: &str) -> u32 {
    let orig = db.invoice(id).unwrap().clone();
    let now = chrono::Local::now();
    let inv = Invoice {
        id: db.new_id(),
        series: orig.series.replace('F', "R"),
        created: now.naive_local(),
        lines: orig.lines.iter().map(|l| InvoiceLine { price: -l.price, ..l.clone() }).collect(),
        rectifies: Some(id),
        reason: reason.into(),
        entry_ids: vec![],
        gen_ts: now.format(GEN).to_string(),
        tipo: "R1".into(),
        ..orig
    };
    let rid = seal(db, inv);
    db.invoices.iter_mut().find(|i| i.id == id).unwrap().rectified_by = Some(rid);
    free_entries(db, id);
    rid
}

/// Su registro de anulación (VERI*FACTU), y los tratamientos libres.
pub fn cancellation(db: &mut Db, id: u32, reason: &str) -> u32 {
    let inv = db.invoice(id).unwrap().clone();
    let now = chrono::Local::now();
    let mut r = VfRecord {
        id: db.new_id(),
        invoice_id: id,
        kind: RecKind::Anulacion,
        created: now.naive_local(),
        gen_ts: now.format(GEN).to_string(),
        prev_hash: last_hash(db),
        hash: String::new(),
        subsanacion: false,
        rechazo_previo: String::new(),
        sin_registro_previo: false,
        issuer_nif: nif_norm(&inv.issuer_nif),
        num_serie: inv.code(),
        fecha: inv.date,
        tipo: inv.kind().into(),
        cuota: inv.vat(),
        importe: inv.total(),
        reason: reason.into(),
        user: String::new(),
        aeat: Default::default(),
    };
    r.hash = sha256_hex(&r.canonical());
    let rid = r.id;
    db.vf_records.push(r);
    free_entries(db, id);
    rid
}

fn free_entries(db: &mut Db, id: u32) {
    for e in db.entries.iter_mut().filter(|e| e.invoice_id == Some(id)) {
        e.invoice_id = None;
    }
}

/// Los datos de ejemplo con tres facturas de una versión anterior.
pub fn sample(today: NaiveDate) -> Db {
    let mut db = Db::sample(today);
    // hasta la 0.2.3 los datos de ejemplo ya las traían
    if db.invoices.is_empty() {
        for (pid, ago) in [(101, 140), (109, 65), (100, 25)] {
            let day = today - Duration::days(ago);
            let ids: Vec<u32> = db.entries.iter().filter(|e| e.patient_id == pid && e.is_act() && e.date <= day && e.amount() > 0.0).map(|e| e.id).collect();
            invoice(&mut db, pid, &ids, day);
        }
    }
    db
}
