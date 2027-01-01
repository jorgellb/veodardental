//! Pruebas de pantalla de las mejoras de la 0.2.5: elegir ficheros, ayuda,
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
    h.get_all_by_label("📂 Elegir…").next().unwrap().scroll_to_me();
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
    h.get_by_label_contains("por llamar (").click();
    steps(&mut h, 4);
    assert_eq!(h.state().screen, Screen::Llamar);
    h.get_by_label(&format!("Aceptados sin cita ({n})"));
    crate::buscador::open(h.state_mut(), crate::buscador::Target::Do(crate::buscador::Cmd::SinCita));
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

/// El programa no hace facturas: ni en la ficha ni en «Gestoría» hay con qué, y
/// sin facturas de antes no se habla de ellas.
#[test]
fn nowhere_can_an_invoice_be_made() {
    let mut h = laptop();
    h.state_mut().open_patient(101, PatTab::Cuenta);
    steps(&mut h, 3);
    for gone in ["Emitir", "Rectificar", "VERI*FACTU"] {
        assert!(h.query_all_by_label_contains(gone).next().is_none(), "ficha: {gone}");
    }
    assert!(h.query_by_label("Facturas anteriores").is_none());
    h.state_mut().screen = Screen::Gestoria;
    steps(&mut h, 3);
    for (tab, title) in [(None, "Los tratamientos del mes en un fichero para su programa: ella los importa y hace las facturas"), (Some("Listado del mes"), "Listado para la gestoría")] {
        if let Some(t) = tab {
            h.get_by_label(t).click();
            steps(&mut h, 3);
        }
        h.get_by_label(title);
        for gone in ["Emitir", "Rectificar", "VERI*FACTU", "Facturas anteriores"] {
            assert!(h.query_all_by_label_contains(gone).next().is_none(), "gestoría: {gone}");
        }
    }
}

/// «Gestoría»: el listado del último mes completo, quién no tiene NIF con el
/// acceso a su ficha, y al guardarlo queda dicho; si el mes cambia, se avisa.
#[test]
fn the_month_is_handed_over_to_the_accountant() {
    let mut h = laptop();
    let month = {
        let a = h.state_mut();
        let m = a.lists.gest_month;
        assert_eq!(m.next(), crate::gestoria::Month::of(a.today), "el último mes completo");
        for (pid, nif) in [(101, ""), (102, "12345678Z")] {
            let p = a.db.patient_mut(pid).unwrap();
            (p.nif, p.payer) = (nif.into(), Default::default());
            let e = a.db.add_entry(pid, "0101", vec![], vec![], crate::model::TxState::Realizado, 1, m.first());
            a.db.entries.iter_mut().find(|x| x.id == e).unwrap().price = 50.0;
        }
        // que solo falte el de una persona
        let first = m.first();
        for p in a.db.patients.iter_mut().filter(|p| p.id != 101 && p.nif.trim().is_empty()) {
            p.nif = "12345678Z".into();
        }
        for p in a.db.patients.iter_mut().filter(|p| !p.payer.is_empty() && p.payer.nif.trim().is_empty()) {
            p.payer.nif = "12345678Z".into();
        }
        a.screen = Screen::Gestoria;
        first
    };
    steps(&mut h, 3);
    h.get_by_label("Listado del mes").click();
    steps(&mut h, 3);
    h.get_by_label("⚠ A una persona le falta el NIF:");
    h.get_by_label("⬇ Guardar en Excel").click();
    steps(&mut h, 3);
    let file = crate::screens::gestoria::folder().join(format!("gestoria_{}.xlsx", crate::gestoria::Month::of(month).key()));
    assert!(file.exists(), "{}", file.display());
    h.get_by_label_contains("Guardado el ");
    assert!(h.query_all_by_label_contains("El mes ha cambiado").next().is_none());
    {
        let a = h.state_mut();
        let e = a.db.add_entry(102, "0101", vec![], vec![], crate::model::TxState::Realizado, 1, month);
        a.db.entries.iter_mut().find(|x| x.id == e).unwrap().price = 10.0;
    }
    steps(&mut h, 3);
    h.get_by_label_contains("El mes ha cambiado desde entonces");
    let name = h.state().db.patient_name(101);
    h.get_all_by_label(&name).next().unwrap().click();
    steps(&mut h, 3);
    assert_eq!((h.state().patient, h.state().screen), (Some(101), Screen::Pacientes));
    let _ = std::fs::remove_file(file);
}

/// «Enviar a la gestoría»: se elige su programa, salen sus ficheros en una carpeta y
/// lo enviado no vuelve a salir; sin los códigos que hacen falta no se envía nada, y
/// lo que cambia después se dice hasta que se avisa.
#[test]
fn the_month_is_sent_in_the_format_of_the_accountants_program() {
    let mut h = laptop();
    let (month, entry) = {
        let a = h.state_mut();
        let m = a.lists.gest_month;
        a.db.entries.retain(|e| e.date < m.first() && !m.prev().has(e.date));
        let e = a.db.add_entry(101, "0101", vec![], vec![], crate::model::TxState::Realizado, 1, m.first());
        a.db.entries.iter_mut().find(|x| x.id == e).unwrap().price = 50.0;
        a.db.config.advisor.program = "Sage50".into();
        a.screen = Screen::Gestoria;
        (m, e)
    };
    steps(&mut h, 3);
    h.get_by_label("⚠ Pida a su gestoría: Código de artículo, Primer código de cliente.");
    h.get_by_label("⬇ Preparar el envío").click();
    steps(&mut h, 3);
    assert!(h.state().db.entries.iter().all(|e| e.advisor.is_none()), "sin los códigos, no");
    let a = &mut h.state_mut().db.config.advisor;
    (a.article, a.first_client) = ("0001".into(), "43000000".into());
    steps(&mut h, 3);
    let dir = |program: &str| crate::screens::gestoria::folder().join(format!("{}_envio-001_{program}", month.key()));
    h.get_by_label("⬇ Preparar el envío").click();
    steps(&mut h, 3);
    for f in ["albaranes.xlsx", "clientes.xlsx", "LEEME.txt"] {
        assert!(dir("Sage50").join(f).exists(), "{f}");
    }
    h.get_by_label_contains("Envío 1 · ");
    h.get_by_label("Todo lo de este mes está enviado.");
    // el mismo envío, para otro programa
    h.state_mut().db.config.advisor.program = "FactuSol".into();
    steps(&mut h, 2);
    h.get_by_label("Sacarlo otra vez").click();
    steps(&mut h, 3);
    assert!(!dir("FactuSol").exists(), "ese código de cliente no cabe en FactuSol");
    h.state_mut().db.config.advisor.first_client.clear();
    steps(&mut h, 2);
    h.get_by_label("Sacarlo otra vez").click();
    steps(&mut h, 3);
    for f in ["CLI.xlsx", "ALB.xlsx", "LAL.xlsx", "LEEME.txt"] {
        assert!(dir("FactuSol").join(f).exists(), "{f}");
    }
    assert_eq!(crate::albaranes::batches(&h.state().db, month).len(), 1);
    h.state_mut().db.entries.iter_mut().find(|e| e.id == entry).unwrap().price = 40.0;
    steps(&mut h, 3);
    h.get_by_label_contains("50,00 € → 40,00 €");
    h.get_by_label("Ya lo he avisado").click();
    steps(&mut h, 3);
    assert!(h.query_by_label("Ya lo he avisado").is_none());
    for p in ["Sage50", "FactuSol"] {
        let _ = std::fs::remove_dir_all(dir(p));
    }
}

/// Con un programa que no está en la lista: se carga su plantilla, se ve qué va en
/// cada columna y el envío sale con ellas. Un fichero que no lo es no cambia nada.
#[test]
fn the_month_is_sent_with_the_template_of_any_other_program() {
    use crate::plantilla::{Field, tests as plantilla};
    let mut h = laptop();
    let month = {
        let a = h.state_mut();
        let m = a.lists.gest_month;
        a.db.entries.retain(|e| e.date < m.first() && !m.prev().has(e.date));
        let e = a.db.add_entry(101, "0101", vec![], vec![], crate::model::TxState::Realizado, 1, m.first());
        a.db.entries.iter_mut().find(|x| x.id == e).unwrap().price = 50.0;
        a.db.config.advisor.program = "Plantilla".into();
        a.screen = Screen::Gestoria;
        m
    };
    steps(&mut h, 3);
    h.get_by_label_contains("⚠ Pida a su gestoría la plantilla de su programa");
    let choose = |h: &mut Harness<'static, App>, name: &str, text: &str| {
        elegir::tests::will_choose(Some(plantilla::file(name, text.as_bytes())));
        h.get_by_label("📂 Elegir…").click();
        steps(h, 4);
    };
    choose(&mut h, "mia.csv", "Fecha*;Cliente*;Descripción;Importe;Almacén*;Nº factura\n");
    assert_eq!(elegir::tests::asked(), [What::File(elegir::TABLES)]);
    h.get_by_label("Plantilla «mia.csv», con 6 columnas");
    h.get_by_label("⚠ La plantilla las marca como obligatorias y van vacías: Almacén*.");
    h.get_by_label_contains("El número de la factura lo pone su gestoría");
    // lo que va a salir en cada una
    let name = h.state().db.patient_name(101);
    for want in ["Descripción", "50,00", &name] {
        assert!(h.query_all_by_label(want).next().is_some(), "{want}");
    }
    assert!(crate::ui_tests::offscreen(&h, 1366.0).is_empty(), "{:?}", crate::ui_tests::offscreen(&h, 1366.0));
    // se dice qué va en el almacén
    let t = h.state_mut().db.config.advisor.template.as_mut().unwrap();
    t.columns[4].set(Field::Text);
    t.columns[4].text = "GEN".into();
    steps(&mut h, 3);
    assert!(h.query_by_label_contains("obligatorias").is_none());
    h.get_by_label("Ocultar las columnas").click();
    steps(&mut h, 3);
    h.get_by_label("Ver las columnas ›");
    // un fichero que no es una plantilla: se dice, y sigue la de antes
    let before = h.state().db.config.advisor.template.clone();
    choose(&mut h, "carta.txt", "Hola, buenos días\n");
    assert_eq!(h.state().db.config.advisor.template, before);
    h.get_by_label("⬇ Preparar el envío").click();
    steps(&mut h, 3);
    let dir = crate::screens::gestoria::folder().join(format!("{}_envio-001_Plantilla", month.key()));
    let text = std::fs::read_to_string(dir.join("albaranes.csv")).unwrap();
    assert!(text.starts_with("Fecha*;Cliente*;Descripción;Importe;Almacén*;Nº factura\r\n") && text.contains(&format!(";{name};")) && text.ends_with(";50,00;GEN;\r\n"), "{text}");
    let _ = std::fs::remove_dir_all(dir);
}

/// El programa y su plantilla los cambia Dirección: los demás ven cuál es.
#[test]
fn only_management_changes_the_template() {
    let mut h = laptop();
    {
        let a = h.state_mut();
        (a.db.config.advisor.program, a.db.config.advisor.template) = ("Plantilla".into(), Some(crate::plantilla::tests::simple()));
        a.screen = Screen::Gestoria;
        a.lists.gest_codes = true;
    }
    steps(&mut h, 3);
    h.get_by_label("📂 Elegir…");
    let id = h.state().db.users.iter().find(|u| u.profile == crate::users::Profile::Recepcion).map(|u| u.id).unwrap();
    h.state_mut().user_id = Some(id);
    steps(&mut h, 3);
    h.get_by_label("Plantilla «Plantilla de ejemplo.xlsx», con 9 columnas");
    assert!(h.query_by_label("📂 Elegir…").is_none() && h.query_by_label("Ocultar las columnas").is_none());
}

/// Lo que se enviaba a la AEAT y no consta allí se dice en Inicio y lleva a las
/// facturas anteriores, hasta que Dirección dice que lo ha hablado.
#[test]
fn invoices_missing_at_the_aeat_are_told_until_handled() {
    let mut h = laptop();
    {
        let a = h.state_mut();
        a.db = crate::facturas_antiguas::sample(a.today);
        a.db.verifactu.enabled = true;
        a.db.verifactu.env = crate::verifactu::Env::Produccion;
        for i in a.db.invoices.iter_mut() {
            i.aeat.state = "Correcto".into();
        }
        a.db.invoices[0].aeat.state = "ErrorConexion".into();
        a.screen = Screen::Inicio;
    }
    steps(&mut h, 3);
    let notice = "1 factura de una versión anterior no consta en la AEAT: dígaselo a su gestoría";
    h.get_by_label(notice).click();
    steps(&mut h, 3);
    assert_eq!((h.state().screen, h.state().lists.fact_tab), (Screen::Gestoria, 2));
    // cuál es, y la lista con todas (las filas se dibujan y no se leen como texto)
    let code = h.state().db.invoices[0].code();
    h.get_by_label(&code);
    assert!(h.query_by_label("Sin facturas en el periodo.").is_none());
    h.get_by_label("Ya lo he hablado con la gestoría").click();
    steps(&mut h, 3);
    assert!(h.state().db.audit_log.iter().any(|a| a.action == "Facturas que no constan en la AEAT"));
    h.state_mut().screen = Screen::Inicio;
    steps(&mut h, 3);
    assert!(h.query_by_label(notice).is_none());
    // y la ficha de quien tiene facturas de antes las enseña
    let pid = h.state().db.invoices[0].patient_id;
    h.state_mut().open_patient(pid, PatTab::Cuenta);
    steps(&mut h, 3);
    h.get_by_label("Facturas anteriores");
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
    // ni se envía otra vez a la gestoría lo que ya tiene
    let sent = crate::albaranes::Sent { batch: 1, note: 1, cents: 100, on: crate::model::today() };
    a.db.entries[0].advisor = Some(sent.clone());
    assert_eq!(a.restore(old.clone(), "ensayo"), Ok(0));
    assert_eq!(a.db.entries[0].advisor, Some(sent));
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

// ───────────────────────── recepción: faltas, familia, justificante y pagos ─────────────────────────

/// Una cita de hoy del paciente, ya guardada, con esas horas.
fn visit(h: &mut Harness<'static, App>, pid: u32, state: crate::model::ApptState) -> crate::model::Appointment {
    let a = h.state_mut();
    let mut ap = a.db.appointments[0].clone();
    (ap.id, ap.patient_id, ap.date, ap.state, ap.reason) = (a.db.new_id(), Some(pid), a.today, state, "Extracción secreta".into());
    ap.center_id = a.db.config.current_center;
    ap.arrived_at = chrono::NaiveTime::from_hms_opt(10, 5, 0);
    ap.finished_at = chrono::NaiveTime::from_hms_opt(10, 50, 0);
    a.db.appointments.push(ap.clone());
    ap
}

fn edit(h: &mut Harness<'static, App>, a: crate::model::Appointment) {
    h.state_mut().dialog = crate::app::Dialog::Appointment(crate::screens::agenda::ApptDraft { a, is_new: false, search: String::new(), repeat: 0, repeat_count: 4, from_id: None, wait_id: None });
    steps(h, 3);
}

#[test]
fn the_proof_of_attendance_says_the_hours_and_not_why() {
    use crate::model::ApptState;
    let mut h = laptop();
    let waiting = visit(&mut h, 101, ApptState::Planificada);
    edit(&mut h, waiting.clone());
    h.get_by_label("🖨 Justificante").click();
    steps(&mut h, 2);
    assert!(h.state().agenda.proof.is_none(), "si no consta que ha venido, no hay justificante");
    assert!(crate::screens::centros::proof_html(h.state(), &waiting, &crate::recepcion::Proof::of(&waiting)).is_err());
    let came = visit(&mut h, 101, ApptState::Finalizada);
    edit(&mut h, came.clone());
    h.get_by_label("🖨 Justificante").click();
    steps(&mut h, 3);
    let mut p = h.state().agenda.proof.clone().unwrap();
    assert_eq!((p.from.as_str(), p.to.as_str()), ("10:05", "10:50"));
    p.companion = "<b>Marta</b>".into();
    let html = crate::screens::centros::proof_html(h.state(), &came, &p).unwrap();
    assert!(html.contains("de 10:05 a 10:50") && html.contains(&h.state().db.patient_name(101)), "{html}");
    assert!(!html.contains("Extracción") && !html.contains("<b>Marta</b>") && html.contains("&lt;b&gt;Marta"), "{html}");
    // con una hora imposible, avisa y no se cierra
    assert!(h.get_by_label("🖨 Imprimir justificante").rect().bottom() <= 768.0);
    h.state_mut().agenda.proof.as_mut().unwrap().to = "9:00".into();
    steps(&mut h, 1);
    h.get_by_label("🖨 Imprimir justificante").click();
    steps(&mut h, 3);
    assert!(h.state().toast.as_ref().is_some_and(|t| t.0.contains("posterior")) && h.state().agenda.proof.is_some());
    // y al volver sigue la cita abierta
    h.get_by_label("Volver a la cita").click();
    steps(&mut h, 3);
    assert!(h.state().agenda.proof.is_none());
    assert!(h.get_by_label("🖨 Justificante").rect().bottom() <= 768.0, "se ve en un portátil");
}

#[test]
fn who_misses_appointments_is_said_when_giving_another() {
    let mut h = laptop();
    let today = h.state().today;
    h.state_mut().db.appointments.retain(|a| a.patient_id != Some(101));
    let ap = visit(&mut h, 101, crate::model::ApptState::Planificada);
    edit(&mut h, ap.clone());
    assert!(h.query_by_label_contains("No acudió").is_none());
    let old = visit(&mut h, 101, crate::model::ApptState::NoAcude);
    h.state_mut().db.appointments.iter_mut().find(|a| a.id == old.id).unwrap().date = today - chrono::Duration::days(30);
    steps(&mut h, 2);
    assert!(h.query_by_label_contains("No acudió a su cita").is_some());
}

#[test]
fn the_family_is_one_click_away() {
    let mut h = laptop();
    for p in h.state_mut().db.patients.iter_mut().filter(|p| [101, 102].contains(&p.id)) {
        p.mobile = "611 222 333".into();
    }
    h.state_mut().open_patient(101, PatTab::Resumen);
    steps(&mut h, 4);
    let name = h.state().db.patient_name(102);
    assert!(h.query_by_label_contains("mismo teléfono").is_some());
    h.get_by_label(&name).click();
    steps(&mut h, 3);
    assert_eq!(h.state().patient, Some(102));
}

#[test]
fn what_is_missing_today_is_next_to_the_agenda() {
    let mut h = laptop();
    let ap = visit(&mut h, 101, crate::model::ApptState::Planificada);
    let a = h.state_mut();
    a.db.appointments.retain(|x| x.id == ap.id);
    a.db.patients.iter_mut().find(|p| p.id == 101).unwrap().accepts_gdpr = false;
    (a.screen, a.agenda.date) = (Screen::Agenda, a.today);
    steps(&mut h, 4);
    assert!(h.query_by_label("Falta para este día (1)").is_some());
    assert!(h.query_by_label_contains("firmar la protección de datos").is_some());
    let a = h.state_mut();
    let m = a.day_missing(a.today);
    assert!(a.db.day_sheet_html(a.today, &m).contains("firmar la protección de datos"), "y en la hoja impresa");
    // de un día pasado ya no hay nada que preparar
    a.agenda.date = a.today - chrono::Duration::days(1);
    steps(&mut h, 3);
    assert!(h.query_by_label_contains("Falta para este día").is_none());
}

/// Deja a 101 debiendo dinero, con permiso para escribirle.
fn owing(h: &mut Harness<'static, App>) -> String {
    let a = h.state_mut();
    a.db.payments.retain(|p| p.patient_id != 101);
    a.db.entries.retain(|e| e.patient_id != 101);
    let id = a.db.add_entry(101, "0802", vec![11], vec![], crate::model::TxState::Realizado, 2, a.today);
    a.db.entries.iter_mut().find(|e| e.id == id).unwrap().price = 600.0;
    let p = a.db.patients.iter_mut().find(|p| p.id == 101).unwrap();
    (p.accepts_gdpr, p.accepts_whatsapp, p.restricted, p.blocked) = (true, true, None, None);
    p.mobile = "611222333".into();
    a.open_patient(101, PatTab::Cuenta);
    let owed = crate::model::money(a.db.patient_balance(101));
    steps(h, 4);
    owed
}

#[test]
fn a_payment_reminder_is_written_but_not_sent() {
    let mut h = laptop();
    let owed = owing(&mut h);
    let before = h.state().db.messages.len();
    h.get_by_label("✉ Recordar el pago").click();
    steps(&mut h, 3);
    let a = h.state();
    assert!(a.pat_tab == PatTab::Citas && a.comms.free_text.contains(&owed), "{}", a.comms.free_text);
    assert_eq!(a.db.messages.len(), before, "lo envía la persona, tras leerlo");
    steps(&mut h, 3);
    assert!(h.get_by_label("Enviar").rect().bottom() <= 740.0, "a la vista, sin buscarlo");
    // al pasar a otro paciente no queda escrito: se lo mandaría a quien no es
    h.state_mut().open_patient(102, PatTab::Citas);
    steps(&mut h, 3);
    assert!(h.state().comms.free_text.is_empty());
}

#[test]
fn nobody_who_limited_their_data_is_written_to() {
    let mut h = laptop();
    owing(&mut h);
    let a = h.state_mut();
    let today = a.today;
    a.db.patients.iter_mut().find(|p| p.id == 101).unwrap().restricted = Some(crate::rgpd::Mark { since: today.and_hms_opt(9, 0, 0).unwrap(), by: String::new(), reason: String::new() });
    let before = a.db.messages.len();
    h.get_by_label("✉ Recordar el pago").click();
    steps(&mut h, 3);
    assert!(h.state().comms.free_text.is_empty() && h.state().pat_tab == PatTab::Cuenta);
    // tampoco a mano, ni en un mensaje para varios
    h.state_mut().open_patient(101, PatTab::Citas);
    steps(&mut h, 3);
    h.state_mut().comms.free_text = "Hola".into();
    h.get_by_label("Comunicaciones con el paciente").scroll_to_me();
    steps(&mut h, 4);
    h.get_by_label("Enviar").click();
    steps(&mut h, 3);
    assert_eq!(h.state().db.messages.len(), before);
    let a = h.state_mut();
    (a.screen, a.lists.report_tab) = (Screen::Informes, 6);
    (a.tools.query_ids, a.tools.msg_text) = (Some(vec![101, 102]), "Hola [NOMBRE] [TRATAMIENTOS]".into());
    let p = a.db.patients.iter_mut().find(|p| p.id == 102).unwrap();
    (p.accepts_gdpr, p.accepts_whatsapp, p.mobile) = (true, true, "611222334".into());
    steps(&mut h, 4);
    h.get_by_label("Preparar mensajes (WhatsApp/SMS)").scroll_to_me();
    steps(&mut h, 4);
    h.get_by_label("Preparar mensajes (WhatsApp/SMS)").click();
    steps(&mut h, 3);
    let a = h.state();
    let sent: Vec<_> = a.db.messages.iter().filter(|m| m.kind == crate::comms::MsgKind::Libre && [101, 102].contains(&m.patient_id)).map(|m| (m.patient_id, m.text.trim().to_string())).collect();
    assert_eq!(sent, [(102, format!("Hola {}", a.db.patient(102).unwrap().first_name))], "sin los datos de salud");
}

#[test]
fn the_payments_of_the_year_add_up() {
    use chrono::Datelike;
    let mut h = laptop();
    owing(&mut h);
    let a = h.state_mut();
    assert!(crate::screens::centros::year_html(a, 101, a.today.year()).is_none(), "sin pagos no hay documento");
    a.db.add_payment(101, 100.5, "Tarjeta", "Corona <b>11</b>");
    a.db.add_payment(101, 50.0, "Efectivo", "");
    let year = a.db.payment_years(101)[0];
    let html = crate::screens::centros::year_html(a, 101, year).unwrap();
    for s in ["150,50", "100,50", "Tarjeta", "Efectivo", "no sustituye a las facturas", "&lt;b&gt;11"] {
        assert!(html.contains(s), "falta «{s}»: {html}");
    }
    steps(&mut h, 3);
    assert!(h.query_by_label("🖨 Pagos del año").is_some());
}

/// Se llega a los botones de todas las ventanas en la más pequeña que admite el
/// programa y en las pantallas corrientes. «Guardar paciente» quedaba fuera
/// hasta en una de 1920 × 1080 (0.2.2).
#[test]
fn every_window_can_be_finished_on_a_small_screen() {
    use crate::app::Dialog;
    let open = |size: egui::Vec2, set: &dyn Fn(&mut App)| {
        let mut h = laptop();
        h.set_size(size);
        set(h.state_mut());
        steps(&mut h, 6);
        h
    };
    type Case<'a> = (&'a str, &'a dyn Fn(&mut App));
    let cases: [Case; 8] = [
        ("Guardar cita", &|a| {
            // con todos los avisos a la vez
            let mut x = a.db.appointments.iter().find(|x| x.patient_id == Some(101)).unwrap().clone();
            (a.db.booking.enabled, a.db.booking.links) = (true, true);
            let mut other = x.clone();
            other.id = a.db.new_id();
            a.db.appointments.push(other);
            for d in [10, 20] {
                let mut y = x.clone();
                (y.id, y.date, y.state) = (a.db.new_id(), a.today - chrono::Duration::days(d), crate::model::ApptState::NoAcude);
                a.db.appointments.push(y);
            }
            let e = a.db.add_entry(101, "0802", vec![11], vec![], crate::model::TxState::Realizado, 2, a.today);
            a.db.entries.iter_mut().find(|x| x.id == e).unwrap().price = 9000.0;
            a.db.new_lab_work(101, Some(e), 3, 7);
            x.state = crate::model::ApptState::Planificada;
            a.dialog = Dialog::Appointment(crate::screens::agenda::ApptDraft { a: x, is_new: false, search: String::new(), repeat: 0, repeat_count: 4, from_id: None, wait_id: None });
        }),
        ("Cobrar", &|a| a.dialog = Dialog::Payment(crate::screens::cobros::PayDraft::new(a, 101))),
        ("Guardar paciente", &|a| a.dialog = Dialog::NewPatient(Box::new(crate::screens::pacientes::blank_patient(&a.db, a.today)))),
        ("🖨 Imprimir / PDF", &|a| a.dialog = Dialog::Budget(a.db.budgets.iter().max_by_key(|b| b.lines.len()).unwrap().id)),
        ("🖨 Imprimir una copia", &|a| {
            a.db = crate::facturas_antiguas::sample(a.today);
            a.dialog = Dialog::Invoice(a.db.invoices[0].id);
        }),
        ("Cerrar", &|a| (a.screen, a.agenda.blocks_open) = (Screen::Agenda, true)),
        ("＋ Añadir tarea", &|a| a.tasks.open = true),
        ("Cerrar", &|a| crate::screens::papelera::open(a)),
    ];
    let mut bad = vec![];
    for size in [crate::theme::MIN_WINDOW, egui::vec2(1366.0, 705.0), egui::vec2(1440.0, 900.0), egui::vec2(1920.0, 1017.0)] {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        for (i, (label, set)) in cases.iter().enumerate() {
            let mut h = open(size, set);
            // en las largas, a la vista; en las demás, vale con desplazar
            if ![0, 2, 3, 4].contains(&i) {
                for n in h.query_all_by_label(label) {
                    n.scroll_to_me();
                }
                steps(&mut h, 8);
            }
            if !h.query_all_by_label(label).any(|n| screen.contains_rect(n.rect())) {
                bad.push(format!("{size:?} {i} «{label}»: {:?}", h.query_all_by_label(label).map(|n| n.rect()).collect::<Vec<_>>()));
            }
        }
    }
    assert!(bad.is_empty(), "fuera de la pantalla: {bad:#?}");
}

#[test]
fn another_appointment_on_the_same_day_is_said() {
    let mut h = laptop();
    h.state_mut().db.appointments.retain(|a| a.patient_id != Some(101));
    let one = visit(&mut h, 101, crate::model::ApptState::Planificada);
    edit(&mut h, one.clone());
    assert!(h.query_by_label_contains("Ya tiene otra cita ese día").is_none());
    let other = visit(&mut h, 101, crate::model::ApptState::Planificada);
    steps(&mut h, 2);
    assert!(h.query_by_label_contains("Ya tiene otra cita ese día").is_some());
    h.state_mut().db.appointments.iter_mut().find(|a| a.id == other.id).unwrap().state = crate::model::ApptState::Anulada;
    steps(&mut h, 2);
    assert!(h.query_by_label_contains("Ya tiene otra cita ese día").is_none(), "la anulada no cuenta");
}

/// La ficha del paciente no se monta ni se sale en una pantalla estrecha.
#[test]
fn the_patient_form_fits_on_a_small_screen() {
    for size in [crate::theme::MIN_WINDOW, egui::vec2(1280.0, 720.0), egui::vec2(1366.0, 768.0)] {
        let mut h = laptop();
        h.set_size(size);
        h.state_mut().open_patient(101, PatTab::Filiacion);
        steps(&mut h, 5);
        let left = |s: &str| h.get_by_label(s).rect();
        let (one, two) = (left("Datos personales"), left("Datos administrativos"));
        let edge = if two.top() > one.bottom() { size.x } else { two.left() - 18.0 };
        for s in ["Mujer", "Hombre", "▾"] {
            assert!(left(s).right() <= edge, "{s} a {size:?}: {:?} se sale de {edge}", left(s));
        }
        for s in ["Paciente activo", "Firmado", "WhatsApp"] {
            assert!(left(s).right() <= size.x - 18.0 && left(s).height() < 45.0, "{s} a {size:?}: {:?}", left(s));
        }
    }
}

/// Las listas de la agenda no se quedan en una fila en un portátil.
#[test]
fn the_lists_next_to_the_agenda_show_several_rows() {
    let mut h = laptop();
    h.set_size(egui::vec2(1366.0, 705.0));
    let (rows, a) = (5, h.state_mut());
    a.db.booking_requests.clear();
    let first = a.db.appointments[0].clone();
    a.db.appointments.clear();
    for i in 0..rows {
        let mut x = first.clone();
        (x.id, x.patient_id, x.free_name, x.date, x.state) = (a.db.new_id(), None, format!("Persona {i}"), a.today, crate::model::ApptState::Planificada);
        x.center_id = a.db.config.current_center;
        a.db.appointments.push(x);
    }
    a.changed();
    (a.screen, a.agenda.date, a.lists.scroll_to) = (Screen::Agenda, a.today, Some(400.0));
    steps(&mut h, 6);
    // «darle de alta la ficha», una por cita: la última queda dentro de su lista
    let all: Vec<_> = h.query_all_by_label("darle de alta la ficha").map(|n| n.rect()).collect();
    assert_eq!(all.len(), rows);
    let next = h.get_by_label("Buscar hueco libre").rect().top();
    assert!(all.last().unwrap().bottom() < next, "{all:?} · {next}");
}

// ───────────────────────── a quién llamar ─────────────────────────

/// Solo dos a quien llamar: uno por un presupuesto y otro por su revisión.
fn two_calls() -> Harness<'static, App> {
    use crate::model::{BudgetState, RecallState};
    let mut h = laptop();
    let a = h.state_mut();
    let today = a.today;
    a.db.appointments.retain(|x| x.date < today - chrono::Duration::days(60));
    a.db.tasks.clear();
    let mut b = a.db.budgets.iter().find(|b| b.state == BudgetState::Pendiente && !b.lines.is_empty()).unwrap().clone();
    (b.patient_id, b.date, b.tp) = (101, today - chrono::Duration::days(20), Default::default());
    a.db.budgets.clear();
    a.db.budgets.push(b);
    a.db.entries.retain(|e| e.state != crate::model::TxState::Previsto);
    let mut r = a.db.recalls[0].clone();
    (r.patient_id, r.date, r.state, r.appt_id) = (102, today, RecallState::Pendiente, None);
    a.db.recalls.clear();
    a.db.recalls.push(r);
    a.changed();
    a.screen = Screen::Llamar;
    steps(&mut h, 4);
    assert_eq!(h.state_mut().call_list().iter().map(|x| x.patient_id).collect::<Vec<_>>(), [101, 102]);
    h
}

fn call(h: &mut Harness<'static, App>, pid: u32) {
    let a = h.state_mut();
    let x = a.call_list().iter().find(|x| x.patient_id == pid).unwrap().clone();
    a.dialog = crate::app::Dialog::Call(Box::new(crate::screens::llamar::CallDraft::new(a, &x)));
    steps(h, 4);
}

fn calls_made(h: &Harness<'static, App>) -> Vec<crate::llamar::Outcome> {
    h.state().db.tasks.iter().filter_map(|t| t.call.as_ref().map(|c| c.outcome)).collect()
}

/// De la lista al cuadro con un clic; «No contesta» lo deja para otro día y se
/// puede deshacer.
#[test]
fn a_call_is_logged_from_the_list_and_can_be_undone() {
    use crate::app::Dialog;
    let mut h = two_calls();
    let all = h.get_by_label("Todos (2)").rect();
    // la primera fila, debajo de los filtros y de la cabecera
    let at = egui::pos2(all.left() + 60.0, all.bottom() + 66.0);
    for pressed in [true, false] {
        h.event(egui::Event::PointerMoved(at));
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }
    steps(&mut h, 3);
    assert!(matches!(&h.state().dialog, Dialog::Call(d) if d.pid == 101), "el de más importe, el primero");
    h.get_by_label("No contesta").click();
    steps(&mut h, 4);
    assert!(matches!(h.state().dialog, Dialog::None));
    assert_eq!(calls_made(&h), [crate::llamar::Outcome::NoContesta]);
    h.get_by_label("Todos (1)");
    h.get_by_label("Hechas hoy (1)").click();
    steps(&mut h, 3);
    h.get_by_label("Deshacer").click();
    steps(&mut h, 4);
    assert!(calls_made(&h).is_empty());
    h.get_by_label("Todos (2)").click();
    steps(&mut h, 3);
    // el día de volver a llamar tiene que ser otro
    call(&mut h, 102);
    let today = h.state().today;
    if let Dialog::Call(d) = &mut h.state_mut().dialog {
        d.again = today;
    }
    steps(&mut h, 2);
    h.get_by_label("Apuntar").click();
    steps(&mut h, 3);
    assert!(calls_made(&h).is_empty() && matches!(h.state().dialog, Dialog::Call(_)));
}

/// La cita que ya tenía no es una cita conseguida.
#[test]
fn an_appointment_from_before_is_not_won_by_the_call() {
    let mut h = two_calls();
    {
        let a = h.state_mut();
        let mut x = crate::model::Db::sample(a.today).appointments[0].clone();
        (x.id, x.patient_id, x.date, x.state) = (80_000, Some(101), a.today + chrono::Duration::days(12), crate::model::ApptState::Planificada);
        a.db.appointments.push(x);
        a.changed();
    }
    call(&mut h, 101);
    h.state_mut().dialog = match std::mem::replace(&mut h.state_mut().dialog, crate::app::Dialog::None) {
        crate::app::Dialog::Call(mut d) => {
            d.note = "Lo piensa".into();
            crate::app::Dialog::Call(d)
        }
        _ => panic!("sin llamada"),
    };
    steps(&mut h, 2);
    h.get_by_label("Apuntar").click();
    steps(&mut h, 4);
    let a = h.state_mut();
    assert_eq!((a.recovered(a.today).calls, a.recovered(a.today).cited), (1, 0));
    assert!(a.db.tasks.iter().any(|t| t.text == "Llamada: volver a llamar · Lo piensa"));
}

/// Cancelar la cita no da por hecha la llamada; guardarla, sí.
#[test]
fn an_appointment_given_on_the_phone_settles_the_call() {
    use crate::app::Dialog;
    let mut h = two_calls();
    call(&mut h, 102);
    h.get_by_label("📅 Dar cita").click();
    steps(&mut h, 4);
    assert!(matches!(&h.state().dialog, Dialog::Appointment(d) if d.a.patient_id == Some(102)));
    h.get_by_label("Cancelar").click();
    steps(&mut h, 4);
    assert!(calls_made(&h).is_empty() && matches!(&h.state().dialog, Dialog::Call(d) if d.pid == 102), "se sigue con la llamada");
    h.get_by_label("📅 Dar cita").click();
    steps(&mut h, 4);
    h.get_by_label("Guardar cita").click();
    steps(&mut h, 5);
    assert!(matches!(h.state().dialog, Dialog::None));
    assert_eq!(calls_made(&h), [crate::llamar::Outcome::Cita]);
    let a = h.state_mut();
    assert_eq!(a.call_list().iter().map(|x| x.patient_id).collect::<Vec<_>>(), [101]);
    let got = a.recovered(a.today);
    assert_eq!((got.calls, got.cited, got.budgets), (1, 1, 0));
}

/// Acepta el presupuesto por teléfono: cuenta como recuperado, y lo siguiente
/// que se ofrece es darle la cita.
#[test]
fn a_budget_accepted_on_the_phone_counts_and_asks_for_the_appointment() {
    use crate::app::Dialog;
    let mut h = two_calls();
    let total = h.state().db.budgets[0].total();
    call(&mut h, 101);
    h.get_by_label("📋 Abrir el presupuesto").click();
    steps(&mut h, 4);
    let id = h.state().db.budgets[0].id;
    assert!(matches!(h.state().dialog, Dialog::Budget(b) if b == id));
    let today = h.state().today;
    h.state_mut().db.accept_plan(id, "El paciente", today).unwrap();
    h.state_mut().changed();
    steps(&mut h, 3);
    h.get_by_label("Guardar y cerrar").click();
    steps(&mut h, 5);
    assert_eq!(calls_made(&h), [crate::llamar::Outcome::Acepta]);
    let a = h.state_mut();
    assert_eq!((a.recovered(today).budgets, a.recovered(today).amount), (1, crate::model::round2(total)));
    assert!(matches!(&a.dialog, Dialog::Call(d) if d.pid == 101 && d.reasons[0].kind == crate::llamar::Kind::Aceptado), "ahora, la cita");
}

/// Quien no ve la economía llama por revisiones y faltas, sin ver importes; y
/// lo que se dejó a medias no le sale al siguiente que entra.
#[test]
fn who_does_not_see_money_does_not_see_it_here_either() {
    let mut h = two_calls();
    call(&mut h, 101);
    h.get_by_label("📅 Dar cita").click();
    steps(&mut h, 3);
    h.state_mut().lock("Prueba");
    assert!(h.state().calls.giving.is_none());
    let hyg = h.state().db.users.iter().find(|u| u.profile == crate::users::Profile::Higienista).map(|u| u.id);
    let id = hyg.unwrap_or_else(|| {
        let u = h.state_mut().db.users.iter_mut().find(|u| u.profile == crate::users::Profile::Recepcion).unwrap();
        u.profile = crate::users::Profile::Higienista;
        u.id
    });
    h.state_mut().user_id = Some(id);
    h.state_mut().changed();
    steps(&mut h, 4);
    assert!(matches!(h.state().dialog, crate::app::Dialog::None));
    h.get_by_label("Todos (1)");
    for s in ["En juego", "Recuperado este mes", "Importe"] {
        assert!(h.query_by_label_contains(s).is_none(), "{s}");
    }
    assert!(h.query_by_label_contains("Presupuestos sin respuesta").is_none());
}

/// Tampoco ve lo ya apuntado sobre un presupuesto, ni lo puede deshacer (lo
/// volvería a poner pendiente); lo suyo, sí.
#[test]
fn who_does_not_see_money_cannot_see_or_undo_a_call_about_it() {
    use crate::model::BudgetState;
    let mut h = two_calls();
    {
        let a = h.state_mut();
        let today = a.today;
        let list = a.call_list();
        let about = |pid: u32| list.iter().find(|x| x.patient_id == pid).unwrap().reasons.clone();
        a.db.log_outcome(today, "Dirección", 101, &about(101), crate::llamar::Outcome::NoQuiere, None, "Le parece caro", vec![]);
        a.db.log_outcome(today, "Dirección", 102, &about(102), crate::llamar::Outcome::NoContesta, Some(today + chrono::Duration::days(1)), "", vec![]);
        // al del presupuesto le toca también la revisión
        let mut r = a.db.recalls[0].clone();
        (r.id, r.patient_id, r.contacted_on) = (90_000, 101, None);
        a.db.recalls.push(r);
        let u = a.db.users.iter_mut().find(|u| u.profile == crate::users::Profile::Recepcion).unwrap();
        u.profile = crate::users::Profile::Higienista;
        a.user_id = Some(u.id);
        a.changed();
    }
    steps(&mut h, 4);
    call(&mut h, 101);
    for s in ["Le parece caro", "Llamadas anteriores"] {
        assert!(h.query_by_label_contains(s).is_none(), "{s}");
    }
    h.get_by_label("Cerrar").click();
    steps(&mut h, 3);
    h.get_by_label("Hechas hoy (1)").click();
    steps(&mut h, 3);
    assert!(h.query_by_label_contains("Le parece caro").is_none());
    h.get_by_label("Deshacer").click();
    steps(&mut h, 4);
    assert_eq!(calls_made(&h), [crate::llamar::Outcome::NoQuiere], "la suya se deshace; la del presupuesto sigue");
    assert_eq!(h.state().db.budgets[0].state, BudgetState::Rechazado);
}

/// El cuadro de la llamada cabe en un portátil con todos los motivos.
#[test]
fn the_call_window_fits_on_a_small_screen() {
    let mut h = two_calls();
    h.set_size(egui::vec2(1280.0, 720.0));
    {
        let a = h.state_mut();
        let mut r = a.db.recalls[0].clone();
        for (i, reason) in ["Higiene", "Revisión de implantes", "Control de férula de descarga nocturna"].into_iter().enumerate() {
            (r.id, r.patient_id, r.reason) = (70_000 + i as u32, 101, reason.into());
            a.db.recalls.push(r.clone());
        }
        a.changed();
    }
    steps(&mut h, 2);
    call(&mut h, 101);
    for s in ["📅 Dar cita", "📋 Abrir el presupuesto", "No contesta", "No le interesa", "Apuntar", "Cerrar", "👤 Abrir ficha"] {
        let r = h.get_by_label(s).rect();
        assert!(r.bottom() <= 720.0 && r.right() <= 980.0 && r.left() >= 300.0, "{s}: {r:?}");
    }
}

// ───────────────────────── encontrar el ordenador principal ─────────────────────────

fn found(name: &str, address: &str, pin: &str) -> crate::encontrar::Found {
    crate::encontrar::Found { name: name.into(), address: address.into(), pin: pin.into() }
}

/// Se busca, se rellena la dirección y el cursor queda en la clave, que es lo
/// único que hay que escribir.
#[test]
fn a_station_finds_the_main_computer_and_only_asks_for_the_key() {
    use crate::encontrar::tests::will_find;
    let mut h = laptop();
    crate::screens::config::open(h.state_mut(), crate::screens::config::CfgTab::Red);
    steps(&mut h, 3);
    will_find(vec![]);
    h.get_by_label("🔍 Buscar el ordenador principal").click();
    steps(&mut h, 4);
    h.get_by_label_contains("No se ha encontrado.");
    will_find(vec![found("RECEPCION", "192.168.1.40:8899", &"ab".repeat(32))]);
    h.get_by_label("🔍 Buscar el ordenador principal").click();
    steps(&mut h, 4);
    h.get_by_label("✔ RECEPCION");
    assert_eq!(h.state().tools.puesto.st.server, "192.168.1.40:8899");
    h.event(egui::Event::Text("CLAVE9".into()));
    steps(&mut h, 2);
    assert_eq!(h.state().tools.puesto.st.key, "CLAVE9");
    // con dos, elige la persona
    h.state_mut().tools.puesto.st.server.clear();
    will_find(vec![found("DESPACHO", "192.168.1.41:8899", &"cd".repeat(32)), found("RECEPCION", "192.168.1.40:8899", &"ab".repeat(32))]);
    h.get_by_label("🔍 Buscar el ordenador principal").click();
    steps(&mut h, 4);
    assert!(h.state().tools.puesto.st.server.is_empty());
    h.get_by_label("DESPACHO").click();
    steps(&mut h, 3);
    assert_eq!(h.state().tools.puesto.st.server, "192.168.1.41:8899");
}

#[test]
fn the_first_login_can_join_a_clinic_that_already_uses_it() {
    let mut h = first_login();
    crate::encontrar::tests::will_find(vec![found("RECEPCION", "192.168.1.40:8899", &"ab".repeat(32))]);
    h.get_by_label("Conectar este ordenador con el principal de la clínica").click();
    steps(&mut h, 5);
    let a = h.state();
    assert!(a.login.welcome.is_none() && a.screen == Screen::Config);
    assert_eq!((a.lists.cfg_tab, a.tools.puesto.st.server.as_str()), (crate::screens::config::CfgTab::Red, "192.168.1.40:8899"));
}

/// El router le ha dado otra dirección al servidor: se le reconoce por su huella.
/// Otro que diga ser él, sin serlo, no cambia nada.
#[test]
fn a_station_follows_its_server_to_a_new_address_and_no_other() {
    use crate::server::{Remote, new_identity, serve};
    let dir = tmp("sigue");
    let start = |name: &str, identity: Vec<u8>| {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("127.0.0.1:{}", listener.local_addr().unwrap().port());
        let path = dir.join(name);
        let db = crate::model::Db::sample(crate::model::today());
        (addr, std::thread::spawn(move || serve(listener, path, "CLAVE_SIGUE".into(), identity, db)))
    };
    let id = new_identity().unwrap();
    let (first, t1) = start("uno.json", id.clone());
    let (liar, t2) = start("otro.json", new_identity().unwrap());
    // los ajustes con los que arrancan las pruebas, leídos antes de guardar otros
    crate::shared::station();
    let mut h = laptop();
    h.state_mut().connect_to(Remote::new(&first, "CLAVE_SIGUE", 0)).unwrap();
    let pin = h.state().remote.as_ref().unwrap().pinned();
    Remote::new(&first, "CLAVE_SIGUE", 0).stop().unwrap();
    t1.join().unwrap();
    h.state_mut().offline = Some("No hay conexión.".into());
    steps(&mut h, 3);
    // alguien en la red dice ser el servidor
    crate::encontrar::tests::will_find(vec![found("RECEPCION", &liar, &pin)]);
    h.get_by_label("🔍 Buscar el servidor en la red").click();
    steps(&mut h, 4);
    h.get_by_label_contains("no ha demostrado ser el de la clínica");
    let a = h.state();
    assert_eq!((a.offline.as_deref(), a.remote.as_ref().unwrap().address()), (Some("No hay conexión."), first.as_str()));
    assert!(h.query_by_label("La huella coincide: confiar en este servidor").is_none());
    // y el de verdad, en otra dirección
    let (second, t3) = start("dos.json", id);
    crate::encontrar::tests::will_find(vec![found("OTRO", &liar, &"cd".repeat(32)), found("RECEPCION", &second, &pin)]);
    h.get_by_label("🔍 Buscar el servidor en la red").click();
    steps(&mut h, 4);
    let a = h.state();
    assert!(a.offline.is_none(), "{:?}", a.offline);
    assert_eq!((a.remote.as_ref().unwrap().address(), crate::shared::load_station().server.as_str()), (second.as_str(), second.as_str()));
    crate::shared::save_station(crate::shared::station()).unwrap();
    for (addr, t) in [(liar, t2), (second, t3)] {
        Remote::new(&addr, "CLAVE_SIGUE", 0).stop().unwrap();
        t.join().unwrap();
    }
    let _ = std::fs::remove_dir_all(dir);
}

// ───────────────────────── que me ayude Veodar ─────────────────────────

/// El botón está donde cuesta, el mensaje no lleva pacientes y lo escrito no se
/// pierde al cambiar de tema.
#[test]
fn help_from_veodar_is_offered_where_it_is_hard() {
    use crate::screens::{config::CfgTab, pedir_ayuda::Topic};
    let mut h = laptop();
    for (tab, topic) in [(CfgTab::Importar, Topic::Datos), (CfgTab::Red, Topic::Red), (CfgTab::Marcha, Topic::Marcha)] {
        crate::screens::config::open(h.state_mut(), tab);
        steps(&mut h, 3);
        h.get_by_label("🤝 Que me ayude Veodar").click();
        steps(&mut h, 3);
        let a = h.state();
        let ask = a.ask.as_ref().unwrap();
        assert_eq!(ask.topic, topic);
        assert!(ask.text.contains(env!("CARGO_PKG_VERSION")) && ask.text.to_lowercase().contains(&topic.label().to_lowercase()), "{}", ask.text);
        // los datos de ejemplo no se mandan como si fueran de la clínica
        assert!(!ask.text.contains(&a.db.config.name) && a.db.patients.iter().all(|p| !ask.text.contains(&p.last_name)), "{}", ask.text);
        h.get_by_label("Cerrar").click();
        steps(&mut h, 3);
        assert!(h.state().ask.is_none());
    }
    h.state_mut().db.config.name = "Clínica Prueba".into();
    h.get_by_label("🤝 Que me ayude Veodar").click();
    steps(&mut h, 3);
    assert!(h.state().ask.as_ref().unwrap().text.contains("Somos Clínica Prueba"));
    h.get_by_label(Topic::Otro.label()).click();
    steps(&mut h, 3);
    assert!(h.state().ask.as_ref().unwrap().text.contains("otra cosa"), "sin tocar, cambia con el tema");
    h.state_mut().ask.as_mut().unwrap().text.push_str(" Tenemos tres gabinetes.");
    steps(&mut h, 2);
    h.get_by_label(Topic::Red.label()).click();
    steps(&mut h, 3);
    let ask = h.state().ask.as_ref().unwrap();
    assert!(ask.topic == Topic::Red && ask.text.contains("tres gabinetes"), "lo escrito se queda");
    for s in ["✉ Abrir mi correo", "Copiar el mensaje", "Copiar la dirección"] {
        h.get_by_label(s);
    }
    // y desde la ayuda, que se aparta
    h.get_by_label("Cerrar").click();
    h.state_mut().help.show(crate::screens::ayuda::Page::Acerca);
    steps(&mut h, 3);
    h.query_all_by_label("🤝 Que me ayude Veodar").last().unwrap().click();
    steps(&mut h, 3);
    assert!(!h.state().help.open && h.state().ask.is_some());
}
