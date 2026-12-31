//! Pruebas de pantalla de las mejoras de la 0.2.3: elegir ficheros, ayuda,
//! menú, logo, buscador, aceptados sin cita, tarjeta de cita y primer arranque.

use crate::app::{App, PatTab, Screen};
use crate::elegir::{self, What};
use crate::ui_tests::{laptop, steps};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("vd_mejoras_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Dibuja hasta que se cumpla (lo que va en otro hilo tarda un momento).
fn until(h: &mut Harness<'static, App>, what: &str, ok: impl Fn(&App) -> bool) {
    for _ in 0..200 {
        h.step();
        if ok(h.state()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("no llega: {what}");
}

fn png(path: &Path) {
    image::RgbImage::from_pixel(8, 6, image::Rgb([120, 90, 60])).save(path).unwrap();
}

/// La radiografía elegida en un USB se guarda en la carpeta del paciente: al
/// sacar el USB se sigue viendo.
#[test]
fn a_chosen_image_survives_when_the_usb_is_removed() {
    let usb = tmp("usb");
    let file = usb.join("PANO de Carlos.PNG");
    png(&file);
    let mut h = laptop();
    h.state_mut().open_patient(101, PatTab::Imagenes);
    steps(&mut h, 4);
    elegir::tests::will_choose(Some(file.clone()));
    h.get_by_label("📂 Elegir…").click();
    steps(&mut h, 3);
    assert_eq!(elegir::tests::asked(), [What::File(elegir::IMAGES)]);
    assert_eq!(h.state().img.new_path, file.display().to_string());
    assert_eq!(h.state().img.new_kind, crate::model::ImageKind::Panoramica, "el tipo, por el nombre");
    let before = h.state().db.images.len();
    h.get_by_label("Añadir").click();
    until(&mut h, "la imagen en la galería", |a| a.db.images.len() == before + 1);
    std::fs::remove_dir_all(&usb).unwrap();
    let a = h.state();
    let img = a.db.images.iter().max_by_key(|i| i.id).unwrap();
    assert_eq!((img.patient_id, img.kind), (101, crate::model::ImageKind::Panoramica));
    assert!(Path::new(&img.path).starts_with(a.db.patient_image_dir(101)), "{}", img.path);
    assert!(image::open(&img.path).is_ok(), "se sigue viendo sin el USB");
    assert!(a.img.new_path.is_empty());
}

/// Cancelar la ventana deja el campo como estaba.
#[test]
fn cancelling_the_window_changes_nothing() {
    let mut h = laptop();
    h.state_mut().open_patient(101, PatTab::Imagenes);
    h.state_mut().img.new_path = "/tmp/escrita.png".into();
    steps(&mut h, 4);
    elegir::tests::will_choose(None);
    h.get_by_label("📂 Elegir…").click();
    steps(&mut h, 3);
    assert_eq!(h.state().img.new_path, "/tmp/escrita.png");
    assert_eq!(elegir::tests::asked().len(), 1);
    // y se puede volver a pulsar
    h.get_by_label("📂 Elegir…").click();
    steps(&mut h, 3);
    assert_eq!(elegir::tests::asked().len(), 1);
}

#[derive(Debug)]
struct Dropped(PathBuf);
impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

/// Varias fotos arrastradas de una vez entran en la ficha abierta; lo que no es
/// una imagen se dice y no entra.
#[test]
fn images_dropped_on_the_record_go_into_its_gallery() {
    let d = tmp("soltar");
    for n in ["foto frontal.png", "foto lateral.png"] {
        png(&d.join(n));
    }
    std::fs::write(d.join("lista.xlsx"), b"x").unwrap();
    let mut h = laptop();
    h.state_mut().open_patient(101, PatTab::Imagenes);
    steps(&mut h, 4);
    h.input_mut().hovered_files.push(egui::HoveredFile { path: Some(d.join("foto frontal.png")), mime: String::new() });
    h.step();
    assert!(h.query_by_label_contains("Suelte las imágenes").is_some());
    h.input_mut().hovered_files.clear();
    let before = h.state().db.images.len();
    for n in ["foto frontal.png", "foto lateral.png", "lista.xlsx"] {
        h.input_mut().dropped_files.push(std::sync::Arc::new(Dropped(d.join(n))));
    }
    until(&mut h, "las dos fotos", |a| a.db.images.len() == before + 2);
    let a = h.state();
    assert!(a.db.images.iter().rev().take(2).all(|i| i.patient_id == 101 && i.kind == crate::model::ImageKind::FotoIntraoral));
    let (text, ..) = a.toast.as_ref().expect("un aviso");
    assert!(text.contains("2 imágenes") && text.contains("«lista.xlsx» no es una imagen"), "{text}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Un DICOM de otra persona se añade (lo pide quien está delante), pero avisa.
#[test]
fn a_file_of_someone_else_warns() {
    let d = tmp("ajeno");
    let id = (0x0010, 0x0020, "LO", b"1001".to_vec());
    std::fs::write(d.join("corte.dcm"), crate::dicom::tests::synth(true, 4, 4, 0.0, 1, |_, _| 0, "1.2.840.10008.1.2.1", &[id])).unwrap();
    let mut h = laptop();
    h.state_mut().open_patient(101, PatTab::Imagenes);
    steps(&mut h, 3);
    let before = h.state().db.images.len();
    let ctx = h.ctx.clone();
    crate::screens::imagenes::add_files(h.state_mut(), &ctx, 101, vec![d.join("corte.dcm")], None, vec![]);
    until(&mut h, "el corte", |a| a.db.images.len() == before + 1);
    let (text, ..) = h.state().toast.as_ref().unwrap();
    assert!(text.contains("el fichero dice que es de"), "{text}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Los demás sitios en los que había que escribir una ruta: extracto del banco,
/// hoja que se importa, certificado, segunda copia y programas de los aparatos.
#[test]
fn every_path_field_has_its_button() {
    use crate::screens::config::{CfgTab, open};
    let mut h = laptop();
    let pick = |h: &mut Harness<'static, App>, label: &str, n: usize| {
        elegir::tests::asked();
        elegir::tests::will_choose(Some(PathBuf::from("/elegido/cosa.x")));
        h.get_all_by_label(label).nth(n).unwrap_or_else(|| panic!("falta «{label}»")).click();
        steps(h, 3);
        elegir::tests::asked()
    };
    h.state_mut().screen = Screen::Bancos;
    steps(&mut h, 3);
    assert_eq!(pick(&mut h, "📂 Elegir…", 0), [What::File(elegir::STATEMENTS)]);
    assert_eq!(h.state().bank.path, "/elegido/cosa.x");
    open(h.state_mut(), CfgTab::Importar);
    steps(&mut h, 3);
    assert_eq!(pick(&mut h, "📂 Elegir…", 0), [What::File(elegir::TABLES)]);
    open(h.state_mut(), CfgTab::Copias);
    steps(&mut h, 3);
    assert_eq!(pick(&mut h, "📂 Elegir carpeta…", 0), [What::Folder]);
    assert_eq!(h.state().db.config.backup_extra, "/elegido/cosa.x");
    assert!(h.state().dirty, "elegir también guarda");
}

// ───────────────────────── ayuda y atajos ─────────────────────────

fn press(h: &mut Harness<'static, App>, m: egui::Modifiers, k: egui::Key) {
    h.key_press_modifiers(m, k);
    steps(h, 4);
}

/// F1 abre la ayuda, buscar lleva al apartado y Esc la cierra.
#[test]
fn the_help_opens_with_f1_and_finds_answers() {
    let mut h = laptop();
    steps(&mut h, 3);
    press(&mut h, egui::Modifiers::NONE, egui::Key::F1);
    assert!(h.state().help.open);
    h.get_by_label_contains("Para el día a día de recepción");
    // se lee de arriba abajo y cabe en la ventana (salía todo en una fila)
    let (first, next) = (h.get_by_label_contains("Para el día a día de recepción").rect(), h.get_by_label("Entrar").rect());
    assert!(next.top() >= first.bottom() && first.left() > 300.0 && first.right() < 1366.0, "{first:?} {next:?}");
    h.state_mut().help.query = "olvidado contraseña direccion".into();
    steps(&mut h, 3);
    h.get_by_label("Instalación y red › Dirección ha olvidado la contraseña").click();
    steps(&mut h, 4);
    assert_eq!(h.state().help.page, crate::screens::ayuda::Page::Instalar);
    assert!(h.state().help.query.is_empty());
    h.get_by_label("Declaración responsable").click();
    steps(&mut h, 3);
    h.get_by_label_contains("Borrador sin suscribir");
    h.get_by_label("Acerca de VeodarDental").click();
    steps(&mut h, 3);
    h.get_by_label(&format!("Versión {}", env!("CARGO_PKG_VERSION")));
    press(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    assert!(!h.state().help.open);
}

/// La ayuda también se abre sin haber entrado: es donde hace falta si no se puede.
#[test]
fn the_help_opens_from_the_login_screen() {
    let mut h = laptop();
    h.state_mut().user_id = None;
    steps(&mut h, 3);
    h.get_by_label("Ayuda").click();
    steps(&mut h, 3);
    assert!(h.state().help.open);
    h.get_by_label_contains("Para el día a día de recepción");
    h.state_mut().help.show(crate::screens::ayuda::Page::Acerca);
    steps(&mut h, 3);
    assert!(h.query_by_label("Avisar cuando haya una versión nueva").is_none(), "los ajustes, solo quien ha entrado");
}

#[test]
fn shortcuts_open_things_and_never_lose_a_draft() {
    use crate::app::Dialog;
    let mut h = laptop();
    steps(&mut h, 3);
    press(&mut h, egui::Modifiers::COMMAND, egui::Key::N);
    assert!(matches!(h.state().dialog, Dialog::Appointment(_)), "Ctrl+N: nueva cita");
    // con la cita a medias, otro atajo no la quita
    if let Dialog::Appointment(d) = &mut h.state_mut().dialog {
        d.a.reason = "a medias".into();
    }
    press(&mut h, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::N);
    press(&mut h, egui::Modifiers::COMMAND, egui::Key::L);
    assert!(h.state().user_id.is_some() && matches!(&h.state().dialog, Dialog::Appointment(d) if d.a.reason == "a medias"));
    h.state_mut().dialog = Dialog::None;
    steps(&mut h, 3);
    press(&mut h, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::N);
    assert!(matches!(h.state().dialog, Dialog::NewPatient(_)), "Ctrl+Mayús+N: nuevo paciente");
    h.state_mut().dialog = Dialog::None;
    steps(&mut h, 3);
    press(&mut h, egui::Modifiers::COMMAND, egui::Key::L);
    assert!(h.state().user_id.is_none(), "Ctrl+L: bloquea");
}

// ───────────────────────── buscador ─────────────────────────

fn search(h: &mut Harness<'static, App>, text: &str) -> Vec<String> {
    h.state_mut().search = text.into();
    steps(h, 3);
    let a = h.state();
    crate::buscador::find(a, text).into_iter().map(|x| if x.kind.is_empty() { x.text } else { format!("{}  ·  {}", x.text, x.kind) }).collect()
}

#[test]
fn the_search_box_finds_screens_settings_and_help() {
    use crate::screens::config::CfgTab;
    let mut h = laptop();
    steps(&mut h, 3);
    assert_eq!(search(&mut h, "arqueo")[0], "Caja  ·  Pantalla");
    h.get_by_label("Caja  ·  Pantalla").click();
    steps(&mut h, 4);
    assert_eq!(h.state().screen, Screen::Caja);
    assert!(h.state().search.is_empty());
    assert_eq!(search(&mut h, "copias")[0], "Copias de seguridad  ·  Configuración");
    h.get_by_label("Copias de seguridad  ·  Configuración").click();
    steps(&mut h, 4);
    assert_eq!((h.state().screen, h.state().lists.cfg_tab), (Screen::Config, CfgTab::Copias));
    // un paciente va siempre primero
    let name = h.state().db.patient(101).unwrap().full_name();
    let list = search(&mut h, &name);
    assert!(list[0].starts_with(&name), "{list:?}");
    // lo que no tiene pantalla, en la ayuda
    let list = search(&mut h, "olvidado contraseña direccion");
    assert_eq!(list[0], "Dirección ha olvidado la contraseña  ·  Ayuda", "{list:?}");
    assert!(list.iter().all(|x| x.ends_with("Ayuda")), "{list:?}");
    // Intro abre el primero, con Ctrl+F y el teclado
    h.state_mut().search.clear();
    press(&mut h, egui::Modifiers::COMMAND, egui::Key::F);
    h.event(egui::Event::Text("laborat".into()));
    steps(&mut h, 3);
    press(&mut h, egui::Modifiers::NONE, egui::Key::Enter);
    assert_eq!(h.state().screen, Screen::Laboratorio);
}

/// A Recepción no le salen las pantallas que no puede abrir.
#[test]
fn the_search_box_respects_permissions() {
    let mut h = laptop();
    let rec = h.state().db.users.iter().find(|u| u.profile == crate::users::Profile::Recepcion).unwrap().id;
    h.state_mut().user_id = Some(rec);
    steps(&mut h, 3);
    for q in ["copias", "informes", "gastos", "ajustes", "imagenes", "usuarios"] {
        let l = search(&mut h, q);
        assert!(l.iter().all(|x| x.ends_with("Ayuda") || x.ends_with("Acción")), "{q}: {l:?}");
    }
    assert_eq!(search(&mut h, "caja")[0], "Caja  ·  Pantalla");
}

// ───────────────────────── menú y logo ─────────────────────────

#[test]
fn a_screen_taken_off_the_menu_is_still_found() {
    let mut h = laptop();
    crate::screens::config::open(h.state_mut(), crate::screens::config::CfgTab::Clinica);
    steps(&mut h, 4);
    let buttons = |h: &Harness<'static, App>| h.query_all_by_role_and_label(egui::accesskit::Role::Button, "Ortodoncia").count();
    assert_eq!(buttons(&h), 1);
    let check = h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Ortodoncia");
    check.scroll_to_me();
    steps(&mut h, 6);
    h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Ortodoncia").click();
    steps(&mut h, 4);
    assert_eq!(h.state().db.config.hidden_screens, ["Ortodoncia"]);
    assert_eq!(buttons(&h), 0, "fuera del menú");
    assert!(h.query_by_role_and_label(egui::accesskit::Role::CheckBox, "Agenda").is_none(), "la agenda no se puede quitar");
    search(&mut h, "ortodoncia");
    h.get_by_label("Ortodoncia  ·  Pantalla").click();
    steps(&mut h, 4);
    assert_eq!(h.state().screen, Screen::Ortodoncia);
    assert_eq!(buttons(&h), 1, "mientras está abierta, se ve dónde se está");
}

#[test]
fn the_logo_goes_on_what_is_printed() {
    let d = tmp("logo");
    let file = d.join("logo.png");
    png(&file);
    let mut h = laptop();
    crate::screens::config::open(h.state_mut(), crate::screens::config::CfgTab::Clinica);
    steps(&mut h, 4);
    let pay = h.state().db.payments[0].id;
    let img = "<img src='data:image/png;base64,";
    assert!(!crate::screens::centros::receipt_html(h.state(), pay).unwrap().contains(img));
    h.get_by_label("📂 Elegir…").scroll_to_me();
    steps(&mut h, 6);
    elegir::tests::will_choose(Some(file.clone()));
    h.get_by_label("📂 Elegir…").click();
    until(&mut h, "el logo", |a| !a.db.config.logo.is_empty());
    let a = h.state();
    assert!(crate::screens::centros::receipt_html(a, pay).unwrap().contains(img));
    let doc = a.db.documents[0].clone();
    assert!(crate::doc_link::doc_html(&a.db, &doc).contains(img));
    assert!(crate::screens::agenda::card_html(&a.db, &a.db.appointments[0]).contains(img));
    // sin el fichero sigue estando: va con los datos
    std::fs::remove_dir_all(&d).unwrap();
    steps(&mut h, 3);
    h.get_by_label("Quitar logo").click();
    steps(&mut h, 3);
    assert!(h.state().db.config.logo.is_empty());
}

// ───────────────────────── citas ─────────────────────────

/// De Inicio a la lista, y de la lista a la cita con su tratamiento.
#[test]
fn an_accepted_treatment_without_appointment_gets_one() {
    use crate::app::Dialog;
    use crate::model::{BudgetState, TxState};
    let mut h = laptop();
    {
        let a = h.state_mut();
        let today = a.today;
        a.db.appointments.retain(|x| x.date < today);
        let b = a.db.budgets.iter().find(|b| b.state == BudgetState::Pendiente && !b.lines.is_empty()).unwrap().id;
        a.db.accept_budget(b, today);
        a.changed();
        a.screen = Screen::Inicio;
    }
    steps(&mut h, 4);
    let list = h.state().db.accepted_without_appt(h.state().today);
    assert!(!list.is_empty());
    let n = list.len();
    h.get_by_label(&if n == 1 { "1 paciente con tratamiento aceptado y sin cita".to_string() } else { format!("{n} pacientes con tratamiento aceptado y sin cita") }).click();
    steps(&mut h, 4);
    assert!(h.state().screen == Screen::Presupuestos && h.state().lists.budget_no_appt);
    let x = list[0].clone();
    let (d, found) = crate::screens::presupuestos::appointment_for(h.state(), &x);
    assert_eq!((d.a.patient_id, d.a.treatment_code.as_str(), d.a.reason.as_str()), (Some(x.patient_id), x.code.as_str(), x.what[0].as_str()));
    assert!(found && d.a.date > h.state().today && h.state().db.is_free(d.a.doctor_id, d.a.date, d.a.start, d.a.end(), None), "en un hueco libre");
    h.state_mut().dialog = Dialog::Appointment(d);
    steps(&mut h, 4);
    h.get_by_label("Guardar cita").click();
    steps(&mut h, 4);
    let a = h.state();
    assert!(a.db.accepted_without_appt(a.today).iter().all(|y| y.patient_id != x.patient_id), "ya tiene cita");
    assert!(a.db.entries.iter().any(|e| e.patient_id == x.patient_id && e.state == TxState::Previsto), "darle cita no da por hecho el tratamiento");
}

#[test]
fn the_appointment_card_says_when_and_not_why() {
    let h = laptop();
    let a = h.state();
    let mut ap = a.db.appointments.iter().find(|x| x.patient_id.is_some()).unwrap().clone();
    ap.reason = "Extracción <secreta>".into();
    let html = crate::screens::agenda::card_html(&a.db, &ap);
    assert!(html.contains(&ap.start.format("%H:%M").to_string()) && html.contains(&crate::model::long_date(ap.date)[1..]), "{html}");
    assert!(html.contains(&a.db.patient_name(ap.patient_id.unwrap())) && html.contains(&a.db.config.phone));
    assert!(!html.contains("Extracción") && !html.contains("secreta"), "no dice a qué viene");
    // una primera visita sin ficha, con un nombre que intenta colar HTML
    (ap.patient_id, ap.free_name) = (None, "<script>alert(1)</script>".into());
    assert!(!crate::screens::agenda::card_html(&a.db, &ap).contains("<script>"));
}

// ───────────────────────── versión nueva y primera entrada ─────────────────────────

#[test]
fn a_new_version_is_announced_only_to_who_can_install_it() {
    let mut h = laptop();
    h.state_mut().screen = Screen::Inicio;
    h.state_mut().db.config.update_notice = true;
    steps(&mut h, 3);
    assert!(!h.state().news.busy(), "en las pruebas no se consulta nada");
    let text = "Hay una versión nueva de VeodarDental: la 99.1.0";
    assert!(h.query_by_label(text).is_none());
    h.state_mut().news.latest = Some("99.1.0".into());
    steps(&mut h, 3);
    h.get_by_label(text).click();
    steps(&mut h, 3);
    h.get_by_label("Descargar la versión nueva");
    h.get_by_label("Avisar cuando haya una versión nueva").click();
    steps(&mut h, 3);
    assert!(!h.state().db.config.update_notice, "se puede apagar");
    h.get_by_label("Cerrar").click();
    let rec = h.state().db.users.iter().find(|u| u.profile == crate::users::Profile::Recepcion).unwrap().id;
    h.state_mut().user_id = Some(rec);
    steps(&mut h, 3);
    assert!(h.query_by_label(text).is_none());
}

/// Primera entrada de Dirección: contraseña, código y cómo empezar.
fn first_login() -> Harness<'static, App> {
    let mut h = laptop();
    h.state_mut().user_id = None;
    h.state_mut().login.selected = Some(1);
    steps(&mut h, 3);
    h.state_mut().login.pin = "0000".into();
    h.get_by_label("Entrar").click();
    steps(&mut h, 4);
    let l = &mut h.state_mut().login;
    (l.new_pin, l.new_pin2) = ("empiezo72".into(), "empiezo72".into());
    steps(&mut h, 2);
    h.get_by_label("Guardar").click();
    steps(&mut h, 4);
    assert!(h.query_by_label("¿Cómo quiere empezar?").is_none(), "antes, que apunte el código");
    h.get_by_label("Ya lo he apuntado").click();
    steps(&mut h, 4);
    h.get_by_label("¿Cómo quiere empezar?");
    h
}

#[test]
fn the_first_login_starts_the_own_clinic() {
    let mut h = first_login();
    let treatments = h.state().db.treatments.len();
    // sin nombre no se empieza
    h.get_by_label("Empezar con mi clínica").click();
    steps(&mut h, 3);
    assert!(!h.state().db.patients.is_empty());
    {
        let w = h.state_mut().login.welcome.as_mut().unwrap();
        (w.name, w.nif, w.phone) = ("Clínica Dental Prueba".into(), "B14287719".into(), "950 111 222".into());
    }
    steps(&mut h, 3);
    h.get_by_label("El NIF no es válido: revise la letra o el número final.");
    h.state_mut().login.welcome.as_mut().unwrap().nif = "b14287718".into();
    steps(&mut h, 3);
    h.get_by_label("Empezar con mi clínica").click();
    steps(&mut h, 4);
    let a = h.state();
    assert!(a.db.patients.is_empty() && a.db.appointments.is_empty() && a.db.invoices.is_empty());
    assert_eq!((a.db.config.name.as_str(), a.db.config.nif.as_str(), a.db.config.phone.as_str()), ("Clínica Dental Prueba", "B14287718", "950 111 222"));
    assert!(a.db.config.address.is_empty() && a.db.config.email.is_empty(), "nada de la clínica de ejemplo");
    assert_eq!(a.db.treatments.len(), treatments);
    assert!(!a.db.config.update_notice, "no se activa sin marcarlo");
    assert!(a.login.welcome.is_none() && a.screen == Screen::Config);
    assert_eq!(a.lists.cfg_tab, crate::screens::config::CfgTab::Marcha);
    // y entra con su contraseña
    assert!(h.state_mut().db.user(1).unwrap().recovery_hash.len() > 10);
}

#[test]
fn the_first_login_can_keep_the_example_clinic() {
    let mut h = first_login();
    let n = h.state().db.patients.len();
    h.get_by_label("Conocer el programa con los datos de ejemplo").click();
    steps(&mut h, 4);
    assert!(h.state().login.welcome.is_none());
    assert_eq!(h.state().db.patients.len(), n);
}

/// Con algo propio ya apuntado (el caso de quien escribió), no se ofrece vaciar.
#[test]
fn a_clinic_already_in_use_is_not_offered_to_start_over() {
    let mut h = laptop();
    let a = h.state_mut();
    assert!(crate::golive::only_demo(&a.db));
    let mut mine = a.db.appointments[0].clone();
    (mine.id, mine.patient_id, mine.free_name) = (90_001, None, "Primera visita real".into());
    a.db.appointments.push(mine);
    assert!(!crate::golive::only_demo(&a.db));
    a.db.appointments.pop();
    let mut p = a.db.patients[0].clone();
    (p.id, p.first_name) = (90_002, "Marta".into());
    a.db.patients.push(p);
    assert!(!crate::golive::only_demo(&a.db));
}

/// La ficha del paciente de la barra de arriba no pisa los botones de la
/// derecha en ninguna anchura.
#[test]
fn the_top_bar_does_not_overlap_when_narrow() {
    for (w, hgt) in [(1100.0, 760.0), (1280.0, 720.0), (1280.0, 1024.0), (1366.0, 1080.0), (1500.0, 900.0), (1920.0, 1080.0)] {
        let mut h = Harness::builder().with_size(egui::vec2(w, hgt)).with_accessibility_check(false).allow_missing_glyphs().build_eframe(|cc| {
            let mut a = App::new(cc, Some(std::env::temp_dir().join("veodardental_test.png")), None, None, None);
            a.screenshot = None;
            a
        });
        let a = h.state_mut();
        a.user_id = Some(1);
        let pid = a.db.patients.iter().filter(|p| !p.alerts.is_empty()).max_by_key(|p| p.first_name.len()).unwrap().id;
        a.db.patients.iter_mut().find(|p| p.id == pid).unwrap().first_name = "Maximiliano Bartolomé".into();
        a.patient = Some(pid);
        steps(&mut h, 5);
        let pill = h.query_all_by_label_contains("⚠").map(|n| n.rect()).filter(|r| r.top() < 60.0).min_by(|a, b| a.left().total_cmp(&b.left())).unwrap();
        let menu = h.query_all_by_label_contains("⚠").map(|n| n.rect()).filter(|r| r.top() < 60.0).max_by(|a, b| a.left().total_cmp(&b.left())).unwrap();
        assert!(menu.left() > pill.left(), "{w}: son dos botones");
        assert!(pill.right() + 4.0 <= menu.left(), "{w}×{hgt}: la ficha {pill:?} pisa los botones {menu:?}");
    }
}

/// Lo que falta por enviar a la AEAT se ve en todas las pantallas, con cuántos
/// son, hasta que no queda ninguno (Orden HAC/1177/2024, art. 16.4).
#[test]
fn what_is_left_to_send_to_the_aeat_is_always_in_sight() {
    let mut h = laptop();
    {
        let a = h.state_mut();
        a.db.verifactu.enabled = true;
        for i in a.db.invoices.iter_mut() {
            i.aeat.state = "Correcto".into();
        }
        a.db.invoices[0].aeat.state = "ErrorConexion".into();
        // se cuenta cada 5 segundos: que cuente ya
        a.vf = Default::default();
        a.screen = Screen::Agenda;
    }
    steps(&mut h, 3);
    let bar = "⚠ VERI*FACTU: falta 1 registro por enviar a la AEAT";
    h.get_by_label(bar);
    h.state_mut().screen = Screen::Inicio;
    steps(&mut h, 3);
    h.get_by_label("VERI*FACTU: falta 1 registro por enviar a la AEAT");
    // en un portátil no se pisa con lo que hay a su derecha
    let right = h.get_by_label("Modo demostración (sin guardar)").rect();
    let r = h.get_by_label(bar).rect();
    assert!(r.right() <= right.left() && (r.center().y - right.center().y).abs() < 1.5, "{r:?} {right:?}");
    h.get_by_label(bar).click();
    steps(&mut h, 3);
    assert_eq!((h.state().screen, h.state().lists.fact_tab), (Screen::Facturas, 2));
    // enviado: se quita solo
    h.state_mut().db.invoices[0].aeat.state = "Correcto".into();
    h.state_mut().vf = Default::default();
    steps(&mut h, 3);
    assert!(h.query_by_label(bar).is_none());
}

/// El hueco se busca los días que haga falta: en víspera de festivo o con el día
/// siguiente completo se proponía mañana igualmente.
#[test]
fn the_gap_for_an_accepted_treatment_is_never_on_a_closed_day() {
    use crate::agenda_extra::Holiday;
    let mut h = laptop();
    let a = h.state_mut();
    let x = crate::sin_cita::NoAppt { patient_id: 101, budget_id: 1, accepted: a.today, what: vec!["Corona".into()], code: String::new(), doctor_id: 1, amount: 1.0, waiting: false };
    let first = crate::screens::presupuestos::appointment_for(a, &x).0.a.date;
    // ese día, festivo; el siguiente que valía, también
    for _ in 0..3 {
        let (d, found) = crate::screens::presupuestos::appointment_for(a, &x);
        assert!(found && a.db.is_free(d.a.doctor_id, d.a.date, d.a.start, d.a.end(), None), "{}", d.a.date);
        a.db.holidays.push(Holiday { date: d.a.date, name: "Fiesta local".into() });
    }
    assert!(crate::screens::presupuestos::appointment_for(a, &x).0.a.date > first);
    // sin ningún hueco se dice
    for k in 1..=60 {
        a.db.holidays.push(Holiday { date: a.today + chrono::Duration::days(k), name: "Cerrado".into() });
    }
    assert!(!crate::screens::presupuestos::appointment_for(a, &x).1);
}

/// Un paciente de ejemplo con una imagen que se está añadiendo a su ficha (cada
/// prueba con el suyo: la carpeta es la misma para todas).
fn adding_one(name: &str, pid: u32) -> (Harness<'static, App>, PathBuf, usize) {
    let dir = std::env::temp_dir().join(format!("vd_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{name}.png"));
    png(&file);
    let mut h = laptop();
    h.state_mut().open_patient(pid, PatTab::Imagenes);
    steps(&mut h, 3);
    let n = h.state().db.images.len();
    let ctx = h.ctx.clone();
    crate::screens::imagenes::add_files(h.state_mut(), &ctx, pid, vec![file.clone()], None, vec![]);
    (h, file, n)
}

/// Quitar una imagen es para siempre: antes el fichero se quedaba en la carpeta
/// del paciente y volvía a entrar solo.
#[test]
fn a_removed_image_does_not_come_back() {
    let (mut h, _, n) = adding_one("quitar", 103);
    until(&mut h, "la imagen", |a| a.db.images.len() == n + 1);
    steps(&mut h, 3);
    let path = PathBuf::from(&h.state().db.images.iter().max_by_key(|i| i.id).unwrap().path);
    let dir = h.state().db.patient_image_dir(103);
    assert!(path.starts_with(&dir) && dir.ends_with("ejemplo-1004"), "un paciente de ejemplo no usa la carpeta del 1004 de verdad: {path:?}");
    h.get_by_label("Quitar").scroll_to_me();
    steps(&mut h, 6);
    h.get_by_label("Quitar").click();
    steps(&mut h, 3);
    assert_eq!(h.state().db.images.len(), n);
    assert!(!path.exists() && dir.join(elegir::REMOVED).join(path.file_name().unwrap()).exists(), "queda aparte");
    assert_eq!(crate::screens::imagenes::import_folder(h.state_mut(), 103), 0);
    assert_eq!(h.state().db.images.len(), n);
}

/// Con la pantalla bloqueada no sale ningún aviso con nombres, y lo que se estaba
/// copiando entra en la ficha cuando alguien vuelve.
#[test]
fn what_was_being_copied_waits_for_someone_to_come_in() {
    let (mut h, _, n) = adding_one("bloqueo", 104);
    let who = h.state_mut().user_id.take();
    h.state_mut().toast = None;
    until(&mut h, "la copia", |a| !crate::screens::imagenes::adding(a));
    steps(&mut h, 3);
    assert!(h.state().toast.is_none() && h.state().db.images.len() == n);
    h.state_mut().user_id = who;
    until(&mut h, "la imagen", |a| a.db.images.len() == n + 1);
    assert!(h.state().toast.is_some());
}

/// Cerrar la ventana a media copia espera a que la imagen esté en la ficha.
#[test]
fn closing_waits_for_the_images() {
    let (mut h, _, n) = adding_one("cerrar", 105);
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
    h.step();
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.clear();
    until(&mut h, "la imagen", |a| a.db.images.len() == n + 1);
    assert!(!crate::screens::imagenes::adding(h.state()));
}

/// El número de un paciente nuevo no puede ser el de una carpeta con imágenes de
/// otro (borrado, o de antes de vaciar la clínica).
#[test]
fn a_number_with_images_is_not_given_again() {
    let mut db = crate::model::Db::sample(crate::model::today());
    for p in db.patients.iter_mut() {
        p.history_no += 7_000_000;
    }
    let n = db.next_history_no();
    let dir = crate::model::images_dir().join(n.to_string());
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(db.next_history_no(), n, "vacía, se puede usar");
    std::fs::write(dir.join("a.png"), "x").unwrap();
    assert_eq!(db.next_history_no(), n + 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// En una pantalla pequeña caben los filtros con el número puesto.
#[test]
fn the_budget_filters_fit_with_the_count() {
    for hgt in [720.0, 1024.0] {
        let mut h = laptop();
        h.set_size(egui::vec2(1280.0, hgt));
        let a = h.state_mut();
        let today = a.today;
        a.db.appointments.clear();
        for b in a.db.budgets.iter().map(|b| b.id).collect::<Vec<_>>() {
            a.db.accept_budget(b, today);
        }
        a.changed();
        a.screen = Screen::Presupuestos;
        steps(&mut h, 4);
        let n = h.state_mut().no_appt().len();
        let r = h.get_by_label(&format!("Aceptados sin cita ({n})")).rect();
        assert!(n > 0 && r.right() < 1262.0, "{hgt}: {r:?}");
    }
}

/// La copia de las imágenes se ve en «Copias de seguridad», y lo que falta
/// vuelve con el botón, sin tocar lo que ya está.
#[test]
fn missing_images_come_back_from_the_copies_screen() {
    use crate::screens::config::{CfgTab, open};
    let d = tmp("copias_imagenes");
    let images = crate::model::images_dir();
    let (lost, kept) = (images.join("901").join("perdida.png"), images.join("901").join("queda.png"));
    std::fs::create_dir_all(images.join("901")).unwrap();
    png(&lost);
    png(&kept);
    let mut h = laptop();
    h.state_mut().db.config.backup_extra.clear();
    h.state_mut().persist = true;
    h.state_mut().image_copy.now();
    let copied = crate::tools::backup_dir().join("imagenes_copia");
    until(&mut h, "la copia de las imágenes", |a| !a.image_copy.working());
    assert!(copied.is_dir() && h.state().backup.images_error.is_none(), "{:?}", h.state().backup.images_error);
    h.state_mut().persist = false;
    std::fs::remove_file(&lost).unwrap();
    std::fs::write(&kept, b"retocada").unwrap();
    open(h.state_mut(), CfgTab::Copias);
    steps(&mut h, 3);
    assert!(h.query_by_label("Abrir la carpeta de imágenes").is_some());
    assert!(h.query_by_label_contains("no llevan las radiografías").is_none(), "el aviso antiguo");
    h.get_by_label("Recuperar las imágenes que faltan").scroll_to_me();
    steps(&mut h, 3);
    h.get_by_label("Recuperar las imágenes que faltan").click();
    until(&mut h, "las imágenes recuperadas", |a| a.tools.images_msg.is_some());
    let (ok, text) = h.state().tools.images_msg.clone().unwrap();
    assert!(ok && lost.is_file(), "{text}");
    assert_eq!(std::fs::read(&kept).unwrap(), b"retocada", "lo que ya estaba no se toca");
    let _ = std::fs::remove_dir_all(&d);
}

/// Quien llega y avisa con el móvil pasa solo a la sala de espera.
#[test]
fn a_patient_who_scans_the_code_goes_to_the_waiting_room() {
    let mut h = laptop();
    let now = chrono::Local::now().naive_local();
    let a = h.state_mut();
    a.db.booking.enabled = true;
    a.db.booking.station = crate::screens::cita_online::me();
    a.db.booking.port = 0;
    a.db.booking.arrival = true;
    a.db.booking.arrival_code = crate::portal::new_token();
    let p = a.db.patients.iter_mut().find(|p| p.id == 101).unwrap();
    (p.mobile, p.birth) = ("600 111 222".into(), chrono::NaiveDate::from_ymd_opt(1980, 5, 7));
    a.db.appointments.retain(|x| x.patient_id != Some(101));
    let mut x = a.db.appointments[0].clone();
    (x.id, x.date, x.start, x.patient_id, x.state, x.arrived_at) = (99_001, now.date(), now.time(), Some(101), crate::model::ApptState::Confirmada, None);
    a.db.appointments.push(x);
    let code = a.db.booking.arrival_code.clone();
    until(&mut h, "la página", |a| a.booking.server.is_some());
    let port = h.state().booking.server.as_ref().unwrap().port;
    let r = ureq::post(&format!("http://127.0.0.1:{port}/api/llegada/{code}")).set("Content-Type", "application/x-www-form-urlencoded").send_string("movil=600111222&nacimiento=7/5/1980").unwrap();
    assert_eq!(r.status(), 200);
    let state = |a: &App| a.db.appointments.iter().find(|x| x.id == 99_001).map(|x| (x.state, x.arrived_at.is_some()));
    until(&mut h, "la sala de espera", |a| state(a) == Some((crate::model::ApptState::SalaEspera, true)));
    let (text, ..) = h.state().toast.as_ref().expect("un aviso");
    assert!(text.contains("ha llegado"), "{text}");
}

/// Tras restaurar una copia antigua, un paciente nuevo no recibe el número de
/// otro que sigue en la papelera: lo recuperado acabaría en su ficha.
#[test]
fn a_restored_old_copy_does_not_reuse_the_numbers_of_the_bin() {
    use crate::model::Db;
    let mut h = laptop();
    steps(&mut h, 2);
    let a = h.state_mut();
    let old = Db::sample(crate::model::today());
    let mut later = a.db.next_id;
    for _ in 0..30 {
        later = a.db.new_id();
    }
    std::fs::create_dir_all(Db::path().parent().unwrap()).unwrap();
    a.restore(old.clone(), "ensayo").unwrap();
    assert!(old.next_id < later && a.db.new_id() > later);
    // y si los datos no se habían podido abrir, solo lo sabe la papelera
    let gone = crate::sync::Change { field: "appointments".into(), key: Some((later + 500).to_string()), before: Some(format!(r#"{{"id":{},"patient_id":{}}}"#, later + 500, later + 900)), after: None };
    crate::papelera::note(&Db::path(), &[gone], "Ana", crate::model::now()).unwrap();
    a.restore(old, "ensayo").unwrap();
    assert!(a.db.new_id() > later + 900);
}

/// Antes de compartir las imágenes de antes, se ve de qué carpetas saldrán: la
/// ruta la pudo escribir otra persona.
#[test]
fn before_sharing_old_images_the_folders_are_shown() {
    let mut h = laptop();
    let a = h.state_mut();
    a.remote = Some(crate::server::Remote::new("127.0.0.1:9", "CLAVE", 0));
    for (id, p) in [(920_001, "/home/ana/Escritorio/nominas.pdf".to_string()), (920_002, crate::model::images_dir().join("1001").join("rx.jpg").display().to_string())] {
        a.db.images.push(crate::compartidas::tests::image(id, Path::new(&p), ""));
    }
    a.screen = Screen::Imagenes;
    steps(&mut h, 3);
    assert!(h.query_by_label("Compartir las imágenes de este ordenador").is_some());
    assert!(h.query_by_label("/home/ana/Escritorio").is_none());
    h.get_by_label_contains("Carpetas de las que se mandarán").click();
    steps(&mut h, 20);
    assert!(h.query_by_label("/home/ana/Escritorio").is_some());
    let own = crate::model::images_dir().join("1001").display().to_string();
    assert!(h.query_by_label(&own).is_none(), "la suya no hace falta decirla");
}
