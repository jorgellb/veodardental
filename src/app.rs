//! Ventana principal: barra lateral de módulos, barra superior con búsqueda
//! de pacientes, barra de estado y despacho a cada pantalla.

use crate::model::*;
use crate::screens;
use crate::theme::{self, *};
use chrono::NaiveDate;
use egui::{Align2, Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, Ui, vec2};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Inicio,
    Pacientes,
    Agenda,
    Presupuestos,
    Cobros,
    Facturas,
    Caja,
    Recalls,
    Llamar,
    Comunicaciones,
    Listin,
    Pizarra,
    Imagenes,
    Almacen,
    Laboratorio,
    Ortodoncia,
    Gastos,
    Bancos,
    Tarifas,
    Colaboradores,
    Informes,
    Config,
    Modulos,
}

impl Screen {
    /// Los apartados del menú lateral.
    pub const GROUPS: [(&'static str, &'static [Screen]); 5] = [
        ("", &[Screen::Inicio, Screen::Agenda, Screen::Pacientes, Screen::Llamar]),
        ("Clínica", &[Screen::Imagenes, Screen::Ortodoncia, Screen::Laboratorio, Screen::Recalls, Screen::Comunicaciones, Screen::Listin]),
        ("Economía", &[Screen::Presupuestos, Screen::Cobros, Screen::Facturas, Screen::Caja, Screen::Gastos, Screen::Bancos]),
        ("Gestión", &[Screen::Almacen, Screen::Tarifas, Screen::Colaboradores, Screen::Informes]),
        ("Sistema", &[Screen::Config, Screen::Modulos]),
    ];
    pub const NAV: [(Screen, &'static str, &'static str); 22] = [
        (Screen::Inicio, "🏠", "Inicio"),
        (Screen::Agenda, "📅", "Agenda"),
        (Screen::Pacientes, "👥", "Pacientes"),
        (Screen::Llamar, "📞", "A quién llamar"),
        (Screen::Presupuestos, "📋", "Presupuestos"),
        (Screen::Cobros, "💳", "Cobros"),
        (Screen::Facturas, "📄", "Facturas"),
        (Screen::Caja, "💰", "Caja"),
        (Screen::Recalls, "🔔", "Recalls"),
        (Screen::Comunicaciones, "💬", "Comunicaciones"),
        (Screen::Listin, "☎", "Listín telefónico"),
        (Screen::Imagenes, "📷", "Imágenes y enlaces"),
        (Screen::Almacen, "📦", "Almacén"),
        (Screen::Laboratorio, "🦷", "Laboratorio"),
        (Screen::Ortodoncia, "😁", "Ortodoncia"),
        (Screen::Gastos, "🧾", "Gastos"),
        (Screen::Bancos, "🏦", "Bancos"),
        (Screen::Tarifas, "🏷", "Tarifas y tratamientos"),
        (Screen::Colaboradores, "👤", "Colaboradores"),
        (Screen::Informes, "📊", "Informes"),
        (Screen::Config, "⚙", "Configuración"),
        (Screen::Modulos, "➕", "Más módulos"),
    ];
    /// El rótulo del menú.
    pub fn label(self) -> &'static str {
        Screen::NAV.iter().find(|n| n.0 == self).map_or("", |n| n.2)
    }

    pub fn from_name(s: &str) -> Option<Screen> {
        let f = fold(s);
        if f.starts_with("pizarra") {
            return Some(Screen::Pizarra);
        }
        Screen::NAV.iter().find(|(_, _, n)| fold(n).starts_with(&f)).map(|x| x.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PatTab {
    Resumen,
    Filiacion,
    Salud,
    Odontograma,
    Periodontograma,
    Imagenes,
    Documentos,
    Historial,
    Presupuestos,
    Cuenta,
    Citas,
}

impl PatTab {
    pub const ALL: [(PatTab, &'static str); 11] = [
        (PatTab::Resumen, "Resumen"),
        (PatTab::Filiacion, "Filiación"),
        (PatTab::Salud, "Salud"),
        (PatTab::Odontograma, "Odontograma"),
        (PatTab::Periodontograma, "Periodontograma"),
        (PatTab::Imagenes, "Imágenes"),
        (PatTab::Documentos, "Documentos"),
        (PatTab::Historial, "Historial"),
        (PatTab::Presupuestos, "Presupuestos"),
        (PatTab::Cuenta, "Cuenta"),
        (PatTab::Citas, "Citas"),
    ];
}

/// Diálogos modales activos.
pub enum Dialog {
    None,
    Appointment(screens::agenda::ApptDraft),
    Payment(screens::cobros::PayDraft),
    NewPatient(Box<Patient>),
    Budget(u32),
    Invoice(u32),
    Confirm {
        text: String,
        action: ConfirmAction,
    },
    /// La llamada que se está haciendo (ver `screens::llamar`).
    Call(Box<screens::llamar::CallDraft>),
}

#[derive(Clone, Debug)]
pub enum ConfirmAction {
    DeleteAppointment(u32),
    DeleteEntry(u32),
    DeleteBudget(u32),
    ResetSample,
    StartEmpty,
}

pub struct Screenshot {
    pub path: PathBuf,
    pub frames: u32,
    /// 0 = pendiente, 1 = pedida, 2 = guardada, 3 = error
    pub state: Arc<AtomicU8>,
}

pub struct App {
    pub db: Db,
    pub today: NaiveDate,
    /// El paciente del fotograma anterior (ver `check_patient`).
    shown_patient: Option<u32>,
    /// Ha cambiado dónde están los datos: hasta volver a abrir el programa no
    /// se trabaja (lo que se apuntara se perdería). Lo que se enseña.
    pub restart: Option<Vec<String>>,
    /// No se pudo guardar al cerrar (el error), y ya se puede cerrar.
    pub unsaved: Option<String>,
    closing: bool,
    /// Se ha pedido cerrar mientras se copiaban imágenes: se cierra al acabar.
    close_after_copy: bool,
    /// Aceptados sin cita, ya calculados (y cuándo).
    no_appt: Option<(std::time::Instant, std::rc::Rc<Vec<crate::sin_cita::NoAppt>>)>,
    /// La familia del paciente abierto y lo que falta para un día, ya calculados.
    pub family: crate::recepcion::Kept<u32, Vec<(u32, String)>>,
    pub missing: crate::recepcion::Kept<(NaiveDate, u32, bool), crate::recepcion::Missing>,
    /// A quién llamar y lo recuperado en el mes, ya calculados.
    to_call: crate::recepcion::Kept<(NaiveDate, bool), Vec<crate::llamar::ToCall>>,
    recovered: crate::recepcion::Kept<NaiveDate, crate::llamar::Recovered>,
    pub calls: screens::llamar::CallsState,
    /// El mensaje para pedir ayuda a Veodar, abierto.
    pub ask: Option<screens::pedir_ayuda::Ask>,
    /// Cuándo se miró si faltaba la segunda copia.
    second: crate::tools::SecondCopy,
    /// Con datos de ejemplo a propósito (capturas y pruebas).
    demo: bool,
    pub screen: Screen,
    pub patient: Option<u32>,
    pub pat_tab: PatTab,
    pub search: String,
    pub dialog: Dialog,
    pub toast: Option<(String, f64, Color32)>,
    /// Ctrl+F: el cursor, al buscador de arriba.
    pub focus_search: bool,
    pub dirty: bool,
    pub persist: bool,
    pub last_save: f64,
    pub save_error: Option<String>,
    /// Cómo van las copias de seguridad de este ordenador (en red, las del servidor).
    pub backup: crate::tools::BackupStatus,
    /// La copia de las imágenes, en otro hilo.
    pub image_copy: crate::copia_imagenes::ImageCopy,
    /// Últimos datos leídos o guardados (para combinar con otros puestos).
    pub base: serde_json::Value,
    /// En red: cómo están los datos en el servidor (lo último recibido o
    /// enviado), registro a registro, para enviar solo lo que cambie.
    pub synced: crate::sync::Snapshot,
    /// En red: para qué perfil son los datos recibidos (si entra otro, se recargan).
    pub loaded_view: Option<crate::vista::View>,
    /// Un solo ordenador: los datos abiertos para guardar (con su diario).
    pub local: Option<crate::local::LocalStore>,
    pub last_poll: f64,
    /// Conexión con el servidor de la clínica (puesto cliente).
    pub remote: Option<crate::server::Remote>,
    /// Sin conexión con el servidor: se muestra la pantalla de reintento.
    pub offline: Option<String>,
    /// Usuario que hizo los cambios sin enviar cuando caducó su sesión: no se
    /// envían con la sesión de otro (están en su bandeja).
    pub unsent_owner: Option<u32>,
    /// Puesto conectado al servidor que aún no tiene los datos: solo conoce la
    /// clínica y sus usuarios hasta que alguien entra (el servidor da los datos
    /// con una sesión).
    pub awaiting_data: bool,
    /// Los servicios del arranque (avisos, WhatsApp, copia diaria…) esperan a
    /// tener los datos.
    pub pending_start: bool,
    pub screenshot: Option<Screenshot>,
    /// Cita de primera visita cuya ficha se está dando de alta (al guardarla,
    /// se le pone a esa cita y a las demás de esa persona).
    pub new_patient_for: Option<u32>,
    pub agenda: screens::agenda::AgendaState,
    pub odg: screens::odontograma::OdgState,
    pub lists: screens::ListsState,
    pub img: screens::imagenes::ImgState,
    pub help: screens::ayuda::Help,
    pub trash: screens::papelera::Trash,
    /// Las imágenes que van y vienen de los demás ordenadores.
    pub share: crate::reparto::Share,
    pub news: crate::novedades::News,
    pub comms: screens::comunicaciones::CommsState,
    pub docs: screens::documentos::DocsState,
    pub stock: screens::almacen::StockState,
    pub gastos: screens::gastos::GastosState,
    pub rx: screens::recetas::RxState,
    pub ia: screens::ia::IaUi,
    pub vf: screens::verifactu::VfUi,
    pub mail_ui: screens::correo::MailUi,
    pub booking: screens::cita_online::BookingUi,
    pub marcha: screens::marcha::MarchaUi,
    pub tasks: screens::tareas::TaskState,
    pub chat: screens::avisos::ChatState,
    pub phone: screens::llamadas::CallState,
    pub wa: screens::whatsapp::WaUi,
    pub login: screens::login::LoginState,
    pub user_id: Option<u32>,
    /// Esta sesión entró con el código de la app del móvil (segundo factor).
    pub second_factor: bool,
    pub last_activity: f64,
    pub docs_mode: u8,
    pub imp: screens::importar::ImportState,
    pub support: screens::soporte::SupportState,
    pub rights: screens::derechos::RightsForm,
    pub jornada: screens::jornada::JornadaState,
    /// Pasarela de SMS de este ordenador y el envío en curso.
    pub sms: crate::sms::SmsSettings,
    /// Tarea que se está midiendo para el piloto, y desde cuándo no hay conexión.
    pub timing: Option<crate::medidas::Timing>,
    pub offline_since: Option<std::time::Instant>,
    /// Medidas que esperan a que estén los datos (tras reconectar).
    pub pending_measures: Vec<(crate::medidas::Kind, u64, String)>,
    /// Registro de accesos a las historias: freno de las consultas y lo que ve Dirección.
    pub history_throttle: crate::accesos::Throttle,
    pub history_view: Option<(u32, crate::accesos::Loaded)>,
    pub sms_job: Option<std::sync::mpsc::Receiver<(u32, Result<(), crate::mail::SendError>)>>,
    pub ortho: screens::ortodoncia::OrthoUi,
    pub rem: screens::remesas::RemState2,
    pub cobros_tab: u8,
    pub tools: screens::herramientas::ToolsState,
    pub bank: screens::bancos::BankUi,
    /// Notas de evolución: el borrador y el dictado en curso.
    pub evo: screens::evolucion::EvoUi,
    /// Sondaje por voz: el dictado, lo interpretado, la grabación y su transcripción en curso.
    pub perio_dictation: String,
    pub perio_parsed: Option<crate::perio_voz::Parsed>,
    pub perio_audio: String,
    pub perio_voice: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    /// Grupo de clínicas (claves de esta clínica y vista del grupo).
    pub grupo: screens::grupo::GroupUi,
    /// Pantalla de este puesto: modo tableta y contraste alto (T-F6-06).
    pub display: theme::Display,
    /// Datáfono y financiación en la cuenta del paciente.
    pub card: screens::datafono::CardUi,
    /// Autorizaciones de la compañía y respuestas de las liquidaciones.
    pub auth_ui: screens::autorizaciones::AuthUi,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, shot: Option<PathBuf>, start: Option<Screen>, patient: Option<u32>, tab: Option<PatTab>) -> Self {
        // con el ajuste de pantalla de este puesto (tableta, contraste)
        let display = theme::load_display();
        if cfg!(test) {
            theme::apply_style(&cc.egui_ctx, display);
        } else {
            theme::apply_display(&cc.egui_ctx, display);
        }
        let live = shot.is_none();
        let mut persist = shot.is_none();
        // un solo ordenador: los datos se bloquean para esta ventana (otra
        // ventana, o el servidor de datos, los abre sin guardar)
        let local_mode = persist && !crate::shared::shared() && !crate::shared::remote_mode();
        let lock = local_mode.then(|| crate::local::lock(&Db::path()));
        // aviso si el servidor tiene otra zona horaria
        let mut clock: Option<String> = None;
        let (mut db, mut err) = match (&lock, persist) {
            (_, false) => (Db::sample(today()), None),
            (Some(Err(_)), true) => Db::load_from(&Db::path(), false),
            _ => Db::load_or_sample(),
        };
        let mut local = None;
        match lock {
            // si no se han podido leer los datos, no se guarda encima de ellos
            Some(Ok(_)) if err.is_some() => persist = false,
            Some(Ok(l)) => match crate::local::LocalStore::new(Db::path(), l, &mut db) {
                Ok(s) => local = Some(s),
                Err(e) => {
                    err = Some(format!("No se pueden guardar los datos: {e}"));
                    persist = false;
                }
            },
            Some(Err(e)) => {
                err = Some(e);
                persist = false;
            }
            None => {}
        }
        if persist && crate::shared::shared() {
            if !Db::path().exists() {
                err = Some(format!("No se encuentra la carpeta compartida {}: se muestran datos de ejemplo sin guardar.", crate::shared::station().data_dir));
                persist = false;
            } else if err.is_some() {
                persist = false;
            }
            db.station = crate::shared::station().number;
        }
        // para combinar con otros puestos en la carpeta compartida
        let mut base = if crate::shared::shared() { serde_json::to_value(&db).unwrap_or_default() } else { serde_json::Value::Null };
        let mut remote = None;
        let mut offline = None;
        let mut awaiting_data = false;
        if persist && crate::shared::remote_mode() {
            let st = crate::shared::station();
            let local = crate::server::is_local(&st.server);
            if local && !crate::server::local_server_running() {
                let _ = crate::server::spawn_local_server();
            }
            // solo acepta el servidor cuya huella apuntó al darse de alta
            let mut r = crate::server::Remote::with_pin(&st.server, &st.key, 0, &st.server_pin);
            // hasta que alguien entre, el puesto no tiene los datos (ni los de este ordenador)
            persist = false;
            match crate::server::connect(&mut r, &crate::shared::machine_name(), if local { 20 } else { 1 }) {
                Ok(info) => {
                    clock = crate::server::clock_warning(info.utc_offset, chrono::Local::now().offset().local_minus_utc());
                    // puesto dado de alta con una versión anterior: apunta ahora la huella,
                    // ya comprobada (el servidor ha demostrado saber la clave de la clínica)
                    if st.server_pin.is_empty() && !r.pinned().is_empty() {
                        let _ = crate::shared::save_station(&crate::shared::Station { server_pin: r.pinned(), ..st.clone() });
                    }
                    db = login_shell(&info, &db.config.current_user, today());
                    db.station = r.station;
                    base = serde_json::Value::Null;
                    awaiting_data = true;
                    err = None;
                }
                Err(e) => offline = Some(e),
            }
            remote = Some(r);
        }
        // copiar los datos de ejemplo como si fueran los de la clínica echaría a las buenas
        crate::tools::set_unopened(live && !persist && remote.is_none());
        let mut app = App {
            db,
            today: today(),
            shown_patient: None,
            restart: None,
            unsaved: None,
            closing: false,
            close_after_copy: false,
            no_appt: None,
            family: Default::default(),
            missing: Default::default(),
            to_call: Default::default(),
            recovered: Default::default(),
            calls: Default::default(),
            ask: None,
            second: Default::default(),
            demo: !live,
            screen: start.unwrap_or(Screen::Inicio),
            patient: patient.or(Some(100)),
            pat_tab: tab.unwrap_or(PatTab::Resumen),
            search: String::new(),
            dialog: Dialog::None,
            toast: None,
            focus_search: false,
            dirty: false,
            persist,
            last_save: 0.0,
            save_error: err,
            backup: crate::tools::BackupStatus::from_dir(&crate::tools::backup_dir()),
            image_copy: Default::default(),
            base,
            synced: crate::sync::Snapshot::default(),
            loaded_view: None,
            local,
            last_poll: 0.0,
            remote,
            offline,
            unsent_owner: None,
            awaiting_data,
            pending_start: false,
            screenshot: shot.map(|path| Screenshot { path, frames: 0, state: Arc::new(AtomicU8::new(0)) }),
            new_patient_for: None,
            agenda: screens::agenda::AgendaState::new(today()),
            odg: screens::odontograma::OdgState::default(),
            lists: screens::ListsState::default(),
            img: screens::imagenes::ImgState::default(),
            help: Default::default(),
            trash: Default::default(),
            share: Default::default(),
            news: Default::default(),
            comms: screens::comunicaciones::CommsState::default(),
            docs: screens::documentos::DocsState::default(),
            stock: screens::almacen::StockState::default(),
            gastos: screens::gastos::GastosState::default(),
            rx: screens::recetas::RxState::default(),
            ia: screens::ia::IaUi::default(),
            vf: screens::verifactu::VfUi::default(),
            mail_ui: screens::correo::MailUi::default(),
            booking: screens::cita_online::BookingUi::default(),
            marcha: screens::marcha::MarchaUi::default(),
            tasks: screens::tareas::TaskState::new(today()),
            chat: screens::avisos::ChatState::default(),
            phone: screens::llamadas::CallState::default(),
            wa: screens::whatsapp::WaUi::new(live),
            login: screens::login::LoginState::default(),
            user_id: None,
            second_factor: false,
            last_activity: 0.0,
            docs_mode: 0,
            imp: screens::importar::ImportState::default(),
            support: Default::default(),
            rights: Default::default(),
            jornada: screens::jornada::JornadaState::new(today()),
            sms: if live { crate::sms::load_settings() } else { Default::default() },
            sms_job: None,
            timing: None,
            offline_since: None,
            pending_measures: vec![],
            history_throttle: Default::default(),
            history_view: None,
            ortho: screens::ortodoncia::OrthoUi::default(),
            rem: screens::remesas::RemState2::default(),
            cobros_tab: 0,
            tools: screens::herramientas::ToolsState::default(),
            bank: screens::bancos::BankUi::default(),
            evo: Default::default(),
            perio_dictation: String::new(),
            perio_parsed: None,
            perio_audio: String::new(),
            perio_voice: None,
            grupo: Default::default(),
            display,
            card: Default::default(),
            auth_ui: Default::default(),
        };
        if let Some(w) = clock {
            app.toast = Some((w, 15.0, crate::theme::WARN));
        }
        // En modo captura se entra directamente como Recepción.
        if app.screenshot.is_some() {
            app.user_id = app.db.users.iter().find(|u| u.profile == crate::users::Profile::Recepcion).map(|u| u.id);
        }
        // el programa ha cambiado de nombre: se avisa de que sus datos siguen ahí
        if crate::brand::migrated() > 0 {
            app.notify(format!("El programa ahora se llama {}: sus datos, ajustes y documentos de {} están en las carpetas con el nombre nuevo.", crate::brand::NAME, crate::brand::OLD_DIR));
        }
        if app.awaiting_data || app.offline.is_some() {
            app.pending_start = true;
        } else {
            app.start_services(&cc.egui_ctx);
        }
        app
    }

    /// El programa se queda abierto de un día para otro: al cambiar el día,
    /// cambia la fecha con la que se factura y se apunta, los filtros que
    /// acababan «hoy» y la agenda pasan al día nuevo, y se hace lo de cada día.
    fn check_day(&mut self) {
        let now = today();
        if now == self.today {
            return;
        }
        let old = std::mem::replace(&mut self.today, now);
        let l = &mut self.lists;
        let j = &mut self.jornada;
        for d in [&mut self.agenda.date, &mut self.agenda.blk_date, &mut self.agenda.blk_to, &mut self.agenda.hol_date, &mut l.report_to, &mut l.report_debt_at, &mut l.pay_to, &mut l.inv_to, &mut j.to, &mut j.fix_day, &mut self.tasks.due] {
            if *d == old {
                *d = now;
            }
        }
        if self.data_ready() && !self.pending_start {
            self.daily();
        }
    }

    /// La segunda copia que faltaba, cuando se conecta el disco (en red, el servidor).
    /// Y la del día, si falló: se vuelve a intentar.
    fn second_copy(&mut self) {
        if !self.persist || self.remote.is_some() || self.pending_start {
            return;
        }
        if self.second.retry() && self.backup.error.is_some() && crate::tools::needs_daily(self.today) {
            self.backup.record(&crate::tools::create_backup(&self.db, "automatica"), crate::model::now());
        }
        if let Some(done) = self.second.poll(&self.db.config.backup_extra, self.today, || Some(self.db.clone())) {
            self.backup.record_second(&done);
            self.tools.extra_info = None;
        }
    }

    /// La copia de las imágenes: cada día y al pedirla (en red, el servidor; en su
    /// ordenador, la ventana solo cuando se pide).
    fn copy_images(&mut self) {
        let asked = self.image_copy.by_user();
        if !self.persist || self.remote.is_some() && !self.image_copy.working() || self.pending_start || !self.data_ready() || self.unopened() {
            return;
        }
        if let Some(done) = self.image_copy.poll(&self.db.config.backup_extra, self.remote.is_some() || crate::shared::shared(), || self.db.images.to_vec()) {
            if asked && let Err(e) = &done {
                self.warn(e.clone());
            }
            self.backup.images_error = done.err();
            self.tools.images_info = None;
        }
    }

    /// Lo de cada día: copia de seguridad, festivos del año que viene, avisos y tareas.
    fn daily(&mut self) {
        // copia de seguridad automática (en red la hace el servidor, con todo;
        // un puesto solo tiene lo que puede ver quien ha entrado)
        if self.persist && self.remote.is_none() && crate::tools::needs_daily(self.today) {
            let done = crate::tools::create_backup(&self.db, "automatica");
            self.backup.record(&done, crate::model::now());
            if let Err(e) = done {
                self.save_error = Some(e);
            }
        }
        if self.db.complete_holidays(self.today) > 0 {
            self.changed();
        }
        let (_, skipped) = self.db.generate_messages(self.today);
        self.db.generate_tasks(self.today);
        self.comms.last_skipped = skipped;
    }

    /// Lo que se hace al tener los datos: lo de cada día y los servicios de la
    /// centralita y de WhatsApp.
    fn start_services(&mut self, ctx: &egui::Context) {
        self.daily();
        // avisos de llamada de la centralita (no en capturas ni pruebas)
        if self.screenshot.is_none() {
            screens::llamadas::start(self, ctx);
            screens::whatsapp::start(self, ctx);
        }
        if self.db.patient(self.patient.unwrap_or(0)).is_none() {
            self.patient = self.db.patients.first().map(|p| p.id);
        }
    }

    /// ¿Están los datos de la clínica? (En red, después de entrar.)
    pub fn data_ready(&self) -> bool {
        !self.awaiting_data && self.offline.is_none()
    }

    /// Abre un diálogo al arrancar (útil para revisar pantallas): cita, cobro, paciente, presupuesto.
    pub fn open_dialog_by_name(&mut self, name: &str) {
        let pid = self.patient.unwrap_or(100);
        self.dialog = match name {
            "cita" => {
                let a = self.db.appointments.iter().find(|a| a.date == self.today && a.state == ApptState::SalaEspera).cloned();
                match a {
                    Some(a) => Dialog::Appointment(screens::agenda::ApptDraft::from(&a)),
                    None => Dialog::Appointment(screens::agenda::ApptDraft::new_at(self, self.today, None, Some(pid))),
                }
            }
            "factura" => match self.db.invoices.first().map(|i| i.id) {
                Some(id) => Dialog::Invoice(id),
                None => Dialog::None,
            },
            "avisos" => {
                let to = self.user_id.and_then(|u| self.db.user(u)).map(|u| u.name.clone()).unwrap_or_default();
                self.db.send_msg("Dra. Ruiz", &to, "Pase el siguiente paciente", None);
                self.db.send_msg("Dr. Navarro", "", "Necesito ayuda en el gabinete 2", Some(101));
                Dialog::None
            }
            "chat" => {
                self.chat.open = true;
                self.chat.to = "Dra. Ruiz".into();
                Dialog::None
            }
            "llamada" => {
                let n = self.db.patient(101).map(|p| p.mobile.clone()).unwrap_or_default();
                screens::llamadas::incoming(self, &format!("+34 {n}"));
                Dialog::None
            }
            // el cuadro del primero de «A quién llamar»
            "a-quien-llamar" => match self.call_list().first() {
                Some(x) => Dialog::Call(Box::new(screens::llamar::CallDraft::new(self, x))),
                None => Dialog::None,
            },
            "llamada-desconocida" => {
                screens::llamadas::incoming(self, "699 000 111");
                Dialog::None
            }
            "wa-pasarela" => {
                screens::config::open(self, screens::config::CfgTab::Whatsapp);
                self.wa.form.provider = crate::whatsapp::Provider::Pasarela;
                self.wa.scroll_here = true;
                Dialog::None
            }
            "wa-agenda" => {
                self.screen = Screen::Agenda;
                let mut d = self.today + chrono::Duration::days(1);
                while !self.db.working_day(d) {
                    d += chrono::Duration::days(1);
                }
                self.agenda.date = d;
                Dialog::None
            }
            "wa-log" => {
                self.screen = Screen::Comunicaciones;
                self.comms.tab = 3;
                Dialog::None
            }
            "tareas" => {
                self.tasks.open = true;
                Dialog::None
            }
            "festivos" => {
                self.agenda.blocks_open = true;
                Dialog::None
            }
            "repetir" => {
                let mut d = screens::agenda::ApptDraft::new_at(self, self.today, None, Some(pid));
                d.repeat = 1;
                Dialog::Appointment(d)
            }
            "cobro" => Dialog::Payment(screens::cobros::PayDraft::new(self, pid)),
            "paciente" => Dialog::NewPatient(Box::new(screens::pacientes::blank_patient(&self.db, self.today))),
            "presupuesto" => match self.db.budgets.iter().find(|b| b.patient_id == pid).map(|b| b.id) {
                Some(id) => Dialog::Budget(id),
                None => Dialog::None,
            },
            _ => Dialog::None,
        };
    }

    pub fn notify(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), 3.5, ACCENT));
    }
    pub fn warn(&mut self, text: impl Into<String>) {
        let text = text.into();
        crate::registro::log_free(crate::registro::Level::Aviso, "aviso", &text, &self.db);
        self.toast = Some((text, 4.5, DANGER));
    }
    pub fn changed(&mut self) {
        self.dirty = true;
        self.no_appt = None;
        self.family.forget();
        self.missing.forget();
        self.to_call.forget();
        self.recovered.forget();
        // una cita movida o anulada se lleva su recordatorio sin enviar; si sigue
        // siendo para mañana, se prepara otro con la hora buena
        if self.db.drop_stale_reminders() > 0 {
            self.db.generate_messages(self.today);
        }
    }

    /// Lo que se ha cambiado en el cuestionario de salud pasa a las alertas y
    /// alergias de la ficha, y se dice si algo se ha quitado de ellas.
    pub fn finish_health(&mut self) {
        let Some(before) = self.lists.health_edit.take() else { return };
        let notes = |db: &Db| db.patient(before.patient_id).map(|p| format!("{} · {}", p.alerts, p.allergies)).unwrap_or_default();
        let old = notes(&self.db);
        if !self.db.health_changed(&before) {
            return;
        }
        let new = notes(&self.db);
        let gone: Vec<&str> = old.split(" · ").filter(|x| !x.trim().is_empty() && !new.contains(*x)).collect();
        self.changed();
        let what = "Los avisos de salud de la ficha del paciente se han puesto al día.";
        self.notify(if gone.is_empty() { what.to_string() } else { format!("{what} Se ha quitado: {}.", gone.join(", ")) });
    }

    /// Al pasar a otro paciente, lo que estaba a medias con el anterior no le
    /// sigue: quién firma y su trazo, el dictado del sondaje, el puente…
    fn check_patient(&mut self) {
        // el cuestionario de salud pasa a la ficha también si se sale de él con
        // el cursor aún en una casilla
        if self.lists.health_edit.is_some() && (self.shown_patient != self.patient || self.screen != Screen::Pacientes || self.pat_tab != PatTab::Salud) {
            self.finish_health();
        }
        let before = std::mem::replace(&mut self.shown_patient, self.patient);
        if before == self.patient || before.is_none() {
            return;
        }
        self.odg.doctor_for = None;
        self.docs.leave();
        // lo escrito para uno no se le manda a otro
        self.comms.free_text.clear();
        self.odg.bridge_start = None;
        self.odg.selected_tooth = None;
        self.odg.until = None;
        self.lists.perio_sel = None;
        self.lists.perio_tooth = None;
        self.perio_dictation.clear();
        self.perio_audio.clear();
        self.perio_parsed = None;
        self.perio_voice = None;
    }

    pub fn open_patient(&mut self, id: u32, tab: PatTab) {
        self.patient = Some(id);
        self.pat_tab = tab;
        self.screen = Screen::Pacientes;
        self.lists.patient_list_open = false;
    }

    /// Aviso de las copias de seguridad para Dirección (en red, las del servidor;
    /// cada puesto con los datos en un servidor no hace las suyas de verdad).
    pub fn backup_warning(&self) -> Option<String> {
        if !self.persist || !self.can(crate::users::Perm::Configuracion) {
            return None;
        }
        let status = match &self.remote {
            Some(r) => r.backup.lock().ok().and_then(|b| b.clone())?,
            None => self.backup.clone(),
        };
        status.warning(crate::model::now()).map(|w| if self.remote.is_some() { format!("Servidor: {w}") } else { w })
    }

    /// En red: si este puesto no tiene cambios pendientes, recoge los de los demás.
    fn poll_shared(&mut self, time: f64) {
        if !self.persist || self.dirty || time - self.last_poll < 3.0 || self.session_missing() {
            return;
        }
        self.last_poll = time;
        if let Some(r) = self.remote.clone() {
            // solo lo que ha cambiado desde la última vez (casi siempre, nada)
            match r.pull(self.db.rev) {
                Ok(d) if d.full || !d.changes.is_empty() || d.rev != self.db.rev => match r.receive(&mut self.db, &mut self.synced, d) {
                    Ok(()) => self.save_error = None,
                    Err(e) => self.remote_error(e),
                },
                Ok(_) => self.save_error = None,
                Err(e) => {
                    self.remote_error(e);
                    // sin conexión: no insistir cada 3 s para no frenar la pantalla
                    self.last_poll = time + 12.0;
                }
            }
            return;
        }
        if !crate::shared::shared() {
            return;
        }
        if let Some((db, v)) = crate::shared::reload_if_changed(&self.db, &Db::path()) {
            self.db = db;
            self.base = v;
        }
    }

    fn autosave(&mut self, time: f64) {
        if !self.persist || !self.dirty || time - self.last_save < 1.5 || self.session_missing() {
            return;
        }
        match self.save_now() {
            Ok(n) => {
                self.dirty = false;
                self.save_error = None;
                if n > 0 {
                    self.notify(format!("Se han combinado cambios de otro puesto ({n} datos tocados a la vez: se mantiene lo de este puesto)."));
                }
                self.last_save = time;
            }
            Err(e) => {
                self.remote_error(e);
                // reintento más espaciado si falla (p. ej. sin conexión)
                self.last_save = time + 8.0;
            }
        }
    }

    /// En red, sin sesión con el servidor (hasta volver a entrar no se guarda ni se recoge nada).
    fn session_missing(&self) -> bool {
        self.remote.as_ref().is_some_and(|r| r.session.is_empty())
    }

    /// Error al hablar con el servidor. Si la sesión ya no vale, se vuelve a la
    /// pantalla de entrada; los cambios pendientes se envían al entrar.
    fn remote_error(&mut self, e: String) {
        if e != crate::server::SESSION_EXPIRED {
            self.pending_measures.push((crate::medidas::Kind::Incidencia, 0, e.clone()));
        }
        crate::registro::log_free(crate::registro::Level::Error, "servidor", &e, &self.db);
        if e == crate::server::SESSION_EXPIRED {
            // lo que este usuario no ha enviado, a su bandeja (no se envía con la sesión de otro)
            let _ = self.keep_unsent();
            if self.dirty {
                self.unsent_owner = self.user_id;
            }
            if let Some(r) = self.remote.as_mut() {
                r.session.clear();
            }
            self.user_id = None;
            self.second_factor = false;
            self.dialog = Dialog::None;
            self.login.pending_code = None;
            self.login.error = e.clone();
        }
        self.save_error = Some(e);
    }

    /// Al cerrar la ventana: se guarda lo pendiente y, con los datos en este
    /// ordenador, el fichero queda completo.
    fn on_close(&mut self) -> Result<(), String> {
        self.finish_health();
        if self.persist && self.dirty {
            match self.save_now() {
                Ok(_) => self.dirty = false,
                // en red, lo que no se envía se queda en la bandeja de este
                // ordenador; si tampoco cabe ahí, no se cierra sin decirlo
                Err(_) if self.remote.is_some() => self.keep_unsent()?,
                Err(e) => return Err(e),
            }
        }
        if let Some(st) = self.local.as_mut() {
            // (si falla, lo apuntado sigue en el diario y se pone al abrir)
            let _ = st.close(&self.db);
        }
        Ok(())
    }

    /// Si se pide cerrar la ventana: se guarda, y si no se puede (disco lleno),
    /// no se cierra sin decirlo.
    fn check_close(&mut self, ctx: &egui::Context) {
        let asked = ctx.input(|i| i.viewport().close_requested());
        if self.closing || !asked && !self.close_after_copy {
            return;
        }
        if screens::imagenes::adding(self) {
            // a medias, la imagen no llegaría a la ficha (la segunda vez que se
            // pide, se cierra: la carpeta puede haber dejado de contestar)
            if !asked {
                return;
            }
            if !self.close_after_copy {
                self.close_after_copy = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.notify("Se están copiando imágenes: el programa se cerrará solo al terminar. Si lo cierra otra vez, no se espera.");
                return;
            }
        } else if !asked {
            self.close_after_copy = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.close_after_copy = false;
        match self.on_close() {
            Ok(()) => self.closing = true,
            Err(e) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.unsaved = Some(e);
            }
        }
    }

    /// Los pacientes con tratamiento aceptado y sin cita. Recorre todas las citas:
    /// se guarda unos segundos, o hasta el siguiente cambio.
    pub fn no_appt(&mut self) -> std::rc::Rc<Vec<crate::sin_cita::NoAppt>> {
        if let Some((t, v)) = &self.no_appt
            && t.elapsed() < std::time::Duration::from_secs(3)
        {
            return v.clone();
        }
        let v = std::rc::Rc::new(self.db.accepted_without_appt(self.today));
        self.no_appt = Some((std::time::Instant::now(), v.clone()));
        v
    }

    /// Lo que falta para las citas de un día (ver `recepcion`). Lo que se debe,
    /// solo a quien ve la economía.
    pub fn day_missing(&mut self, day: NaiveDate) -> std::rc::Rc<crate::recepcion::Missing> {
        let key = (day, self.db.config.current_center, self.can(crate::users::Perm::Economia));
        let db = &self.db;
        self.missing.get(key, |k| db.day_missing(k.0, k.2))
    }

    /// A quién llamar hoy (ver `llamar`). Presupuestos e importes, solo a quien ve
    /// la economía.
    pub fn call_list(&mut self) -> std::rc::Rc<Vec<crate::llamar::ToCall>> {
        let key = (self.today, self.can(crate::users::Perm::Economia));
        let db = &self.db;
        self.to_call.get(key, |k| db.to_call(k.0, k.1))
    }

    /// Lo conseguido con las llamadas desde un día hasta hoy.
    pub fn recovered(&mut self, from: NaiveDate) -> std::rc::Rc<crate::llamar::Recovered> {
        let (db, today) = (&self.db, self.today);
        self.recovered.get(from, |f| db.recovered(*f, today))
    }

    /// «No se han podido guardar los últimos cambios», al cerrar.
    fn unsaved_dialog(&mut self, ctx: &egui::Context) {
        let Some(e) = self.unsaved.clone() else { return };
        let (mut retry, mut quit) = (false, false);
        theme::modal("sin_guardar").show(ctx, |ui| {
            ui.set_width(520.0);
            theme::title(ui, "No se han podido guardar los últimos cambios", "Si cierra ahora, se pierden");
            ui.label(RichText::new(&e).color(DANGER));
            theme::muted(ui, "Compruebe que queda sitio en el disco y que la carpeta de datos está disponible, y vuelva a intentarlo.");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                retry = theme::primary(ui, "Guardar y cerrar").clicked();
                if ui.button("Seguir trabajando").clicked() {
                    self.unsaved = None;
                }
                quit = theme::danger(ui, "Cerrar sin guardarlos").clicked();
            });
        });
        if retry {
            match self.on_close() {
                Ok(()) => quit = true,
                Err(e) => self.unsaved = Some(e),
            }
        }
        if quit {
            self.unsaved = None;
            self.closing = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Antes de que el servidor de datos de este ordenador abra los datos: los
    /// deja guardados y completos y los suelta (esta ventana deja de guardar).
    /// Si no se pueden guardar, no los suelta.
    pub fn release_local(&mut self) -> Result<(), String> {
        if let Some(mut st) = self.local.take() {
            if self.dirty
                && let Err(e) = st.save(&mut self.db)
            {
                self.local = Some(st);
                return Err(e);
            }
            self.dirty = false;
            let _ = st.close(&self.db);
            self.persist = false;
        }
        Ok(())
    }

    /// Vuelve a abrir los datos de este ordenador para guardar, si esta ventana
    /// los tenía (`had`) y los soltó para nada. Si no los tenía es que no se
    /// habían podido abrir: lo que se ve no es suyo y no se guarda encima.
    pub fn reopen_local(&mut self, had: bool) {
        if !had || self.local.is_some() || crate::shared::shared() || crate::shared::remote_mode() {
            return;
        }
        match crate::local::reopen(&Db::path(), &mut self.db) {
            Ok(st) => {
                self.local = Some(st);
                self.persist = true;
            }
            // sin poder guardar no se sigue trabajando
            Err(e) => self.restart = Some(vec![format!("No se han podido volver a abrir los datos: {e}"), "Lo que había hecho hasta ahora está guardado.".into()]),
        }
    }

    /// ¿No se han podido abrir los datos de la clínica? Lo que se ve entonces
    /// son datos de ejemplo, o los de verdad pero sin poder guardar.
    pub fn unopened(&self) -> bool {
        !self.demo && !self.persist && self.local.is_none() && self.remote.is_none()
    }

    /// Pone los datos de una copia de seguridad en lugar de los actuales. Si no
    /// se habían podido abrir, los ficheros que hay se apartan sin borrarlos.
    pub fn restore(&mut self, mut db: Db, from: &str) -> Result<(), String> {
        if self.unopened() {
            if crate::shared::shared() {
                return Err("Los datos de la carpeta compartida no están abiertos: compruebe que se llega a ella y vuelva a abrir el programa.".into());
            }
            let (st, aside) = crate::local::restore_over(&Db::path(), &mut db)?;
            self.local = Some(st);
            self.persist = true;
            self.save_error = None;
            crate::tools::set_unopened(false);
            self.db = db;
            for p in aside {
                self.db.audit("Fichero de datos apartado", &p.display().to_string());
            }
        } else {
            crate::tools::create_backup(&self.db, "antes de restaurar").map_err(|e| format!("no se pudo guardar antes la copia de seguridad ({e})"))?;
            db.next_id = db.next_id.max(self.db.next_id);
            self.db = db;
        }
        // un número que usa algo de la papelera no se vuelve a dar: al recuperarlo
        // acabaría en la ficha de otro paciente
        self.db.next_id = self.db.next_id.max(crate::papelera::highest_id(&Db::path(), crate::model::now()) + 1);
        self.db.audit("Restaurar copia", from);
        self.db.measure(crate::medidas::Kind::Restauracion, 0, 0, true, "");
        self.lists.health_edit = None;
        self.changed();
        self.patient = self.db.patients.first().map(|p| p.id);
        self.user_id = None; // volver a identificarse con los usuarios de la copia
        Ok(())
    }

    /// Una operación de la cadena de facturas (emitir, rectificar, subsanar,
    /// anular): en red la hace el servidor y con carpeta compartida se hace con
    /// el fichero bloqueado, para que dos puestos no saquen el mismo número ni
    /// rompan la cadena de VERI*FACTU. Devuelve el id creado.
    pub fn chain_op(&mut self, op: ChainOp) -> Result<u32, String> {
        let user = self.db.config.current_user.clone();
        let admin = self.can(crate::users::Perm::Configuracion);
        if let Some(r) = self.remote.clone() {
            // con el centro de este puesto (para la caja de los cobros)
            let mut v = op.json();
            v["centro"] = self.db.config.current_center.into();
            let id = r.chain_op(&mut self.db, &mut self.synced, &v)?;
            self.dirty = false;
            return Ok(id);
        }
        if crate::shared::shared() {
            let (_, id) = crate::shared::save_synced_with(&mut self.db, &mut self.base, &Db::path(), |db| op.run(db, &user, admin))?;
            self.dirty = false;
            return id;
        }
        let id = op.run(&mut self.db, &user, admin)?;
        self.changed();
        Ok(id)
    }

    /// Comprueba la contraseña: en el servidor de la clínica o en los datos de este ordenador.
    pub fn check_login(&mut self, id: u32, pin: &str) -> Result<crate::users::LoginStep, String> {
        let Some(r) = self.remote.clone() else { return self.db.login(id, pin) };
        match r.login(id, pin) {
            Ok(crate::server::Entry::Inside(session)) => {
                self.begin_session(id, session)?;
                Ok(crate::users::LoginStep::Done)
            }
            Ok(crate::server::Entry::NeedCode(previous)) => {
                self.login.previous = previous;
                Ok(crate::users::LoginStep::NeedCode)
            }
            Err(e) => {
                self.refresh_users();
                Err(e)
            }
        }
    }

    /// Segundo paso de la entrada: el código de la app del móvil.
    pub fn check_login_code(&mut self, id: u32, code: &str) -> Result<(), String> {
        let Some(r) = self.remote.clone() else { return self.db.login_code(id, code, crate::totp::unix_now()) };
        match r.login_code(id, code, &self.login.previous) {
            Ok(session) => {
                self.login.previous.clear();
                self.begin_session(id, session)
            }
            Err(e) => {
                self.refresh_users();
                Err(e)
            }
        }
    }

    /// Sesión nueva con el servidor: recoge sus datos o, si este puesto tenía
    /// cambios sin enviar (la sesión anterior caducó), los envía y combina.
    fn begin_session(&mut self, id: u32, session: String) -> Result<(), String> {
        let Some(r) = self.remote.as_mut() else { return Err("Sin servidor".into()) };
        r.session = session;
        let r = r.clone();
        let view = self.db.user(id).map(crate::vista::View::of_user).unwrap_or(crate::vista::View::FULL);
        // entra otro usuario: lo que el anterior dejó sin enviar está en su bandeja y
        // no se envía con esta sesión; se recogen los datos de nuevo
        if self.dirty && self.unsent_owner.is_some_and(|o| o != id) {
            self.dirty = false;
            self.loaded_view = None;
        }
        if self.awaiting_data || self.loaded_view.as_ref() != Some(&view) {
            // primera vez, o entra un perfil que ve otras cosas: los datos que le tocan
            if !self.awaiting_data && self.dirty {
                r.push(&mut self.db, &mut self.synced)?;
            }
            let (d, synced) = r.load()?;
            self.db = crate::server::adopt(&self.db, d);
            self.synced = synced;
            self.loaded_view = Some(view);
        } else if self.dirty {
            r.push(&mut self.db, &mut self.synced)?;
        } else {
            // al volver a entrar, solo lo nuevo
            let d = r.pull(self.db.rev)?;
            r.receive(&mut self.db, &mut self.synced, d)?;
        }
        // lo que este mismo usuario dejó sin enviar a este servidor (sin conexión o antes de actualizar)
        let outbox = crate::server::outbox_path(id, &r.pinned());
        let (pending, skipped) = crate::server::replayable(crate::server::load_outbox(&outbox));
        if !pending.is_empty() || skipped > 0 {
            let n = r.push_changes(&mut self.db, &mut self.synced, &pending)?;
            let _ = std::fs::remove_file(&outbox);
            let extra = if skipped > 0 { format!(" {skipped} cambios de usuarios, puestos o configuración no se reenvían: hágalos de nuevo.") } else { String::new() };
            self.notify(format!("Enviados al servidor {n} cambios que habían quedado en este puesto.{extra}"));
        }
        self.dirty = false;
        self.unsent_owner = None;
        self.awaiting_data = false;
        self.persist = true;
        self.save_error = None;
        if let Some(name) = self.db.user(id).map(|u| u.name.clone()) {
            self.db.config.current_user = name;
        }
        Ok(())
    }

    /// Apunta que el usuario consulta una parte de la historia de `pid` (una
    /// vez cada cinco minutos). En red lo apunta el servidor con el usuario de
    /// la sesión; en un solo ordenador, este programa.
    pub fn note_access(&mut self, pid: u32, context: &str) {
        let Some(user) = self.user_id else { return };
        if self.awaiting_data || !self.history_throttle.fresh(user, pid, context) {
            return;
        }
        if let Some(r) = self.remote.clone() {
            let ctx = context.to_string();
            std::thread::spawn(move || {
                let _ = r.note_access(pid, &ctx);
            });
        } else if self.local.is_some() || (self.persist && crate::shared::shared()) {
            // (en la carpeta compartida se apuntan las consultas; las modificaciones,
            // no: ese modo se retira en favor del servidor)
            self.append_history(user, pid, crate::accesos::Action::Consulta, context.to_string());
        }
    }

    /// En un solo ordenador: lo que se acaba de guardar de cada historia.
    fn note_changes(&mut self, touched: std::collections::BTreeMap<u32, std::collections::BTreeSet<String>>) {
        let Some(user) = self.user_id else { return };
        for (pid, parts) in touched {
            self.append_history(user, pid, crate::accesos::Action::Modificacion, parts.into_iter().collect::<Vec<_>>().join(", "));
        }
    }

    fn append_history(&mut self, user: u32, patient: u32, action: crate::accesos::Action, context: String) {
        let name = self.db.user(user).map(|u| u.name.clone()).unwrap_or_default();
        let e = crate::accesos::Entry { at: crate::model::now(), user_id: user, user: name, station: 0, patient, action, context, prev: String::new() };
        if let Err(err) = crate::accesos::append(&crate::accesos::log_file(&Db::path()), e) {
            self.save_error = Some(err);
        }
    }

    /// Dirección: carga el registro de accesos a la historia de `pid`.
    pub fn load_history_log(&mut self, pid: u32) {
        let r = match self.remote.clone() {
            Some(r) => r.history_log(pid),
            None => {
                let f = crate::accesos::log_file(&Db::path());
                let integrity = match crate::accesos::verify(&f) {
                    Ok(n) => format!("Íntegro ({n} entradas)"),
                    Err(e) => e,
                };
                Ok((crate::accesos::read(&f, Some(pid)), integrity))
            }
        };
        self.history_view = Some((pid, r));
    }

    /// Instrumentos del piloto (`medidas`): mide dar cita, cobrar y cerrar la
    /// caja (tiempo y pasos), las caídas de la conexión, y apunta lo pendiente
    /// en cuanto están los datos.
    fn track_pilot(&mut self, ctx: &egui::Context) {
        use crate::medidas::{Kind, Timing};
        let kind = match &self.dialog {
            Dialog::Appointment(d) if d.is_new => Some(Kind::Cita),
            Dialog::Payment(_) => Some(Kind::Cobro),
            Dialog::None if self.screen == Screen::Caja => Some(Kind::CierreCaja),
            _ => None,
        };
        let step = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::PointerButton { pressed: true, .. } | egui::Event::Key { pressed: true, .. })));
        match (&mut self.timing, kind) {
            (Some(t), Some(k)) if t.kind == k => t.steps += step as u32,
            (_, Some(k)) => {
                let mut t = Timing::new(k);
                t.steps = 1;
                self.timing = Some(t);
            }
            (Some(_), None) => self.timing = None,
            (None, None) => {}
        }
        match (self.offline.is_some(), self.offline_since) {
            (true, None) => self.offline_since = Some(std::time::Instant::now()),
            (false, Some(t)) => {
                self.pending_measures.push((Kind::Caida, t.elapsed().as_millis() as u64, String::new()));
                self.offline_since = None;
            }
            _ => {}
        }
        if !self.pending_measures.is_empty() && self.data_ready() && self.user_id.is_some() {
            for (k, ms, note) in std::mem::take(&mut self.pending_measures) {
                self.db.measure(k, ms, 0, true, &note);
            }
            self.changed();
        }
    }

    /// Termina la tarea medida (al guardar la cita, el cobro o el cierre).
    pub fn measure_done(&mut self, kind: crate::medidas::Kind) {
        if let Some(t) = self.timing.take().filter(|t| t.kind == kind) {
            self.db.measure(kind, t.start.elapsed().as_millis() as u64, t.steps, true, "");
            self.changed();
        }
    }

    /// Guarda en la bandeja de este ordenador lo que el puesto no ha podido
    /// enviar al servidor (para no perderlo al cerrar o al actualizar).
    pub fn keep_unsent(&mut self) -> Result<(), String> {
        let (Some(user), Some(pin)) = (self.user_id, self.remote.as_ref().map(|r| r.pinned())) else { return Ok(()) };
        if self.awaiting_data {
            return Ok(());
        }
        let changes = crate::server::unsent(&self.db, &self.synced);
        if !changes.is_empty()
            && let Err(e) = crate::server::save_outbox(&crate::server::outbox_path(user, &pin), &changes)
        {
            let e = format!("No se pudo guardar en este ordenador lo pendiente de enviar: {e}");
            self.save_error = Some(e.clone());
            return Err(e);
        }
        Ok(())
    }

    /// Antes de tener los datos: vuelve a pedir los usuarios (por si alguno ha quedado bloqueado).
    fn refresh_users(&mut self) {
        if !self.awaiting_data {
            return;
        }
        if let Some(info) = self.remote.as_ref().and_then(|r| r.access().ok()) {
            *self.db.users = info.users;
        }
    }

    /// Tras cambiar algo en el servidor (contraseña, código del móvil): envía
    /// los cambios pendientes o recoge los datos nuevos.
    pub fn sync_with_server(&mut self) {
        let Some(r) = self.remote.clone() else { return };
        let res = if self.dirty { self.save_now().map(|_| ()) } else { r.pull(self.db.rev).and_then(|d| r.receive(&mut self.db, &mut self.synced, d)) };
        match res {
            Ok(()) => {
                self.dirty = false;
                self.save_error = None;
            }
            Err(e) => self.remote_error(e),
        }
    }

    /// Contraseña nueva de un usuario. Con `current`, la propia (comprobando la
    /// actual); sin ella, la inicial propia o, para Dirección, la de otro.
    /// `change_at_login`: el usuario tendrá que cambiarla al entrar.
    pub fn set_user_pin(&mut self, id: u32, current: Option<&str>, new: &str, change_at_login: bool) -> Result<(), String> {
        if let Some(r) = self.remote.clone() {
            r.set_pin(id, current, new, change_at_login)?;
            self.sync_with_server();
            return Ok(());
        }
        match current {
            Some(old) => self.db.change_pin(id, old, new)?,
            None => self.db.set_pin(id, new)?,
        }
        if let Some(u) = self.db.users.iter_mut().find(|u| u.id == id) {
            u.must_change = change_at_login;
        }
        self.changed();
        Ok(())
    }

    /// Código de recuperación nuevo para quien ha entrado (Dirección). Solo se
    /// devuelve si ya está guardado: uno sin guardar no valdría.
    pub fn new_recovery_code(&mut self) -> Result<String, String> {
        let id = self.user_id.ok_or("Entre antes con su usuario.")?;
        if let Some(r) = self.remote.clone() {
            let code = r.new_recovery_code()?;
            self.sync_with_server();
            return Ok(code);
        }
        self.save_user_now(id, |db| db.new_recovery_code(id))
    }

    /// Dirección ha olvidado la contraseña: pone otra con su código de
    /// recuperación. Devuelve el código siguiente.
    pub fn recover_password(&mut self, id: u32, code: &str, new: &str) -> Result<String, String> {
        if let Some(r) = self.remote.clone() {
            let next = r.recover(id, code, new);
            self.refresh_users();
            return next;
        }
        self.save_user_now(id, |db| db.recover(id, code, new))
    }

    /// Un cambio en el acceso de un usuario que tiene que quedar en el disco
    /// antes de seguir; si no se puede guardar, el usuario queda como estaba.
    fn save_user_now<T>(&mut self, id: u32, f: impl FnOnce(&mut Db) -> Result<T, String>) -> Result<T, String> {
        if let Some(e) = &self.save_error {
            return Err(format!("Ahora no se puede guardar: {e}"));
        }
        let before = self.db.user(id).cloned();
        let out = f(&mut self.db);
        self.changed();
        if out.is_ok() && self.persist {
            if let Err(e) = self.save_now() {
                if let (Some(u), Some(b)) = (self.db.users.iter_mut().find(|u| u.id == id), before) {
                    *u = b;
                }
                return Err(format!("No se ha podido guardar: {e}"));
            }
            self.dirty = false;
        }
        out
    }

    /// Activa el código del móvil de un usuario (comprobando un código de la app).
    pub fn enable_user_totp(&mut self, id: u32, secret: &str, code: &str) -> Result<(), String> {
        if let Some(r) = self.remote.clone() {
            r.totp_on(id, secret, code)?;
            self.sync_with_server();
            return Ok(());
        }
        self.db.enable_totp(id, secret, code, crate::totp::unix_now())?;
        self.changed();
        Ok(())
    }

    /// Quita el código del móvil de un usuario.
    pub fn disable_user_totp(&mut self, id: u32) -> Result<(), String> {
        if let Some(r) = self.remote.clone() {
            r.totp_off(id)?;
            self.sync_with_server();
            return Ok(());
        }
        let by = self.db.config.current_user.clone();
        self.db.disable_totp(id, &by);
        self.changed();
        Ok(())
    }

    /// Guarda en el servidor, en la carpeta compartida o en este ordenador.
    /// Devuelve cuántos datos coincidieron con cambios de otro puesto.
    pub fn save_now(&mut self) -> Result<usize, String> {
        if let Some(r) = self.remote.clone() {
            // solo lo que ha cambiado (si nada, no se envía nada); si no se puede,
            // a la bandeja de este ordenador, para no perderlo al cerrar
            if let Err(e) = r.push(&mut self.db, &mut self.synced) {
                let _ = self.keep_unsent();
                return Err(e);
            }
            // enviado: lo de la bandeja de este usuario (de esta sesión) ya está en el
            // servidor; la de otros usuarios se queda para cuando entren ellos
            if let Some(user) = self.user_id {
                let _ = std::fs::remove_file(crate::server::outbox_path(user, &r.pinned()));
            }
            return Ok(0);
        }
        // un solo ordenador: solo lo que ha cambiado, en el diario
        if let Some(st) = self.local.as_mut() {
            st.save(&mut self.db)?;
            let touched = std::mem::take(&mut st.touched);
            self.note_changes(touched);
            return Ok(0);
        }
        // sin tenerlos abiertos no se escribe: lo que se ve podrían ser los de ejemplo
        if !crate::shared::shared() || !self.persist {
            return Err(self.save_error.clone().unwrap_or_else(|| "Los datos de este ordenador no están abiertos para guardar.".into()));
        }
        let gone = crate::papelera::changes_since(&self.base, &self.db);
        let saved = crate::shared::save_synced(&mut self.db, &mut self.base, &Db::path())?;
        // (lo que otro ordenador haya conservado sigue en los datos)
        let gone: Vec<_> = gone.into_iter().filter(|c| c.after.is_some() || !c.key.as_deref().is_some_and(|k| crate::papelera::in_db(&self.db, &c.field, k))).collect();
        if let Err(e) = crate::papelera::note(&Db::path(), &gone, &self.db.config.current_user, crate::model::now()) {
            eprintln!("Papelera: {e}");
        }
        match saved {
            crate::shared::Synced::Merged(n) => Ok(n),
            crate::shared::Synced::Saved => Ok(0),
        }
    }

    /// Reintenta la conexión con el servidor.
    pub fn reconnect(&mut self) {
        let Some(mut r) = self.remote.clone() else { return };
        // los datos se recogen de nuevo: lo que no se había enviado, antes a la bandeja
        let _ = self.keep_unsent();
        match crate::server::connect(&mut r, &crate::shared::machine_name(), if crate::server::is_local(&crate::shared::station().server) { 12 } else { 1 }) {
            Ok(info) => {
                // los datos llegan al entrar con un usuario
                self.db = login_shell(&info, &self.db.config.current_user, self.today);
                self.db.station = r.station;
                self.base = serde_json::Value::Null;
                self.synced = crate::sync::Snapshot::default();
                self.loaded_view = None;
                self.remote = Some(r);
                self.awaiting_data = true;
                self.persist = false;
                self.offline = None;
                self.save_error = None;
                self.user_id = None;
                match crate::server::clock_warning(info.utc_offset, chrono::Local::now().offset().local_minus_utc()) {
                    Some(w) => self.toast = Some((w, 15.0, crate::theme::WARN)),
                    None => self.notify("Conectado con el servidor de la clínica."),
                }
            }
            Err(e) => self.offline = Some(e),
        }
    }

    /// El servidor tiene otra huella y quien está en el puesto ha comprobado
    /// que es la que muestra el servidor: se apunta la nueva y se reconecta.
    /// Si la clave también es otra, `old_key` es la que tenía el puesto.
    pub fn trust_server(&mut self, pin: &str, old_key: &str) {
        let Some(old) = self.remote.clone() else { return };
        if !may_trust(&crate::shared::load_station().key, old.key(), old_key) {
            self.warn("La clave anterior no es la que tenía este puesto: no se ha cambiado de servidor.");
            return;
        }
        // el servidor nuevo también tiene que demostrar que sabe la clave de la clínica
        let fresh = crate::server::Remote::new(old.address(), old.key(), 0);
        if let Err(e) = fresh.access() {
            self.offline = Some(e);
            return;
        }
        if fresh.pinned() != pin {
            self.warn("La huella del servidor ha vuelto a cambiar: compruébela otra vez.");
            return;
        }
        // (con la dirección y la clave de ahora: pueden haberse cambiado en «Sin conexión»)
        let st = crate::shared::Station { server: old.address().to_string(), key: old.key().to_string(), server_pin: pin.to_string(), ..crate::shared::station().clone() };
        if let Err(e) = crate::shared::save_station(&st) {
            self.warn(format!("No se pudo guardar el ajuste: {e}"));
            return;
        }
        self.remote = Some(crate::server::Remote::with_pin(old.address(), old.key(), 0, pin));
        self.reconnect();
    }

    /// Otra dirección u otra clave del servidor (vacía, la de ahora), desde la
    /// pantalla «Sin conexión»: se guarda si conecta y es el de siempre.
    pub fn change_server(&mut self, address: &str, key: &str) {
        let Some(old) = self.remote.clone() else { return };
        let (address, key) = (address.trim(), if key.trim().is_empty() { old.key() } else { key.trim() }.to_string());
        self.remote = match old.moved(address, &key) {
            Ok(r) => Some(r),
            Err(e) => {
                self.offline = Some(e);
                return;
            }
        };
        self.reconnect();
        match (&self.offline, &self.remote) {
            // otra huella: la pantalla la enseña y, si coincide, `trust_server`
            (Some(e), _) if e == crate::server::SERVER_CHANGED => {}
            (Some(e), _) => {
                self.offline = Some(format!("En {address}: {e}"));
                self.remote = Some(old);
            }
            (None, Some(r)) => {
                let st = crate::shared::Station { server: address.to_string(), key, server_pin: r.pinned(), number: r.station, ..crate::shared::station().clone() };
                if let Err(e) = crate::shared::save_station(&st) {
                    self.warn(format!("Conectado, pero no se pudo guardar el ajuste: {e}"));
                }
            }
            (None, None) => {}
        }
    }

    /// El servidor de siempre ha aparecido en otra dirección: se sigue allí. Quien
    /// contesta en la red puede mentir, así que si no demuestra ser él, todo queda
    /// como estaba (tampoco se ofrece confiar en otra huella).
    pub fn follow_server(&mut self, address: &str) -> bool {
        let (remote, offline) = (self.remote.clone(), self.offline.clone());
        self.change_server(address, "");
        if self.offline.is_some() {
            (self.remote, self.offline) = (remote, offline);
            return false;
        }
        self.tools.puesto.st.server = address.to_string();
        true
    }

    /// Para las pruebas: conecta este puesto con un servidor (queda en la
    /// pantalla de entrada, sin datos hasta entrar).
    #[cfg(test)]
    pub fn connect_to(&mut self, mut r: crate::server::Remote) -> Result<(), String> {
        let info = crate::server::connect(&mut r, "Puesto de prueba", 1)?;
        self.db = login_shell(&info, "", self.today);
        self.db.station = r.station;
        self.base = serde_json::Value::Null;
        self.synced = crate::sync::Snapshot::default();
        self.loaded_view = None;
        self.remote = Some(r);
        self.awaiting_data = true;
        self.pending_start = true;
        self.persist = false;
        self.user_id = None;
        Ok(())
    }
}

/// ¿Se puede confiar en un servidor con otra huella? Con la clave de siempre
/// (`saved`), sí. Si la clave también es otra, la ha escrito alguien que aún no
/// ha entrado: tiene que saber además la que tenía el puesto.
pub(crate) fn may_trust(saved: &str, now: &str, typed: &str) -> bool {
    let saved = saved.trim();
    !saved.is_empty() && (now.trim() == saved || typed.trim() == saved)
}

/// Operaciones que, con varios puestos, se hacen una tras otra (en el
/// servidor, o con la carpeta compartida bloqueada) para que dos puestos no
/// hagan lo mismo a la vez: la cadena de facturas, y lo que cobra o liquida
/// algo (remesas, liquidaciones a mutuas, conciliación del banco). Ver
/// [`App::chain_op`].
pub enum ChainOp {
    Issue {
        patient: u32,
        entries: Vec<u32>,
        date: chrono::NaiveDate,
    },
    Rectify {
        invoice: u32,
        reason: String,
    },
    Correct {
        invoice: u32,
    },
    Cancel {
        invoice: u32,
        reason: String,
    },
    /// Remesa SEPA con las cuotas domiciliables hasta `until` (las que aún
    /// estén sin remesar al hacerla).
    Remit {
        until: chrono::NaiveDate,
        collection: chrono::NaiveDate,
    },
    Collected {
        remittance: u32,
    },
    Returned {
        remittance: u32,
        item: usize,
        reason: String,
    },
    /// Liquidación a la mutua con los actos aún sin liquidar del periodo.
    Claim {
        tariff: u32,
        from: chrono::NaiveDate,
        to: chrono::NaiveDate,
        date: chrono::NaiveDate,
    },
    /// Conciliación automática del banco. Devuelve cuántos movimientos.
    Reconcile,
    /// Extracto del banco: se añade sin repetir lo que ya hay, también si otro
    /// puesto acaba de importarlo (devuelve cuántos movimientos son nuevos).
    ImportBank {
        account: u32,
        moves: Vec<crate::bank::RawMove>,
    },
    /// Conciliación a mano de un movimiento del banco, si cuadra y nada de lo
    /// elegido está ya conciliado.
    MatchBank {
        bank_move: u32,
        with: crate::bank::Match,
    },
    /// Deshacer la conciliación de un movimiento, y lo que ella cambió.
    UnmatchBank {
        bank_move: u32,
    },
    /// Gasto nuevo con un cargo del banco, conciliado con él (devuelve el gasto).
    BankExpense {
        bank_move: u32,
    },
    /// Reserva de correos pendientes para enviarlos desde este puesto (con la
    /// marca `token`), para que otro no los envíe a la vez. Devuelve cuántos.
    ClaimEmails {
        ids: Vec<u32>,
        token: String,
    },
    /// Cita pedida por internet: se apunta en la agenda (devuelve la cita) o se rechaza.
    Confirm {
        request: u32,
    },
    Reject {
        request: u32,
        why: String,
    },
    /// Cobro en la clínica de una cuota (devuelve el cobro).
    PayInstallment {
        budget: u32,
        index: u32,
        method: String,
    },
    /// Anulación de un cobro equivocado (devuelve la anulación).
    CancelPayment {
        payment: u32,
        reason: String,
    },
    /// Devolución al paciente de dinero que tiene a favor.
    Refund {
        patient: u32,
        amount: f64,
        method: String,
        reason: String,
    },
    /// Fusión de dos fichas del mismo paciente (solo Dirección): todo lo de
    /// `remove`, también lo firmado, pasa a `keep`.
    MergePatients {
        keep: u32,
        remove: u32,
    },
    /// Pasa a la cola los mensajes de las campañas programadas que tocan
    /// ahora (con la hora y los datos del servidor). Devuelve cuántos.
    QueueCampaigns,
    /// Un paso de la entidad (aprobada, denegada, firmada), con la fecha del
    /// servidor (ver `financiacion`).
    FinStep {
        fin: u32,
        to: crate::financiacion::FinState,
        provider_ref: String,
    },
    /// La entidad financiera ha pagado: el cobro y la comisión (importe
    /// recibido en céntimos), con la fecha del servidor.
    FinPaid {
        fin: u32,
        received: i64,
    },
    /// Cancelar una financiación (si ya pagó la entidad, con la devolución). El
    /// plazo para desistir se cuenta con la fecha del servidor.
    FinCancel {
        fin: u32,
        reason: String,
    },
    /// Solicitud de autorización a la compañía del paciente para estos actos
    /// (ver `autorizaciones`): la hace el servidor, para que dos puestos no
    /// pidan lo mismo a la vez.
    AuthRequest {
        patient: u32,
        entries: Vec<u32>,
    },
    /// Pasos de una autorización y de una liquidación (ver `autorizaciones`
    /// e `insurer`): solo por aquí, en el servidor, que apunta quién lo hizo.
    AuthSent {
        req: u32,
        channel: String,
        external_ref: String,
    },
    AuthAnswer {
        req: u32,
        approved: bool,
        number: String,
        denied: Vec<u32>,
        valid_until: Option<chrono::NaiveDate>,
        note: String,
        raw: String,
    },
    AuthCancel {
        req: u32,
        reason: String,
    },
    ClaimSent {
        claim: u32,
        channel: String,
        external_ref: String,
    },
    ClaimAnswer {
        claim: u32,
        rejected: Vec<(u32, String)>,
        raw: String,
    },
    /// Lo que ha pagado la compañía de una liquidación (en céntimos).
    ClaimPaid {
        claim: u32,
        amount: i64,
    },
    ClaimCancel {
        claim: u32,
        reason: String,
    },
    /// Pedidos a proveedores (ver `compras`): proponer (devuelve el primero,
    /// o 0), confirmar, aprobar, enviado, recibir (línea, cantidad, lote,
    /// caducidad), cerrar con lo recibido y cancelar.
    ProposeOrders,
    SubmitOrder {
        order: u32,
    },
    ApproveOrder {
        order: u32,
    },
    OrderSent {
        order: u32,
        channel: String,
    },
    ReceiveOrder {
        order: u32,
        lines: Vec<(usize, f64, String, String)>,
    },
    CloseOrder {
        order: u32,
    },
    CancelOrder {
        order: u32,
    },
    /// Conciliar el ingreso de la entidad con la financiación.
    FinMatchBank {
        fin: u32,
        bank_move: u32,
    },
}

impl ChainOp {
    /// Hace la operación con los datos al día. `admin`: la hace Dirección.
    pub(crate) fn run(&self, db: &mut Db, user: &str, admin: bool) -> Result<u32, String> {
        match self {
            ChainOp::Issue { patient, entries, date } => db.issue_invoice(*patient, entries, *date),
            ChainOp::Rectify { invoice, reason } => db.rectify_invoice(*invoice, reason),
            ChainOp::Correct { invoice } => crate::verifactu::create_correction(db, *invoice, user),
            ChainOp::Cancel { invoice, reason } => crate::verifactu::create_cancellation(db, *invoice, reason, user),
            ChainOp::Remit { until, collection } => {
                let due = db.due_installments(*until);
                if due.is_empty() {
                    return Err("No quedan cuotas que remesar: puede que otro puesto acabe de generar la remesa.".into());
                }
                db.create_remittance(&due, *collection)
            }
            ChainOp::Collected { remittance } => db.remittance_collected(*remittance).map(|_| *remittance),
            ChainOp::Returned { remittance, item, reason } => db.remittance_returned(*remittance, *item, reason).map(|_| *remittance),
            ChainOp::Claim { tariff, from, to, date } => {
                let id = db.create_claim(*tariff, *from, *to, *date).ok_or("No hay actos pendientes de liquidar en el periodo: puede que otro puesto acabe de liquidarlos.")?;
                let num = db.claims.iter().find(|c| c.id == id).map(|c| c.number.clone()).unwrap_or_default();
                let tname = db.tariff_name(*tariff);
                db.audit("Liquidación a mutua", &format!("{num} · {tname}"));
                Ok(id)
            }
            ChainOp::Reconcile => Ok(db.auto_reconcile() as u32),
            ChainOp::ImportBank { account, moves } => db.import_bank_moves(*account, moves),
            ChainOp::MatchBank { bank_move, with } => db.match_bank_move(*bank_move, with.clone()),
            ChainOp::UnmatchBank { bank_move } => db.unmatch_bank_move(*bank_move),
            ChainOp::BankExpense { bank_move } => db.expense_for_move(*bank_move),
            ChainOp::ClaimEmails { ids, token } => Ok(db.claim_emails(ids, token, crate::model::now())),
            ChainOp::QueueCampaigns => Ok(db.campaign_tick(crate::model::now()) as u32),
            // la fecha es la de quien lo hace (el servidor, en red), nunca la que diga el puesto
            ChainOp::FinStep { fin, to, provider_ref } => db.fin_step(*fin, *to, provider_ref, crate::model::today(), crate::model::now()).map(|_| *fin),
            ChainOp::FinPaid { fin, received } => db.fin_paid(*fin, crate::model::today(), crate::cents::Cents(*received), crate::model::now()),
            ChainOp::FinCancel { fin, reason } => db.fin_cancel(*fin, reason, crate::model::today(), crate::model::now()).map(|_| *fin),
            ChainOp::FinMatchBank { fin, bank_move } => db.fin_match_bank(*fin, *bank_move).map(|_| *fin),
            ChainOp::AuthRequest { patient, entries } => db.auth_new(*patient, entries, crate::model::now()),
            ChainOp::AuthSent { req, channel, external_ref } => db.auth_sent(*req, channel, external_ref, crate::model::now()).map(|_| *req),
            ChainOp::AuthAnswer { req, approved, number, denied, valid_until, note, raw } => db.auth_answer(*req, *approved, number, denied, *valid_until, note, raw, crate::model::now()).map(|_| *req),
            ChainOp::AuthCancel { req, reason } => db.auth_cancel(*req, reason, crate::model::now()).map(|_| *req),
            ChainOp::ClaimSent { claim, channel, external_ref } => db.claim_sent(*claim, channel, external_ref, crate::model::now()).map(|_| *claim),
            ChainOp::ClaimAnswer { claim, rejected, raw } => db.claim_answer(*claim, rejected, raw, crate::model::now()).map(|_| *claim),
            ChainOp::ClaimPaid { claim, amount } => {
                let c = db.claims.iter().find(|c| c.id == *claim).cloned().ok_or("La liquidación ya no existe.")?;
                if c.cancelled.is_some() {
                    return Err("Esa liquidación está anulada.".into());
                }
                let eur = crate::cents::Cents(*amount).eur();
                if eur <= 0.0 || eur > c.pending() + 0.005 {
                    return Err(format!("El cobro tiene que estar entre 0 y lo pendiente ({}).", crate::model::money(c.pending())));
                }
                db.claim_paid(*claim, eur, crate::model::today());
                db.audit("Cobro de mutua", &format!("{} · {}", c.number, crate::model::money(eur)));
                Ok(*claim)
            }
            ChainOp::ClaimCancel { claim, reason } => db.cancel_claim(*claim, reason, crate::model::today()).map(|_| *claim),
            ChainOp::ProposeOrders => Ok(db.propose_orders().first().copied().unwrap_or(0)),
            ChainOp::SubmitOrder { order } => db.order_submit(*order, crate::model::now()).map(|_| *order),
            ChainOp::ApproveOrder { order } => db.order_approve(*order, crate::model::now()).map(|_| *order),
            ChainOp::OrderSent { order, channel } => db.order_sent(*order, channel, crate::model::now()).map(|_| *order),
            ChainOp::ReceiveOrder { order, lines } => db.order_receive(*order, lines, crate::model::now()).map(|_| *order),
            ChainOp::CloseOrder { order } => db.order_close(*order, crate::model::now()).map(|_| *order),
            ChainOp::CancelOrder { order } => db.order_cancel(*order).map(|_| *order),
            ChainOp::Confirm { request } => db.booking_confirm(*request),
            ChainOp::Reject { request, why } => db.booking_reject(*request, why).map(|_| *request),
            ChainOp::PayInstallment { budget, index, method } => db.pay_installment(*budget, *index, method),
            ChainOp::CancelPayment { payment, reason } => db.cancel_payment(*payment, reason, admin),
            ChainOp::Refund { patient, amount, method, reason } => db.refund(*patient, *amount, method, reason),
            ChainOp::MergePatients { keep, remove } => {
                if !admin {
                    return Err("Solo Dirección puede fusionar pacientes.".into());
                }
                db.merge_patients(*keep, *remove).map(|_| *keep)
            }
        }
    }

    pub(crate) fn json(&self) -> serde_json::Value {
        use serde_json::json;
        match self {
            ChainOp::Issue { patient, entries, date } => json!({ "accion": "emitir", "paciente": patient, "tratamientos": entries, "fecha": date }),
            ChainOp::Rectify { invoice, reason } => json!({ "accion": "rectificar", "factura": invoice, "motivo": reason }),
            ChainOp::Correct { invoice } => json!({ "accion": "subsanar", "factura": invoice }),
            ChainOp::Cancel { invoice, reason } => json!({ "accion": "anular", "factura": invoice, "motivo": reason }),
            ChainOp::Remit { until, collection } => json!({ "accion": "remesa", "hasta": until, "cargo": collection }),
            ChainOp::Collected { remittance } => json!({ "accion": "remesa_cobrada", "remesa": remittance }),
            ChainOp::Returned { remittance, item, reason } => json!({ "accion": "recibo_devuelto", "remesa": remittance, "recibo": item, "motivo": reason }),
            ChainOp::Claim { tariff, from, to, date } => json!({ "accion": "liquidacion", "tarifa": tariff, "desde": from, "hasta": to, "fecha": date }),
            ChainOp::Reconcile => json!({ "accion": "conciliar" }),
            ChainOp::ImportBank { account, moves } => json!({
                "accion": "importar_extracto",
                "cuenta": account,
                "movimientos": moves.iter().map(|m| json!({ "fecha": m.date, "centimos": (m.amount * 100.0).round() as i64, "concepto": m.concept, "referencia": m.reference })).collect::<Vec<_>>(),
            }),
            ChainOp::MatchBank { bank_move, with } => json!({ "accion": "conciliar_movimiento", "movimiento": bank_move, "con": with }),
            ChainOp::UnmatchBank { bank_move } => json!({ "accion": "deshacer_conciliacion", "movimiento": bank_move }),
            ChainOp::BankExpense { bank_move } => json!({ "accion": "gasto_del_cargo", "movimiento": bank_move }),
            ChainOp::ClaimEmails { ids, token } => json!({ "accion": "reservar_correos", "mensajes": ids, "marca": token }),
            ChainOp::QueueCampaigns => json!({ "accion": "campanas" }),
            ChainOp::FinStep { fin, to, provider_ref } => json!({ "accion": "financiacion_paso", "financiacion": fin, "estado": to, "referencia": provider_ref }),
            ChainOp::FinPaid { fin, received } => json!({ "accion": "financiacion_pagada", "financiacion": fin, "recibido": received }),
            ChainOp::FinCancel { fin, reason } => json!({ "accion": "financiacion_cancelada", "financiacion": fin, "motivo": reason }),
            ChainOp::FinMatchBank { fin, bank_move } => json!({ "accion": "financiacion_banco", "financiacion": fin, "movimiento": bank_move }),
            ChainOp::AuthRequest { patient, entries } => json!({ "accion": "autorizacion", "paciente": patient, "actos": entries }),
            ChainOp::AuthSent { req, channel, external_ref } => json!({ "accion": "autorizacion_enviada", "solicitud": req, "canal": channel, "referencia": external_ref }),
            ChainOp::AuthAnswer { req, approved, number, denied, valid_until, note, raw } => {
                json!({ "accion": "autorizacion_respuesta", "solicitud": req, "aprobada": approved, "numero": number, "denegados": denied, "valida_hasta": valid_until, "nota": note, "texto": raw })
            }
            ChainOp::AuthCancel { req, reason } => json!({ "accion": "autorizacion_anulada", "solicitud": req, "motivo": reason }),
            ChainOp::ClaimSent { claim, channel, external_ref } => json!({ "accion": "liquidacion_enviada", "liquidacion": claim, "canal": channel, "referencia": external_ref }),
            ChainOp::ClaimAnswer { claim, rejected, raw } => json!({ "accion": "liquidacion_respuesta", "liquidacion": claim, "rechazos": rejected, "texto": raw }),
            ChainOp::ClaimPaid { claim, amount } => json!({ "accion": "liquidacion_cobrada", "liquidacion": claim, "importe": amount }),
            ChainOp::ClaimCancel { claim, reason } => json!({ "accion": "liquidacion_anulada", "liquidacion": claim, "motivo": reason }),
            ChainOp::ProposeOrders => json!({ "accion": "pedidos_proponer" }),
            ChainOp::SubmitOrder { order } => json!({ "accion": "pedido_confirmar", "pedido": order }),
            ChainOp::ApproveOrder { order } => json!({ "accion": "pedido_aprobar", "pedido": order }),
            ChainOp::OrderSent { order, channel } => json!({ "accion": "pedido_enviado", "pedido": order, "canal": channel }),
            ChainOp::ReceiveOrder { order, lines } => json!({ "accion": "pedido_recibir", "pedido": order, "lineas": lines }),
            ChainOp::CloseOrder { order } => json!({ "accion": "pedido_cerrar", "pedido": order }),
            ChainOp::CancelOrder { order } => json!({ "accion": "pedido_cancelar", "pedido": order }),
            ChainOp::Confirm { request } => json!({ "accion": "confirmar_cita", "solicitud": request }),
            ChainOp::Reject { request, why } => json!({ "accion": "rechazar_cita", "solicitud": request, "motivo": why }),
            ChainOp::PayInstallment { budget, index, method } => json!({ "accion": "cobrar_cuota", "presupuesto": budget, "cuota": index, "forma": method }),
            ChainOp::CancelPayment { payment, reason } => json!({ "accion": "anular_cobro", "cobro": payment, "motivo": reason }),
            ChainOp::Refund { patient, amount, method, reason } => json!({ "accion": "devolver", "paciente": patient, "importe": amount, "forma": method, "motivo": reason }),
            ChainOp::MergePatients { keep, remove } => json!({ "accion": "fusionar", "conservar": keep, "eliminar": remove }),
        }
    }

    /// La misma operación a partir de lo que manda un puesto al servidor.
    pub(crate) fn from_json(v: &serde_json::Value) -> Result<ChainOp, String> {
        let num = |k: &str| v[k].as_u64().map(|n| n as u32).ok_or_else(|| format!("Falta «{k}»."));
        let date = |k: &str| v[k].as_str().and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()).ok_or_else(|| format!("Falta «{k}»."));
        let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        Ok(match v["accion"].as_str().unwrap_or_default() {
            "emitir" => ChainOp::Issue {
                patient: num("paciente")?,
                entries: v["tratamientos"].as_array().ok_or("Faltan los tratamientos.")?.iter().map(|x| x.as_u64().map(|n| n as u32).ok_or("Tratamiento no válido.")).collect::<Result<_, _>>()?,
                date: date("fecha").unwrap_or_else(|_| crate::model::today()),
            },
            "rectificar" => ChainOp::Rectify { invoice: num("factura")?, reason: text("motivo") },
            "subsanar" => ChainOp::Correct { invoice: num("factura")? },
            "anular" => ChainOp::Cancel { invoice: num("factura")?, reason: text("motivo") },
            "remesa" => ChainOp::Remit { until: date("hasta")?, collection: date("cargo")? },
            "remesa_cobrada" => ChainOp::Collected { remittance: num("remesa")? },
            "recibo_devuelto" => ChainOp::Returned { remittance: num("remesa")?, item: num("recibo")? as usize, reason: text("motivo") },
            "liquidacion" => ChainOp::Claim { tariff: num("tarifa")?, from: date("desde")?, to: date("hasta")?, date: date("fecha")? },
            "conciliar" => ChainOp::Reconcile,
            "importar_extracto" => ChainOp::ImportBank { account: num("cuenta")?, moves: bank_moves_json(&v["movimientos"])? },
            "conciliar_movimiento" => ChainOp::MatchBank { bank_move: num("movimiento")?, with: bank_match_json(&v["con"])? },
            "deshacer_conciliacion" => ChainOp::UnmatchBank { bank_move: num("movimiento")? },
            "gasto_del_cargo" => ChainOp::BankExpense { bank_move: num("movimiento")? },
            "reservar_correos" => {
                let ids = v["mensajes"].as_array().ok_or("Faltan los mensajes.")?;
                if ids.len() > 10_000 {
                    return Err("Demasiados mensajes de una vez.".into());
                }
                let token = text("marca");
                if token.is_empty() || token.len() > 64 {
                    return Err("Falta la marca del envío.".into());
                }
                ChainOp::ClaimEmails { ids: ids.iter().map(|x| x.as_u64().map(|n| n as u32).ok_or("Mensaje no válido.")).collect::<Result<_, _>>()?, token }
            }
            "confirmar_cita" => ChainOp::Confirm { request: num("solicitud")? },
            "rechazar_cita" => ChainOp::Reject { request: num("solicitud")?, why: text("motivo") },
            "cobrar_cuota" => ChainOp::PayInstallment { budget: num("presupuesto")?, index: num("cuota")?, method: pay_method(&text("forma"))? },
            "anular_cobro" => ChainOp::CancelPayment { payment: num("cobro")?, reason: text("motivo") },
            "devolver" => ChainOp::Refund { patient: num("paciente")?, amount: v["importe"].as_f64().filter(|a| a.is_finite()).ok_or("Falta «importe».")?, method: pay_method(&text("forma"))?, reason: text("motivo") },
            "fusionar" => ChainOp::MergePatients { keep: num("conservar")?, remove: num("eliminar")? },
            "campanas" => ChainOp::QueueCampaigns,
            "financiacion_paso" => ChainOp::FinStep { fin: num("financiacion")?, to: serde_json::from_value(v["estado"].clone()).map_err(|_| "Estado no válido.")?, provider_ref: text("referencia") },
            "financiacion_pagada" => ChainOp::FinPaid { fin: num("financiacion")?, received: v["recibido"].as_i64().ok_or("Falta «recibido».")? },
            "financiacion_cancelada" => ChainOp::FinCancel { fin: num("financiacion")?, reason: text("motivo") },
            "financiacion_banco" => ChainOp::FinMatchBank { fin: num("financiacion")?, bank_move: num("movimiento")? },
            "autorizacion_enviada" => ChainOp::AuthSent { req: num("solicitud")?, channel: text("canal"), external_ref: text("referencia") },
            "autorizacion_respuesta" => {
                let denied = v["denegados"].as_array().map(|a| a.iter().take(500).filter_map(|x| x.as_u64().map(|n| n as u32)).collect()).unwrap_or_default();
                let valid_until = v["valida_hasta"].as_str().and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
                ChainOp::AuthAnswer {
                    req: num("solicitud")?,
                    approved: v["aprobada"].as_bool().unwrap_or(false),
                    number: text("numero"),
                    denied,
                    valid_until,
                    note: text("nota"),
                    raw: text("texto").chars().take(crate::autorizaciones::RAW_MAX).collect(),
                }
            }
            "autorizacion_anulada" => ChainOp::AuthCancel { req: num("solicitud")?, reason: text("motivo") },
            "liquidacion_enviada" => ChainOp::ClaimSent { claim: num("liquidacion")?, channel: text("canal"), external_ref: text("referencia") },
            "liquidacion_respuesta" => {
                let rejected = v["rechazos"].as_array().map(|a| a.iter().take(500).filter_map(|x| Some((x[0].as_u64()? as u32, x[1].as_str()?.to_string()))).collect()).unwrap_or_default();
                ChainOp::ClaimAnswer { claim: num("liquidacion")?, rejected, raw: text("texto").chars().take(crate::autorizaciones::RAW_MAX).collect() }
            }
            "liquidacion_cobrada" => ChainOp::ClaimPaid { claim: num("liquidacion")?, amount: v["importe"].as_i64().ok_or("Falta «importe».")? },
            "liquidacion_anulada" => ChainOp::ClaimCancel { claim: num("liquidacion")?, reason: text("motivo") },
            "pedidos_proponer" => ChainOp::ProposeOrders,
            "pedido_confirmar" => ChainOp::SubmitOrder { order: num("pedido")? },
            "pedido_aprobar" => ChainOp::ApproveOrder { order: num("pedido")? },
            "pedido_enviado" => ChainOp::OrderSent { order: num("pedido")?, channel: text("canal") },
            "pedido_recibir" => {
                let list = v["lineas"].as_array().ok_or("Faltan las líneas.")?;
                if list.len() > 500 {
                    return Err("Demasiadas líneas.".into());
                }
                let lines = list
                    .iter()
                    .map(|x| {
                        let s = |i: usize| x[i].as_str().unwrap_or_default().chars().take(60).collect::<String>();
                        Some((x[0].as_u64()? as usize, x[1].as_f64().filter(|q| q.is_finite())?, s(2), s(3)))
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or("Línea no válida.")?;
                ChainOp::ReceiveOrder { order: num("pedido")?, lines }
            }
            "pedido_cerrar" => ChainOp::CloseOrder { order: num("pedido")? },
            "pedido_cancelar" => ChainOp::CancelOrder { order: num("pedido")? },
            "autorizacion" => {
                let list = v["actos"].as_array().ok_or("Faltan los actos.")?;
                if list.len() > 200 {
                    return Err("Demasiados actos en una solicitud.".into());
                }
                ChainOp::AuthRequest { patient: num("paciente")?, entries: list.iter().map(|x| x.as_u64().map(|n| n as u32).ok_or("Acto no válido.")).collect::<Result<_, _>>()? }
            }
            _ => return Err("Acción no válida.".into()),
        })
    }

    /// Registro de un centro sobre el que actúa (para un usuario de unos
    /// centros, tiene que ser de uno de ellos).
    pub(crate) fn center_record(&self) -> Option<(&'static str, u32)> {
        match self {
            ChainOp::Confirm { request } | ChainOp::Reject { request, .. } => Some(("booking_requests", *request)),
            ChainOp::CancelPayment { payment, .. } => Some(("payments", *payment)),
            _ => None,
        }
    }

    /// Quién puede hacerla (con qué permiso; ninguno = todos), y qué datos usa
    /// (los que el servidor le prepara).
    pub(crate) fn needs(&self) -> (Option<crate::users::Perm>, &'static [&'static str]) {
        use crate::users::Perm::*;
        const CHAIN: &[&str] = &["invoices", "vf_records", "entries", "patients", "config", "verifactu", "next_id"];
        const REMIT: &[&str] = &["remittances", "budgets", "patients", "payments", "cash", "config", "audit_log", "next_id"];
        const CLAIM: &[&str] = &["claims", "entries", "patients", "tariffs", "auths", "config", "audit_log", "next_id"];
        const BANK: &[&str] = &["bank_moves", "bank_accounts", "expenses", "remittances", "budgets", "patients", "payments", "cash", "config", "audit_log", "next_id"];
        const MESSAGES: &[&str] = &["messages"];
        // lo que mira al pasar los mensajes a la cola y lo que lleva el texto
        const CAMPAIGNS: &[&str] = &["campaigns", "patients", "appointments", "messages", "collaborators", "config", "next_id"];
        // autorizaciones: los actos, la compañía y lo que ya está pedido o liquidado
        const AUTH: &[&str] = &["auth_requests", "entries", "patients", "tariffs", "claims", "auths", "config", "audit_log", "next_id"];
        // pedidos: el almacén, los proveedores y el gasto
        const ORDERS: &[&str] = &["orders", "products", "suppliers", "stock_moves", "expenses", "config", "audit_log", "next_id"];
        // financiación: el cobro, la comisión, la devolución y el banco
        const FIN: &[&str] = &["financings", "payments", "expenses", "bank_moves", "bank_accounts", "patients", "budgets", "cash", "config", "audit_log", "next_id"];
        const BOOKING: &[&str] = &["booking_requests", "appointments", "boxes", "blocks", "holidays", "booking", "appt_links", "next_id"];
        // el saldo del paciente sale de sus tratamientos y sus cobros
        const PAY: &[&str] = &["payments", "budgets", "remittances", "entries", "patients", "cash", "config", "audit_log", "next_id"];
        const MERGE: &[&str] = &[
            "patients",
            "entries",
            "budgets",
            "payments",
            "recalls",
            "waitlist",
            "invoices",
            "perio",
            "images",
            "messages",
            "documents",
            "lab_works",
            "prescriptions",
            "ortho",
            "health",
            "ia_reports",
            "whatsapp",
            "rx_links",
            "appointments",
            "stock_moves",
            "tasks",
            "chat",
            "booking_requests",
            "remittances",
            "claims",
            "slot_offers",
            "calls",
            "imports",
            "rights_requests",
            "pay_requests",
            "evo_notes",
            "alert_acks",
            "sterile_packs",
            "surveys",
            "portal_access",
            "campaigns",
            "card_txs",
            "financings",
            "auth_requests",
            "config",
            "audit_log",
        ];
        match self {
            ChainOp::Issue { .. } | ChainOp::Rectify { .. } | ChainOp::Correct { .. } | ChainOp::Cancel { .. } => (Some(Facturacion), CHAIN),
            ChainOp::Remit { .. } | ChainOp::Collected { .. } | ChainOp::Returned { .. } => (Some(Economia), REMIT),
            ChainOp::Claim { .. } => (Some(Facturacion), CLAIM),
            ChainOp::Reconcile | ChainOp::ImportBank { .. } | ChainOp::MatchBank { .. } | ChainOp::UnmatchBank { .. } | ChainOp::BankExpense { .. } => (Some(Gastos), BANK),
            ChainOp::Confirm { .. } | ChainOp::Reject { .. } => (None, BOOKING),
            // como generar los mensajes del día: cualquier usuario
            ChainOp::ClaimEmails { .. } => (None, MESSAGES),
            // como generar los mensajes del día; las reglas son las de la campaña
            ChainOp::QueueCampaigns => (None, CAMPAIGNS),
            // cobrar, sacar dinero y el banco, cada uno con su permiso
            ChainOp::FinStep { .. } | ChainOp::FinPaid { .. } => (Some(Economia), FIN),
            ChainOp::FinCancel { .. } => (Some(Caja), FIN),
            ChainOp::FinMatchBank { .. } => (Some(Gastos), FIN),
            ChainOp::AuthRequest { .. } | ChainOp::AuthSent { .. } | ChainOp::AuthAnswer { .. } | ChainOp::AuthCancel { .. } | ChainOp::ClaimSent { .. } | ChainOp::ClaimAnswer { .. } | ChainOp::ClaimPaid { .. } | ChainOp::ClaimCancel { .. } => {
                (Some(Facturacion), AUTH)
            }
            // aprobar un pedido es gastar: quien lleva los gastos
            ChainOp::ApproveOrder { .. } => (Some(Gastos), ORDERS),
            ChainOp::ProposeOrders | ChainOp::SubmitOrder { .. } | ChainOp::OrderSent { .. } | ChainOp::ReceiveOrder { .. } | ChainOp::CloseOrder { .. } | ChainOp::CancelOrder { .. } => (Some(Almacen), ORDERS),
            ChainOp::PayInstallment { .. } => (Some(Economia), PAY),
            // sacar dinero (o quitar un cobro) es cosa de quien lleva la caja
            ChainOp::CancelPayment { .. } | ChainOp::Refund { .. } => (Some(Caja), PAY),
            // Dirección (se comprueba al hacerla); todo lo que puede ser de un paciente
            ChainOp::MergePatients { .. } => (Some(Configuracion), MERGE),
        }
    }
}

/// Más movimientos que esto no trae un extracto: se importa por partes.
const MAX_BANK_MOVES: usize = 50_000;

/// Movimientos de un extracto que manda un puesto (acotados).
fn bank_moves_json(v: &serde_json::Value) -> Result<Vec<crate::bank::RawMove>, String> {
    let list = v.as_array().ok_or("Faltan los movimientos del extracto.")?;
    if list.len() > MAX_BANK_MOVES {
        return Err(format!("El extracto trae más de {MAX_BANK_MOVES} movimientos: impórtelo por partes."));
    }
    list.iter()
        .map(|m| {
            let date = m["fecha"].as_str().and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()).ok_or("Un movimiento no tiene una fecha válida.")?;
            let cents = m["centimos"].as_i64().filter(|c| c.abs() < 1_000_000_000_000).ok_or("Un movimiento no tiene un importe válido.")?;
            let text = |k: &str| m[k].as_str().unwrap_or_default().chars().take(500).collect::<String>();
            Ok(crate::bank::RawMove { date, amount: cents as f64 / 100.0, concept: text("concepto"), reference: text("referencia") })
        })
        .collect()
}

/// Con qué se concilia un movimiento, según lo manda un puesto (acotado).
fn bank_match_json(v: &serde_json::Value) -> Result<crate::bank::Match, String> {
    let m: crate::bank::Match = serde_json::from_value(v.clone()).map_err(|_| "Falta con qué se concilia el movimiento.")?;
    if let crate::bank::Match::Payments(p) = &m
        && p.len() > 5_000
    {
        return Err("Demasiados cobros en una conciliación.".into());
    }
    Ok(m)
}

/// Forma de pago de las que hay (las que llegan de un puesto se comprueban).
fn pay_method(m: &str) -> Result<String, String> {
    crate::model::PAY_METHODS.iter().find(|x| **x == m).map(|x| x.to_string()).ok_or_else(|| format!("Forma de pago no válida: «{m}»."))
}

/// Datos de un puesto conectado a un servidor antes de entrar: solo el nombre
/// de la clínica y sus usuarios (sin contraseñas), sin pacientes ni nada más.
pub fn login_shell(info: &crate::server::AccessInfo, last_user: &str, today: chrono::NaiveDate) -> Db {
    let mut db = Db::sample(today);
    let _ = db.start_empty();
    *db.users = info.users.clone();
    db.config.name = info.clinic.clone();
    db.config.current_user = last_user.to_string();
    db
}

impl App {
    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.screenshot else { return };
        s.frames += 1;
        ctx.request_repaint();
        let st = s.state.load(Ordering::SeqCst);
        if st == 0 && s.frames >= 120 {
            s.state.store(1, Ordering::SeqCst);
            let path = s.path.clone();
            let flag = s.state.clone();
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let mut buf = Vec::with_capacity(w * h * 4);
                for p in &img.pixels {
                    buf.extend_from_slice(&[p.r(), p.g(), p.b(), 255]);
                }
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let ok = image::save_buffer(&path, &buf, w as u32, h as u32, image::ColorType::Rgba8).is_ok();
                if ok {
                    crate::captura::save_next_to(&path);
                } else {
                    eprintln!("No se pudo guardar la captura en {}", path.display());
                }
                flag.store(if ok { 2 } else { 3 }, Ordering::SeqCst);
            });
        } else if st >= 2 || s.frames > 900 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        // grupos del menú (las pantallas sin permiso, o quitadas, no se muestran)
        const GROUPS: [(&str, &[Screen]); 5] = Screen::GROUPS;
        let soft = Color32::from_rgb(70, 86, 81);
        // en una ventana baja, cada entrada un poco más junta para que el menú se
        // vea entero (con sitio, 38 px; sin él, hasta 24)
        let low = theme::compact();
        let (entries, titles) = GROUPS.iter().fold((0, 0), |(e, t), (g, s)| {
            let n = s.iter().filter(|s| self.in_menu(**s)).count();
            (e + n, t + (n > 0 && !g.is_empty()) as usize)
        });
        let entry_h = if low { ((ui.clip_rect().height() - 76.0 - 23.0 * titles as f32) / entries.max(1) as f32 - 1.0).floor().clamp(24.0, 38.0) } else { 38.0 };
        ui.spacing_mut().item_spacing.y = if low { 1.0 } else { 2.0 };
        ui.add_space(theme::dense(20.0, 8.0));
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
            crate::screens::odontograma::draw_logo(ui.painter(), r);
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.add_space(1.0);
                ui.label(RichText::new("VeodarDental").color(HEADING).font(theme::df(20.0)));
                ui.add_space(-2.0);
                ui.label(RichText::new(crate::i18n::t(self.db.config.ui_lang, "Gestión de clínica dental")).color(ACCENT_DARK).font(theme::mdf(12.0)));
            });
        });
        ui.add_space(theme::dense(16.0, 4.0));
        for (group, screens) in GROUPS {
            let visible: Vec<Screen> = screens.iter().copied().filter(|s| self.in_menu(*s)).collect();
            if visible.is_empty() {
                continue;
            }
            if !group.is_empty() {
                ui.add_space(theme::dense(12.0, 4.0));
                ui.horizontal(|ui| {
                    if low {
                        ui.set_height(14.0);
                    }
                    ui.add_space(24.0);
                    ui.label(RichText::new(crate::i18n::t(self.db.config.ui_lang, group).to_uppercase()).font(theme::sbf(10.8)).color(MUTED()));
                });
                ui.add_space(theme::dense(2.0, 1.0));
            }
            for scr in visible {
                let name = crate::i18n::t(self.db.config.ui_lang, scr.label());
                let sel = self.screen == scr;
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), entry_h), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                let r = rect.shrink2(vec2(12.0, if low { 0.0 } else { 1.5 }));
                let p = ui.painter();
                // el apartado abierto, como una pieza blanca en relieve
                if sel {
                    theme::tile(p, r, 10);
                } else if resp.hovered() {
                    p.rect_filled(r, CornerRadius::same(10), Color32::from_rgba_unmultiplied(255, 255, 255, 120));
                }
                let col = if sel || resp.hovered() { HEADING } else { soft };
                crate::icons::nav_icon(p, scr, r.min + vec2(24.0, r.height() / 2.0), if sel { ACCENT } else { col });
                p.text(r.min + vec2(46.0, r.height() / 2.0), Align2::LEFT_CENTER, name, if sel { theme::sbf(14.5) } else { theme::mdf(14.5) }, col);
                // contador
                let badge = match scr {
                    Screen::Recalls => self.db.recalls.iter().filter(|r| self.db.recall_due(r) && r.date <= self.today).count(),
                    Screen::Llamar => self.call_list().len(),
                    Screen::Presupuestos => self.db.budgets.iter().filter(|b| b.state == BudgetState::Pendiente).count(),
                    Screen::Agenda => self.db.appointments.iter().filter(|a| a.date == self.today && a.state == ApptState::SalaEspera).count(),
                    _ => 0,
                };
                let mut right = r.right_center().x - 10.0;
                if badge > 0 {
                    let txt = badge.to_string();
                    let bw = 12.0 + 7.5 * txt.len() as f32;
                    let br = egui::Rect::from_center_size(egui::pos2(right - bw.max(22.0) / 2.0, r.center().y), vec2(bw.max(22.0), 20.0));
                    // colores hondos: la cifra blanca se lee (contraste de 4,5 o más)
                    let bc = if scr == Screen::Agenda { BADGE_WAIT } else { ACCENT };
                    p.rect_filled(br, CornerRadius::same(10), bc);
                    p.text(br.center(), Align2::CENTER_CENTER, txt, theme::sbf(11.5), Color32::WHITE);
                    right = br.min.x - 5.0;
                }
                // citas pedidas por internet por confirmar (en violeta)
                let online = if scr == Screen::Agenda { self.db.booking_pending() } else { 0 };
                if online > 0 {
                    let txt = online.to_string();
                    let bw = (12.0 + 7.5 * txt.len() as f32).max(22.0);
                    let br = egui::Rect::from_center_size(egui::pos2(right - bw / 2.0, r.center().y), vec2(bw, 20.0));
                    p.rect_filled(br, CornerRadius::same(10), VIOLET);
                    p.text(br.center(), Align2::CENTER_CENTER, txt, theme::sbf(11.5), Color32::WHITE);
                }
                if resp.clicked() {
                    self.screen = scr;
                }
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
        }
        // usuario en la parte de abajo (en una ventana baja ya está en la barra de estado)
        if low {
            return;
        }
        ui.add_space(18.0);
        let user = self.user_id.and_then(|u| self.db.user(u)).cloned();
        if let Some(u) = user {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::hover());
            let r = rect.shrink2(vec2(12.0, 4.0));
            let p = ui.painter();
            p.rect_filled(r, CornerRadius::same(12), Color32::from_rgba_unmultiplied(255, 255, 255, 150));
            p.rect_stroke(r, CornerRadius::same(12), Stroke::new(1.0, BORDER()), egui::StrokeKind::Inside);
            theme::avatar(p, r.left_center() + vec2(24.0, 0.0), 16.0, &u.name, ACCENT);
            p.text(r.left_center() + vec2(48.0, -9.0), Align2::LEFT_CENTER, &u.name, theme::sbf(13.5), HEADING);
            p.text(r.left_center() + vec2(48.0, 9.0), Align2::LEFT_CENTER, u.profile.label(), theme::mdf(11.8), MUTED());
        }
        ui.add_space(12.0);
    }

    fn topbar(&mut self, ui: &mut Ui) {
        // en ventanas estrechas el buscador y la ficha del paciente se compactan
        let total = ui.available_width();
        let tier = if total > 1120.0 {
            0
        } else if total > 1000.0 {
            1
        } else {
            2
        };
        ui.horizontal_centered(|ui| {
            ui.add_space(4.0);
            if self.db.multi_center() {
                // solo los centros en los que trabaja el usuario
                let mine = self.user_id.and_then(|id| self.db.user(id)).map(|u| u.centers.iter().map(|c| crate::model::cid(*c)).collect::<Vec<u32>>()).unwrap_or_default();
                let list: Vec<(u32, String)> = self.db.centers.iter().filter(|c| c.active && (mine.is_empty() || mine.contains(&c.id))).map(|c| (c.id, c.name.clone())).collect();
                if !mine.is_empty()
                    && !mine.contains(&crate::model::cid(self.db.config.current_center))
                    && let Some((first, _)) = list.first()
                {
                    self.db.config.current_center = *first;
                }
                let cur = self.db.config.current_center;
                let mut sel = crate::model::cid(cur);
                crate::theme::combo("center_sel").width(if tier == 2 { 130.0 } else { 160.0 }).selected_text(RichText::new(self.db.center_name(sel)).family(crate::theme::sb())).show_ui(ui, |ui| {
                    for (id, n) in &list {
                        ui.selectable_value(&mut sel, *id, n);
                    }
                });
                if sel != crate::model::cid(cur) {
                    self.db.config.current_center = sel;
                    self.changed();
                    self.notify(format!("Trabajando en {}", self.db.center_name(sel)));
                }
            } else {
                ui.label(RichText::new(&self.db.config.name).font(theme::sbf(16.0)).color(HEADING));
            }
            ui.add_space(if tier == 2 { 6.0 } else { 14.0 });
            // Búsqueda global de pacientes (píldora con lupa)
            let resp = Frame::new()
                .fill(CARD)
                .stroke(Stroke::new(1.0, CONTROL))
                .corner_radius(CornerRadius::same(20))
                .inner_margin(Margin { left: 36, right: 12, top: 0, bottom: 0 })
                .show(ui, |ui| {
                    let sw = [230.0, 170.0, 96.0][tier];
                    let r = ui.add_sized([sw, 38.0], egui::TextEdit::singleline(&mut self.search).frame(Frame::NONE).align(egui::Align2::LEFT_CENTER).hint_text("Paciente, NIF, móvil o pantalla…"));
                    let c = r.rect.left_center() - vec2(20.0, 0.0);
                    ui.painter().circle_stroke(c - vec2(1.5, 1.5), 5.5, Stroke::new(1.8, SUBTLE()));
                    ui.painter().line_segment([c + vec2(2.6, 2.6), c + vec2(6.5, 6.5)], Stroke::new(2.0, SUBTLE()));
                    r
                })
                .inner;
            if std::mem::take(&mut self.focus_search) {
                resp.request_focus();
            }
            if !self.search.trim().is_empty() {
                let results = crate::buscador::find(self, &self.search);
                let pos = resp.rect.left_bottom() + vec2(0.0, 4.0);
                let mut chosen = None;
                egui::Area::new(egui::Id::unique("search_results")).fixed_pos(pos).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
                    Frame::popup(ui.style()).inner_margin(Margin::same(6)).show(ui, |ui| {
                        ui.set_width(400.0);
                        if results.is_empty() {
                            muted(ui, "Sin resultados");
                        }
                        for (i, h) in results.iter().enumerate() {
                            // lo que no es un paciente, detrás de una raya y con qué es
                            if !h.kind.is_empty() && i > 0 && results[i - 1].kind.is_empty() {
                                ui.separator();
                            }
                            let txt = if h.kind.is_empty() { h.text.clone() } else { format!("{}  ·  {}", h.text, h.kind) };
                            if theme::left_button(ui, vec2(390.0, 32.0), txt, Color32::TRANSPARENT).clicked() {
                                chosen = Some(h.target);
                            }
                        }
                    });
                });
                // con el teclado: Enter abre el primero
                let enter = (resp.has_focus() || resp.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if enter && chosen.is_none() {
                    chosen = results.first().map(|h| h.target);
                }
                if let Some(t) = chosen {
                    self.search.clear();
                    crate::buscador::open(self, t);
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.search.clear();
                }
            }
            ui.add_space(if tier == 2 { 4.0 } else { 8.0 });
            if let Some(pid) = self.patient
                && let Some(p) = self.db.patient(pid).cloned()
            {
                let alert = !p.alerts.is_empty() || !p.allergies.is_empty();
                let name = format!("{} {}", p.first_name, p.last_name.split_whitespace().next().unwrap_or(""));
                let label = |n: usize| {
                    let short: String = name.chars().take(n).collect();
                    if n == 0 { format!("      {}", if alert { "⚠" } else { "" }) } else { format!("        {}{}", short.trim(), if alert { "  ⚠" } else { "" }) }
                };
                // el nombre, tan largo como quepa sin tocar los botones de la derecha
                // (lo que ocupan se sabe del dibujo anterior)
                let right: f32 = ui.data(|d| d.get_temp(egui::Id::unique("topbar_right"))).unwrap_or(0.0);
                let room = ui.max_rect().right() - right - ui.cursor().left() - 2.0 * ui.spacing().button_padding.x - 10.0;
                let fits = |n: usize| ui.painter().layout_no_wrap(label(n), theme::mdf(14.0), HEADING).size().x <= room;
                let txt = label([20, 12, 8, 0].into_iter().skip(tier).filter(|n| tier < 2 || *n == 0).find(|n| fits(*n)).unwrap_or(0));
                let col = if alert { DANGER } else { ACCENT };
                let b = egui::Button::new(RichText::new(txt).font(theme::mdf(14.0)).color(if alert { DANGER } else { HEADING }))
                    .fill(tint(col, 0.09))
                    .stroke(Stroke::new(1.0, tint(col, 0.25)))
                    .corner_radius(CornerRadius::same(19))
                    .min_size(vec2(0.0, 38.0));
                let r = ui.add(b);
                theme::avatar(ui.painter(), r.rect.left_center() + vec2(19.0, 0.0), 13.0, &p.full_name(), col);
                let r = if alert { r.on_hover_text(format!("{}\nAlertas: {} {}", p.full_name(), p.alerts, p.allergies)) } else { r.on_hover_text(format!("Paciente activo: {}", p.full_name())) };
                if r.clicked() {
                    self.open_patient(pid, self.pat_tab);
                }
            }
            theme::right_aligned(ui, |ui| {
                ui.add_space(8.0);
                if theme::primary(ui, "＋ Nueva cita").clicked() {
                    self.new_appointment();
                }
                if theme::secondary(ui, if tier == 2 { "＋" } else { "＋ Paciente" }).on_hover_text("Nuevo paciente").clicked() {
                    self.new_patient();
                }
                ui.add_space(4.0);
                if theme::secondary(ui, "?").on_hover_text("Ayuda (F1)").clicked() {
                    self.help.show(screens::ayuda::Page::Guia);
                }
                screens::tareas::bell(self, ui);
                screens::avisos::button(self, ui);
                let uname = self.user_id.and_then(|u| self.db.user(u)).map(|u| u.name.clone()).unwrap_or_default();
                let warn = self.user_id.and_then(|u| self.db.user(u)).map(|u| u.must_change).unwrap_or(false);
                // el usuario va como iniciales (su nombre completo está en el menú lateral)
                let initials: String = uname.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect::<String>().to_uppercase();
                ui.menu_button(RichText::new(format!("{}{}", if warn { "⚠ " } else { "" }, initials)).font(theme::sbf(13.5)).color(if warn { WARN } else { ACCENT_DARK }), |ui| {
                    if ui.button("🔑 Cambiar contraseña").clicked() {
                        self.login.show_change = true;
                        ui.close();
                    }
                    if ui.button("🔒 Bloquear pantalla").clicked() {
                        self.lock("Pantalla bloqueada");
                        ui.close();
                    }
                    ui.separator();
                    // de este aparato (no de la clínica): se guarda en este ordenador
                    let mut d = self.display;
                    ui.checkbox(&mut d.tablet, "Modo tableta (controles grandes)");
                    ui.checkbox(&mut d.high_contrast, "Contraste alto");
                    ui.add_space(4.0);
                    ui.label(RichText::new("Tamaño de letra").size(13.5).color(MUTED()));
                    ui.horizontal(|ui| {
                        let room = theme::window_size(ui.ctx());
                        for z in theme::ZOOMS {
                            let fits = theme::fits(room, z);
                            ui.add_enabled_ui(fits, |ui| {
                                if ui.selectable_label(d.zoom() == z, format!("{z} %")).on_disabled_hover_text("No cabe en esta ventana: maximícela o use una pantalla más grande").clicked() {
                                    d.zoom = z;
                                }
                            });
                        }
                    });
                    if d != self.display {
                        self.set_display(ui.ctx(), d);
                    }
                });
                let used = ui.max_rect().right() - ui.min_rect().left();
                ui.data_mut(|d| d.insert_temp(egui::Id::unique("topbar_right"), used));
            });
        });
    }

    /// Los atajos de teclado (los que enseña la ayuda). Con un cuadro abierto solo
    /// vale el de la ayuda: una cita a medias no se pierde por pulsar Ctrl+N.
    fn shortcuts(&mut self, ctx: &egui::Context) {
        use screens::ayuda::Act;
        let busy = !ctx.memory(|m| m.allows_interaction(egui::LayerId::background()));
        match screens::ayuda::pressed(ctx) {
            Some(Act::Ayuda) if !self.help.open => self.help.show(Default::default()),
            _ if busy => {}
            Some(Act::Buscar) => self.focus_search = true,
            Some(Act::NuevaCita) => self.new_appointment(),
            Some(Act::NuevoPaciente) => self.new_patient(),
            Some(Act::Bloquear) => self.lock("Pantalla bloqueada"),
            _ => {}
        }
        if let Some(step) = screens::ayuda::zoom_pressed(ctx) {
            let mut d = self.display;
            d.zoom = theme::next_zoom(d.zoom(), step, theme::window_size(ctx));
            if d != self.display {
                self.set_display(ctx, d);
                self.notify(format!("Tamaño de letra: {} %", d.zoom()));
            }
        }
    }

    pub fn new_appointment(&mut self) {
        self.dialog = Dialog::Appointment(screens::agenda::ApptDraft::new_at(self, self.today, None, None));
    }

    pub fn new_patient(&mut self) {
        self.dialog = Dialog::NewPatient(Box::new(screens::pacientes::blank_patient(&self.db, self.today)));
    }

    /// Cambia el ajuste de pantalla de este puesto y lo guarda en este ordenador.
    pub fn set_display(&mut self, ctx: &egui::Context, d: theme::Display) {
        self.display = d;
        theme::apply_display(ctx, d);
        if let Err(e) = theme::save_display(d) {
            self.warn(format!("No se pudo guardar el ajuste de pantalla: {e}"));
        }
    }

    pub fn profile(&self) -> crate::users::Profile {
        self.user_id.and_then(|u| self.db.user(u)).map(|u| u.profile).unwrap_or(crate::users::Profile::Recepcion)
    }

    pub fn can(&self, p: crate::users::Perm) -> bool {
        self.profile().can(p)
    }

    /// ¿Sale en el menú? Lo que la clínica ha quitado sigue en el buscador, y se
    /// ve mientras está abierto para saber dónde se está.
    fn in_menu(&self, s: Screen) -> bool {
        self.allowed(s) && (self.screen == s || !crate::aspecto::hidden(&self.db.config, s))
    }

    /// Pantallas permitidas según el perfil del usuario.
    pub fn allowed(&self, s: Screen) -> bool {
        use crate::users::Perm::*;
        match s {
            Screen::Caja => self.can(Caja),
            Screen::Facturas => self.can(Facturacion),
            Screen::Cobros | Screen::Presupuestos => self.can(Economia),
            Screen::Informes => self.can(Informes),
            Screen::Gastos | Screen::Bancos => self.can(Gastos),
            Screen::Config | Screen::Colaboradores | Screen::Tarifas => self.can(Configuracion),
            Screen::Almacen => self.can(Almacen),
            // imágenes (y su análisis con IA) y ortodoncia son datos clínicos
            Screen::Imagenes | Screen::Ortodoncia => self.can(Clinico),
            _ => true,
        }
    }

    pub fn lock(&mut self, reason: &str) {
        self.finish_health();
        // lo pendiente se envía con la sesión de quien lo hizo (si entra otro
        // perfil, podría no tener permiso para guardarlo)
        if self.remote.is_some() && self.persist && self.dirty && self.save_now().is_ok() {
            self.dirty = false;
        }
        self.second_factor = false;
        if let Some(u) = self.user_id.take() {
            self.db.logout(u, reason);
            self.changed();
        }
        self.dialog = Dialog::None;
        self.calls.giving = None;
        self.ask = None;
        self.login.pin.clear();
    }

    /// Pantallas que van en una sola página con desplazamiento vertical.
    fn page(&mut self, ui: &mut egui::Ui) {
        match self.screen {
            Screen::Inicio => screens::inicio::show(self, ui),
            Screen::Llamar => screens::llamar::show(self, ui),
            Screen::Caja => screens::caja::show(self, ui),
            Screen::Tarifas => screens::tarifas::show(self, ui),
            Screen::Colaboradores => screens::config::collaborators(self, ui),
            Screen::Imagenes => screens::imagenes::screen(self, ui),
            Screen::Almacen => screens::almacen::screen(self, ui),
            Screen::Laboratorio => screens::laboratorio::screen(self, ui),
            Screen::Gastos => screens::gastos::screen(self, ui),
            Screen::Ortodoncia => screens::ortodoncia::screen(self, ui),
            Screen::Listin => screens::herramientas::listin(self, ui),
            Screen::Bancos => screens::bancos::screen(self, ui),
            _ => screens::config::modules(self, ui),
        }
    }

    fn statusbar(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            theme::right_aligned(ui, |ui| {
                ui.add_space(6.0);
                if let Some(e) = &self.save_error {
                    ui.label(RichText::new(format!("⚠ {e}")).size(12.5).color(DANGER));
                } else if !self.persist {
                    ui.label(RichText::new("Modo demostración (sin guardar)").size(12.5).color(MUTED()));
                } else if self.dirty {
                    ui.label(RichText::new("Guardando…").size(12.5).color(MUTED()));
                } else {
                    ui.label(RichText::new("✔ Datos guardados").size(12.5).color(OK)).on_hover_text(Db::path().display().to_string());
                }
                if self.persist && self.remote.is_some() {
                    ui.separator();
                    ui.label(RichText::new(format!("🖧 Servidor de la clínica · puesto {}", self.db.station)).size(12.5).color(INFO)).on_hover_text(crate::shared::station().server.clone());
                } else if self.persist && crate::shared::shared() {
                    ui.separator();
                    ui.label(RichText::new(format!("🖧 En red · {}", crate::shared::station_label())).size(12.5).color(INFO));
                }
                // lo de la izquierda ocupa lo que deja libre lo de la derecha
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| self.status_left(ui));
            });
        });
    }

    /// Usuario, centro, caja y sala de espera. Si no cabe todo se quita lo menos
    /// necesario, nunca lo que falta por enviar a la AEAT: tiene que verse en
    /// todas las pantallas mientras quede algo (Orden HAC/1177/2024, art. 16.4).
    fn status_left(&mut self, ui: &mut Ui) {
        const GAP: f32 = 24.0;
        let db = &self.db;
        let here = crate::model::cid(db.config.current_center);
        let cname = if db.multi_center() { db.center_name(db.config.current_center) } else { db.config.name.clone() };
        let waiting = db.appointments.iter().filter(|a| a.date == self.today && crate::model::cid(a.center_id) == here && a.state == ApptState::SalaEspera).count();
        let cash = match db.open_cash() {
            Some(c) => (format!("● Caja abierta · efectivo esperado {}", money(db.cash_expected(c))), OK),
            None => ("● Caja cerrada".to_string(), DANGER),
        };
        // el número es el orden en que se quitan
        let mut parts = vec![(3, format!("Usuario: {}", db.config.current_user), MUTED()), (0, format!("Centro: {cname}"), MUTED()), (2, cash.0, cash.1), (1, format!("Sala de espera: {waiting}"), if waiting > 0 { WARN } else { MUTED() })];
        let unsent = screens::verifactu::unsent(self);
        let notice = format!("⚠ {}", screens::verifactu::unsent_text(unsent));
        let width = |ui: &Ui, s: &str| ui.painter().layout_no_wrap(s.to_string(), egui::FontId::proportional(12.5), MUTED()).size().x + GAP;
        let mut free = ui.available_width() - 6.0;
        if unsent > 0 {
            free -= width(ui, &notice);
        }
        for drop in 0..4 {
            if parts.iter().map(|p| width(ui, &p.1)).sum::<f32>() <= free {
                break;
            }
            parts.retain(|p| p.0 != drop);
        }
        ui.add_space(6.0);
        for (k, (_, text, color)) in parts.iter().enumerate() {
            if k > 0 {
                ui.separator();
            }
            ui.label(RichText::new(text).size(12.5).color(*color));
        }
        if unsent > 0 {
            if !parts.is_empty() {
                ui.separator();
            }
            // como texto: un botón es más alto que la barra
            let r = ui.add(egui::Label::new(RichText::new(notice).size(12.5).color(DANGER)).selectable(false).sense(Sense::click()));
            if self.allowed(Screen::Facturas) && r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Ver qué ha pasado").clicked() {
                screens::verifactu::open(self);
            }
        }
    }

    fn toast(&mut self, ctx: &egui::Context) {
        let dt = ctx.input(|i| i.stable_dt).min(0.1) as f64;
        if let Some((text, left, color)) = &mut self.toast {
            *left -= dt;
            let rect = ctx.content_rect();
            egui::Area::new(egui::Id::unique("toast")).fixed_pos(rect.center_bottom() - vec2(180.0, 70.0)).order(egui::Order::Tooltip).show(ctx, |ui| {
                // aviso oscuro con una marca del color del mensaje
                let accent = *color;
                Frame::new()
                    .fill(Color32::from_rgb(17, 27, 44))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin { left: 40, right: 20, top: 13, bottom: 13 })
                    .shadow(egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_rgba_unmultiplied(10, 20, 40, 60) })
                    .show(ui, |ui| {
                        ui.set_min_width(330.0);
                        ui.set_max_width(560.0);
                        let r = ui.label(RichText::new(text.as_str()).font(theme::mdf(14.0)).color(Color32::from_rgb(236, 241, 247)));
                        let c = egui::pos2(r.rect.min.x - 20.0, r.rect.center().y);
                        ui.painter().circle_filled(c, 9.0, mix(accent, Color32::WHITE, 0.15));
                        ui.painter().circle_filled(c, 3.5, Color32::WHITE);
                    });
            });
            ctx.request_repaint();
            if *left <= 0.0 {
                self.toast = None;
            }
        }
    }
}

impl eframe::App for App {
    /// Con la letra al 125 % los paneles pueden dejar un hilo entre ellos: del
    /// color de la raya que los separa, no negro.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::BORDER().to_normalized_gamma_f32()
    }

    /// Al cerrar: lo que no se haya podido enviar al servidor, a la bandeja.
    fn on_exit(&mut self) {
        if self.remote.is_some() {
            let _ = self.keep_unsent();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        theme::fit_zoom(&ctx, self.display);
        theme::fit_height(&ctx, self.display);
        self.track_pilot(&ctx);
        let time = ctx.input(|i| i.time);
        if ctx.input(|i| !i.events.is_empty() || i.pointer.is_moving()) {
            self.last_activity = time;
        }
        // (la pizarra de la tele no la toca nadie: no se bloquea)
        let board = self.screen == Screen::Pizarra && self.tools.board_full;
        if self.user_id.is_some() && self.screenshot.is_none() && !board && time - self.last_activity > 15.0 * 60.0 {
            self.lock("Bloqueo automático por inactividad");
        }
        self.unsaved_dialog(&ctx);
        if self.restart.is_some() {
            egui::CentralPanel::default().frame(Frame::new().fill(DEEP)).show(ui, |ui| screens::puestos::restart_screen(self, ui));
            self.autosave(time);
            self.check_close(&ctx);
            self.toast(&ctx);
            self.handle_screenshot(&ctx);
            return;
        }
        self.check_day();
        self.check_patient();
        self.second_copy();
        self.copy_images();
        screens::imagenes::poll_adding(self);
        // ni en pruebas ni en capturas se consulta nada
        let news = self.persist && self.user_id.is_some() && self.db.config.update_notice && self.can(crate::users::Perm::Configuracion);
        self.news.poll(&ctx, time, news);
        // en red, los servicios del arranque esperan a que lleguen los datos
        if self.pending_start && self.data_ready() {
            self.pending_start = false;
            self.start_services(&ctx);
        }
        if self.offline.is_some() {
            egui::CentralPanel::default().frame(Frame::new().fill(DEEP)).show(ui, |ui| screens::puestos::offline_screen(self, ui));
            self.toast(&ctx);
            self.handle_screenshot(&ctx);
            return;
        }
        if self.user_id.is_none() {
            egui::CentralPanel::default().frame(Frame::new().fill(DEEP)).show(ui, |ui| {
                // fondo verde casi negro, con la luz de la lámpara del gabinete
                // arriba a la izquierda y un reflejo frío abajo
                let r = ui.max_rect();
                theme::vgradient(ui.painter(), r, DEEP_TOP, DEEP);
                let p = ui.painter();
                theme::radial_glow(p, r.left_top() + vec2(r.width() * 0.18, r.height() * 0.10), r.width() * 0.46, Color32::from_rgb(44, 190, 156), 0.17);
                theme::radial_glow(p, r.right_bottom() - vec2(r.width() * 0.1, r.height() * 0.08), r.width() * 0.34, Color32::from_rgb(52, 120, 150), 0.11);
                p.text(r.center_bottom() - vec2(0.0, 26.0), Align2::CENTER_CENTER, "VeodarDental · gestión de clínica dental", theme::mdf(12.5), Color32::from_rgb(122, 152, 144));
                screens::login::login_screen(self, ui)
            });
            // con la pantalla bloqueada (y los datos ya cargados) los servicios siguen
            if self.data_ready() {
                // la llamada se apunta, pero no se muestra
                screens::llamadas::poll(self, &ctx);
                // los WhatsApp automáticos y la cita online siguen funcionando
                screens::whatsapp::tick(self, time);
                screens::cita_online::tick(self, &ctx, time);
                // y el envío automático de comunicaciones por correo
                screens::comunicaciones::outbox_tick(self, &ctx);
                screens::campanas::tick(self);
            }
            if screens::ayuda::pressed(&ctx) == Some(screens::ayuda::Act::Ayuda) && !self.help.open {
                self.help.show(screens::ayuda::Page::Guia);
            }
            screens::ayuda::window(self, &ctx);
            screens::pedir_ayuda::window(self, &ctx);
            self.toast(&ctx);
            self.autosave(time);
            self.check_close(&ctx);
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
            self.handle_screenshot(&ctx);
            return;
        }
        if !self.allowed(self.screen) {
            self.screen = Screen::Inicio;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(30));
        if board {
            ctx.request_repaint_after(std::time::Duration::from_secs(3));
            egui::CentralPanel::default().frame(Frame::new().fill(DEEP).inner_margin(Margin::same(28))).show(ui, |ui| screens::herramientas::pizarra(self, ui));
            screens::whatsapp::tick(self, time);
            screens::cita_online::tick(self, &ctx, time);
            screens::comunicaciones::outbox_tick(self, &ctx);
            screens::campanas::tick(self);
            // la tele también recoge lo que hacen los demás puestos
            self.poll_shared(time);
            self.autosave(time);
            self.check_close(&ctx);
            self.handle_screenshot(&ctx);
            return;
        }
        // el menú, sobre el esmalte un tono más hondo; la barra de arriba y la de
        // estado, sobre el mismo esmalte que la página, con una línea finísima
        egui::Panel::left("nav").exact_size(258.0).resizable(false).frame(Frame::new().fill(SIDEBAR)).show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().vline(r.right() - 0.5, r.y_range(), Stroke::new(1.0, BORDER()));
            egui::ScrollArea::vertical().id_salt("nav_scroll").show(ui, |ui| self.sidebar(ui));
        });
        egui::Panel::top("top").exact_size(theme::dense(66.0, 54.0)).frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(20, 0))).show(ui, |ui| {
            let r = ui.max_rect().expand2(vec2(20.0, 0.0));
            ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, BORDER()));
            self.topbar(ui)
        });
        egui::Panel::bottom("status").exact_size(theme::dense(32.0, 26.0)).frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(14, 0))).show(ui, |ui| {
            let r = ui.max_rect().expand2(vec2(14.0, 0.0));
            ui.painter().hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0, BORDER()));
            self.statusbar(ui)
        });
        egui::CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(if theme::compact() { Margin::symmetric(22, 12) } else { Margin::symmetric(26, 22) })).show(ui, |ui| match self.screen {
            Screen::Inicio
            | Screen::Caja
            | Screen::Tarifas
            | Screen::Colaboradores
            | Screen::Modulos
            | Screen::Imagenes
            | Screen::Almacen
            | Screen::Laboratorio
            | Screen::Gastos
            | Screen::Ortodoncia
            | Screen::Listin
            | Screen::Bancos
            | Screen::Llamar => {
                let mut sa = egui::ScrollArea::vertical().id_salt(("page", self.screen as u8)).auto_shrink([false, false]);
                if let Some(y) = self.lists.scroll_to.take() {
                    sa = sa.vertical_scroll_offset(y);
                }
                sa.show(ui, |ui| {
                    // el contenido no pasa por debajo de la barra de desplazamiento
                    // (a 1280 px, dos columnas se salían por la derecha)
                    let w = crate::theme::fit_width(ui);
                    ui.set_max_width(w);
                    self.page(ui)
                });
            }
            // Configuración: menú de apartados fijo y el apartado con su propio desplazamiento
            Screen::Config => screens::config::show(self, ui),
            Screen::Pacientes => screens::pacientes::show(self, ui),
            Screen::Agenda => screens::agenda::show(self, ui),
            Screen::Presupuestos => screens::presupuestos::show(self, ui),
            Screen::Cobros => screens::cobros::show(self, ui),
            Screen::Facturas => screens::facturas::show(self, ui),
            Screen::Recalls => screens::recalls::show(self, ui),
            Screen::Comunicaciones => screens::comunicaciones::screen(self, ui),
            Screen::Pizarra => screens::herramientas::pizarra(self, ui),
            Screen::Informes => screens::informes::show(self, ui),
        });
        self.shortcuts(&ctx);
        screens::dialogs(self, &ctx);
        screens::llamar::settle(self);
        screens::avisos::window(self, &ctx);
        screens::avisos::popups(self, &ctx);
        screens::llamadas::poll(self, &ctx);
        screens::llamadas::popups(self, &ctx);
        // los análisis con IA terminan aunque se haya cambiado de pantalla
        screens::ia::poll(self);
        // lo nuevo de las carpetas de los aparatos de imagen
        screens::imagenes::tick(self, time);
        crate::reparto::tick(self, &ctx, time);
        // envíos por correo (órdenes de laboratorio y correo de prueba)
        screens::laboratorio::poll(self, &ctx);
        screens::correo::poll(self, &ctx);
        screens::recetas::poll(self, &ctx);
        // VERI*FACTU: recoge los envíos y, si está activado, envía los pendientes
        screens::verifactu::tick(self, &ctx);
        screens::whatsapp::tick(self, time);
        // cita online: solicitudes que llegan y huecos libres de la página
        screens::cita_online::tick(self, &ctx, time);
        // correos que se están enviando y envío automático del día
        screens::comunicaciones::outbox_tick(self, &ctx);
        screens::campanas::tick(self);
        screens::login::change_pin_dialog(self, &ctx);
        screens::login::recovery_dialogs(self, &ctx);
        screens::ayuda::window(self, &ctx);
        screens::pedir_ayuda::window(self, &ctx);
        screens::papelera::window(self, &ctx);
        self.toast(&ctx);
        self.poll_shared(time);
        self.autosave(time);
        if (crate::shared::shared() || self.remote.is_some()) && self.persist {
            ctx.request_repaint_after(std::time::Duration::from_secs(3));
        }
        if self.dirty && self.persist {
            ctx.request_repaint_after(std::time::Duration::from_millis(1600));
        }
        self.check_close(&ctx);
        self.handle_screenshot(&ctx);
    }
}

#[cfg(test)]
mod tests {
    /// T-R7-6. Un extracto que manda un puesto trae como mucho
    /// `MAX_BANK_MOVES` movimientos, y cada texto, 500 caracteres.
    #[test]
    fn a_bank_statement_from_a_station_is_bounded() {
        let one = serde_json::json!({ "fecha": "2026-11-02", "centimos": 1250, "concepto": "c".repeat(2_000), "referencia": "R" });
        let ok = super::bank_moves_json(&serde_json::Value::Array(vec![one.clone(); 3])).unwrap();
        assert_eq!((ok.len(), ok[0].concept.chars().count()), (3, 500));
        let too_many = serde_json::Value::Array(vec![one; super::MAX_BANK_MOVES + 1]);
        assert!(super::bank_moves_json(&too_many).unwrap_err().contains("por partes"));
    }

    /// T-R7-6. Las operaciones que manda un puesto traen listas acotadas.
    #[test]
    fn lists_in_station_operations_are_bounded() {
        use serde_json::json;
        let op = |v: serde_json::Value| super::ChainOp::from_json(&v).map(|_| ());
        assert!(op(json!({ "accion": "reservar_correos", "mensajes": vec![1; 10_001], "marca": "m" })).unwrap_err().contains("Demasiados"));
        assert!(op(json!({ "accion": "reservar_correos", "mensajes": [1], "marca": "m".repeat(65) })).is_err());
        assert!(op(json!({ "accion": "pedido_recibir", "pedido": 1, "lineas": vec![json!([0, 1.0, "", ""]); 501] })).unwrap_err().contains("Demasiadas"));
        assert!(op(json!({ "accion": "pedido_recibir", "pedido": 1, "lineas": vec![json!([0, 1.0, "", ""]); 500] })).is_ok());
        assert!(op(json!({ "accion": "autorizacion", "paciente": 1, "actos": vec![1; 201] })).unwrap_err().contains("Demasiados"));
        assert!(op(json!({ "accion": "autorizacion", "paciente": 1, "actos": vec![1; 200] })).is_ok());
    }
}
