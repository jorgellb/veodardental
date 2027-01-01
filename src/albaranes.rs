//! El envío a la gestoría en el formato de su programa de facturación (D-45):
//! los tratamientos del mes como albaranes sin número de factura, para que ella
//! los importe y haga las facturas.
//!
//! - **Qué columnas:** solo las que documenta cada fabricante. FactuSol («Importación
//!   de datos desde Excel/Calc», 2021: `ALB`, `LAL` y `CLI`, por posición y sin
//!   cabecera), Sage 50 («Importador documentos Excel», 50.7840.3.4, albaranes de
//!   venta), FacturaDirecta (su CSV de ejemplo de albaranes) y Holded («Importar un
//!   envío»). Los que dejan asignar las columnas al importar (FacturaScripts,
//!   Factura.city, a3asesor…) reciben un Excel con cada dato en la suya. Con los demás
//!   se carga la plantilla de ese programa (ver [`crate::plantilla`]).
//! - **Un albarán** por paciente, día y centro, a nombre de quien paga, con líneas
//!   exentas de IVA. Lo que se cobra a las mutuas va aparte, en sus liquidaciones.
//! - **Nada va dos veces:** cada tratamiento enviado guarda su envío, su albarán y su
//!   importe ([`Sent`]). Lo marca el servidor, y queda en el registro de actividad.
//!   El mismo envío se puede volver a sacar, también para otro programa.
//! - No se ha podido probar dentro de esos programas: por eso `LEEME.txt` pide
//!   hacerlo antes en una empresa de prueba.

use crate::cents::Cents;
use crate::gestoria::{GENERIC, Month, STYLES, V, sheet};
use crate::libros::{book, physical};
use crate::model::{Db, MedEntry, Patient, cid, defuse, sheet_cell};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// Acción del registro de actividad al enviarlo.
pub const ACTION: &str = "Envío a la gestoría";

/// Lo que se sabe de un tratamiento ya enviado a la gestoría.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sent {
    pub batch: u32,
    pub note: u32,
    /// Importe con el que se envió, en céntimos.
    pub cents: i64,
    pub on: NaiveDate,
}

/// El programa de la gestoría y los códigos que ella usa en él.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// [`Program::key`] (como texto: otra versión puede conocer más).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub program: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub series: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub article: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub warehouse: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub payment: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub seller: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub first_client: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tax: String,
    /// La plantilla de su programa, si no tiene formato propio aquí.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<crate::plantilla::Template>,
    /// Últimos números usados: no se repiten aunque se borre algo.
    #[serde(skip_serializing_if = "zero")]
    pub last_note: u32,
    #[serde(skip_serializing_if = "zero")]
    pub last_batch: u32,
}

fn zero(n: &u32) -> bool {
    *n == 0
}

impl Settings {
    pub fn is_default(&self) -> bool {
        *self == Settings::default()
    }
    pub fn program(&self) -> Program {
        Program::ALL.into_iter().find(|p| p.key() == self.program).unwrap_or(Program::Otro)
    }
    pub fn code(&self, c: Code) -> &str {
        match c {
            Code::Series => &self.series,
            Code::Article => &self.article,
            Code::Warehouse => &self.warehouse,
            Code::Payment => &self.payment,
            Code::Seller => &self.seller,
            Code::FirstClient => &self.first_client,
            Code::Tax => &self.tax,
        }
        .trim()
    }
    pub fn code_mut(&mut self, c: Code) -> &mut String {
        match c {
            Code::Series => &mut self.series,
            Code::Article => &mut self.article,
            Code::Warehouse => &mut self.warehouse,
            Code::Payment => &mut self.payment,
            Code::Seller => &mut self.seller,
            Code::FirstClient => &mut self.first_client,
            Code::Tax => &mut self.tax,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    Series,
    Article,
    Warehouse,
    Payment,
    Seller,
    FirstClient,
    Tax,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    FactuSol,
    Sage50,
    Holded,
    FacturaDirecta,
    FacturaScripts,
    Plantilla,
    Otro,
}

impl Program {
    pub const ALL: [Program; 7] = [Program::FactuSol, Program::Sage50, Program::Holded, Program::FacturaDirecta, Program::FacturaScripts, Program::Plantilla, Program::Otro];

    pub fn key(self) -> &'static str {
        match self {
            Program::FactuSol => "FactuSol",
            Program::Sage50 => "Sage50",
            Program::Holded => "Holded",
            Program::FacturaDirecta => "FacturaDirecta",
            Program::FacturaScripts => "FacturaScripts",
            Program::Plantilla => "Plantilla",
            Program::Otro => "Excel",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Program::FactuSol => "FactuSol",
            Program::Sage50 => "Sage 50",
            Program::Holded => "Holded",
            Program::FacturaDirecta => "FacturaDirecta",
            Program::FacturaScripts => "FacturaScripts / Factura.city",
            Program::Plantilla => "Otro programa, con su plantilla",
            Program::Otro => "Otro programa (Excel)",
        }
    }
    /// Los códigos que pone la gestoría: cuál, cómo se llama y si hace falta.
    pub fn codes(self) -> &'static [(Code, &'static str, bool)] {
        match self {
            Program::FactuSol => {
                &[(Code::Series, "Serie (un carácter)", false), (Code::FirstClient, "Primer código de cliente", false), (Code::Article, "Código de artículo", false), (Code::Warehouse, "Almacén", false), (Code::Payment, "Forma de pago", false)]
            }
            Program::Sage50 => &[
                (Code::Article, "Código de artículo", true),
                (Code::FirstClient, "Primer código de cliente", true),
                (Code::Series, "Serie", false),
                (Code::Warehouse, "Almacén", false),
                (Code::Payment, "Forma de pago", false),
                (Code::Seller, "Vendedor", false),
            ],
            Program::Holded => &[(Code::Article, "SKU del producto", true), (Code::Tax, "Clave del IVA exento", true), (Code::Series, "Serie", false), (Code::Payment, "ID de la forma de pago", false)],
            Program::FacturaDirecta => &[(Code::Series, "Serie", false), (Code::Article, "Código del concepto", false)],
            Program::FacturaScripts | Program::Plantilla | Program::Otro => &[],
        }
    }
    /// Qué sale, en una frase.
    pub fn about(self) -> &'static str {
        match self {
            Program::FactuSol => "Tres ficheros: clientes, albaranes y líneas de albarán. Al primer código de cliente se le suma el número de historia: si en FactuSol ya hay clientes, elija uno con sitio libre detrás (por ejemplo, 50000).",
            Program::Sage50 => "Un Excel para su «Importador de documentos» y otro con los clientes. Los códigos tienen que existir en Sage 50, también los de los clientes: el primero (por ejemplo, 43000000) más el número de historia.",
            Program::Holded => "Un Excel con las columnas de su plantilla de albaranes. La clave del IVA está en Holded, en Configuración › Facturación › Impuestos.",
            Program::FacturaDirecta => "Un CSV como su ejemplo de carga de albaranes. Los clientes que no existan, los crea al importar.",
            Program::FacturaScripts => "Un Excel con una fila por tratamiento. Al importarlo se dice qué es cada columna. Los clientes tienen que existir: van en otro fichero.",
            Program::Plantilla => "Un fichero con las mismas columnas que la plantilla de su programa para importar albaranes, y otro con los clientes. La plantilla se carga una vez.",
            Program::Otro => "Un Excel con una fila por tratamiento y cada dato en su columna, para los programas que dejan elegirlas al importar (a3asesor, por ejemplo) o para copiarlo.",
        }
    }
    /// Cómo se importa (va en `LEEME.txt`).
    fn steps(self) -> &'static [&'static str] {
        match self {
            Program::FactuSol => &[
                "Use la importación desde Excel/Calc de FactuSol, en este orden: clientes (CLI), albaranes (ALB) y líneas de albarán (LAL).",
                "Los ficheros no llevan cabecera: las columnas son las de su guía de importación. Si su versión pide .xls, ábralos en Excel y guárdelos con ese formato.",
                "Las líneas van como exentas de IVA. Si un código de cliente ya lo usa otro cliente, no importe: pida a la clínica que cambie el primer código.",
            ],
            Program::Sage50 => &[
                "Dé de alta antes los clientes de clientes.xlsx, con esos mismos códigos: el importador de albaranes no los crea.",
                "En el «Importador de documentos Excel» (albaranes de venta), marque «Importar definiciones de artículos» y deje sin marcar «Aplicar precios según tarifa cliente».",
                "El artículo tiene que estar exento de IVA en Sage 50. El fichero no lleva número de factura: lo pone Sage 50.",
            ],
            Program::Holded => &[
                "En Importar › Inventario › Albaranes, descargue la plantilla de ejemplo y compruebe que las columnas coinciden; si alguna está en otro sitio, copie los datos a la plantilla.",
                "La fecha de vencimiento es la del albarán, porque Holded la exige: cámbiela si hace falta.",
            ],
            Program::FacturaDirecta => &["En la versión clásica, cargue albaranes.csv en la importación de albaranes.", "Las líneas van sin impuestos, porque están exentas. Las notas llevan el artículo de la Ley del IVA."],
            Program::FacturaScripts => &[
                "Importe antes los clientes que falten, con clientes.xlsx.",
                "Con el plugin CSVimport, en Ventas › Albaranes › Importar, elija «Nueva plantilla» y diga qué es cada columna. Para encontrar al cliente, asigne el NIF y el nombre.",
                "No asigne «Importe» a los totales del albarán: es el de cada línea.",
            ],
            Program::Plantilla => &[
                "Impórtelo donde su programa importa albaranes con esa plantilla. Si solo admite su propio fichero, copie en él las filas.",
                "Cada fila es un tratamiento. Las que tienen el mismo número de albarán van juntas.",
                "Si su programa no crea los clientes al importar, dé de alta antes los de clientes.xlsx.",
            ],
            Program::Otro => &["Cada fila es un tratamiento. Las que tienen el mismo número de albarán van juntas.", "Si su programa no importa albaranes, el fichero sirve para copiar los datos."],
        }
    }
}

/// A nombre de quién va, con la dirección por partes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Party {
    pub history: u32,
    pub name: String,
    /// Nombre y apellidos, si es una persona.
    pub first: String,
    pub last: String,
    pub nif: String,
    pub street: String,
    pub zip: String,
    pub city: String,
    pub province: String,
    /// El paciente, si no es él quien paga.
    pub patient: String,
}

impl Party {
    fn of(p: Option<&Patient>) -> Party {
        let Some(p) = p else { return Party::default() };
        let s = |x: &str| x.trim().to_string();
        let own = Party {
            history: p.history_no,
            name: p.full_name(),
            first: s(&p.first_name),
            last: s(&p.last_name),
            nif: s(&p.nif).to_uppercase(),
            street: s(&p.address),
            zip: s(&p.zip),
            city: s(&p.city),
            province: s(&p.province),
            patient: String::new(),
        };
        if p.payer.is_empty() {
            return own;
        }
        let x = &p.payer;
        let nif = s(&x.nif).to_uppercase();
        let (first, last) = match x.name.trim().split_once(' ') {
            Some((a, b)) if physical(&nif) => (s(a), s(b)),
            _ => (s(&x.name), String::new()),
        };
        let patient = own.name.clone();
        let mut out = Party { name: s(&x.name), first, last, nif, patient, ..own };
        if !x.address.trim().is_empty() {
            (out.street, out.zip, out.city) = split_address(&x.address);
            out.province.clear();
        }
        out
    }
}

/// «C/ Mayor 3, 28001 Madrid» por partes, si acaba en código postal y población;
/// si no, entera en la calle.
fn split_address(a: &str) -> (String, String, String) {
    let a = a.trim();
    let trim = |s: &str| s.trim_matches([' ', ',', '.', '-']).to_string();
    let mut at = a.char_indices().filter(|(i, c)| c.is_ascii_digit() && !a[..*i].ends_with(|x: char| x.is_alphanumeric())).map(|(i, _)| i).filter(|i| {
        let n = a[*i..].chars().take_while(|c| c.is_ascii_digit()).count();
        n == 5 && !a[i + 5..].starts_with(|x: char| x.is_alphanumeric())
    });
    match at.next_back().map(|i| (trim(&a[..i]), a[i..i + 5].to_string(), trim(&a[i + 5..]))) {
        Some((street, zip, city)) if !street.is_empty() && !city.is_empty() => (street, zip, city),
        _ => (a.to_string(), String::new(), String::new()),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub concept: String,
    pub units: u32,
    pub price: Cents,
    pub amount: Cents,
}

/// Unidades por precio da siempre el importe exacto: si no se puede repartir al
/// céntimo, va como una sola unidad y se dice cuántas eran.
fn line(concept: &str, units: u32, amount: Cents) -> Line {
    let n = units.max(1);
    if amount.0 % n as i64 == 0 {
        return Line { concept: concept.into(), units: n, price: Cents(amount.0 / n as i64), amount };
    }
    Line { concept: format!("{concept} ({n} unidades)"), units: 1, price: amount, amount }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub number: u32,
    pub date: NaiveDate,
    pub patient_id: u32,
    pub party: Party,
    pub center: String,
    pub lines: Vec<Line>,
}

impl Note {
    pub fn total(&self) -> Cents {
        self.lines.iter().map(|l| l.amount).sum()
    }
}

/// Falta enviarlo: hecho y cobrable, sin factura de una versión anterior.
fn waiting(e: &MedEntry) -> bool {
    e.billable() && e.invoice_id.is_none() && e.advisor.is_none()
}

fn last_note(db: &Db) -> u32 {
    db.entries.iter().filter_map(|e| e.advisor.as_ref()).map(|s| s.note).max().unwrap_or(0).max(db.config.advisor.last_note)
}

fn last_batch(db: &Db) -> u32 {
    db.entries.iter().filter_map(|e| e.advisor.as_ref()).map(|s| s.batch).max().unwrap_or(0).max(db.config.advisor.last_batch)
}

/// Qué albarán le toca a cada tratamiento del mes que falta por enviar: uno por
/// paciente, día y centro, del más antiguo al más nuevo.
fn plan(db: &Db, month: Month) -> Vec<(u32, u32)> {
    let mut groups: BTreeMap<(NaiveDate, u32, u32), Vec<u32>> = BTreeMap::new();
    for e in db.entries.iter().filter(|e| month.has(e.date) && waiting(e)) {
        groups.entry((e.date, e.patient_id, cid(e.center_id))).or_default().push(e.id);
    }
    let first = last_note(db) + 1;
    groups.values().zip(first..).flat_map(|(ids, n)| ids.iter().map(move |id| (*id, n))).collect()
}

fn notes(db: &Db, mut acts: Vec<(&MedEntry, u32, Cents)>, names: bool) -> Vec<Note> {
    let patients: HashMap<u32, &Patient> = db.patients.iter().map(|p| (p.id, p)).collect();
    acts.sort_by_key(|(e, n, _)| (*n, e.id));
    let mut out: Vec<Note> = vec![];
    for (e, number, amount) in acts {
        let concept = if names && !e.description.trim().is_empty() { e.description.trim() } else { GENERIC };
        let l = line(concept, e.units, amount);
        match out.last_mut().filter(|n| n.number == number) {
            Some(n) => n.lines.push(l),
            None => out.push(Note { number, date: e.date, patient_id: e.patient_id, party: Party::of(patients.get(&e.patient_id).copied()), center: db.center_name(cid(e.center_id)), lines: vec![l] }),
        }
    }
    out
}

/// Lo que falta por enviar del mes, con los números que llevaría.
pub fn pending(db: &Db, month: Month, names: bool) -> Vec<Note> {
    let plan: HashMap<u32, u32> = plan(db, month).into_iter().collect();
    notes(db, db.entries.iter().filter_map(|e| plan.get(&e.id).map(|n| (e, *n, Cents::from_eur(e.amount())))).collect(), names)
}

/// Lo que se envió en `batch`, con los importes de entonces.
pub fn sent(db: &Db, batch: u32, names: bool) -> Vec<Note> {
    notes(db, db.entries.iter().filter_map(|e| e.advisor.as_ref().filter(|s| s.batch == batch).map(|s| (e, s.note, Cents(s.cents)))).collect(), names)
}

/// Da por enviado lo que falta del mes y devuelve el número del envío. Con varios
/// puestos lo hace el servidor (`ChainOp::ToAdvisor`): nada sale en dos ficheros.
pub fn assign(db: &mut Db, month: Month, today: NaiveDate) -> Result<u32, String> {
    let plan: HashMap<u32, u32> = plan(db, month).into_iter().collect();
    let (Some(first), Some(last)) = (plan.values().min().copied(), plan.values().max().copied()) else {
        return Err("No queda nada por enviar de ese mes: puede que otro puesto acabe de hacerlo.".into());
    };
    let batch = last_batch(db) + 1;
    let mut total = Cents(0);
    for e in db.entries.iter_mut() {
        if let Some(note) = plan.get(&e.id) {
            let amount = Cents::from_eur(e.amount());
            total += amount;
            e.advisor = Some(Sent { batch, note: *note, cents: amount.0, on: today });
        }
    }
    (db.config.advisor.last_note, db.config.advisor.last_batch) = (last, batch);
    let program = db.config.advisor.program().label();
    db.audit(ACTION, &format!("Envío {batch} · {} · {program} · albaranes {first} a {last} · {} tratamientos, {total}", month.key(), plan.len()));
    Ok(batch)
}

/// Antes de poner `copy` en lugar de `now`: lo ya enviado sigue enviado y los números
/// no vuelven atrás. Devuelve cuántos tratamientos enviados no están en la copia.
pub fn keep_sent(now: &Db, copy: &mut Db) -> usize {
    let mut there: HashMap<u32, &mut MedEntry> = copy.entries.iter_mut().map(|e| (e.id, e)).collect();
    let mut lost = 0;
    for e in now.entries.iter().filter(|e| e.advisor.is_some()) {
        match there.get_mut(&e.id).filter(|c| (c.patient_id, c.date) == (e.patient_id, e.date)) {
            Some(c) => c.advisor = e.advisor.clone(),
            None => lost += 1,
        }
    }
    let (note, batch) = (last_note(now), last_batch(now));
    let c = &mut copy.config.advisor;
    (c.last_note, c.last_batch) = (c.last_note.max(note), c.last_batch.max(batch));
    lost
}

/// Un envío de ese mes.
#[derive(Clone, Debug, PartialEq)]
pub struct Batch {
    pub number: u32,
    pub on: NaiveDate,
    pub notes: usize,
    pub amount: Cents,
}

pub fn batches(db: &Db, month: Month) -> Vec<Batch> {
    let mut all: BTreeMap<u32, (NaiveDate, std::collections::HashSet<u32>, Cents)> = BTreeMap::new();
    for s in db.entries.iter().filter(|e| month.has(e.date)).filter_map(|e| e.advisor.as_ref()) {
        let b = all.entry(s.batch).or_insert((s.on, Default::default(), Cents(0)));
        b.1.insert(s.note);
        b.2 += Cents(s.cents);
    }
    all.into_iter().map(|(number, (on, notes, amount))| Batch { number, on, notes: notes.len(), amount }).collect()
}

/// Un tratamiento que ha cambiado después de enviarlo.
#[derive(Clone, Debug, PartialEq)]
pub struct Changed {
    pub entry: u32,
    pub patient_id: u32,
    pub what: String,
    pub note: u32,
    pub was: Cents,
    /// Lo que vale ahora (nada: ya no está hecho).
    pub now: Option<Cents>,
}

pub fn changed(db: &Db) -> Vec<Changed> {
    let now = |e: &MedEntry| e.billable().then(|| Cents::from_eur(e.amount()));
    db.entries
        .iter()
        .filter_map(|e| e.advisor.as_ref().map(|s| (e, s)))
        .filter(|(e, s)| now(e) != Some(Cents(s.cents)))
        .map(|(e, s)| Changed { entry: e.id, patient_id: e.patient_id, what: format!("{} · {}", db.patient_name(e.patient_id), e.description), note: s.note, was: Cents(s.cents), now: now(e) })
        .collect()
}

/// La gestoría ya sabe que ese tratamiento ha cambiado: queda con el importe de
/// ahora o, si no está hecho, como si no se hubiera enviado.
pub fn told(db: &mut Db, entry: u32) -> Result<(), String> {
    let c = changed(db).into_iter().find(|c| c.entry == entry).ok_or("Ya estaba avisado.")?;
    if let Some(e) = db.entries.iter_mut().find(|e| e.id == entry) {
        e.advisor = e.advisor.take().zip(c.now).map(|(s, now)| Sent { cents: now.0, ..s });
    }
    let now = c.now.map_or("ya no está hecho".to_string(), |n| n.to_string());
    db.audit("Cambio avisado a la gestoría", &format!("Albarán {} · {}: {} → {now}", c.note, c.what, c.was));
    Ok(())
}

/// Meses anteriores de los que ya se envió algo y en los que queda algo sin enviar.
pub fn late(db: &Db, month: Month) -> Vec<(Month, usize)> {
    let mut all: BTreeMap<NaiveDate, (bool, usize)> = BTreeMap::new();
    for e in db.entries.iter().filter(|e| e.date < month.first()) {
        let m = all.entry(Month::of(e.date).first()).or_default();
        m.0 |= e.advisor.is_some();
        m.1 += waiting(e) as usize;
    }
    all.into_iter().filter(|(_, (sent, n))| *sent && *n > 0).map(|(d, (_, n))| (Month::of(d), n)).collect()
}

/// Lo que falta por rellenar para ese programa.
fn missing(s: &Settings) -> Vec<&'static str> {
    s.program().codes().iter().filter(|(c, _, needed)| *needed && s.code(*c).is_empty()).map(|(_, label, _)| *label).collect()
}

/// Por qué no se puede enviar todavía.
pub fn not_ready(s: &Settings) -> Option<String> {
    if s.program() == Program::Plantilla {
        return s.template.clone().unwrap_or_default().problem();
    }
    let lacking = missing(s);
    if lacking.is_empty() { None } else { Some(format!("Pida a su gestoría: {}.", lacking.join(", "))) }
}

/// Lo que ha escrito una persona, como texto y sin pasar de lo que admite el
/// programa (FactuSol no guarda un registro con un texto más largo).
fn cut(s: &str, max: usize) -> String {
    sheet_cell(s.trim(), '\t').chars().take(max).collect::<String>().trim_end().to_string()
}

pub(crate) fn tx(s: &str) -> V {
    V::T(cut(s, 1000))
}

fn head(names: &[&str]) -> Vec<V> {
    names.iter().map(|h| V::T((*h).into())).collect()
}

/// Una fila con cada cosa en la columna que se dice («A», «BK»); las demás, vacías.
fn at(cells: Vec<(&str, V)>) -> Vec<V> {
    let index = |c: &str| c.bytes().fold(0usize, |n, b| n * 26 + (b - b'A') as usize + 1) - 1;
    let mut row: Vec<V> = vec![];
    for (c, v) in cells {
        let i = index(c);
        if row.len() <= i {
            row.resize_with(i + 1, || V::T(String::new()));
        }
        row[i] = v;
    }
    row
}

pub(crate) fn workbook(name: &str, widths: &[u32], rows: &[Vec<V>]) -> Result<Vec<u8>, String> {
    book(&[(name, sheet(widths, rows))], Some(STYLES))
}

/// El código de cliente: el primero que dio la gestoría más el número de historia,
/// con las mismas cifras.
fn client_code(s: &Settings, history: u32) -> Result<String, String> {
    let base = s.code(Code::FirstClient);
    let n: u64 = if base.is_empty() { 0 } else { base.parse().map_err(|_| "El primer código de cliente tiene que ser un número.")? };
    Ok(format!("{:0w$}", n + history as u64, w = base.len()))
}

type Files = Vec<(String, Vec<u8>)>;

/// Los ficheros que importa el programa elegido.
pub fn files(db: &Db, notes: &[Note]) -> Result<Files, String> {
    let s = &db.config.advisor;
    let program = s.program();
    if let Some(why) = not_ready(s) {
        return Err(why);
    }
    let exempt = db.config.vat_exemption.legend();
    match program {
        Program::FactuSol => factusol(s, notes, &exempt),
        Program::Sage50 => sage50(s, notes),
        Program::Holded => holded(s, notes),
        Program::FacturaDirecta => Ok(vec![("albaranes.csv".into(), facturadirecta(s, notes, &exempt).into_bytes())]),
        Program::Plantilla => {
            let t = s.template.as_ref().ok_or("Falta la plantilla.")?;
            Ok(vec![t.file(notes, &exempt)?, client_list(notes, |h| Ok(h.to_string()), "N.º de historia")?])
        }
        Program::FacturaScripts | Program::Otro => general(notes, &exempt, db.multi_center(), program == Program::FacturaScripts),
    }
}

/// «Paciente: …», si no es quien paga.
fn for_patient(p: &Party) -> String {
    if p.patient.is_empty() { String::new() } else { format!("Paciente: {}", p.patient) }
}

/// Un registro por cliente del envío (el número de historia es de uno solo).
fn clients(notes: &[Note]) -> Vec<&Party> {
    let all: BTreeMap<u32, &Party> = notes.iter().map(|n| (n.party.history, &n.party)).collect();
    all.into_values().collect()
}

fn factusol(s: &Settings, notes: &[Note], exempt: &str) -> Result<Files, String> {
    use V::*;
    let series = if s.code(Code::Series).is_empty() { "1" } else { s.code(Code::Series) };
    if series.chars().count() != 1 {
        return Err("En FactuSol la serie es un solo carácter.".into());
    }
    let code = |p: &Party| -> Result<f64, String> {
        let c = client_code(s, p.history)?;
        let n: u32 = c.parse().unwrap_or(u32::MAX);
        if n > 99_999 {
            return Err(format!("El código de cliente {c} no cabe en FactuSol, que admite cinco cifras: ponga un primer código más bajo."));
        }
        Ok(n as f64)
    };
    let mut cli = vec![];
    for p in clients(notes) {
        cli.push(at(vec![("A", N(code(p)?)), ("C", T(cut(&p.nif, 18))), ("D", T(cut(&p.name, 50))), ("E", T(cut(&p.name, 50))), ("F", T(cut(&p.street, 50))), ("G", T(cut(&p.city, 30))), ("H", T(cut(&p.zip, 10))), ("I", T(cut(&p.province, 40)))]));
    }
    let (mut alb, mut lal) = (vec![], vec![]);
    for n in notes {
        if n.number > 999_999 {
            return Err("El número de albarán no cabe en FactuSol, que admite seis cifras.".into());
        }
        let p = &n.party;
        alb.push(at(vec![
            ("A", T(series.into())),
            ("B", N(n.number as f64)),
            ("D", D(n.date)),
            ("E", N(0.0)),
            ("F", T(cut(s.code(Code::Warehouse), 3))),
            ("I", N(code(p)?)),
            ("J", T(cut(&p.name, 50))),
            ("K", T(cut(&p.street, 100))),
            ("L", T(cut(&p.city, 30))),
            ("M", T(cut(&p.zip, 10))),
            ("N", T(cut(&p.province, 40))),
            ("O", T(cut(&p.nif, 18))),
            ("P", N(0.0)),
            ("Q", N(0.0)),
            ("BK", E(n.total())),
            ("BL", T(cut(s.code(Code::Payment), 3))),
            ("BO", T(cut(exempt, 100))),
            ("BP", T(cut(&for_patient(p), 100))),
            ("BX", N(0.0)),
            ("BY", N(0.0)),
            ("BZ", T("N".into())),
            // exento de IVA: neto y base
            ("CM", E(n.total())),
            ("CV", E(n.total())),
        ]));
        for (l, pos) in n.lines.iter().zip(1..) {
            lal.push(at(vec![
                ("A", T(series.into())),
                ("B", N(n.number as f64)),
                ("C", T(pos.to_string())),
                ("D", T(cut(s.code(Code::Article), 13))),
                ("E", tx(&l.concept)),
                ("F", N(l.units as f64)),
                ("J", E(l.price)),
                ("K", E(l.amount)),
                // exento de IVA
                ("L", N(3.0)),
                ("Z", N(0.0)),
            ]));
        }
    }
    Ok(vec![("CLI.xlsx".into(), workbook("CLI", &[], &cli)?), ("ALB.xlsx".into(), workbook("ALB", &[], &alb)?), ("LAL.xlsx".into(), workbook("LAL", &[], &lal)?)])
}

/// Los clientes, para darlos de alta en los programas que no los crean solos.
fn client_list(notes: &[Note], code: impl Fn(u32) -> Result<String, String>, title: &str) -> Result<(String, Vec<u8>), String> {
    let mut rows = vec![head(&[title, "Nombre", "NIF", "Dirección", "Código postal", "Población", "Provincia"])];
    for p in clients(notes) {
        rows.push(vec![V::T(code(p.history)?), tx(&p.name), tx(&p.nif), tx(&p.street), tx(&p.zip), tx(&p.city), tx(&p.province)]);
    }
    Ok(("clientes.xlsx".into(), workbook("Clientes", &[14, 34, 13, 40, 14, 24, 20], &rows)?))
}

fn sage50(s: &Settings, notes: &[Note]) -> Result<Files, String> {
    use V::*;
    let mut rows = vec![head(&["SERIE", "ALBARAN", "CLIENTE", "FECHA", "ALMACEN", "FORMAPAGO", "VENDEDOR", "ARTICULO", "UNIDADES", "PRECIO", "DTO1", "DTO2", "DEFINICION", "OBSERVACIONES"])];
    for n in notes {
        let code = client_code(s, n.party.history)?;
        for l in &n.lines {
            let c = |c: Code| tx(s.code(c));
            rows.push(vec![
                c(Code::Series),
                T(n.number.to_string()),
                T(code.clone()),
                D(n.date),
                c(Code::Warehouse),
                c(Code::Payment),
                c(Code::Seller),
                c(Code::Article),
                N(l.units as f64),
                E(l.price),
                N(0.0),
                N(0.0),
                tx(&l.concept),
                tx(&for_patient(&n.party)),
            ]);
        }
    }
    let code = |h: u32| client_code(s, h);
    Ok(vec![("albaranes.xlsx".into(), workbook("Albaranes", &[8, 10, 12, 12, 10, 12, 10, 12, 10, 10, 8, 8, 40, 30], &rows)?), client_list(notes, code, "Código")?])
}

fn holded(s: &Settings, notes: &[Note]) -> Result<Files, String> {
    use V::*;
    let mut rows = vec![head(&[
        "Núm. de documento",
        "Formato de numeración",
        "Fecha dd/mm/yyyy",
        "Fecha de vencimiento dd/mm/yyyy",
        "Descripción",
        "Nombre del contacto",
        "NIF",
        "Dirección",
        "Población",
        "Código postal",
        "Provincia",
        "País",
        "Concepto",
        "Descripción del producto",
        "SKU",
        "Precio unidad",
        "Unidades",
        "Unidades recibidas",
        "Descuento %",
        "IVA %",
        "Retención %",
        "Rec. de eq. %",
        "Operación",
        "Forma de pago",
        "Tags separados por -",
        "Nombre canal venta",
        "Cuenta canal de venta",
        "Moneda",
        "Cambio de moneda",
    ])];
    let none = || T(String::new());
    for n in notes {
        let p = &n.party;
        for l in &n.lines {
            rows.push(vec![
                T(format!("{}{}", s.code(Code::Series), n.number)),
                none(),
                D(n.date),
                D(n.date),
                tx(&for_patient(p)),
                tx(&p.name),
                tx(&p.nif),
                tx(&p.street),
                tx(&p.city),
                tx(&p.zip),
                tx(&p.province),
                none(),
                tx(&l.concept),
                none(),
                tx(s.code(Code::Article)),
                E(l.price),
                N(l.units as f64),
                none(),
                none(),
                tx(s.code(Code::Tax)),
                none(),
                none(),
                T("exento".into()),
                tx(s.code(Code::Payment)),
                none(),
                none(),
                none(),
                T("EUR".into()),
                none(),
            ]);
        }
    }
    Ok(vec![("albaranes.xlsx".into(), workbook("Albaranes", &[], &rows)?)])
}

/// Las columnas de su fichero de ejemplo, en el mismo orden.
const FACTURADIRECTA: [&str; 39] = [
    "Número de registro",
    "Cliente - NIF",
    "Cliente - Nombre",
    "Cliente - Apellidos",
    "Cliente - Nombre comercial",
    "Cliente - Código cliente",
    "Albarán - Fecha",
    "Albarán - Serie",
    "Albarán - Número",
    "Albarán - Precios con impuestos",
    "Albarán - Impuesto 1 - Nombre",
    "Albarán - Impuesto 1 - Porcentaje",
    "Albarán - Impuesto 2 - Nombre",
    "Albarán - Impuesto 2 - Porcentaje",
    "Albarán - Moneda",
    "Albarán - Notas",
    "Albarán - Etiquetas",
    "Línea albarán - Código",
    "Línea albarán - Concepto",
    "Línea albarán - Cantidad",
    "Línea albarán - Precio unitario",
    "Línea albarán - Descuento - Porcentaje",
    "Línea albarán - Impuesto 1 - Activado",
    "Línea albarán - Impuesto 2 - Activado",
    "Cliente - Dirección 1",
    "Cliente - Dirección 2",
    "Cliente - Localidad",
    "Cliente - Provincia",
    "Cliente - Código postal",
    "Cliente - País",
    "Cliente - Web",
    "Cliente - Email",
    "Cliente - Teléfono",
    "Cliente - Móvil",
    "Cliente - Idioma",
    "Cliente - Notas",
    "Cliente - Banco - País",
    "Cliente - Banco - Número cuenta",
    "Cliente - Banco - SWIFT/BIC",
];

fn facturadirecta(s: &Settings, notes: &[Note], exempt: &str) -> String {
    let text = |s: &str| {
        let s = defuse(&cut(s, 1000));
        if s.is_empty() { s } else { format!("\"{s}\"") }
    };
    let mut rows = vec![FACTURADIRECTA.map(text).to_vec()];
    for n in notes {
        let p = &n.party;
        for (l, i) in n.lines.iter().zip(0..) {
            // la cabecera del albarán y el cliente, solo en su primera fila (como en el ejemplo)
            let once = |s: &str| if i == 0 { text(s) } else { String::new() };
            let mut r = vec![String::new(); FACTURADIRECTA.len()];
            r[0] = n.number.to_string();
            r[1] = once(&p.nif);
            r[2] = once(&p.first);
            r[3] = once(&p.last);
            r[5] = once(&p.history.to_string());
            r[6] = once(&n.date.format("%d/%m/%Y").to_string());
            r[7] = once(s.code(Code::Series));
            r[8] = once(&n.number.to_string());
            r[14] = once("EUR");
            r[15] = once(&[exempt.to_string(), for_patient(p)].join(" "));
            r[17] = text(s.code(Code::Article));
            r[18] = text(&l.concept);
            r[19] = l.units.to_string();
            r[20] = format!("{:.2}", l.price.eur());
            r[24] = once(&p.street);
            r[26] = once(&p.city);
            r[27] = once(&p.province);
            r[28] = once(&p.zip);
            rows.push(r);
        }
    }
    rows.iter().map(|r| r.join(",") + "\r\n").collect()
}

/// Un Excel con una fila por tratamiento, para los programas que dejan decir qué es
/// cada columna. `dashes`: la fecha como texto con guiones, como la pide Factura.city.
fn general(notes: &[Note], exempt: &str, multi: bool, dashes: bool) -> Result<Files, String> {
    use V::*;
    let mut h = vec!["Albarán", "Fecha", "N.º de historia", "Nombre", "NIF", "Dirección", "Código postal", "Población", "Provincia", "Paciente, si es otro", "Concepto", "Unidades", "Precio", "Importe", "IVA %", "Exención"];
    let mut w = vec![10, 12, 14, 34, 13, 40, 14, 24, 20, 30, 40, 10, 12, 12, 8, 60];
    if multi {
        h.push("Centro");
        w.push(20);
    }
    let mut rows = vec![head(&h)];
    for n in notes {
        let p = &n.party;
        for l in &n.lines {
            let date = if dashes { T(n.date.format("%d-%m-%Y").to_string()) } else { D(n.date) };
            let mut r = vec![
                N(n.number as f64),
                date,
                N(p.history as f64),
                tx(&p.name),
                tx(&p.nif),
                tx(&p.street),
                tx(&p.zip),
                tx(&p.city),
                tx(&p.province),
                tx(&p.patient),
                tx(&l.concept),
                N(l.units as f64),
                E(l.price),
                E(l.amount),
                N(0.0),
                T(exempt.into()),
            ];
            if multi {
                r.push(tx(&n.center));
            }
            rows.push(r);
        }
    }
    let mut out = vec![("albaranes.xlsx".to_string(), workbook("Albaranes", &w, &rows)?)];
    if dashes {
        out.push(client_list(notes, |h| Ok(h.to_string()), "N.º de historia")?);
    }
    Ok(out)
}

/// Lo que tiene que saber quien lo importa.
fn readme(db: &Db, batch: u32, notes: &[Note]) -> String {
    let program = db.config.advisor.program();
    let total: Cents = notes.iter().map(Note::total).sum();
    let range = match (notes.iter().map(|n| n.date).min(), notes.iter().map(|n| n.date).max()) {
        (Some(a), Some(b)) => format!("del {} al {}", a.format("%d/%m/%Y"), b.format("%d/%m/%Y")),
        _ => String::new(),
    };
    let mut t = vec![
        format!("{} · NIF {}", db.config.name.trim(), db.config.nif.trim()),
        format!("Envío {batch} a la gestoría, {range}, para {}", program.label()),
        format!("{} albaranes, {total}", notes.len()),
        String::new(),
        "Son los tratamientos hechos, como albaranes sin número de factura. No son".into(),
        "facturas ni borradores de factura: las facturas las hace la gestoría con su".into(),
        "programa y su numeración.".into(),
        String::new(),
        "Antes de la primera vez, impórtelo en una empresa de prueba y compruebe que el".into(),
        "número de albaranes y el total son los de arriba.".into(),
        String::new(),
    ];
    if let Some(x) = db.config.advisor.template.as_ref().filter(|_| program == Program::Plantilla) {
        t.push(format!("Lleva las columnas de la plantilla «{}», en el mismo orden.", x.file));
        let empty = x.empty();
        if !empty.is_empty() {
            t.push(format!("Van vacías: {}.", empty.join(", ")));
        }
        t.push(String::new());
    }
    t.extend(program.steps().iter().zip(1..).map(|(s, i)| format!("{i}. {s}")));
    t.extend([
        String::new(),
        "Cada tratamiento va en un solo envío: no importe el mismo dos veces.".into(),
        format!("Los servicios están exentos de IVA (art. {} de la Ley 37/1992).", db.config.vat_exemption.article()),
        "Lo que pagan las mutuas no va aquí: está en el listado del mes.".into(),
        "Lleva datos personales y de salud: guárdelo y envíelo por un medio seguro.".into(),
    ]);
    // con marca de orden: el Bloc de notas antiguo lee así los acentos
    format!("\u{feff}{}\r\n", t.join("\r\n"))
}

/// Guarda en una carpeta de `dir` los ficheros de ese envío para el programa elegido.
pub fn save(db: &Db, batch: u32, names: bool, dir: &Path) -> Result<PathBuf, String> {
    let notes = sent(db, batch, names);
    let first = notes.first().ok_or("De ese envío ya no queda nada.")?;
    let out = dir.join(format!("{}_envio-{batch:03}_{}", Month::of(first.date).key(), db.config.advisor.program().key()));
    let mut files = files(db, &notes)?;
    files.push(("LEEME.txt".into(), readme(db, batch, &notes).into_bytes()));
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    for (name, bytes) in files {
        crate::paths::write_private(&out.join(&name), &bytes).map_err(|e| format!("No se pudo guardar {name} (¿está abierto en otro programa?): {e}"))?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Payer, TxState};
    use calamine::{Data, Reader};

    fn day(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }
    const DEC: Month = Month { year: 2026, month: 12 };

    /// Una clínica sin movimientos, con una gestoría que usa `program`.
    fn db(program: Program) -> Db {
        let mut db = Db::sample(day(12, 31));
        db.entries.clear();
        db.claims.clear();
        db.config.advisor.program = program.key().into();
        let p = db.patient_mut(101).unwrap();
        (p.first_name, p.last_name, p.nif, p.payer) = ("Ana".into(), "Pérez Gil".into(), "12345678z".into(), Payer::default());
        (p.address, p.zip, p.city, p.province, p.history_no) = ("C/ Mayor 3".into(), "08001".into(), "Barcelona".into(), "Barcelona".into(), 101);
        db
    }

    fn act(db: &mut Db, pid: u32, d: NaiveDate, what: &str, price: f64, units: u32) -> u32 {
        let id = db.add_entry(pid, "0101", vec![], vec![], TxState::Realizado, 1, d);
        let e = db.entries.iter_mut().find(|e| e.id == id).unwrap();
        (e.price, e.units, e.discount_pct, e.description) = (price, units, 0.0, what.into());
        id
    }

    fn rows(files: &Files, name: &str) -> Vec<Vec<Data>> {
        let bytes = &files.iter().find(|f| f.0 == name).unwrap_or_else(|| panic!("falta {name}")).1;
        let mut x: calamine::Xlsx<_> = calamine::open_workbook_from_rs(std::io::Cursor::new(bytes)).unwrap();
        let r = x.worksheet_range_at(0).unwrap().unwrap();
        // desde A1, aunque la primera columna esté vacía
        let (h, w) = r.end().unwrap();
        (0..=h).map(|i| (0..=w).map(|j| r.get_value((i, j)).cloned().unwrap_or(Data::Empty)).collect()).collect()
    }

    /// Lo que hay en una columna («BK») de una fila.
    fn col(row: &[Data], c: &str) -> String {
        let i = c.bytes().fold(0usize, |n, b| n * 26 + (b - b'A') as usize + 1) - 1;
        match row.get(i) {
            Some(Data::DateTime(d)) => (NaiveDate::from_ymd_opt(1899, 12, 30).unwrap() + chrono::Duration::days(d.as_f64() as i64)).format("%d/%m/%Y").to_string(),
            Some(v) => v.to_string(),
            None => String::new(),
        }
    }

    fn all(row: &[Data]) -> Vec<String> {
        (0..row.len()).map(|i| col(row, &crate::libros::col_name(i))).collect()
    }

    #[test]
    fn an_address_is_split_only_when_it_ends_in_postcode_and_town() {
        let s = |a: &str| {
            let (x, y, z) = split_address(a);
            [x, y, z].join("|")
        };
        assert_eq!(s("C/ Mayor 3, 28001 Madrid"), "C/ Mayor 3|28001|Madrid");
        assert_eq!(s("Avda. del Puerto 12345, 1.º B - 46021 - València"), "Avda. del Puerto 12345, 1.º B|46021|València");
        for whole in ["C/ Mayor 3", "28001 Madrid", "C/ Mayor 3, 28001", "Polígono 123456 Norte", ""] {
            assert_eq!(s(whole), format!("{whole}||"), "{whole}");
        }
    }

    /// Unidades por precio es siempre el importe, al céntimo.
    #[test]
    fn a_line_always_adds_up_to_what_was_charged() {
        for units in 0..8u32 {
            for cents in [1, 99, 100, 3333, 10_000, 12_345] {
                let l = line("Obturación", units, Cents(cents));
                assert_eq!((l.price * l.units as i64, l.amount), (Cents(cents), Cents(cents)), "{units} {cents}");
            }
        }
        assert_eq!(line("Obturación", 2, Cents(9000)), Line { concept: "Obturación".into(), units: 2, price: Cents(4500), amount: Cents(9000) });
        assert_eq!(line("Obturación", 3, Cents(10_000)).concept, "Obturación (3 unidades)");
    }

    /// Un albarán por paciente, día y centro; solo lo hecho y cobrable del mes que no
    /// está ya en una factura; y lo enviado no vuelve a salir, ni se repite un número.
    #[test]
    fn each_treatment_is_sent_once_and_numbers_are_never_reused() {
        let mut db = db(Program::Otro);
        act(&mut db, 102, day(12, 20), "Limpieza", 60.0, 1);
        act(&mut db, 101, day(12, 20), "Corona", 300.0, 1);
        let first = act(&mut db, 101, day(12, 3), "Endodoncia", 180.0, 1);
        act(&mut db, 101, day(12, 3), "Radiografía", 20.5, 1);
        let other = act(&mut db, 101, day(12, 3), "Férula", 90.0, 1);
        let old = act(&mut db, 101, day(12, 4), "Ya facturado", 50.0, 1);
        let there = act(&mut db, 101, day(12, 4), "Del programa anterior", 50.0, 1);
        act(&mut db, 101, day(12, 4), "Gratis", 0.0, 1);
        act(&mut db, 101, day(11, 30), "De noviembre", 50.0, 1);
        db.add_entry(101, "0101", vec![], vec![], TxState::Previsto, 1, day(12, 5));
        for e in db.entries.iter_mut() {
            (e.center_id, e.invoice_id, e.settled_elsewhere) = (if e.id == other { 2 } else { 1 }, (e.id == old).then_some(7), e.id == there);
        }
        let p = pending(&db, DEC, true);
        assert_eq!(p.iter().map(|n| (n.number, n.date, n.patient_id, n.lines.len())).collect::<Vec<_>>(), [(1, day(12, 3), 101, 2), (2, day(12, 3), 101, 1), (3, day(12, 20), 101, 1), (4, day(12, 20), 102, 1)]);
        let total = p.iter().map(Note::total).sum::<Cents>();
        assert_eq!(total, Cents(65_050));
        assert_eq!(assign(&mut db, DEC, day(12, 31)), Ok(1));
        assert_eq!(sent(&db, 1, true), p, "sale lo que se enseñaba");
        assert_eq!(batches(&db, DEC), [Batch { number: 1, on: day(12, 31), notes: 4, amount: total }]);
        assert!(pending(&db, DEC, true).is_empty());
        assert!(assign(&mut db, DEC, day(12, 31)).unwrap_err().contains("No queda nada"));
        let log = db.audit_log.last().unwrap();
        assert_eq!((log.action.as_str(), log.detail.as_str()), (ACTION, "Envío 1 · 2026-12 · Otro programa (Excel) · albaranes 1 a 4 · 5 tratamientos, 650,50 €"));
        // lo de después va en otro envío, con números nuevos aunque falten los últimos
        db.entries.retain(|e| e.date != day(12, 20));
        act(&mut db, 101, day(12, 3), "Tardío", 10.0, 1);
        assert_eq!(assign(&mut db, DEC, day(12, 31)), Ok(2));
        assert_eq!(sent(&db, 2, true).iter().map(|n| n.number).collect::<Vec<_>>(), [5]);
        assert!(db.entries.iter().find(|e| e.id == first).unwrap().advisor.as_ref().is_some_and(|s| (s.batch, s.note, s.cents) == (1, 1, 18_000)));
        // de un mes ya enviado, lo que se apunta tarde no se olvida
        assert!(late(&db, DEC.next()).is_empty(), "de noviembre no se ha enviado nada");
        act(&mut db, 102, day(12, 9), "Olvidado", 10.0, 1);
        assert_eq!(late(&db, DEC.next()), [(DEC, 1)]);
        assert!(late(&db, DEC).is_empty());
    }

    /// Lo que cambia después de enviarlo se dice, no se puede borrar sin más, y el
    /// envío repetido lleva lo que se envió.
    #[test]
    fn what_changes_after_sending_it_is_told() {
        let mut db = db(Program::Otro);
        let a = act(&mut db, 101, day(12, 3), "Endodoncia", 180.0, 1);
        let b = act(&mut db, 101, day(12, 3), "Corona", 300.0, 1);
        assign(&mut db, DEC, day(12, 31)).unwrap();
        assert!(changed(&db).is_empty());
        assert!(db.delete_entry(a).unwrap_err().contains("albarán 1"));
        db.unrealize_entry(a).unwrap();
        db.entries.iter_mut().find(|e| e.id == b).unwrap().price = 250.0;
        let c = changed(&db);
        assert_eq!(c.iter().map(|c| (c.entry, c.note, c.was, c.now)).collect::<Vec<_>>(), [(a, 1, Cents(18_000), None), (b, 1, Cents(30_000), Some(Cents(25_000)))]);
        assert_eq!(sent(&db, 1, true)[0].total(), Cents(48_000));
        assert!(db.delete_entry(a).is_err(), "mientras no se avise");
        told(&mut db, a).unwrap();
        told(&mut db, b).unwrap();
        assert!(changed(&db).is_empty() && told(&mut db, b).is_err());
        assert!(pending(&db, DEC, true).is_empty(), "el cambiado ya se envió: no sale otra vez");
        db.delete_entry(a).unwrap();
        assert_eq!(db.audit_log.iter().filter(|e| e.action == "Cambio avisado a la gestoría").count(), 2);
    }

    /// Una copia de antes del envío no hace que lo enviado salga otra vez, ni que se
    /// repita un número; de lo que ya no está en ella se dice cuánto es.
    #[test]
    fn an_older_copy_does_not_send_things_twice() {
        let mut now = db(Program::Otro);
        let a = act(&mut now, 101, day(12, 3), "Endodoncia", 180.0, 1);
        let mut copy = now.clone();
        act(&mut now, 102, day(12, 9), "Después de la copia", 50.0, 1);
        assign(&mut now, DEC, day(12, 31)).unwrap();
        assert_eq!(keep_sent(&now, &mut copy), 1);
        assert_eq!(copy.entries[0].advisor, now.entries.iter().find(|e| e.id == a).unwrap().advisor);
        act(&mut copy, 101, day(12, 20), "Nuevo", 10.0, 1);
        assert_eq!(pending(&copy, DEC, true).iter().map(|n| n.number).collect::<Vec<_>>(), [3]);
        assert_eq!(assign(&mut copy, DEC, day(12, 31)), Ok(2));
        // la copia de otra clínica, con los mismos números, no se marca
        let mut other = db(Program::Otro);
        act(&mut other, 103, day(11, 2), "De otra", 10.0, 1);
        other.entries[0].id = a;
        keep_sent(&now, &mut other);
        assert!(other.entries[0].advisor.is_none());
    }

    /// FactuSol: por posición, sin cabecera, exento de IVA y sin pasar de lo que admite.
    #[test]
    fn factusol_gets_its_three_files_by_position() {
        let mut db = db(Program::FactuSol);
        db.patient_mut(101).unwrap().address = "Calle larga ".repeat(20);
        act(&mut db, 101, day(12, 3), "=Endodoncia", 180.0, 2);
        act(&mut db, 101, day(12, 3), "Corona", 300.0, 1);
        (db.config.advisor.first_client, db.config.advisor.payment) = ("50000".into(), "CON".into());
        let f = files(&db, &pending(&db, DEC, true)).unwrap();
        assert_eq!(f.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["CLI.xlsx", "ALB.xlsx", "LAL.xlsx"]);
        let (cli, alb, lal) = (rows(&f, "CLI.xlsx"), rows(&f, "ALB.xlsx"), rows(&f, "LAL.xlsx"));
        assert_eq!((cli.len(), alb.len(), lal.len()), (1, 1, 2), "sin cabecera");
        assert_eq!(["A", "C", "D", "G", "H", "I"].map(|c| col(&cli[0], c)), ["50101", "12345678Z", "Ana Pérez Gil", "Barcelona", "08001", "Barcelona"]);
        assert!(col(&cli[0], "F").chars().count() <= 50 && col(&alb[0], "K").chars().count() <= 100);
        assert_eq!(["A", "B", "D", "E", "I", "J", "M", "O", "P", "BK", "BL", "BZ", "CM", "CV"].map(|c| col(&alb[0], c)), ["1", "1", "03/12/2026", "0", "50101", "Ana Pérez Gil", "08001", "12345678Z", "0", "660", "CON", "N", "660", "660"]);
        assert!(col(&alb[0], "BO").contains("exenta de IVA"));
        assert_eq!(["A", "B", "C", "E", "F", "J", "K", "L"].map(|c| col(&lal[0], c)), ["1", "1", "1", "'=Endodoncia", "2", "180", "360", "3"]);
        assert_eq!(["B", "C", "E", "K"].map(|c| col(&lal[1], c)), ["1", "2", "Corona", "300"]);
        for (code, value, why) in [(Code::FirstClient, "99999", "no cabe"), (Code::FirstClient, "A1", "ser un número"), (Code::Series, "AB", "un solo carácter")] {
            let mut s = db.config.advisor.clone();
            *s.code_mut(code) = value.into();
            let e = factusol(&s, &pending(&db, DEC, true), "").unwrap_err();
            assert!(e.contains(why), "{e}");
        }
    }

    /// Sage 50: la cabecera de su guía, los códigos con su ancho y sin número de factura.
    #[test]
    fn sage_50_gets_its_columns_and_codes() {
        let mut db = db(Program::Sage50);
        act(&mut db, 101, day(12, 3), "Endodoncia", 180.0, 1);
        act(&mut db, 101, day(12, 3), "Corona", 300.0, 1);
        let e = files(&db, &pending(&db, DEC, true)).unwrap_err();
        assert!(e.contains("Código de artículo") && e.contains("Primer código de cliente"), "{e}");
        (db.config.advisor.article, db.config.advisor.first_client, db.config.advisor.warehouse) = ("0001".into(), "04300000".into(), "01".into());
        let f = files(&db, &pending(&db, DEC, true)).unwrap();
        let r = rows(&f, "albaranes.xlsx");
        assert_eq!(all(&r[0]).join(" "), "SERIE ALBARAN CLIENTE FECHA ALMACEN FORMAPAGO VENDEDOR ARTICULO UNIDADES PRECIO DTO1 DTO2 DEFINICION OBSERVACIONES");
        assert_eq!(all(&r[2]), ["", "1", "04300101", "03/12/2026", "01", "", "", "0001", "1", "300", "0", "0", "Corona", ""]);
        assert!(matches!(r[1][3], Data::DateTime(_)) && matches!(r[1][9], Data::Float(_)), "fecha y número, no texto");
        let c = rows(&f, "clientes.xlsx");
        assert_eq!((c.len(), all(&c[1])), (2, ["04300101", "Ana Pérez Gil", "12345678Z", "C/ Mayor 3", "08001", "Barcelona", "Barcelona"].map(String::from).to_vec()));
    }

    #[test]
    fn holded_gets_the_columns_of_its_template() {
        let mut db = db(Program::Holded);
        act(&mut db, 101, day(12, 3), "Endodoncia", 90.0, 2);
        assert!(files(&db, &pending(&db, DEC, true)).unwrap_err().contains("Clave del IVA exento"));
        (db.config.advisor.article, db.config.advisor.tax, db.config.advisor.series) = ("ODO".into(), "s_iva_ex".into(), "VD-".into());
        let r = rows(&files(&db, &pending(&db, DEC, true)).unwrap(), "albaranes.xlsx");
        let of = |name: &str| all(&r[1])[all(&r[0]).iter().position(|h| h == name).unwrap_or_else(|| panic!("{name}"))].clone();
        for (name, v) in [
            ("Núm. de documento", "VD-1"),
            ("Fecha dd/mm/yyyy", "03/12/2026"),
            ("Nombre del contacto", "Ana Pérez Gil"),
            ("NIF", "12345678Z"),
            ("Concepto", "Endodoncia"),
            ("SKU", "ODO"),
            ("Precio unidad", "90"),
            ("Unidades", "2"),
            ("IVA %", "s_iva_ex"),
            ("Operación", "exento"),
            ("Moneda", "EUR"),
        ] {
            assert_eq!(of(name), v, "{name}");
        }
    }

    /// FacturaDirecta: como su ejemplo (los datos del albarán, solo en su primera fila).
    #[test]
    fn facturadirecta_gets_a_csv_like_its_sample() {
        let mut db = db(Program::FacturaDirecta);
        db.patient_mut(101).unwrap().address = "C/ Mayor, 3 \"bajo\"".into();
        act(&mut db, 101, day(12, 3), "Endodoncia", 180.5, 1);
        act(&mut db, 101, day(12, 3), "Corona", 300.0, 1);
        let f = files(&db, &pending(&db, DEC, true)).unwrap();
        let text = String::from_utf8(f[0].1.clone()).unwrap();
        let lines: Vec<&str> = text.split_terminator("\r\n").collect();
        assert!(lines[0].starts_with("\"Número de registro\",\"Cliente - NIF\",\"Cliente - Nombre\""), "{}", lines[0]);
        assert_eq!(
            lines[1],
            "1,\"12345678Z\",\"Ana\",\"Pérez Gil\",,\"101\",\"03/12/2026\",,\"1\",,,,,,\"EUR\",\"Operación exenta de IVA según el art. 20.Uno.3º de la Ley 37/1992 (asistencia sanitaria).\",,,\"Endodoncia\",1,180.50,,,,\"C/ Mayor, 3 'bajo'\",,\"Barcelona\",\"Barcelona\",\"08001\",,,,,,,,,,"
        );
        assert_eq!(lines[2], "1,,,,,,,,,,,,,,,,,,\"Corona\",1,300.00,,,,,,,,,,,,,,,,,,");
        assert!(lines[2..].iter().all(|l| l.split(',').count() == FACTURADIRECTA.len()));
        // leído con otro separador, un texto tampoco empieza una fórmula
        db.entries[0].description = "Endodoncia;=1+1".into();
        let text = String::from_utf8(files(&db, &pending(&db, DEC, true)).unwrap().remove(0).1).unwrap();
        assert!(text.contains("\"Endodoncia;'=1+1\""), "{text}");
    }

    /// A nombre de quien paga, diciendo de quién es; y sin el tratamiento si no se quiere dar.
    #[test]
    fn it_goes_to_whoever_pays_and_can_leave_out_the_treatment() {
        let mut db = db(Program::FacturaScripts);
        db.patient_mut(101).unwrap().payer = Payer { name: "María Gil Ruiz".into(), nif: "87654321x".into(), address: "C/ Sol 1, 29001 Málaga".into(), relation: "Madre".into() };
        act(&mut db, 101, day(12, 3), "Endodoncia", 180.0, 1);
        let f = files(&db, &pending(&db, DEC, false)).unwrap();
        let r = rows(&f, "albaranes.xlsx");
        assert_eq!(all(&r[1])[..15], ["1", "03-12-2026", "101", "María Gil Ruiz", "87654321X", "C/ Sol 1", "29001", "Málaga", "", "Ana Pérez Gil", GENERIC, "1", "180", "180", "0"]);
        assert_eq!(all(&rows(&f, "clientes.xlsx")[1])[..3], ["101", "María Gil Ruiz", "87654321X"]);
        let p = Party::of(db.patient(101));
        assert_eq!((p.first.as_str(), p.last.as_str()), ("María", "Gil Ruiz"));
        // una empresa no tiene apellidos, y sin dirección propia vale la del paciente
        db.patient_mut(101).unwrap().payer = Payer { name: "Aceros Gil SL".into(), nif: "B12345674".into(), ..Default::default() };
        let p = Party::of(db.patient(101));
        assert_eq!((p.first.as_str(), p.last.as_str(), p.street.as_str(), p.city.as_str()), ("Aceros Gil SL", "", "C/ Mayor 3", "Barcelona"));
    }

    /// En la carpeta, los ficheros del programa y las instrucciones; el mismo envío se
    /// puede volver a sacar para otro programa.
    #[test]
    fn a_batch_is_saved_in_its_folder_and_can_be_made_again_for_another_program() {
        let dir = std::env::temp_dir().join(format!("vd_albaranes_{}", std::process::id()));
        let mut db = db(Program::FactuSol);
        act(&mut db, 101, day(12, 3), "Endodoncia", 180.0, 1);
        let n = assign(&mut db, DEC, day(12, 31)).unwrap();
        for p in Program::ALL {
            let s = &mut db.config.advisor;
            (s.program, s.article, s.first_client, s.tax) = (p.key().into(), "0001".into(), "4300".into(), "s_iva_ex".into());
            s.template = Some(crate::plantilla::tests::simple());
            let out = save(&db, n, true, &dir).unwrap();
            assert_eq!(out.file_name().unwrap().to_str().unwrap(), format!("2026-12_envio-001_{}", p.key()));
            let text = std::fs::read_to_string(out.join("LEEME.txt")).unwrap();
            for want in [p.label(), "1 albaranes, 180,00 €", "sin número de factura", "empresa de prueba", "1. "] {
                assert!(text.contains(want), "{want}: {text}");
            }
            assert!(std::fs::read_dir(&out).unwrap().count() >= 2);
        }
        assert!(save(&db, 99, true, &dir).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Un programa que esta versión no conoce no impide leer la configuración, y sin
    /// elegir nada no se escribe nada en los datos.
    #[test]
    fn settings_from_another_version_are_read() {
        let s: Settings = serde_json::from_str(r#"{"program":"ContaMax","nuevo":1}"#).unwrap();
        assert_eq!((s.program(), s.program.as_str()), (Program::Otro, "ContaMax"));
        assert_eq!(serde_json::to_string(&Settings::default()).unwrap(), "{}");
        assert!(!serde_json::to_string(&Db::sample(day(12, 31)).config).unwrap().contains("advisor"));
        for p in Program::ALL {
            assert_eq!(Settings { program: p.key().into(), ..Default::default() }.program(), p);
        }
    }

    /// Un envío de ejemplo, con datos inventados, en todos los formatos: para que la
    /// gestoría lo pruebe. `VEODARDENTAL_EJEMPLOS=carpeta`, con `--ignored`.
    /// Con `VEODARDENTAL_PLANTILLA=fichero`, el de la plantilla sale con esa.
    #[test]
    #[ignore = "escribe los ejemplos en la carpeta que se le diga"]
    fn write_the_samples() {
        let dir = PathBuf::from(std::env::var("VEODARDENTAL_EJEMPLOS").expect("VEODARDENTAL_EJEMPLOS"));
        let mut db = db(Program::Otro);
        (db.config.name, db.config.nif) = ("Clínica de ejemplo".into(), "B00000000".into());
        for (id, first, last, nif, no) in [(101, "Ana", "Ejemplo Uno", "00000001R", 101), (102, "Luis", "Ejemplo Dos", "00000002W", 102), (103, "Sara", "Ejemplo Tres", "00000003A", 103)] {
            let p = db.patient_mut(id).unwrap();
            (p.first_name, p.last_name, p.nif, p.history_no, p.payer) = (first.into(), last.into(), nif.into(), no, Payer::default());
            (p.address, p.zip, p.city, p.province) = (format!("Calle Inventada {no}"), "28000".into(), "Madrid".into(), "Madrid".into());
        }
        db.patient_mut(103).unwrap().payer = Payer { name: "Marta Ejemplo Cuatro".into(), nif: "00000004G".into(), address: "Calle Inventada 7, 08000 Barcelona".into(), relation: "Madre".into() };
        for (pid, d, what, price, units) in [(101, 3, "Endodoncia unirradicular", 180.0, 1), (101, 3, "Radiografía periapical", 15.5, 2), (102, 10, "Obturación composite", 100.0, 3), (103, 14, "Higiene / tartrectomía", 60.0, 1)] {
            act(&mut db, pid, day(12, d), what, price, units);
        }
        let template = std::env::var("VEODARDENTAL_PLANTILLA").map_or_else(|_| crate::plantilla::tests::simple(), |f| crate::plantilla::read(&f).unwrap());
        let n = assign(&mut db, DEC, day(12, 31)).unwrap();
        for p in Program::ALL {
            let first = if p == Program::Sage50 { "43000000" } else { "" };
            let s = &mut db.config.advisor;
            (s.program, s.article, s.first_client, s.tax) = (p.key().into(), "ODO".into(), first.into(), "CLAVE_IVA_EXENTO".into());
            s.template = Some(template.clone());
            save(&db, n, true, &dir).unwrap();
        }
    }
}
