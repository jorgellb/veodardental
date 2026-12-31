//! Declaración responsable del sistema informático de facturación (Real Decreto
//! 1007/2023, art. 13, y Orden HAC/1177/2024, art. 15): quién produce el
//! programa, qué hace y qué declara su productor. Debe verse dentro del propio
//! programa y es propia de cada versión.
//!
//! El programa no la suscribe por su cuenta: mientras `SIGNED` esté vacío, o sea
//! de otra versión, se enseña como borrador sin suscribir.

use crate::booking::esc_html as esc;

pub const TITLE: &str = "DECLARACIÓN RESPONSABLE DEL SISTEMA INFORMÁTICO DE FACTURACIÓN";
pub const SYSTEM: &str = "VeodarDental";
/// Código del sistema (dos caracteres), el mismo que va en los registros.
pub const CODE: &str = "VD";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const PRODUCER: &str = "Veodar S.L.";
pub const PRODUCER_NIF: &str = "B14287718";
pub const PRODUCER_ADDRESS: &str = "Carretera de Ronda, 80, 04620 Vera (Almería), España";
pub const CONTACT: &str = "info@veodar.com";
pub const WEB: &str = "https://veodar.com/sectores/salud/veodardental/";

/// Cuándo y dónde la suscribe Veodar S.L., y para qué versión.
pub struct Signature {
    pub version: &'static str,
    /// Día, mes y año.
    pub date: &'static str,
    /// Localidad y país.
    pub place: &'static str,
}

/// Lo rellena quien representa a Veodar S.L. al suscribirla, en cada versión.
pub const SIGNED: Option<Signature> = None;

/// La firma, si es de esta versión.
pub fn signature() -> Option<&'static Signature> {
    static S: Option<Signature> = SIGNED;
    S.as_ref().filter(|s| s.version == VERSION)
}

/// Los datos obligatorios, en el orden del art. 15.1 (letras a a l), cada uno
/// con el texto que lo describe.
pub fn items() -> Vec<(&'static str, String)> {
    vec![
        ("a) Nombre del sistema informático a que se refiere la declaración responsable", SYSTEM.into()),
        ("b) Código identificador del sistema informático", CODE.into()),
        ("c) Identificador completo de la versión concreta del sistema informático", VERSION.into()),
        (
            "d) Componentes, hardware y software, de que consta el sistema informático, y descripción de lo que hace y de sus principales funcionalidades",
            "Consta solo de software: un programa de escritorio para Windows, macOS y Linux, que se instala en los ordenadores de la clínica. No incluye ningún componente de hardware. Uno de los ordenadores puede guardar los datos de todos. Sirve para gestionar una clínica dental: pacientes, agenda, historia clínica, presupuestos, cobros y facturas. Al expedir una factura genera su registro de facturación de alta con su huella, encadenada con la del registro anterior; genera los de anulación y subsanación; imprime en la factura el código QR y la leyenda «VERI*FACTU», y remite los registros a la Agencia Estatal de Administración Tributaria.".into(),
        ),
        (
            "e) Indicación de si el sistema informático se ha producido de tal manera que, a los efectos de cumplir con el Reglamento, solo pueda funcionar exclusivamente como «VERI*FACTU»",
            "Sí. Para cumplir con el Reglamento solo funciona como «VERI*FACTU»: no tiene la modalidad de registros firmados y conservados sin remitirlos. Mientras la clínica no active el envío a la Agencia Tributaria, no funciona como «VERI*FACTU» y esta declaración no ampara ese uso.".into(),
        ),
        (
            "f) Indicación de si el sistema informático permite ser usado por varios obligados tributarios o por un mismo usuario para dar soporte a la facturación de varios obligados tributarios",
            "No. Cada instalación da soporte a la facturación de un único obligado tributario, aunque tenga varios centros.".into(),
        ),
        (
            "g) Tipos de firma utilizados para firmar los registros de facturación y de evento en el caso de que el sistema informático no sea utilizado como «VERI*FACTU»",
            "No procede: el sistema no se produce para cumplir con el Reglamento de otra forma que como «VERI*FACTU», por lo que no firma registros de facturación ni de evento.".into(),
        ),
        ("h) Razón social de la entidad productora del sistema informático", PRODUCER.into()),
        ("i) Número de identificación fiscal (NIF) español de la entidad productora", PRODUCER_NIF.into()),
        ("j) Dirección postal completa de contacto de la entidad productora", PRODUCER_ADDRESS.into()),
        (
            "k) Cumplimiento",
            format!(
                "{PRODUCER}, entidad productora del sistema informático a que se refiere esta declaración responsable, hace constar que dicho sistema informático, en la versión indicada en ella, cumple con lo dispuesto en el artículo 29.2.j) de la Ley 58/2003, de 17 de diciembre, General Tributaria; en el Reglamento que establece los requisitos que deben adoptar los sistemas y programas informáticos o electrónicos que soporten los procesos de facturación de empresarios y profesionales, y la estandarización de formatos de los registros de facturación, aprobado por el Real Decreto 1007/2023, de 5 de diciembre; en la Orden HAC/1177/2024, de 17 de octubre, y en la sede electrónica de la Agencia Estatal de Administración Tributaria para todo aquello que complete las especificaciones de dicha orden."
            ),
        ),
        (
            "l) Fecha y lugar en los que la entidad productora suscribe la declaración responsable",
            match signature() {
                Some(s) => format!("{}, en {}", s.date, s.place),
                None => "Sin suscribir todavía.".into(),
            },
        ),
    ]
}

/// Información adicional que recomienda el art. 15.2.
pub fn annex() -> Vec<(&'static str, String)> {
    vec![
        ("Otras formas de contacto", CONTACT.into()),
        ("Dirección de Internet", WEB.into()),
        (
            "Cómo cumple las especificaciones",
            "Integridad e inalterabilidad: cada registro lleva una huella SHA-256 calculada con los campos que fija la orden y con la huella del registro anterior; una factura expedida no se puede cambiar ni borrar, solo rectificar, subsanar o anular con otro registro. Trazabilidad: los registros se guardan en orden, con la fecha y hora de generación y su huso horario, y se puede comprobar la cadena desde Facturas. Conservación y legibilidad: los registros van con los datos de la clínica y en sus copias de seguridad. Remisión: por servicio web con el certificado de la clínica, respetando el tiempo de espera que indica la Agencia Tributaria, con aviso de lo que falta por enviar. QR: en cada factura, con la dirección de cotejo de la Agencia Tributaria.".into(),
        ),
    ]
}

/// La declaración en HTML, para leerla, imprimirla o entregarla.
pub fn html() -> String {
    let rows = |v: Vec<(&'static str, String)>| v.iter().map(|(k, t)| format!("<h3>{}</h3><p>{}</p>", esc(k), esc(t))).collect::<String>();
    let draft = if signature().is_none() { "<p class='b'>BORRADOR SIN SUSCRIBIR. No tiene validez hasta que Veodar S.L. la suscriba para esta versión.</p>" } else { "" };
    format!(
        "<!doctype html><html lang='es'><head><meta charset='utf-8'><title>Declaración responsable · {SYSTEM} {VERSION}</title><style>body{{font-family:'Open Sans',Arial,sans-serif;max-width:780px;margin:36px auto;padding:0 20px;color:#1e293b;line-height:1.5}}h1{{font-size:19px}}h2{{font-size:16px;margin-top:30px;border-top:1px solid #cbd5e1;padding-top:16px}}h3{{font-size:13.5px;margin:18px 0 2px}}p{{margin:0;font-size:14px}}.b{{border:2px solid #b45309;color:#92400e;padding:10px 14px;margin:14px 0}}@media print{{body{{margin:0 auto}}h3,p{{break-inside:avoid}}}}</style></head><body><h1>{TITLE}</h1>{draft}{}<h2>Anexo: información adicional</h2>{}</body></html>",
        rows(items()),
        rows(annex())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// El contenido y el orden del art. 15.1 de la Orden HAC/1177/2024.
    #[test]
    fn it_has_every_item_in_the_order_of_the_law() {
        let v = items();
        assert_eq!(v.iter().map(|(k, _)| k.chars().next().unwrap()).collect::<String>(), "abcdefghijkl");
        assert!(v.iter().all(|(_, t)| !t.trim().is_empty()));
        assert_eq!(v[2].1, env!("CARGO_PKG_VERSION"));
        assert!(v[10].1.contains("29.2.j)") && v[10].1.contains("Real Decreto 1007/2023") && v[10].1.contains("HAC/1177/2024"));
        assert!(html().split("<body>").nth(1).unwrap().starts_with(&format!("<h1>{TITLE}</h1>")), "comienza con el título");
        assert!(crate::golive::nif_ok(PRODUCER_NIF), "el NIF del productor");
    }

    /// Sin suscribir no parece suscrita; y una firma de otra versión no vale.
    #[test]
    fn an_unsigned_declaration_says_so() {
        match SIGNED {
            Some(s) => {
                assert_eq!(s.version, VERSION, "la declaración es de cada versión: hay que suscribir la de esta");
                assert!(s.date.split('/').count() == 3 && s.place.contains(','), "fecha con día, mes y año; localidad y país");
                assert!(!html().contains("BORRADOR"));
            }
            None => assert!(html().contains("BORRADOR SIN SUSCRIBIR") && items()[11].1.contains("Sin suscribir")),
        }
    }

    /// Los registros que se envían dicen lo mismo que la declaración: el productor
    /// es Veodar, no la clínica.
    #[test]
    fn the_records_name_the_same_producer_as_the_declaration() {
        let db = crate::model::Db::sample(chrono::NaiveDate::from_ymd_opt(2026, 12, 30).unwrap());
        let inv = db.invoices[0].clone();
        let xml = crate::verifactu::alta_xml(&db, &db.verifactu, &inv, None, None);
        assert!(xml.contains(&format!(
            "<sum1:SistemaInformatico><sum1:NombreRazon>{PRODUCER}</sum1:NombreRazon><sum1:NIF>{PRODUCER_NIF}</sum1:NIF><sum1:NombreSistemaInformatico>{SYSTEM}</sum1:NombreSistemaInformatico><sum1:IdSistemaInformatico>{CODE}</sum1:IdSistemaInformatico><sum1:Version>{VERSION}</sum1:Version>"
        )), "{xml}");
        assert!(xml.contains("<sum1:TipoUsoPosibleSoloVerifactu>S<") && items()[4].1.starts_with("Sí"));
        assert!(xml.contains("<sum1:TipoUsoPosibleMultiOT>N<") && items()[5].1.starts_with("No"));
        // datos de una versión anterior, con la clínica como productora: no cuentan
        let old: crate::verifactu::VfConfig = serde_json::from_str(r#"{"enabled":true,"env":"Pruebas","producer_name":"Clínica","producer_nif":"B00000000"}"#).unwrap();
        assert!(crate::verifactu::alta_xml(&db, &old, &inv, None, None).contains(PRODUCER_NIF));
    }
}
