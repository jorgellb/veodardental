#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accesos;
mod actualizar;
mod agenda_extra;
mod alertas;
mod app;
mod aspecto;
mod autorizaciones;
mod bank;
mod booking;
mod brand;
mod budget_link;
mod buscador;
mod campanas;
mod captura;
mod cents;
mod chat;
mod cifrado;
mod colegiado;
mod comms;
mod compartidas;
mod compras;
mod copia_imagenes;
mod cuadro;
mod datafono;
mod datos_cifrados;
mod declaracion;
mod dicom;
mod dicom_red;
mod disco;
mod doc_link;
mod docs_tests;
mod elegir;
mod encontrar;
mod encuestas;
mod enlaces;
mod entrada;
mod erx;
mod esterilizacion;
mod evolucion;
mod extra;
mod finance;
mod financiacion;
mod firma;
mod firmado;
mod foral;
mod gesden;
mod golive;
mod grupo;
mod health;
mod horario;
mod i18n;
mod ia;
mod icons;
mod informes;
mod insurer;
mod jornada;
mod lab_order;
mod libros;
mod llamar;
mod llegada;
mod local;
mod mail;
mod medidas;
mod migracion;
mod model;
mod mssql;
mod nomenclator;
mod novedades;
mod pago;
mod papelera;
mod paths;
mod perio_voz;
mod phone;
mod plan;
mod portal;
mod portal_paciente;
#[cfg(test)]
mod propiedades;
mod recepcion;
mod record;
mod registro;
mod rendimiento;
mod reparto;
mod rgpd;
mod rx_link;
mod sample;
mod screens;
mod server;
mod shared;
mod sin_cita;
mod slot_offer;
mod sms;
mod srep;
mod srep_cert;
mod srep_doc;
mod stl;
mod stock;
mod sync;
mod tasks;
#[cfg(test)]
mod test_rng;
mod theme;
mod tools;
mod totp;
mod tunnel;
#[cfg(test)]
mod ui_tests;
#[cfg(test)]
mod ui_tests_mejoras;
mod users;
mod verifactu;
mod vista;
mod whatsapp;

use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    // el programa se llamaba DentaSuite: sus carpetas pasan al nombre nuevo la
    // primera vez que se abre (no en las capturas automáticas, que no tocan nada)
    if !args.iter().any(|a| a == "--screenshot") {
        let n = brand::migrate_dirs();
        if n > 0 {
            eprintln!("{n} carpetas de {} pasadas a {}", brand::OLD_DIR, brand::NAME);
        }
    }
    // los fallos del programa, al registro de errores de este ordenador (sin datos de personas)
    registro::install_panic_hook();
    // una actualización que quedó a medias (apagón): la versión anterior, entera
    if let Some(dir) = actualizar::install_dir() {
        match actualizar::recover(&dir) {
            Ok(actualizar::Outcome::RolledBack(m)) => eprintln!("{m}"),
            Err(e) => eprintln!("No se pudo revisar la última actualización: {e}"),
            _ => {}
        }
    }
    if args.iter().any(|a| a == "--comprobar") {
        return match actualizar::self_check() {
            Ok(m) => {
                println!("{m}");
                Ok(())
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1)
            }
        };
    }
    if args.iter().any(|a| a == "--volver-atras") {
        match actualizar::undo_cli() {
            Ok(m) => println!("{m}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1)
            }
        }
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--actualizar") {
        let pkg = args.get(i + 1).map(std::path::PathBuf::from).unwrap_or_default();
        match actualizar::run_cli(&pkg) {
            Ok(m) => println!("{m}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1)
            }
        }
        return Ok(());
    }
    // Dirección sin contraseña ni código de recuperación
    let mut reset = None;
    if let Some(i) = args.iter().position(|a| a == "--restablecer-direccion") {
        let r = local::reset_director_cli(args.get(i + 1).map(|s| s.as_str()).filter(|s| !s.starts_with("--")));
        match r {
            // en Windows el programa no escribe en la consola: se abre y lo dice en la entrada
            r if cfg!(windows) => reset = Some(r),
            Ok(m) => {
                println!("{m}");
                return Ok(());
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1)
            }
        }
    }
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    if args.iter().any(|a| a == "--servidor") {
        let port = match value("--puerto").map(|p| p.parse::<u16>()) {
            Some(Ok(p)) => Some(p),
            Some(Err(_)) => {
                eprintln!("El puerto tiene que ser un número entre 1 y 65535.");
                std::process::exit(2)
            }
            None => None,
        };
        let opts = server::RunOptions { port, sample_ok: args.iter().any(|a| a == "--datos-de-ejemplo") };
        if let Err(e) = server::run(&opts) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return Ok(());
    }
    // mediciones de rendimiento con clínicas sintéticas (tools/medir.sh)
    if args.iter().any(|a| a == "--medir") {
        // nunca con las carpetas de verdad: el servidor de la medición hace copias
        if std::env::var_os(paths::ROOT_VAR).is_none_or(|v| v.is_empty()) {
            eprintln!("Las mediciones solo se hacen con una raíz aislada: use tools/medir.sh.");
            std::process::exit(2)
        }
        let num = |name: &str, default: f64| value(name).and_then(|v| v.replace(',', ".").parse::<f64>().ok()).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(default);
        let dir = std::env::temp_dir().join(format!("veodardental-medicion-{}", std::process::id()));
        match rendimiento::measure(num("--escala", 1.0).min(5.0), num("--clinicas", 3.0) as usize, num("--puestos", 8.0) as usize, num("--guardados", 20.0) as usize, &dir) {
            Ok(r) => {
                let md = r.markdown();
                print!("{md}");
                if let Some(out) = value("--salida") {
                    if let Err(e) = std::fs::write(&out, &md) {
                        eprintln!("No se pudo guardar {out}: {e}");
                        std::process::exit(1)
                    }
                    let json = std::path::Path::new(&out).with_extension("json");
                    let _ = std::fs::write(&json, serde_json::to_string_pretty(&r).unwrap_or_default());
                }
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1)
            }
        }
        return Ok(());
    }
    // mantenimiento del servidor (en la nube o en la clínica), sin ventana
    if let Some(i) = args.iter().position(|a| a == "--estado-servidor") {
        // la clave de la clínica nunca en la orden (se vería en la lista de
        // procesos y en el historial): de VEODARDENTAL_CLAVE o de la entrada
        let (addr, pin) = (args.get(i + 1).cloned().unwrap_or_default(), args.get(i + 2).cloned().unwrap_or_default());
        let key = std::env::var(server::KEY_VAR).ok().filter(|k| !k.trim().is_empty()).or_else(|| {
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).ok().map(|_| line.trim().to_string())
        });
        let Some(key) = key.filter(|k| !k.is_empty()) else {
            eprintln!("Falta la clave de la clínica: en la variable {} o en la entrada.", server::KEY_VAR);
            std::process::exit(1)
        };
        match server::status_cli(&addr, &key, &pin) {
            Ok(m) => println!("{m}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1)
            }
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--parar-servidor") {
        if let Err(e) = server::stop_cli(value("--parar-servidor").as_deref()) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--clave-servidor") {
        let cfg = server::server_config();
        if cfg.key.is_empty() {
            eprintln!("En este ordenador no hay servidor configurado.");
            std::process::exit(1)
        }
        println!("{}", cfg.key);
        return Ok(());
    }
    // qué servidores contestan en la red (para mirar por qué un puesto no lo encuentra)
    if args.iter().any(|a| a == "--buscar-servidor") {
        let list = encontrar::find();
        for f in &list {
            println!("{} · {} · huella {}", f.name, f.address, server::fingerprint(&f.pin));
        }
        if list.is_empty() {
            eprintln!("No contesta ningún servidor de VeodarDental en esta red.");
            std::process::exit(1)
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--repositorio-recetas") {
        if let Err(e) = srep::run() {
            eprintln!("{e}");
        }
        return Ok(());
    }
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    // iconos para los instaladores
    if let Some(dir) = arg("--icono") {
        match brand::write_icons(std::path::Path::new(&dir)) {
            Ok(files) => files.iter().for_each(|f| println!("{}", f.display())),
            Err(e) => eprintln!("{e}"),
        }
        return Ok(());
    }
    let shot = arg("--screenshot").map(PathBuf::from);
    let shot_mode = shot.is_some();
    // Aviso de llamada desde la centralita: si VeodarDental ya está abierto en
    // este ordenador se le pasa el número y no se abre otra ventana.
    let call_arg = arg("--llamada");
    if let Some(n) = &call_arg
        && shot.is_none()
        && phone::forward(n, phone::CALL_PORT).is_ok()
    {
        return Ok(());
    }
    let login_flag = args.iter().any(|x| x == "--login");
    let recetas_flag = args.iter().any(|x| x == "--recetas");
    let dark_flag = args.iter().any(|x| x == "--radiografia");
    let screen = arg("--screen").and_then(|s| app::Screen::from_name(&s));
    let patient = arg("--patient").and_then(|s| s.parse().ok());
    let tab = arg("--tab").and_then(|s| {
        let f = model::fold(&s);
        app::PatTab::ALL.iter().find(|(_, n)| model::fold(n).starts_with(&f)).map(|x| x.0)
    });

    let size: [f32; 2] = arg("--size").and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))).unwrap_or([1440.0, 900.0]);
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("VeodarDental — Gestión de clínica dental").with_inner_size(size).with_min_inner_size(theme::MIN_WINDOW).with_app_id("veodardental").with_icon(std::sync::Arc::new(brand::window_icon())),
        ..Default::default()
    };
    // suavizado de bordes (MSAA) para los dibujos del odontograma y el periodontograma
    options.multisampling = 4;
    if shot.is_some() {
        // Para la captura no se espera al refresco de la pantalla: con la pantalla
        // apagada o bloqueada cada fotograma esperaría casi un segundo.
        options.wgpu_options.surface.present_mode = eframe::wgpu::PresentMode::AutoNoVsync;
    }
    eframe::run_native(
        "VeodarDental",
        options,
        Box::new(move |cc| {
            // capturas para la web: dónde quedan los teléfonos y DNI de ejemplo, para difuminarlos
            if shot_mode && std::env::args().any(|x| x == "--zonas-privadas") {
                cc.egui_ctx.add_plugin(captura::Zones);
            }
            let mut a = app::App::new(cc, shot, screen, patient, tab);
            if login_flag {
                a.user_id = None;
            }
            match reset {
                Some(Ok(m)) => a.login.notice = m,
                Some(Err(e)) => a.login.error = e,
                None => {}
            }
            if let Some(u) = arg("--user") {
                a.user_id = a.db.users.iter().find(|x| model::fold(&x.name).starts_with(&model::fold(&u))).map(|x| x.id);
                if let Some(n) = a.user_id.and_then(|id| a.db.user(id)).map(|x| x.name.clone()) {
                    a.db.config.current_user = n;
                }
            }
            if let Some(t) = arg("--fact-tab").and_then(|s| s.parse::<u8>().ok()) {
                a.lists.fact_tab = t;
                a.lists.inv_from = a.today - chrono::Duration::days(365);
            }
            // pestaña del almacén («--almacen 1» = pedidos, con el que está en camino abierto)
            if let Some(t) = arg("--almacen").and_then(|s| s.parse::<usize>().ok()) {
                a.stock.tab = t;
                a.stock.order = a.db.orders.iter().find(|o| o.state == stock::OrderState::Enviado).map(|o| o.id);
            }
            if let Some(t) = arg("--pieza").and_then(|s| s.parse::<u8>().ok()) {
                a.lists.perio_tooth = Some(t);
                a.odg.selected_tooth = Some(t);
            }
            if let Some(y) = arg("--bajar").and_then(|s| s.parse::<f32>().ok()) {
                a.lists.scroll_to = Some(y);
            }
            if let Some(k) = arg("--imagen") {
                let k = model::fold(&k);
                a.img.selected = a.db.images.iter().find(|i| Some(i.patient_id) == a.patient && model::fold(i.kind.label()).starts_with(&k)).map(|i| i.id);
            }
            // Un estudio DICOM/CBCT (fichero o carpeta) o un modelo STL en la ficha del
            // paciente, solo en las capturas (que no guardan nada): «--estudio ruta»,
            // con «--pieza N» y «--vista sagital:0.3» (vista y corte, de 0 a 1).
            if shot_mode
                && let Some(path) = arg("--estudio")
                && let Some(pid) = a.patient
            {
                let kind = if [".stl", ".ply", ".obj"].iter().any(|e| path.to_lowercase().ends_with(e)) { model::ImageKind::Escaneo3D } else { model::ImageKind::Tac };
                let source = a.db.connectors.iter().find(|c| c.kind == kind).map(|c| c.name.clone()).unwrap_or_else(|| "Importada".into());
                let teeth = arg("--pieza").and_then(|s| s.parse::<u8>().ok()).into_iter().collect();
                let id = a.db.new_id();
                a.db.images.push(model::PatientImage { id, patient_id: pid, kind, date: a.today, teeth, path, source, notes: String::new(), demo: false, sha: String::new() });
                a.img.selected = Some(id);
            }
            // el enlace con un aparato abierto en «Imágenes y enlaces» («--enlace 3»)
            if let Some(n) = arg("--enlace").and_then(|s| s.parse::<u32>().ok()) {
                a.img.edit_connector = Some(n);
            }
            if let Some(v) = arg("--vista") {
                let (name, at) = v.split_once(':').unwrap_or((&v, "0.5"));
                let view = match model::fold(name).as_str() {
                    "coronal" => Some(dicom::View::Coronal),
                    "sagital" => Some(dicom::View::Sagital),
                    "axial" => Some(dicom::View::Axial),
                    _ => None,
                };
                a.img.v3d.start = view.map(|v| (v, at.parse().unwrap_or(0.5)));
            }
            // la imagen elegida al lado de otra del mismo tipo y del mismo paciente
            if std::env::args().any(|x| x == "--comparar")
                && let Some(sel) = a.img.selected.and_then(|s| a.db.images.iter().find(|i| i.id == s)).cloned()
            {
                a.img.compare = a.db.images.iter().find(|i| i.patient_id == sel.patient_id && i.id != sel.id && i.kind == sel.kind).map(|i| i.id);
            }
            if let Some(n) = arg("--agente").and_then(|s| s.parse::<u32>().ok()) {
                a.ia.edit = Some(n);
            }
            // VERI*FACTU activado (entorno de pruebas), para ver el QR y la pestaña de envíos
            if std::env::args().any(|x| x == "--verifactu") {
                a.db.verifactu.enabled = true;
                a.db.verifactu.since = None;
                a.db.verifactu.installation = "VD-DEMO".into();
                // con «--verifactu rechazada», la primera factura aparece rechazada (para ver la corrección)
                if arg("--verifactu").as_deref() == Some("rechazada")
                    && let Some(id) = verifactu::chain_order(&a.db).first().map(|i| i.id)
                    && let Some(inv) = a.db.invoices.iter_mut().find(|i| i.id == id)
                {
                    inv.aeat.state = "Incorrecto".into();
                    inv.aeat.code = "1104".into();
                    inv.aeat.message = "El NIF del destinatario no está identificado en el censo de la AEAT.".into();
                }
            }
            if dark_flag {
                a.odg.dark = true;
            }
            // agenda en un día concreto («--fecha 2026-11-10»; «--fecha online» = el de la primera cita pedida por internet)
            if let Some(f) = arg("--fecha") {
                let d = if f == "online" { a.db.booking_requests.iter().map(|r| r.date).min() } else { chrono::NaiveDate::parse_from_str(&f, "%Y-%m-%d").ok() };
                if let Some(d) = d {
                    a.agenda.date = d;
                }
            }
            // cita online publicada desde este ordenador (para verla en Configuración)
            if std::env::args().any(|x| x == "--cita-online") {
                a.db.booking.enabled = true;
                a.db.booking.station = shared::machine_name();
            }
            // dos huecos libres de ejemplo (uno sin ofrecer y otro ya ofrecido) para ver la lista de espera de la agenda
            if std::env::args().any(|x| x == "--huecos") {
                use chrono::Datelike;
                let mut d = a.today + chrono::Duration::days(2);
                while d.weekday().num_days_from_monday() >= 5 || a.db.holidays.iter().any(|h| h.date == d) {
                    d += chrono::Duration::days(1);
                }
                let t = |h: u32, m: u32| chrono::NaiveTime::from_hms_opt(h, m, 0).unwrap();
                for (doc, pid, start, mins) in [(1u32, 100u32, t(16, 30), 30u32), (4, 103, t(10, 0), 45)] {
                    a.db.appointments.retain(|x| !(x.date == d && x.doctor_id == doc && x.start < start + chrono::Duration::minutes(mins as i64) && start < x.end()));
                    let id = a.db.new_id();
                    a.db.appointments.push(model::Appointment {
                        id,
                        date: d,
                        start,
                        minutes: mins,
                        patient_id: Some(pid),
                        free_name: String::new(),
                        phone: String::new(),
                        doctor_id: doc,
                        box_id: doc,
                        reason: "Revisión".into(),
                        treatment_code: String::new(),
                        state: model::ApptState::Anulada,
                        notes: "Anulada por el paciente".into(),
                        arrived_at: None,
                        seen_at: None,
                        finished_at: None,
                        reminder_sent: false,
                        first_visit: false,
                        center_id: 1,
                    });
                    if doc == 4
                        && let Ok(o) = a.db.create_offer(slot_offer::FreeSlot { doctor: doc, date: d, start, minutes: mins, center: 1 }, Some(id), model::now())
                    {
                        a.db.offer_messages(o);
                    }
                }
                a.agenda.date = d;
            }
            // horario de ejemplo (para verlo en la agenda y en Configuración): jornada partida de
            // lunes a jueves, viernes y sábado por la mañana, y el Dr. Navarro solo los miércoles por la tarde
            if std::env::args().any(|x| x == "--horario") {
                use horario::{Shift, Week};
                let t = |h: u32| chrono::NaiveTime::from_hms_opt(h, 0, 0).unwrap();
                let mut w = Week::default();
                for d in 0..4 {
                    w.0[d] = vec![Shift::new(t(9), t(14)), Shift::new(t(16), t(20))];
                }
                w.0[4] = vec![Shift::new(t(9), t(15))];
                w.0[5] = vec![Shift::new(t(9), t(14))];
                a.db.config.hours = Some(w);
                let mut nav = Week::default();
                nav.0[2] = vec![Shift::new(t(16), t(20))];
                if let Some(c) = a.db.collaborators.iter_mut().find(|c| c.id == 2) {
                    c.hours = Some(nav);
                }
                a.lists.collab_sel = Some(2);
            }
            // contraseña olvidada: «--recuperar» abre «¿Ha olvidado la contraseña?» de
            // Dirección; «--recuperar inicial», sin haberla cambiado nunca;
            // «--recuperar codigo», el código que se da al crearlo
            if shot_mode
                && let Some(i) = std::env::args().position(|x| x == "--recuperar")
                && let Some(id) = a.db.users.iter().find(|u| u.profile == users::Profile::Direccion).map(|u| u.id)
            {
                let mode = std::env::args().nth(i + 1).unwrap_or_default();
                if mode == "codigo" {
                    a.user_id = Some(id);
                    a.login.recovery_code = Some((a.user_id, "7K2M-9XQ4-PD3T-V8HB".into()));
                } else {
                    if mode != "inicial" {
                        let _ = a.db.set_pin(id, "captura-4821");
                        let _ = a.db.new_recovery_code(id);
                    }
                    a.user_id = None;
                    a.login.selected = Some(id);
                    a.login.forgot = true;
                }
            }
            // código del móvil: «--doble-factor» abre su activación para la Dra. Ruiz;
            // «--doble-factor entrar», el segundo paso de la pantalla de acceso
            if std::env::args().any(|x| x == "--doble-factor")
                && let Some(id) = a.db.users.iter().find(|u| u.name.starts_with("Dra. Ruiz")).map(|u| u.id)
            {
                let secret = totp::new_secret().unwrap_or_default();
                if arg("--doble-factor").as_deref() == Some("entrar") {
                    if let Some(u) = a.db.users.iter_mut().find(|u| u.id == id) {
                        u.totp_secret = secret;
                    }
                    a.user_id = None;
                    a.login.selected = Some(id);
                    a.login.pending_code = Some(id);
                } else {
                    a.screen = app::Screen::Config;
                    a.lists.cfg_tab = screens::config::CfgTab::Usuarios;
                    a.login.edit_user = Some(id);
                    a.login.enroll = Some((id, secret, String::new()));
                }
            }
            if recetas_flag {
                a.docs_mode = 1;
            }
            // pantallas de la 0.2.4: ayuda, buscador, aceptados sin cita y primera entrada
            if let Some(n) = arg("--ayuda").and_then(|s| s.parse::<usize>().ok()) {
                a.help.show(screens::ayuda::Page::ALL[n.min(6)]);
            }
            if let Some(q) = arg("--buscar") {
                a.search = q;
            }
            if shot_mode && std::env::args().any(|x| x == "--sin-cita") {
                // en los datos de ejemplo todos tienen cita
                let today = a.today;
                a.db.appointments.retain(|x| x.date <= today);
                for b in a.db.budgets.iter().filter(|b| b.state == model::BudgetState::Pendiente).map(|b| b.id).collect::<Vec<_>>() {
                    a.db.accept_budget(b, today - chrono::Duration::days(12));
                }
                buscador::open(&mut a, buscador::Target::Do(buscador::Cmd::SinCita));
            }
            // aviso de lo que falta por enviar a la AEAT
            if shot_mode && std::env::args().any(|x| x == "--sin-enviar") {
                a.db.verifactu.enabled = true;
                for i in a.db.invoices.iter_mut().rev().take(3) {
                    i.aeat.state = "ErrorConexion".into();
                }
            }
            if shot_mode && std::env::args().any(|x| x == "--bienvenida") {
                a.login.welcome = Some(screens::login::Welcome::of(a.user_id));
            }
            // lo borrado, y el tamaño de letra (en %)
            if shot_mode && std::env::args().any(|x| x == "--papelera") {
                a.trash = screens::papelera::Trash::sample(&a.db);
            }
            if let Some(z) = arg("--letra").and_then(|s| s.parse::<u16>().ok()) {
                a.display.zoom = z;
            }
            if let Some(r) = arg("--report").and_then(|s| s.parse::<usize>().ok()) {
                a.lists.report_tab = r;
                a.lists.report_from = a.today - chrono::Duration::days(3650);
            }
            if let Some(d) = arg("--dialog") {
                a.open_dialog_by_name(&d);
            }
            // el ordenador principal, encontrado en la red, y el mensaje a Veodar
            if shot_mode && std::env::args().any(|x| x == "--encontrado") {
                let f = encontrar::Found { name: "RECEPCION".into(), address: "192.168.1.40:8899".into(), pin: "ab".repeat(32) };
                a.tools.puesto.st.server = f.address.clone();
                a.tools.puesto.search.found = Some(vec![f]);
            }
            if shot_mode && std::env::args().any(|x| x == "--pedir-ayuda") {
                screens::pedir_ayuda::open(&mut a, screens::pedir_ayuda::Topic::Datos);
            }
            if arg("--scroll").as_deref() == Some("telefonia") {
                a.phone.scroll_here = true;
                a.lists.cfg_tab = screens::config::CfgTab::Telefonia;
            }
            if arg("--scroll").as_deref() == Some("whatsapp") {
                a.wa.scroll_here = true;
                a.lists.cfg_tab = screens::config::CfgTab::Whatsapp;
            }
            // abrir un apartado de Configuración por su nombre (p. ej. «--ajustes receta»)
            if let Some(name) = arg("--ajustes") {
                let f = model::fold(&name);
                if let Some(t) = screens::config::CfgTab::GROUPS.iter().flat_map(|g| g.1.iter()).find(|t| model::fold(t.label()).contains(&f)) {
                    screens::config::open(&mut a, *t);
                }
            }
            // fichero ya leído en Configuración › Importar («--ajustes importar --importar pacientes.csv»)
            if let Some(f) = arg("--importar")
                && let Ok(s) = extra::read_table(&f)
            {
                a.imp.map = extra::guess_mapping(a.imp.kind, &s.headers);
                a.imp.path = f;
                a.imp.sheet = Some(s);
            }
            // migración: hojas de una carpeta («--ajustes importar --migracion carpeta [--simulacro]»)
            if let Some(dir) = arg("--migracion") {
                let _ = a.imp.mig.load_folder(&dir);
                if std::env::args().any(|x| x == "--simulacro") {
                    let rep = migracion::dry_run(&a.db, &a.imp.mig.src(), &a.imp.mig.options(a.today));
                    a.imp.mig.status = format!("Simulacro: {}", rep.summary());
                    a.imp.mig.report = Some((true, rep));
                    a.imp.mig.fresh = true;
                }
            }
            if let Some(n) = call_arg {
                screens::llamadas::incoming(&mut a, &n);
            }
            Ok(Box::new(a))
        }),
    )
}
