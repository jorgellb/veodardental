//! Registros de facturación (VERI*FACTU) de las facturas hechas con versiones
//! hasta la 0.2.3.
//!
//! El programa ya no hace facturas ni envía nada a la AEAT (D-44). Las que hizo
//! se conservan con sus registros: cada uno lleva la huella SHA-256 del anterior,
//! según las especificaciones de la AEAT, y a la misma cadena pueden ir
//! registros de subsanación y de anulación. Aquí está lo que hace falta para
//! leerlos, comprobar que nadie los ha cambiado y volver a imprimir la factura
//! con su código QR.

use crate::model::{Db, Invoice, sha256_hex};
use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

/// Entorno de la AEAT.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Env {
    /// Entorno de pruebas (preproducción): no tiene efectos fiscales.
    #[default]
    Pruebas,
    Produccion,
}

/// Territorio foral que se eligió en los ajustes de versiones anteriores.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Territory {
    Araba,
    Bizkaia,
    Gipuzkoa,
    Navarra,
}

/// El territorio y la confirmación de la gestoría (fecha y quién).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ForalConfig {
    #[serde(default)]
    pub territory: Option<Territory>,
    #[serde(default)]
    pub confirmed: Option<(NaiveDate, String)>,
}

/// Ajustes de VERI*FACTU de versiones anteriores. Ya no se cambian: dicen qué
/// facturas se enviaban y a qué dirección lleva su código QR. Se conservan todos
/// los campos para no perderlos al guardar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct VfConfig {
    /// Se enviaban los registros a la AEAT.
    pub enabled: bool,
    pub env: Env,
    /// Certificado de sello electrónico (servidor www10) en vez de certificado de persona o representante (www1).
    #[serde(default)]
    pub seal: bool,
    /// Se remiten los registros generados desde este momento (al activar).
    #[serde(default)]
    pub since: Option<NaiveDateTime>,
    /// Envío automático en segundo plano.
    #[serde(default)]
    pub auto_send: bool,
    /// Identificador de esta instalación (se genera al activar).
    #[serde(default)]
    pub installation: String,
    /// Dirección alternativa del servicio (sólo para pruebas internas).
    #[serde(default)]
    pub endpoint: String,
    /// Ordenador que envía los registros a la AEAT (vacío: aún ninguno). Si
    /// enviaran dos, mandarían los mismos registros a la vez.
    #[serde(default)]
    pub sender: String,
    /// Con un territorio foral confirmado no se enviaba a la AEAT.
    #[serde(default)]
    pub foral: ForalConfig,
}

impl VfConfig {
    /// ¿Se enviaba a la AEAT? Activado y sin un territorio foral confirmado.
    pub fn active(&self) -> bool {
        self.enabled && !(self.foral.territory.is_some() && self.foral.confirmed.is_some())
    }

    /// Dirección del cotejo de la factura (la que lleva el código QR).
    pub fn qr_base(&self) -> &'static str {
        match self.env {
            Env::Pruebas => "https://prewww2.aeat.es/wlpl/TIKE-CONT/ValidarQR",
            Env::Produccion => "https://www2.agenciatributaria.gob.es/wlpl/TIKE-CONT/ValidarQR",
        }
    }
}

/// Estado de un registro en la AEAT.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct AeatStatus {
    /// "" (pendiente), "ErrorConexion", "Correcto", "AceptadoConErrores" o "Incorrecto".
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub csv: String,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub sent_at: Option<NaiveDateTime>,
    #[serde(default)]
    pub tries: u32,
}

impl AeatStatus {
    pub fn label(&self) -> &'static str {
        match self.state.as_str() {
            "Correcto" => "Registrada en la AEAT",
            "AceptadoConErrores" => "Aceptada con errores",
            "Incorrecto" => "Rechazada por la AEAT",
            _ => "No consta en la AEAT",
        }
    }
    pub fn sent_ok(&self) -> bool {
        matches!(self.state.as_str(), "Correcto" | "AceptadoConErrores")
    }
}

/// Registro añadido a la cadena después de la factura.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecKind {
    /// Nuevo registro de alta que corrige o vuelve a enviar el de una factura.
    Subsanacion,
    /// Anulación de una factura expedida por error.
    Anulacion,
}

/// Registro de subsanación o de anulación. Guarda los datos de la factura
/// que entran en su huella, para poder comprobar la cadena siempre.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfRecord {
    pub id: u32,
    pub invoice_id: u32,
    pub kind: RecKind,
    pub created: NaiveDateTime,
    pub gen_ts: String,
    pub prev_hash: String,
    pub hash: String,
    /// Subsanación «S» (corrige un registro que ya existe en la AEAT).
    #[serde(default)]
    pub subsanacion: bool,
    /// RechazoPrevio: "" (no se indica), "S" (el anterior fue rechazado) o "X".
    #[serde(default)]
    pub rechazo_previo: String,
    /// Anulación de una factura cuyo alta nunca llegó a registrarse en la AEAT.
    #[serde(default)]
    pub sin_registro_previo: bool,
    pub issuer_nif: String,
    pub num_serie: String,
    pub fecha: NaiveDate,
    pub tipo: String,
    pub cuota: f64,
    pub importe: f64,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub aeat: AeatStatus,
}

impl VfRecord {
    pub fn canonical(&self) -> String {
        match self.kind {
            RecKind::Anulacion => {
                format!("IDEmisorFacturaAnulada={}&NumSerieFacturaAnulada={}&FechaExpedicionFacturaAnulada={}&Huella={}&FechaHoraHusoGenRegistro={}", self.issuer_nif, self.num_serie, self.fecha.format("%d-%m-%Y"), self.prev_hash, self.gen_ts)
            }
            RecKind::Subsanacion => format!(
                "IDEmisorFactura={}&NumSerieFactura={}&FechaExpedicionFactura={}&TipoFactura={}&CuotaTotal={:.2}&ImporteTotal={:.2}&Huella={}&FechaHoraHusoGenRegistro={}",
                self.issuer_nif,
                self.num_serie,
                self.fecha.format("%d-%m-%Y"),
                self.tipo,
                self.cuota,
                self.importe,
                self.prev_hash,
                self.gen_ts
            ),
        }
    }
    pub fn label(&self) -> &'static str {
        match (self.kind, self.subsanacion) {
            (RecKind::Anulacion, _) => "Anulación",
            (_, true) => "Subsanación",
            _ => "Reenvío tras rechazo",
        }
    }
}

/// Un eslabón de la cadena: el alta de una factura o un registro posterior.
#[derive(Clone, Copy)]
pub enum Item<'a> {
    Inv(&'a Invoice),
    Rec(&'a VfRecord),
}

impl<'a> Item<'a> {
    fn order(&self) -> (NaiveDateTime, u32) {
        match self {
            Item::Inv(i) => (i.created, i.id),
            Item::Rec(r) => (r.created, r.id),
        }
    }
    pub fn hash(&self) -> &'a str {
        match self {
            Item::Inv(i) => &i.hash,
            Item::Rec(r) => &r.hash,
        }
    }
    pub fn prev_hash(&self) -> &'a str {
        match self {
            Item::Inv(i) => &i.prev_hash,
            Item::Rec(r) => &r.prev_hash,
        }
    }
    pub fn aeat(&self) -> &'a AeatStatus {
        match self {
            Item::Inv(i) => &i.aeat,
            Item::Rec(r) => &r.aeat,
        }
    }
    pub fn invoice_id(&self) -> u32 {
        match self {
            Item::Inv(i) => i.id,
            Item::Rec(r) => r.invoice_id,
        }
    }
    pub fn canonical(&self, nif: &str) -> String {
        match self {
            Item::Inv(i) => i.canonical(nif),
            Item::Rec(r) => r.canonical(),
        }
    }
    /// Nombre para las listas.
    pub fn what(&self) -> String {
        match self {
            Item::Inv(i) => i.code(),
            Item::Rec(r) => format!("{} · {}", r.num_serie, r.label().to_lowercase()),
        }
    }
}

/// Toda la cadena de registros en el orden en que se generaron.
pub fn chain(db: &Db) -> Vec<Item<'_>> {
    let mut v: Vec<Item> = db.invoices.iter().map(Item::Inv).chain(db.vf_records.iter().map(Item::Rec)).collect();
    v.sort_by_key(|i| i.order());
    v
}

/// Huella del último registro de la cadena (con ella enlazaría el siguiente).
#[cfg(test)]
pub fn last_hash(db: &Db) -> String {
    chain(db).last().map(|i| i.hash().to_string()).unwrap_or_default()
}

/// Comprueba que ningún registro se ha alterado. Devuelve cuántos hay o el primero que falla.
pub fn verify(db: &Db) -> Result<usize, String> {
    let list = chain(db);
    let mut prev = String::new();
    for it in &list {
        if it.prev_hash() != prev {
            return Err(format!("El registro de {} no enlaza con el anterior.", it.what()));
        }
        if sha256_hex(&it.canonical(&db.config.nif)) != it.hash() {
            return Err(format!("El registro de {} ha sido modificado después de generarse.", it.what()));
        }
        prev = it.hash().to_string();
    }
    Ok(list.len())
}

/// Último registro de una factura (el que manda su estado).
pub fn latest(db: &Db, invoice_id: u32) -> Option<Item<'_>> {
    chain(db).into_iter().rfind(|i| i.invoice_id() == invoice_id)
}

/// La factura se anuló (con un registro de anulación que la AEAT no rechazó).
pub fn cancelled(db: &Db, invoice_id: u32) -> bool {
    db.vf_records.iter().any(|r| r.invoice_id == invoice_id && r.kind == RecKind::Anulacion && r.aeat.state != "Incorrecto")
}

/// Facturas que se enviaban a la AEAT y que no constan allí: no llegaron a
/// salir, o las rechazó y no se corrigieron. El programa ya no puede enviarlas:
/// se avisa para que la gestoría diga qué hacer.
pub fn not_in_aeat(db: &Db) -> Vec<u32> {
    let c = &db.verifactu;
    if !c.active() || c.env != Env::Produccion {
        return vec![]; // en pruebas no tenían efectos fiscales
    }
    // manda el último registro de cada factura (se mira en cada fotograma de Inicio)
    let last: std::collections::HashMap<u32, bool> = chain(db).iter().map(|r| (r.invoice_id(), r.aeat().sent_ok())).collect();
    db.invoices.iter().filter(|i| c.since.is_none_or(|s| i.created >= s) && last.get(&i.id) == Some(&false)).map(|i| i.id).collect()
}

/// Hasta la 0.2.3, cada ordenador guardaba dónde está el certificado con el que
/// se enviaba a la AEAT y, si se quería, su contraseña. Ya no se usa: no se deja
/// escrita. El certificado no se toca.
pub fn forget_cert(config_dir: &std::path::Path) {
    let _ = std::fs::remove_file(config_dir.join("aeat.json"));
}

fn amount(v: f64) -> String {
    let v = if v.abs() < 0.005 { 0.0 } else { v };
    format!("{v:.2}")
}

pub fn nif_norm(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase()
}

/// Codifica un valor para una URL (RFC 3986).
pub fn url_encode(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

/// URL del código QR de una factura (cotejo en la sede de la AEAT).
pub fn qr_url(cfg: &VfConfig, inv: &Invoice, issuer_nif: &str) -> String {
    let nif = if inv.issuer_nif.is_empty() { issuer_nif } else { &inv.issuer_nif };
    format!("{}?nif={}&numserie={}&fecha={}&importe={}", cfg.qr_base(), url_encode(&nif_norm(nif)), url_encode(&inv.code()), inv.date.format("%d-%m-%Y"), amount(inv.total()))
}

/// Fecha y hora de generación del registro de alta de una factura (con huso horario).
pub fn gen_ts(inv: &Invoice) -> String {
    if inv.gen_ts.is_empty() { inv.created.format("%Y-%m-%dT%H:%M:%S+01:00").to_string() } else { inv.gen_ts.clone() }
}

/// Matriz del código QR (ISO/IEC 18004, corrección de errores M), o None si no cabe.
pub fn qr_matrix(text: &str) -> Option<(usize, Vec<bool>)> {
    let code = qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::M).ok()?;
    let w = code.width();
    let bits = code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
    Some((w, bits))
}

/// Código QR como SVG (para la factura impresa).
pub fn qr_svg(text: &str, size_mm: f32) -> String {
    let Some((w, bits)) = qr_matrix(text) else { return String::new() };
    let q = 4; // margen de silencio
    let n = w + 2 * q;
    let mut path = String::new();
    for (i, dark) in bits.iter().enumerate() {
        if *dark {
            path += &format!("M{},{}h1v1h-1z", i % w + q, i / w + q);
        }
    }
    format!("<svg xmlns='http://www.w3.org/2000/svg' width='{size_mm}mm' height='{size_mm}mm' viewBox='0 0 {n} {n}' shape-rendering='crispEdges'><rect width='{n}' height='{n}' fill='#fff'/><path d='{path}' fill='#000'/></svg>")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facturas_antiguas as old;

    fn db() -> Db {
        let mut db = old::sample(crate::model::today());
        db.verifactu = VfConfig { enabled: true, env: Env::Produccion, installation: "INST-1".into(), ..Default::default() };
        db
    }

    /// Ejemplos del documento de la AEAT «Detalle de las especificaciones técnicas para generación de la huella».
    #[test]
    fn official_hash_examples() {
        let first = "IDEmisorFactura=89890001K&NumSerieFactura=12345678/G33&FechaExpedicionFactura=01-01-2024&TipoFactura=F1&CuotaTotal=12.35&ImporteTotal=123.45&Huella=&FechaHoraHusoGenRegistro=2024-01-01T19:20:30+01:00";
        assert_eq!(sha256_hex(first), "3C464DAF61ACB827C65FDA19F352A4E3BDC2C640E9E9FC4CC058073F38F12F60");
        let second = "IDEmisorFactura=89890001K&NumSerieFactura=12345679/G34&FechaExpedicionFactura=01-01-2024&TipoFactura=F1&CuotaTotal=12.35&ImporteTotal=123.45&Huella=3C464DAF61ACB827C65FDA19F352A4E3BDC2C640E9E9FC4CC058073F38F12F60&FechaHoraHusoGenRegistro=2024-01-01T19:20:35+01:00";
        assert_eq!(sha256_hex(second), "F7B94CFD8924EDFF273501B01EE5153E4CE8F259766F88CF6ACB8935802A2B97");
    }

    /// Las facturas de antes, con su rectificativa y su anulación, se leen
    /// después de guardarlas y se sigue viendo si alguien las cambia.
    #[test]
    fn what_earlier_versions_invoiced_is_kept_and_any_change_shows() {
        let mut db = db();
        let (a, b) = (db.invoices[0].id, db.invoices[1].id);
        let r = old::rectification(&mut db, a, "Error en el importe");
        old::cancellation(&mut db, b, "Duplicada");
        let db: Db = serde_json::from_str(&serde_json::to_string(&db).unwrap()).unwrap();
        assert_eq!(db.verify_chain(), Ok(5), "tres facturas, una rectificativa y una anulación");
        assert!(cancelled(&db, b) && !cancelled(&db, a));
        assert!((db.invoice(a).unwrap().total() + db.invoice(r).unwrap().total()).abs() < 0.001);
        assert!(matches!(latest(&db, b), Some(Item::Rec(x)) if x.label() == "Anulación"));
        let broken = |f: &dyn Fn(&mut Db)| {
            let mut d = db.clone();
            f(&mut d);
            d.verify_chain().is_err()
        };
        assert!(broken(&|d| d.invoices[0].lines[0].price += 1.0), "un importe");
        assert!(broken(&|d| d.vf_records[0].num_serie.push('1')), "un registro posterior");
        assert!(broken(&|d| drop(d.invoices.remove(1))), "una factura que falta");
    }

    /// La anulada se conserva, pero no cuenta en lo facturado.
    #[test]
    fn a_cancelled_invoice_does_not_count() {
        let mut db = db();
        let t = crate::model::today();
        let f = crate::informes::Filter { from: t - chrono::Duration::days(400), to: t, center: None, doctor: None };
        let (before, id) = (db.report_invoiced(&f), db.invoices[1].id);
        old::cancellation(&mut db, id, "Duplicada");
        let after = db.report_invoiced(&f);
        assert_eq!(after.invoices, before.invoices - 1);
        assert_eq!(after.net.0, before.net.0 - (db.invoice(id).unwrap().total() * 100.0).round() as i64);
    }

    /// Cada factura conserva el artículo de exención con que se hizo; las de
    /// antes de poder elegirlo imprimían el 20.Uno.3º.
    #[test]
    fn each_invoice_keeps_its_exemption() {
        use crate::model::VatExemption;
        let mut inv = db().invoices[0].clone();
        inv.exemption = Some(VatExemption::Art20Uno5);
        assert!(inv.exemption_legend().contains("20.Uno.5º"));
        inv.exemption = None;
        assert_eq!(inv.exemption_legend(), "Operación exenta de IVA según el art. 20.Uno.3º de la Ley 37/1992 (asistencia sanitaria).");
    }

    /// Lo que se enviaba de verdad y no consta en la AEAT se dice; lo demás, no.
    #[test]
    fn what_never_reached_the_aeat_is_told() {
        let mut db = db();
        let ids: Vec<u32> = db.invoices.iter().map(|i| i.id).collect();
        for (i, st) in db.invoices.iter_mut().zip(["Correcto", "Incorrecto", "ErrorConexion"]) {
            i.aeat.state = st.into();
        }
        assert_eq!(not_in_aeat(&db), ids[1..]);
        // manda el último registro: una rechazada que después se anuló y constó
        old::cancellation(&mut db, ids[1], "Duplicada");
        db.vf_records[0].aeat.state = "Correcto".into();
        assert_eq!(not_in_aeat(&db), ids[2..]);
        // anterior a activar el envío, en pruebas, sin activar o en un territorio foral: no se enviaba
        let quiet = |f: &dyn Fn(&mut VfConfig)| {
            let mut d = db.clone();
            f(&mut d.verifactu);
            not_in_aeat(&d).is_empty()
        };
        assert!(quiet(&|c| c.since = Some(crate::model::now() + chrono::Duration::days(1))));
        assert!(quiet(&|c| c.env = Env::Pruebas));
        assert!(quiet(&|c| c.enabled = false));
        assert!(quiet(&|c| c.foral = ForalConfig { territory: Some(Territory::Bizkaia), confirmed: Some((crate::model::today(), "Gestoría".into())) }));
    }

    #[test]
    fn qr_url_is_encoded_and_drawable() {
        let mut db = db();
        let u = qr_url(&db.verifactu, &db.invoices[0], &db.config.nif);
        assert!(u.starts_with("https://www2.agenciatributaria.gob.es/wlpl/TIKE-CONT/ValidarQR?nif="));
        assert!(u.contains(&format!("&numserie={}", db.invoices[0].code())));
        db.verifactu.env = Env::Pruebas;
        assert!(qr_url(&db.verifactu, &db.invoices[0], &db.config.nif).starts_with("https://prewww2.aeat.es/"));
        assert_eq!(url_encode("12345678/G33 &x"), "12345678%2FG33%20%26x");
        let (w, bits) = qr_matrix(&u).unwrap();
        assert_eq!(bits.len(), w * w);
        assert!(qr_svg(&u, 35.0).starts_with("<svg"));
    }

    /// La contraseña del certificado no se queda escrita en el ordenador; lo demás
    /// de la carpeta, sí.
    #[test]
    fn the_saved_certificate_password_is_removed() {
        let dir = std::env::temp_dir().join(format!("vd_aeat_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["aeat.json", "clinica.p12", "puesto.json"] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        forget_cert(&dir);
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["clinica.p12", "puesto.json"]);
        forget_cert(&dir); // sin él, tampoco pasa nada
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Los ajustes que guardó una versión anterior se conservan enteros.
    #[test]
    fn the_settings_of_earlier_versions_are_not_lost() {
        let j = r#"{"enabled":true,"env":"Produccion","seal":true,"since":"2026-12-28T10:00:00","auto_send":true,"installation":"VD-1","endpoint":"","sender":"RECEPCION","foral":{"territory":"Gipuzkoa","confirmed":["2026-12-28","Gestoría"]}}"#;
        let c: VfConfig = serde_json::from_str(j).unwrap();
        assert_eq!(serde_json::to_string(&c).unwrap(), j);
    }
}
