//! El buscador de arriba: pacientes primero y, detrás, las pantallas, los
//! apartados de Configuración, lo que se puede hacer y la ayuda. Solo sale lo
//! que puede abrir quien ha entrado, también lo que la clínica quitó del menú.

use crate::app::{App, PatTab, Screen};
use crate::model::fold;
use crate::screens::ayuda::Page;
use crate::screens::config::CfgTab;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Patient(u32),
    Screen(Screen),
    Cfg(CfgTab),
    Do(Cmd),
    Help(Page, Option<usize>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    NuevaCita,
    NuevoPaciente,
    SinCita,
    Papelera,
    Contrasena,
    Bloquear,
}

const CMDS: [(Cmd, &str, &str); 6] = [
    (Cmd::NuevaCita, "Nueva cita", "dar cita crear citar"),
    (Cmd::NuevoPaciente, "Nuevo paciente", "alta crear ficha"),
    (Cmd::SinCita, "Aceptados sin cita", "tratamientos pendientes llamar presupuestos"),
    (Cmd::Papelera, "Papelera", "borrado borrada recuperar deshacer cita presupuesto eliminado"),
    (Cmd::Contrasena, "Cambiar mi contraseña", "clave pin acceso"),
    (Cmd::Bloquear, "Bloquear la pantalla", "salir cerrar sesion cambiar usuario"),
];

/// Con qué otras palabras se busca cada pantalla.
fn screen_words(s: Screen) -> &'static str {
    match s {
        Screen::Inicio => "resumen avisos cumpleaños",
        Screen::Agenda => "citas calendario huecos festivos bloqueos",
        Screen::Pacientes => "fichas historias",
        Screen::Presupuestos => "aceptados planes",
        Screen::Cobros => "pagos recibos deudas anticipos",
        Screen::Gestoria => "facturas listado mes asesor asesoria albaranes enviar factusol sage holded facturadirecta facturascripts a3 mutuas liquidaciones verifactu rectificativas aeat hacienda",
        Screen::Caja => "arqueo efectivo cierre dinero",
        Screen::Recalls => "revisiones llamar recordar",
        Screen::Llamar => "llamadas telefono presupuestos faltas revisiones recuperado dinero",
        Screen::Comunicaciones => "mensajes sms recordatorios plantillas campañas",
        Screen::Listin => "contactos",
        Screen::Imagenes => "radiografias rx fotos tac dicom escaner",
        Screen::Almacen => "stock material pedidos proveedores esterilizacion autoclave",
        Screen::Laboratorio => "protesis protesico",
        Screen::Ortodoncia => "brackets alineadores",
        Screen::Gastos => "compras proveedores",
        Screen::Bancos => "extractos conciliacion remesas sepa",
        Screen::Tarifas => "precios catalogo mutuas",
        Screen::Colaboradores => "doctores honorarios liquidacion vacaciones",
        Screen::Informes => "estadisticas listados produccion",
        Screen::Config => "ajustes opciones",
        Screen::Pizarra => "television llamar turno",
        Screen::Modulos => "funciones",
    }
}

fn cfg_words(t: CfgTab) -> &'static str {
    match t {
        CfgTab::Clinica => "horario logo menu direccion nif telefono idioma",
        CfgTab::Marcha => "empezar vaciar ejemplo",
        CfgTab::Gabinetes => "box sillon",
        CfgTab::Centros => "clinicas sedes",
        CfgTab::Usuarios => "contraseñas perfiles recuperacion codigo doble factor",
        CfgTab::Facturacion => "facturacion facturas series recibos iban sepa tpv datafono libros gestoria",
        CfgTab::Correo => "email smtp gmail",
        CfgTab::CitaOnline => "internet web reservas llegada qr cartel",
        CfgTab::Telefonia => "llamadas centralita",
        CfgTab::Whatsapp => "recordatorios mensajes",
        CfgTab::Receta => "medicamentos farmacia",
        CfgTab::Ia => "radiografias analisis",
        CfgTab::Importar => "gesden novaclinic excel migracion traer",
        CfgTab::Copias => "backup restaurar usb nube",
        CfgTab::Fichas => "pdf imprimir",
        CfgTab::Duplicados => "repetidos fusionar unir",
        CfgTab::Registro => "auditoria errores soporte",
        CfgTab::Red => "servidor puestos ordenadores",
    }
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub target: Target,
    pub text: String,
    /// Qué es: «Pantalla», «Configuración»… (vacío en los pacientes).
    pub kind: &'static str,
}

/// 0: empieza por lo escrito; 1: lo lleva el nombre; 2: lo llevan las otras palabras.
fn score(q: &str, name: &str, more: &str) -> Option<u8> {
    let (name, more) = (fold(name), fold(more));
    let has = |text: &str, w: &str| text.split(|c: char| !c.is_alphanumeric()).any(|x| x.starts_with(w));
    if name.starts_with(q) {
        return Some(0);
    }
    if q.split_whitespace().all(|w| has(&name, w)) {
        return Some(1);
    }
    // una palabra corta puede ser el principio de cualquier cosa («ana»): en las
    // otras palabras tiene que estar entera («rx», «tac»)
    let other = |w: &str| if w.chars().count() < 4 { more.split_whitespace().any(|x| x == w) } else { has(&more, w) };
    q.split_whitespace().all(|w| has(&name, w) || other(w)).then_some(2)
}

pub fn find(app: &App, query: &str) -> Vec<Hit> {
    let q = fold(query.trim());
    if q.is_empty() {
        return vec![];
    }
    let mut out: Vec<Hit> = crate::screens::pacientes::search(&app.db, query, 7)
        .into_iter()
        .filter_map(|id| app.db.patient(id))
        .map(|p| Hit { target: Target::Patient(p.id), text: format!("{}  ·  Nº {}  ·  {}", p.full_name(), p.history_no, p.mobile), kind: "" })
        .collect();
    // con una letra, o buscando un teléfono o un NIF, solo pacientes
    if q.chars().count() < 2 || q.starts_with(|c: char| c.is_ascii_digit()) {
        return out;
    }
    let lang = app.db.config.ui_lang;
    let mut rest: Vec<(u8, Hit)> = vec![];
    let mut put = |target: Target, name: &str, more: &str, kind: &'static str| {
        if let Some(s) = score(&q, name, more) {
            rest.push((s, Hit { target, text: name.to_string(), kind }));
        }
    };
    for s in Screen::NAV.iter().map(|n| n.0).chain([Screen::Pizarra]).filter(|s| app.allowed(*s)) {
        let name = if s == Screen::Pizarra { "Pizarra de sala de espera" } else { s.label() };
        // con la interfaz en otra lengua, también por el nombre en castellano
        put(Target::Screen(s), crate::i18n::t(lang, name), &format!("{name} {}", screen_words(s)), "Pantalla");
    }
    for (c, name, more) in CMDS {
        if c != Cmd::SinCita || app.allowed(Screen::Presupuestos) {
            put(Target::Do(c), name, more, "Acción");
        }
    }
    if app.allowed(Screen::Config) {
        for t in CfgTab::GROUPS.iter().flat_map(|g| g.1) {
            put(Target::Cfg(*t), t.label(), cfg_words(*t), "Configuración");
        }
    }
    rest.sort_by_key(|r| r.0);
    out.extend(rest.into_iter().take(6).map(|r| r.1));
    out.extend(crate::screens::ayuda::find(query).into_iter().take(3).map(|f| Hit { target: Target::Help(f.page, f.heading), text: f.title, kind: "Ayuda" }));
    out
}

pub fn open(app: &mut App, t: Target) {
    match t {
        Target::Patient(id) => app.open_patient(id, PatTab::Resumen),
        Target::Screen(s) => app.screen = s,
        Target::Cfg(t) => crate::screens::config::open(app, t),
        Target::Help(p, Some(h)) => app.help.show_at(p, h),
        Target::Help(p, None) => app.help.show(p),
        Target::Do(c) => match c {
            Cmd::NuevaCita => app.new_appointment(),
            Cmd::NuevoPaciente => app.new_patient(),
            Cmd::SinCita => {
                app.lists.budget_no_appt = true;
                app.lists.budget_text.clear();
                app.screen = Screen::Presupuestos;
            }
            Cmd::Papelera => crate::screens::papelera::open(app),
            Cmd::Contrasena => app.login.show_change = true,
            Cmd::Bloquear => app.lock("Pantalla bloqueada"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_goes_before_the_other_words() {
        assert_eq!(score("caj", "Caja", ""), Some(0));
        assert_eq!(score("copias", "Copias de seguridad", "backup"), Some(0));
        assert_eq!(score("seguridad", "Copias de seguridad", "backup"), Some(1));
        assert_eq!(score("backup", "Copias de seguridad", "backup"), Some(2));
        assert_eq!(score("copias usb", "Copias de seguridad", "usb"), Some(2));
        assert_eq!(score("aja", "Caja", "arqueo"), None, "por el principio de la palabra");
        assert_eq!((score("ana", "Inteligencia artificial", "analisis"), score("rx", "Imágenes", "rx fotos")), (None, Some(2)));
    }
}
