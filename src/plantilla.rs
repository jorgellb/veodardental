//! La plantilla del programa de la gestoría (D-46): se carga una vez la que ese
//! programa da para importar albaranes (Excel o CSV), se dice qué dato va en cada
//! columna y los envíos salen con esas mismas columnas.
//!
//! - **No se inventan columnas:** los títulos, su orden y lo que haya encima son los
//!   de la plantilla. Se propone qué va en cada una por su título; lo que no se
//!   reconoce queda vacío, y una persona lo revisa.
//! - **El número de la factura lo pone la gestoría:** en una columna que se llame así
//!   no se puede poner el número del albarán.

use crate::albaranes::{Line, Note, tx, workbook};
use crate::cents::Cents;
use crate::extra::{Kind, Limits, Rows, cp1252, decode_text, excel, kind, parse_csv};
use crate::gestoria::V;
use crate::model::{defuse, fold};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Más columnas, más filas antes de los títulos o más tamaño no es una plantilla.
const COLUMNS: usize = 300;
const ROWS: usize = 30;
const BYTES: u64 = 10 << 20;
const SAVED: usize = 64 << 10;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Template {
    /// El nombre del fichero que se cargó.
    pub file: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sheet: String,
    /// Cómo está escrita, si es un CSV (si no, es un Excel).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub csv: Option<Csv>,
    /// Las filas de encima de los títulos, tal cual.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub above: Vec<Vec<String>>,
    pub columns: Vec<Column>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Csv {
    pub sep: String,
    /// Decimales con punto (si no, con coma).
    pub dot: bool,
    /// «iso» (2026-12-31), «guiones» (31-12-2026) o nada (31/12/2026).
    pub dates: String,
    /// «bom» (UTF-8 con marca de orden), «1252» (el de Excel en español) o nada (UTF-8).
    pub encoding: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Column {
    pub title: String,
    /// La clave del dato, en [`FIELDS`] (como texto: otra versión puede conocer más).
    #[serde(skip_serializing_if = "String::is_empty")]
    what: String,
    /// Lo que se escribe siempre, si es un texto fijo.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
}

/// Lo que puede ir en una columna.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Nothing,
    Text,
    Number,
    Date,
    History,
    Name,
    First,
    Last,
    Nif,
    Street,
    Zip,
    City,
    Province,
    Patient,
    Concept,
    Units,
    Price,
    Amount,
    Total,
    Vat,
    Exemption,
    Center,
}

/// Cada dato, con la clave que se guarda y cómo se llama en la pantalla.
pub const FIELDS: [(Field, &str, &str); 22] = [
    (Field::Nothing, "", "(vacía)"),
    (Field::Text, "texto", "Siempre lo mismo…"),
    (Field::Number, "albaran", "Número del albarán"),
    (Field::Date, "fecha", "Fecha"),
    (Field::History, "historia", "N.º de historia del paciente"),
    (Field::Name, "nombre", "Nombre de quien paga"),
    (Field::First, "pila", "Nombre, sin apellidos"),
    (Field::Last, "apellidos", "Apellidos"),
    (Field::Nif, "nif", "NIF"),
    (Field::Street, "direccion", "Dirección"),
    (Field::Zip, "cp", "Código postal"),
    (Field::City, "poblacion", "Población"),
    (Field::Province, "provincia", "Provincia"),
    (Field::Patient, "paciente", "Paciente, si paga otro"),
    (Field::Concept, "concepto", "Concepto"),
    (Field::Units, "unidades", "Unidades"),
    (Field::Price, "precio", "Precio de una unidad"),
    (Field::Amount, "importe", "Importe de la línea"),
    (Field::Total, "total", "Total del albarán"),
    (Field::Vat, "iva", "IVA (siempre 0)"),
    (Field::Exemption, "exencion", "Motivo de la exención"),
    (Field::Center, "centro", "Centro"),
];

pub fn label(f: Field) -> &'static str {
    FIELDS.iter().find(|x| x.0 == f).map_or("", |x| x.2)
}

/// Las palabras de un título, sin acentos ni signos; «N.I.F.» es «nif».
fn words(s: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut letters = false;
    for w in fold(s).replace(['º', 'ª', '°'], " ").split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        let one = w.chars().count() == 1;
        match out.last_mut() {
            Some(last) if one && letters => last.push_str(w),
            _ => out.push(w.into()),
        }
        letters = one;
    }
    out
}

fn is(w: &[String], list: &[&str]) -> bool {
    w.iter().any(|x| list.contains(&x.as_str()))
}

fn starts(w: &[String], list: &[&str]) -> bool {
    w.iter().any(|x| list.iter().any(|l| x.starts_with(l)))
}

/// Habla de la factura, y no del albarán.
fn of_invoice(w: &[String]) -> bool {
    is(w, &["factura", "facturas", "fra", "fras", "invoice", "invoices"]) && !starts(w, &["albaran"])
}

/// Qué dato va en una columna, por su título. Ante la duda, ninguno.
fn guess(title: &str) -> Field {
    const CODES: [&str; 17] = ["cod", "codigo", "codi", "id", "n", "no", "nro", "num", "numero", "ref", "referencia", "sku", "ean", "code", "number", "reference", "barras"];
    let w = words(title);
    let w = w.as_slice();
    let code = is(w, &CODES);
    let client = starts(w, &["client", "customer", "contact"]);
    let apart = is(w, &["sin", "con", "mas", "antes", "without"]) || starts(w, &["inclu", "exclu"]);
    if of_invoice(w)
        || is(w, &["bic", "alta", "dto", "due", "discount", "account", "shipping", "web"])
        || starts(
            w,
            &[
                "venc", "entrega", "envio", "banc", "iban", "swift", "cuenta", "mail", "correo", "telef", "movil", "descuent", "retenc", "irpf", "recarg", "pais", "country", "pago", "cobro", "nacim", "serie", "agente", "vendedor", "almacen",
                "tarifa", "moneda", "divisa", "coste", "plazo", "observ", "coment",
            ],
        )
    {
        return Field::Nothing;
    }
    if starts(w, &["exenc"]) {
        Field::Exemption
    } else if is(w, &["fecha", "date", "data"]) {
        Field::Date
    } else if is(w, &["postal", "cp", "zip", "postcode"]) {
        Field::Zip
    } else if starts(w, &["provinc"]) {
        Field::Province
    } else if starts(w, &["poblac", "ciudad", "localid", "municip"]) || is(w, &["city", "town"]) {
        Field::City
    } else if starts(w, &["direcc", "domicil", "adre", "address"]) || is(w, &["calle", "street"]) {
        Field::Street
    } else if is(w, &["nif", "cif", "dni", "nie"]) || (is(w, &["vat", "tax"]) && is(w, &["id", "number", "no"])) {
        Field::Nif
    } else if starts(w, &["precio", "preu", "price"]) || is(w, &["pvp"]) {
        Field::Price
    } else if is(w, &["base", "subtotal"]) {
        Field::Amount
    } else if !apart && (is(w, &["iva", "igic", "vat", "tax"]) || starts(w, &["impuest", "imposit"])) {
        Field::Vat
    } else if is(w, &["tipo", "grupo", "estado", "clase", "familia", "categoria", "type", "group", "status"]) {
        Field::Nothing
    } else if (client && code) || starts(w, &["histori"]) {
        Field::History
    } else if starts(w, &["paciente"]) {
        Field::Patient
    } else if starts(w, &["concept", "descrip", "detall", "articul", "product", "servici", "tratamiento"]) || is(w, &["item"]) {
        if code { Field::Nothing } else { Field::Concept }
    } else if starts(w, &["cantid", "unidad", "unitat", "quantit"]) || is(w, &["cant", "ud", "uds", "qty", "units"]) {
        Field::Units
    } else if is(w, &["total"]) && starts(w, &["albaran", "document"]) {
        Field::Total
    } else if is(w, &["importe", "import", "total", "amount"]) {
        Field::Amount
    } else if starts(w, &["apellid", "cognom", "surname"]) {
        Field::Last
    } else if client || starts(w, &["nombre", "razon", "titular"]) || is(w, &["name"]) {
        Field::Name
    } else if is(w, &["centro", "clinica", "sede"]) {
        Field::Center
    } else if starts(w, &["albaran", "n", "document"]) && w.iter().all(|x| x.starts_with("albaran") || x.starts_with("doc") || ["n", "no", "nro", "num", "numero", "number", "de", "del"].contains(&x.as_str())) && (code || starts(w, &["albaran"])) {
        Field::Number
    } else {
        Field::Nothing
    }
}

impl Column {
    /// Qué dato lleva (ninguno, si no puede llevarlo o esta versión no lo conoce).
    pub fn field(&self) -> Field {
        FIELDS.iter().find(|f| f.1 == self.what).map(|f| f.0).filter(|f| self.admits(*f)).unwrap_or(Field::Nothing)
    }
    pub fn set(&mut self, f: Field) {
        self.what = FIELDS.iter().find(|x| x.0 == f).map(|x| x.1.to_string()).unwrap_or_default();
    }
    /// El número de la factura lo pone la gestoría: ahí no va el del albarán.
    pub fn admits(&self, f: Field) -> bool {
        f != Field::Number || !of_invoice(&words(&self.title))
    }
    /// Sale sin nada en todas las filas.
    fn empty(&self) -> bool {
        match self.field() {
            Field::Nothing => true,
            Field::Text => self.text.trim().is_empty(),
            _ => false,
        }
    }
    fn value(&self, n: &Note, l: &Line, exempt: &str) -> V {
        let p = &n.party;
        match self.field() {
            Field::Nothing => V::T(String::new()),
            // un número, como número; un código con ceros delante, como texto
            Field::Text => match self.text.trim() {
                t if t.parse::<f64>().is_ok_and(|n| n.to_string() == t) => V::N(t.parse().unwrap_or_default()),
                t => V::T(t.into()),
            },
            Field::Number => V::N(n.number as f64),
            Field::Date => V::D(n.date),
            Field::History => V::N(p.history as f64),
            Field::Name => tx(&p.name),
            Field::First => tx(&p.first),
            Field::Last => tx(&p.last),
            Field::Nif => tx(&p.nif),
            Field::Street => tx(&p.street),
            Field::Zip => tx(&p.zip),
            Field::City => tx(&p.city),
            Field::Province => tx(&p.province),
            Field::Patient => tx(&p.patient),
            Field::Concept => tx(&l.concept),
            Field::Units => V::N(l.units as f64),
            Field::Price => V::E(l.price),
            Field::Amount => V::E(l.amount),
            Field::Total => V::E(n.total()),
            Field::Vat => V::N(0.0),
            Field::Exemption => tx(exempt),
            Field::Center => tx(&n.center),
        }
    }
}

/// Una fila de títulos: cuántos se reconocen y cuántas casillas con texto tiene.
fn score(r: &[String]) -> (usize, usize) {
    let text = r.iter().filter(|c| !c.is_empty() && c.parse::<f64>().is_err());
    (text.clone().filter(|c| guess(c) != Field::Nothing).count(), text.count())
}

/// Las filas de cada hoja que se ve, desde A1; de un CSV, las suyas.
fn sheets(path: &Path, csv: &mut Option<Csv>) -> Result<Vec<(String, Rows)>, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let excel_file = path.to_string_lossy();
    match ext.as_str() {
        "xlsx" | "xlsm" | "xls" | "xlsb" | "ods" if kind(&excel_file) == Kind::Other => return Err("No se puede leer. Ábrala y guárdela como Excel (.xlsx) o CSV.".into()),
        // después de los títulos bastan unas filas de ejemplo
        "xlsx" | "xlsm" | "xls" | "xlsb" | "ods" => return excel(&excel_file, &Limits { rows: 2 * ROWS as u32, cols: COLUMNS as u32 + 1, cells: 4 * ROWS * COLUMNS, text: 4 << 20, bytes: 100 << 20 }, true),
        _ => {}
    }
    let bytes = std::fs::read(path).map_err(|e| format!("No se puede leer el fichero: {e}"))?;
    let text = decode_text(&bytes);
    let first = text.lines().next().unwrap_or("");
    let sep = [',', '\t', ';'].into_iter().max_by_key(|c| first.matches(*c).count()).unwrap_or(';');
    let encoding = match &bytes[..] {
        [0xEF, 0xBB, 0xBF, ..] | [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..] => "bom",
        b if std::str::from_utf8(b).is_err() => "1252",
        _ => "",
    };
    *csv = Some(Csv { sep: sep.into(), encoding: encoding.into(), ..Default::default() });
    Ok(vec![(String::new(), parse_csv(&text, sep))])
}

/// Cómo escribe las fechas y los decimales, por las filas de ejemplo que traiga.
fn learn(csv: &mut Csv, samples: &[Vec<String>]) {
    let shape = |c: &str| c.chars().map(|x| if x.is_ascii_digit() { '9' } else { x }).collect::<String>();
    let cells: Vec<String> = samples.iter().flatten().map(|c| shape(c)).collect();
    if cells.iter().any(|c| c == "9999-99-99") {
        csv.dates = "iso".into();
    } else if cells.iter().any(|c| c == "99-99-9999") {
        csv.dates = "guiones".into();
    }
    let ends = |mark: char| cells.iter().any(|c| c.rsplit_once(mark).is_some_and(|(a, b)| a.starts_with('9') && a.chars().all(|x| "9.,".contains(x)) && (b == "9" || b == "99")));
    csv.dot = ends('.') || (csv.sep == "," && !ends(','));
}

/// Lee una plantilla y propone qué va en cada columna.
pub fn read(path: &str) -> Result<Template, String> {
    let path = Path::new(path.trim().trim_matches('"'));
    if std::fs::metadata(path).map_err(|e| format!("No se puede leer el fichero: {e}"))?.len() > BYTES {
        return Err("Es demasiado grande para ser una plantilla.".into());
    }
    let mut csv = None;
    let found = sheets(path, &mut csv)?;
    // los títulos: la fila en la que más se reconocen, en la hoja que sea; si empatan, la primera
    let best = found.iter().enumerate().flat_map(|(s, (_, rows))| rows.iter().take(ROWS).enumerate().map(move |(i, r)| (score(r), std::cmp::Reverse((s, i))))).max();
    let Some(((1.., 2..), std::cmp::Reverse((s, at)))) = best else {
        return Err("No se encuentran los títulos de las columnas. Cargue la plantilla que da su programa para importar albaranes.".into());
    };
    let (sheet, rows) = &found[s];
    let trim = |r: &[String]| r[..r.iter().rposition(|c| !c.is_empty()).map_or(0, |i| i + 1)].to_vec();
    let titles = trim(&rows[at]);
    if titles.len() > COLUMNS {
        return Err(format!("Tiene más de {COLUMNS} columnas: no parece una plantilla."));
    }
    if let Some(c) = &mut csv {
        learn(c, &rows[at + 1..]);
    }
    let file = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut t = Template { file, sheet: sheet.clone(), csv, above: rows[..at].iter().map(|r| trim(r)).collect(), columns: titles.into_iter().map(|title| Column { title, ..Default::default() }).collect() };
    t.propose();
    // se guarda en los ajustes, que van a todos los puestos: se mide entera, como se guarda
    if serde_json::to_string(&t).map_or(0, |x| x.len()) > SAVED {
        return Err("Ocupa demasiado: no parece una plantilla.".into());
    }
    Ok(t)
}

impl Template {
    /// Es para importar facturas: un «Número» a secas puede ser el de la factura.
    pub fn for_invoices(&self) -> bool {
        let all = [&self.file, &self.sheet].into_iter().chain(self.above.iter().flatten()).chain(self.columns.iter().map(|c| &c.title));
        of_invoice(&all.flat_map(|s| words(s)).collect::<Vec<_>>())
    }

    fn propose(&mut self) {
        let invoices = self.for_invoices();
        let mut fields: Vec<Field> = self.columns.iter().map(|c| guess(&c.title)).collect();
        for i in 0..fields.len() {
            // cada dato, una vez (el IVA es 0 tanto en el tipo como en la cuota)
            let again = fields[i] != Field::Vat && fields[..i].contains(&fields[i]);
            if again || (fields[i] == Field::Number && invoices) {
                fields[i] = Field::Nothing;
            }
        }
        if fields.contains(&Field::Last)
            && let Some(f) = fields.iter_mut().find(|f| **f == Field::Name)
        {
            *f = Field::First;
        }
        for (c, f) in self.columns.iter_mut().zip(fields) {
            c.set(f);
        }
    }

    /// Por qué no se puede usar todavía.
    pub fn problem(&self) -> Option<String> {
        if self.columns.is_empty() {
            return Some("Pida a su gestoría la plantilla de su programa para importar albaranes (Excel o CSV) y cárguela aquí.".into());
        }
        let has = |f: Field| self.columns.iter().any(|c| c.field() == f);
        let mut lacking = vec![];
        if !has(Field::Date) {
            lacking.push("la fecha");
        }
        if ![Field::Name, Field::First, Field::Nif, Field::History].into_iter().any(has) {
            lacking.push("de quién es (nombre, NIF o código)");
        }
        if !has(Field::Concept) {
            lacking.push("el concepto");
        }
        if !has(Field::Amount) && !(has(Field::Price) && has(Field::Units)) {
            lacking.push("el importe (o las unidades y el precio)");
        }
        if lacking.is_empty() { None } else { Some(format!("Diga en qué columna de la plantilla va: {}.", lacking.join(", "))) }
    }

    /// Las que la plantilla marca con un asterisco y van vacías.
    pub fn empty_required(&self) -> Vec<&str> {
        self.empty().into_iter().filter(|t| t.contains('*')).collect()
    }

    /// Los títulos de las que van vacías.
    pub fn empty(&self) -> Vec<&str> {
        self.columns.iter().filter(|c| !c.title.is_empty() && c.empty()).map(|c| c.title.as_str()).collect()
    }

    /// Lo que va a salir en una columna.
    pub fn example(&self, column: usize, n: &Note, l: &Line, exempt: &str) -> String {
        let Some(c) = self.columns.get(column) else { return String::new() };
        match (c.value(n, l, exempt), &self.csv) {
            (V::T(s), None) => s,
            (v, csv) => csv.clone().unwrap_or_default().text(&v),
        }
    }

    /// El fichero, con el nombre que lleva.
    pub fn file(&self, notes: &[Note], exempt: &str) -> Result<(String, Vec<u8>), String> {
        let plain = |r: &[String]| r.iter().map(|c| V::T(c.clone())).collect::<Vec<_>>();
        let mut rows: Vec<Vec<V>> = self.above.iter().map(|r| plain(r)).collect();
        rows.push(self.columns.iter().map(|c| V::T(c.title.clone())).collect());
        rows.extend(notes.iter().flat_map(|n| n.lines.iter().map(|l| self.columns.iter().map(|c| c.value(n, l, exempt)).collect())));
        if let Some(csv) = &self.csv {
            return Ok(("albaranes.csv".into(), csv.write(&rows)));
        }
        let widths: Vec<u32> = self.columns.iter().map(|c| (c.title.chars().count() as u32 + 2).clamp(12, 40)).collect();
        Ok(("albaranes.xlsx".into(), workbook(&self.sheet, &widths, &rows)?))
    }
}

impl Csv {
    fn text(&self, v: &V) -> String {
        let money = |c: &Cents| {
            let s = format!("{:.2}", c.eur());
            if self.dot { s } else { s.replace('.', ",") }
        };
        match v {
            V::T(s) | V::B(s) => defuse(s),
            V::N(n) if self.dot => n.to_string(),
            V::N(n) => n.to_string().replace('.', ","),
            V::E(c) | V::Total(c) => money(c),
            V::D(d) => d
                .format(match self.dates.as_str() {
                    "iso" => "%Y-%m-%d",
                    "guiones" => "%d-%m-%Y",
                    _ => "%d/%m/%Y",
                })
                .to_string(),
        }
    }

    fn write(&self, rows: &[Vec<V>]) -> Vec<u8> {
        let sep = if self.sep.is_empty() { ";" } else { &self.sep };
        let cell = |v: &V| {
            let s = self.text(v);
            if s.contains(sep) || s.contains(['"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
        };
        let text: String = rows.iter().map(|r| r.iter().map(cell).collect::<Vec<_>>().join(sep) + "\r\n").collect();
        match self.encoding.as_str() {
            "bom" => format!("\u{feff}{text}").into_bytes(),
            "1252" => text.chars().map(to_1252).collect(),
            _ => text.into_bytes(),
        }
    }
}

/// Una letra en Windows-1252; si no la tiene («ș», «ł»), la misma sin su signo.
fn to_1252(c: char) -> u8 {
    const PLAIN: [(&str, char); 29] = [
        ("ăāą", 'a'),
        ("ĂĀĄ", 'A'),
        ("ćčĉċ", 'c'),
        ("ĆČĈĊ", 'C'),
        ("ďđ", 'd'),
        ("ĎĐ", 'D'),
        ("ęěēė", 'e'),
        ("ĘĚĒĖ", 'E'),
        ("ğģ", 'g'),
        ("ĞĢ", 'G'),
        ("īįı", 'i'),
        ("ĪĮİ", 'I'),
        ("łľĺļ", 'l'),
        ("ŁĽĹĻ", 'L'),
        ("ńňņ", 'n'),
        ("ŃŇŅ", 'N'),
        ("őō", 'o'),
        ("ŐŌ", 'O'),
        ("șşś", 's'),
        ("ȘŞŚ", 'S'),
        ("țţť", 't'),
        ("ȚŢŤ", 'T'),
        ("řŕ", 'r'),
        ("ŘŔ", 'R'),
        ("űūůų", 'u'),
        ("ŰŪŮŲ", 'U'),
        ("źż", 'z'),
        ("ŹŻ", 'Z'),
        ("ẞ", 'S'),
    ];
    let find = |c: char| (0u8..=255).find(|b| cp1252(*b) == c);
    find(c).or_else(|| PLAIN.iter().find(|(l, _)| l.contains(c)).and_then(|(_, p)| find(*p))).unwrap_or(b'?')
}

#[cfg(test)]
pub(crate) mod tests {
    use super::Field::*;
    use super::*;
    use crate::albaranes::{self, Program};
    use crate::gestoria::{Month, STYLES, V, sheet};
    use crate::libros::book;
    use crate::model::{Db, Payer, TxState};
    use calamine::{Data, Reader};
    use chrono::NaiveDate;
    use std::path::PathBuf;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
    }

    /// Un fichero de prueba, en su propia carpeta.
    pub(crate) fn file(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vd_plantilla_{}_{:?}", std::process::id(), std::thread::current().id()).replace(['(', ')'], ""));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }
    pub(crate) fn xlsx(sheets: &[(&str, &[&[&str]])]) -> Vec<u8> {
        let all: Vec<(&str, String)> = sheets.iter().map(|(n, rows)| (*n, sheet(&[], &rows.iter().map(|r| r.iter().map(|c| V::T(c.to_string())).collect()).collect::<Vec<_>>()))).collect();
        book(&all, Some(STYLES)).unwrap()
    }
    fn load(name: &str, bytes: &[u8]) -> Template {
        read(file(name, bytes).to_str().unwrap()).unwrap()
    }
    fn titles(t: &[&str]) -> Template {
        load("t.xlsx", &xlsx(&[("Hoja1", &[t])]))
    }
    /// Una plantilla cualquiera, de un programa inventado.
    pub(crate) fn simple() -> Template {
        load("Plantilla de ejemplo.xlsx", &xlsx(&[("Albaranes", &[&["Número*", "Fecha*", "Cliente*", "NIF", "Descripción*", "Cantidad", "Precio", "% IVA", "Forma de pago"]])]))
    }
    fn fields(t: &Template) -> Vec<Field> {
        t.columns.iter().map(Column::field).collect()
    }

    /// Dos albaranes: uno con dos tratamientos y otro que paga la madre.
    fn notes() -> Vec<Note> {
        let mut db = Db::sample(day(31));
        db.entries.clear();
        db.claims.clear();
        for (id, first, last, nif) in [(101, "Ana", "Pérez Gil", "12345678Z"), (102, "Ștefan", "Núñez; Łuk", "")] {
            let p = db.patient_mut(id).unwrap();
            (p.first_name, p.last_name, p.nif, p.history_no, p.payer) = (first.into(), last.into(), nif.into(), id, Payer::default());
            (p.address, p.zip, p.city, p.province) = ("C/ Mayor 3".into(), "08001".into(), "Barcelona".into(), "Barcelona".into());
        }
        for (pid, d, what, price, units) in [(101, 3, "Endodoncia", 1180.0, 1), (101, 3, "Radiografía", 15.5, 2), (102, 9, "=Higiene", 60.0, 1)] {
            let id = db.add_entry(pid, "0101", vec![], vec![], TxState::Realizado, 1, day(d));
            let e = db.entries.iter_mut().find(|e| e.id == id).unwrap();
            (e.price, e.units, e.discount_pct, e.description) = (price, units, 0.0, what.into());
        }
        albaranes::pending(&db, Month { year: 2026, month: 12 }, true)
    }

    fn cells(bytes: &[u8]) -> (String, Vec<Vec<Data>>) {
        let mut x: calamine::Xlsx<_> = calamine::open_workbook_from_rs(std::io::Cursor::new(bytes)).unwrap();
        let name = x.sheet_names()[0].clone();
        let r = x.worksheet_range(&name).unwrap();
        let (h, w) = r.end().unwrap();
        (name, (0..=h).map(|i| (0..=w).map(|j| r.get_value((i, j)).cloned().unwrap_or(Data::Empty)).collect()).collect())
    }
    fn texts(row: &[Data]) -> Vec<String> {
        row.iter().map(|d| d.to_string()).collect()
    }

    /// Cada título con el dato que le toca; lo que no se reconoce, vacío.
    #[test]
    fn each_title_gets_its_data() {
        for (title, want) in [
            ("Nº Albarán", Number),
            ("Número", Number),
            ("Núm. documento", Number),
            ("N.º", Number),
            ("Fecha *", Date),
            ("Fecha del albarán", Date),
            ("Fecha de vencimiento", Nothing),
            ("Código cliente", History),
            ("Cód. Cliente", History),
            ("Cliente", Name),
            ("Razón social", Name),
            ("Nombre fiscal", Name),
            ("Apellidos", Last),
            ("N.I.F.", Nif),
            ("CIF/DNI", Nif),
            ("VAT number", Nif),
            ("Dirección", Street),
            ("Dirección de envío", Nothing),
            ("C.P.", Zip),
            ("Código postal", Zip),
            ("Población", City),
            ("Provincia", Province),
            ("Concepto", Concept),
            ("Descripción del artículo", Concept),
            ("Código artículo", Nothing),
            ("SKU", Nothing),
            ("Cantidad", Units),
            ("Uds.", Units),
            ("Precio unitario", Price),
            ("Precio sin IVA", Price),
            ("Precio/unidad", Price),
            ("Base imponible", Amount),
            ("Importe (IVA incluido)", Amount),
            ("Total línea", Amount),
            ("Total albarán", Total),
            ("% IVA", Vat),
            ("Cuota de IVA", Vat),
            ("Causa de exención", Exemption),
            ("% Descuento", Nothing),
            ("IBAN", Nothing),
            ("Número de cuenta", Nothing),
            ("Serie", Nothing),
            ("Forma de pago", Nothing),
            ("Observaciones", Nothing),
            ("Data", Date),
            ("Codi client", History),
            ("Adreça", Street),
            ("Quantitat", Units),
            ("Preu", Price),
            ("Import", Amount),
        ] {
            assert_eq!(fields(&titles(&[title, "Motivo de exención"]))[0], want, "{title}");
        }
        // «Nombre» es el nombre de pila si los apellidos van aparte; y nada se repite
        assert_eq!(fields(&titles(&["Nombre", "Apellidos"])), [First, Last]);
        assert_eq!(fields(&titles(&["Nombre", "NIF"])), [Name, Nif]);
        assert_eq!(fields(&titles(&["Concepto", "Descripción", "Importe", "Total"])), [Concept, Nothing, Amount, Nothing]);
    }

    /// El número de la factura es de la gestoría: ni se propone ni se puede poner.
    #[test]
    fn the_invoice_number_is_left_to_the_accountant() {
        let mut t = titles(&["Nº factura", "Fecha factura", "Cliente", "Concepto", "Importe", "Dirección de facturación"]);
        assert_eq!(fields(&t), [Nothing, Nothing, Name, Concept, Amount, Street]);
        assert!(!t.columns[0].admits(Number) && t.columns[1].admits(Date) && t.columns[2].admits(Number));
        t.columns[0].what = "albaran".into();
        assert_eq!(t.columns[0].field(), Nothing, "ni aunque venga escrito así");
        assert!(titles(&["Nº factura / albarán", "NIF"]).columns[0].admits(Number));
        // una plantilla de facturas con un «Número» a secas: no se sabe, y no se propone
        assert_eq!(fields(&load("facturas.xlsx", &xlsx(&[("Hoja1", &[&["Número", "Cliente"]])]))), [Nothing, Name]);
        assert_eq!(fields(&load("t.xlsx", &xlsx(&[("Facturas", &[&["Número", "Cliente"]])]))), [Nothing, Name]);
        assert_eq!(fields(&load("t.xlsx", &xlsx(&[("Facturas y albaranes", &[&["Número", "Cliente"]])]))), [Number, Name]);
    }

    /// Los títulos pueden no estar en la primera hoja ni en la primera fila.
    #[test]
    fn the_titles_are_found_wherever_they_are() {
        let t = load(
            "Importar.xlsx",
            &xlsx(&[
                ("Instrucciones", &[&["Rellene la hoja siguiente", "", "No cambie los títulos"], &["La fecha, con barras"]]),
                ("Datos", &[&["Importación de albaranes"], &[], &["", "Fecha*", "NIF*", "", "Concepto*", "Importe*", "Almacén*"], &["", "01/02/2026", "B123", "", "Mesa", "10"]]),
            ]),
        );
        assert_eq!((t.file.as_str(), t.sheet.as_str(), t.csv.clone()), ("Importar.xlsx", "Datos", None));
        assert_eq!(t.above, vec![vec!["Importación de albaranes".to_string()], vec![]]);
        assert_eq!(t.columns.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["", "Fecha*", "NIF*", "", "Concepto*", "Importe*", "Almacén*"]);
        assert_eq!(fields(&t), [Nothing, Date, Nif, Nothing, Concept, Amount, Nothing]);
        assert_eq!(t.empty_required(), ["Almacén*"], "obligatoria y sin nada");
    }

    #[test]
    fn what_is_not_a_template_is_said() {
        for (name, bytes) in [("vacio.xlsx", xlsx(&[("Hoja1", &[])])), ("una.csv", b"hola\n".to_vec()), ("carta.txt", "Hola, buenos días\n".into()), ("roto.xlsx", b"no es un excel".to_vec())] {
            assert!(read(file(name, &bytes).to_str().unwrap()).is_err(), "{name}");
        }
        assert!(read("/no/existe.csv").is_err());
        let many: Vec<String> = (0..400).map(|i| format!("Fecha {i}")).collect();
        assert!(read(file("ancha.csv", many.join(";").as_bytes()).to_str().unwrap()).is_err());
    }

    /// Sin saber de quién es, qué es, cuándo fue o cuánto es, no se envía.
    #[test]
    fn it_says_what_has_no_column() {
        assert!(Template::default().problem().unwrap().contains("plantilla"));
        let mut t = titles(&["Fecha", "NIF", "Concepto", "Importe"]);
        assert_eq!(t.problem(), None);
        for (i, want) in ["la fecha", "de quién es", "el concepto", "el importe"].into_iter().enumerate() {
            let was = t.columns[i].clone();
            t.columns[i].set(Nothing);
            assert!(t.problem().unwrap().contains(want), "{want}: {:?}", t.problem());
            t.columns[i] = was;
        }
        // el precio vale si van las unidades
        assert!(titles(&["Fecha", "Cliente", "Concepto", "Precio"]).problem().is_some());
        assert_eq!(titles(&["Fecha", "Cliente", "Concepto", "Precio", "Unidades"]).problem(), None);
    }

    /// El Excel sale con los títulos de la plantilla, en su sitio, y una fila por tratamiento.
    #[test]
    fn the_spreadsheet_has_the_columns_of_the_template() {
        let mut t = load("p.xlsx", &xlsx(&[("Datos", &[&["Albaranes"], &["Número", "", "Fecha", "Nombre", "NIF", "CP", "Concepto", "Cantidad", "Precio", "Importe", "Total albarán", "IVA", "Serie", "Notas"]])]));
        let serie = t.columns.iter_mut().find(|c| c.title == "Serie").unwrap();
        serie.set(Text);
        serie.text = "A".into();
        let notas = t.columns.iter_mut().find(|c| c.title == "Notas").unwrap();
        notas.set(Text);
        notas.text = "0".into();
        let (name, bytes) = t.file(&notes(), "Exento").unwrap();
        assert_eq!(name, "albaranes.xlsx");
        let (sheet, rows) = cells(&bytes);
        assert_eq!((sheet.as_str(), rows.len()), ("Datos", 5));
        assert_eq!(texts(&rows[0])[0], "Albaranes");
        assert_eq!(texts(&rows[1]), ["Número", "", "Fecha", "Nombre", "NIF", "CP", "Concepto", "Cantidad", "Precio", "Importe", "Total albarán", "IVA", "Serie", "Notas"]);
        let n = notes()[0].number as f64;
        assert_eq!(rows[2][0], Data::Float(n));
        assert!(matches!(rows[2][2], Data::DateTime(_)), "una fecha de verdad: {:?}", rows[2][2]);
        assert_eq!(texts(&rows[2])[3..7], ["Ana Pérez Gil", "12345678Z", "08001", "Endodoncia"]);
        assert_eq!(rows[2][7..12], [Data::Float(1.0), Data::Float(1180.0), Data::Float(1180.0), Data::Float(1211.0), Data::Float(0.0)]);
        assert_eq!(rows[3][7..11], [Data::Float(2.0), Data::Float(15.5), Data::Float(31.0), Data::Float(1211.0)]);
        assert_eq!(rows[3][12..], [Data::String("A".into()), Data::Float(0.0)], "un número fijo, como número");
        assert_eq!(texts(&rows[4])[6], "'=Higiene", "nunca como fórmula");
    }

    /// El CSV, con el separador, los decimales, las fechas y los acentos de la plantilla.
    #[test]
    fn the_csv_is_written_like_the_template() {
        let heads = "Número;Fecha;Cliente;NIF;Concepto;Importe";
        let t = load("p.csv", format!("{heads}\r\n1;31/12/2025;Uno;B1;Mesa;1.234,50\r\n").as_bytes());
        assert_eq!(t.csv, Some(Csv { sep: ";".into(), dot: false, dates: String::new(), encoding: String::new() }));
        let (name, bytes) = t.file(&notes(), "Exento").unwrap();
        assert_eq!(name, "albaranes.csv");
        let n = notes()[0].number;
        let want = format!("{heads}\r\n{n};03/12/2026;Ana Pérez Gil;12345678Z;Endodoncia;1180,00\r\n{n};03/12/2026;Ana Pérez Gil;12345678Z;Radiografía;31,00\r\n{};09/12/2026;\"Ștefan Núñez; Łuk\";;'=Higiene;60,00\r\n", n + 1);
        assert_eq!(String::from_utf8(bytes).unwrap(), want);

        // con comas, punto decimal, fecha ISO y marca de orden
        let t = load("p.csv", "\u{feff}Date,Customer,Description,Amount\n2025-12-31,Uno,Mesa,10.5\n".as_bytes());
        assert_eq!(t.csv, Some(Csv { sep: ",".into(), dot: true, dates: "iso".into(), encoding: "bom".into() }));
        let text = String::from_utf8(t.file(&notes(), "").unwrap().1).unwrap();
        assert!(text.starts_with("\u{feff}Date,Customer,Description,Amount\r\n2026-12-03,Ana Pérez Gil,Endodoncia,1180.00\r\n"), "{text}");

        // el de Excel en español: los acentos, como los suyos; la letra que no tiene, sin su signo
        let t = load("p.csv", b"Poblaci\xf3n;Fecha;Cliente;Concepto;Importe\r\n");
        assert_eq!(t.csv.as_ref().unwrap().encoding, "1252");
        let bytes = t.file(&notes(), "").unwrap().1;
        assert!(bytes.starts_with(b"Poblaci\xf3n;Fecha;Cliente;Concepto;Importe\r\nBarcelona;03/12/2026;Ana P\xe9rez Gil;Endodoncia;1180,00\r\n"));
        let last = b"Barcelona;09/12/2026;\"Stefan N\xfa\xf1ez; Luk\";'=Higiene;60,00\r\n";
        assert!(bytes.ends_with(last), "{}", String::from_utf8_lossy(&bytes));
    }

    /// Ni los datos, ni la plantilla, ni el texto fijo abren una fórmula en el CSV, se lea
    /// con el separador que se lea; en un Excel son textos y van tal cual.
    #[test]
    fn nothing_starts_a_formula() {
        let mut list = notes();
        list[0].party.name = "Ana;=1+1".into();
        let mut t = load("p.csv", "=A1,Aviso\nFecha,Cliente,Concepto,Importe,@Serie,\"a;=2\"\n".as_bytes());
        t.columns[4].set(Text);
        t.columns[4].text = "+SUMA(A1)".into();
        let text = String::from_utf8(t.file(&list, "").unwrap().1).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[..3], ["'=A1,Aviso", "Fecha,Cliente,Concepto,Importe,'@Serie,a;'=2", "03/12/2026,Ana;'=1+1,Endodoncia,1180.00,'+SUMA(A1),"]);
        assert_eq!(t.example(4, &list[0], &list[0].lines[0], ""), "'+SUMA(A1)");
        t.columns[4].text = "-1".into();
        assert!(String::from_utf8(t.file(&list, "").unwrap().1).unwrap().contains(",-1,"), "un número sí puede ser negativo");
        let t = titles(&["Fecha", "Cliente", "- Notas"]);
        let (_, rows) = cells(&t.file(&list, "").unwrap().1);
        assert_eq!((texts(&rows[0])[2].as_str(), texts(&rows[1])[1].as_str()), ("- Notas", "Ana;=1+1"));
    }

    /// Un dato suelto en la última casilla de la hoja, o un fichero que se hincha al
    /// abrirlo, no se llevan la memoria del ordenador.
    #[test]
    fn a_huge_sheet_does_not_take_the_memory() {
        let far = crate::extra::tests::far_cell(&[&["Fecha", "Cliente", "Concepto", "Importe"]]);
        assert_eq!(fields(&load("lejos.xlsx", &far)), [Date, Name, Concept, Amount]);
        let p = file("bomba.xlsx", &crate::extra::tests::swollen(110 << 20));
        assert!(std::fs::metadata(&p).unwrap().len() < 1 << 20);
        assert!(read(p.to_str().unwrap()).unwrap_err().contains("demasiado grande"));
        // lo que no se puede medir antes de abrirlo no se admite, se llame como se llame
        for name in ["t.ods", "t.xlsb", "t.xls", "t.XLS", "t.xlsx"] {
            let bytes = crate::extra::tests::ods(&["Fecha", "Cliente", "Concepto", "Importe"]);
            assert!(read(file(name, &bytes).to_str().unwrap()).unwrap_err().contains(".xlsx"), "{name}");
        }
        // y lo que se guarda en los ajustes, que van a todos los puestos, es pequeño
        let long = format!("{}\nFecha;Cliente;Concepto;Importe\n", "Instrucciones ".repeat(6000));
        let blanks = format!("{}x\nFecha;Cliente;Concepto;Importe\n", ";".repeat(100_000));
        for (name, text) in [("larga.csv", &long), ("huecos.csv", &blanks)] {
            assert!(read(file(name, text.as_bytes()).to_str().unwrap()).is_err_and(|e| e.contains("plantilla")), "{name}");
        }
        let named = xlsx(&[(&"Hoja".repeat(20_000), &[&["Fecha", "Cliente", "Concepto", "Importe"]])]);
        assert!(read(file("hoja.xlsx", &named).to_str().unwrap()).is_err_and(|e| e.contains("plantilla")), "el nombre de la hoja");
    }

    /// Lo que se ve al elegir una columna es lo que va a salir en ella.
    #[test]
    fn the_example_is_what_will_be_written() {
        let notes = notes();
        let t = load("p.csv", "Fecha;Cliente;Concepto;Importe;Serie\n".as_bytes());
        let show = |t: &Template, i| t.example(i, &notes[0], &notes[0].lines[0], "Exento");
        assert_eq!((0..5).map(|i| show(&t, i)).collect::<Vec<_>>(), ["03/12/2026", "Ana Pérez Gil", "Endodoncia", "1180,00", ""]);
        assert_eq!(show(&titles(&["Fecha", "Importe"]), 1), "1180,00");
    }

    /// Una columna con un dato que esta versión no conoce queda vacía, y el ajuste se lee.
    #[test]
    fn a_template_from_another_version_is_read() {
        let t: Template = serde_json::from_str(r#"{"file":"x.csv","nuevo":1,"columns":[{"title":"Lote","what":"lote"},{"title":"Fecha","what":"fecha"}]}"#).unwrap();
        assert_eq!(fields(&t), [Nothing, Date]);
        for (f, _, _) in FIELDS {
            let mut c = Column { title: "X".into(), ..Default::default() };
            c.set(f);
            assert_eq!(c.field(), f);
        }
    }

    /// Dentro del envío: con su carpeta, los clientes aparte y el «LEEME.txt» que lo explica.
    #[test]
    fn it_goes_in_the_batch_like_any_other_program() {
        assert!(Program::ALL.contains(&Program::Plantilla));
        let mut db = Db::sample(day(31));
        db.config.advisor.program = Program::Plantilla.key().into();
        assert!(albaranes::not_ready(&db.config.advisor).unwrap().contains("plantilla"));
        let list = albaranes::pending(&db, Month { year: 2026, month: 12 }, true);
        assert!(albaranes::files(&db, &list).unwrap_err().contains("plantilla"));
        db.config.advisor.template = Some(load("Mi programa.csv", "Fecha;Cliente;Concepto;Importe;Almacén\n".as_bytes()));
        assert_eq!(albaranes::not_ready(&db.config.advisor), None);
        let n = albaranes::assign(&mut db, Month { year: 2026, month: 12 }, day(31)).unwrap();
        let dir = file("x", b"").parent().unwrap().join("envio");
        let out = albaranes::save(&db, n, true, &dir).unwrap();
        for f in ["albaranes.csv", "clientes.xlsx"] {
            assert!(out.join(f).exists(), "{f}");
        }
        let text = std::fs::read_to_string(out.join("LEEME.txt")).unwrap();
        for want in ["«Mi programa.csv»", "Van vacías: Almacén.", "empresa de prueba"] {
            assert!(text.contains(want), "{want}: {text}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
