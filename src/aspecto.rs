//! Lo que cada clínica adapta: su logo en lo que se imprime y las pantallas que
//! ve en el menú.

use crate::app::Screen;
use crate::model::ClinicConfig;
use std::path::Path;

/// Tamaño del logo guardado: de sobra para imprimirlo y ligero para que viaje
/// con la configuración a todos los puestos.
const LOGO_W: u32 = 480;
const LOGO_H: u32 = 180;
/// Un fichero mayor que esto no es un logo.
const MAX_FILE: u64 = 20 * 1024 * 1024;

/// Lee una imagen y la deja lista para la configuración (PNG reducido, en base64).
pub fn read_logo(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("No se puede leer la imagen: {e}"))?;
    if meta.len() > MAX_FILE {
        return Err("La imagen ocupa demasiado: use una de menos de 20 MB.".into());
    }
    let img = image::ImageReader::open(path).and_then(|r| r.with_guessed_format()).map_err(|e| format!("No se puede leer la imagen: {e}"))?.decode().map_err(|_| "No es una imagen PNG, JPG o BMP que se pueda abrir.".to_string())?;
    // solo se reduce: ampliar un logo pequeño lo deja borroso
    let img = if img.width() > LOGO_W || img.height() > LOGO_H { img.resize(LOGO_W, LOGO_H, image::imageops::FilterType::Lanczos3) } else { img };
    let mut png = std::io::Cursor::new(vec![]);
    img.to_rgba8().write_to(&mut png, image::ImageFormat::Png).map_err(|e| format!("No se puede preparar la imagen: {e}"))?;
    Ok(crate::firma::b64(png.get_ref()))
}

/// El logo como imagen de un documento HTML, o nada si no hay. Lo guardado puede
/// venir de otro puesto: si no es solo base64, no se pone.
pub fn logo_html(cfg: &ClinicConfig, style: &str) -> String {
    let l = &cfg.logo;
    if l.is_empty() || !l.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')) {
        return String::new();
    }
    format!("<img src='data:image/png;base64,{l}' alt='' style='max-height:64px;max-width:200px;{style}'>")
}

/// El logo para enseñarlo en pantalla.
pub fn logo_image(cfg: &ClinicConfig) -> Option<egui::ColorImage> {
    let png = crate::pago::unb64(&cfg.logo).filter(|b| !b.is_empty())?;
    let img = image::load_from_memory_with_format(&png, image::ImageFormat::Png).ok()?.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img))
}

/// ¿Se puede quitar del menú? Sin estas no se trabaja, o no se podría volver.
pub fn can_hide(s: Screen) -> bool {
    !matches!(s, Screen::Inicio | Screen::Agenda | Screen::Pacientes | Screen::Config | Screen::Pizarra)
}

/// Nombre con el que se guarda (no cambia aunque cambie el rótulo del menú).
fn key(s: Screen) -> String {
    format!("{s:?}")
}

pub fn hidden(cfg: &ClinicConfig, s: Screen) -> bool {
    can_hide(s) && cfg.hidden_screens.contains(&key(s))
}

pub fn set_hidden(cfg: &mut ClinicConfig, s: Screen, hide: bool) {
    cfg.hidden_screens.retain(|k| *k != key(s));
    if hide && can_hide(s) {
        cfg.hidden_screens.push(key(s));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("vd_logo_{}_{:?}", std::process::id(), std::thread::current().id()).replace(['(', ')'], ""));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_logo_is_reduced_and_kept_with_its_shape() {
        let d = dir();
        let big = d.join("logo.png");
        image::RgbaImage::from_fn(1200, 300, |x, _| image::Rgba([(x % 255) as u8, 80, 90, 255])).save(&big).unwrap();
        let mut cfg = ClinicConfig { logo: read_logo(&big).unwrap(), ..crate::model::Db::sample(chrono::NaiveDate::from_ymd_opt(2026, 12, 30).unwrap()).config };
        let img = logo_image(&cfg).unwrap();
        assert_eq!(img.size, [480, 120]);
        assert!(cfg.logo.len() < 150_000, "viaja con la configuración: {}", cfg.logo.len());
        assert!(logo_html(&cfg, "float:right").starts_with("<img src='data:image/png;base64,iVBOR"));
        // pequeño: como está
        let small = d.join("p.png");
        image::RgbImage::new(40, 30).save(&small).unwrap();
        cfg.logo = read_logo(&small).unwrap();
        assert_eq!(logo_image(&cfg).unwrap().size, [40, 30]);
        // lo que no es una imagen se dice
        std::fs::write(d.join("x.png"), b"hola").unwrap();
        assert!(read_logo(&d.join("x.png")).unwrap_err().contains("No es una imagen"));
        assert!(read_logo(&d.join("nada.png")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Un «logo» con HTML dentro no entra en las facturas.
    #[test]
    fn a_forged_logo_is_not_printed() {
        let mut cfg = crate::model::Db::sample(chrono::NaiveDate::from_ymd_opt(2026, 12, 30).unwrap()).config;
        assert_eq!(logo_html(&cfg, ""), "", "sin logo no hay hueco");
        cfg.logo = "x' onerror='alert(1)".into();
        assert_eq!(logo_html(&cfg, ""), "");
        assert!(logo_image(&cfg).is_none());
    }

    #[test]
    fn what_is_needed_to_work_cannot_be_hidden() {
        let mut cfg = crate::model::Db::sample(chrono::NaiveDate::from_ymd_opt(2026, 12, 30).unwrap()).config;
        for s in [Screen::Inicio, Screen::Agenda, Screen::Pacientes, Screen::Config] {
            set_hidden(&mut cfg, s, true);
            assert!(!hidden(&cfg, s));
        }
        assert!(cfg.hidden_screens.is_empty());
        set_hidden(&mut cfg, Screen::Ortodoncia, true);
        set_hidden(&mut cfg, Screen::Ortodoncia, true);
        assert!(hidden(&cfg, Screen::Ortodoncia) && cfg.hidden_screens.len() == 1);
        set_hidden(&mut cfg, Screen::Ortodoncia, false);
        assert!(!hidden(&cfg, Screen::Ortodoncia));
    }

    /// Un puesto con una versión anterior guarda la configuración sin saber del
    /// logo ni del menú: en el servidor se quedan.
    #[test]
    fn an_older_station_does_not_erase_them() {
        use crate::sync::{Change, Snapshot, apply};
        let mut db = crate::model::Db::sample(chrono::NaiveDate::from_ymd_opt(2026, 12, 30).unwrap());
        db.config.logo = "iVBORw0KGgo=".into();
        set_hidden(&mut db.config, Screen::Bancos, true);
        let mut snap = Snapshot::from_db(&db);
        // lo que ve y devuelve el puesto antiguo
        let mut old = serde_json::to_value(&db.config).unwrap();
        for f in ["logo", "hidden_screens"] {
            assert!(old.as_object_mut().unwrap().remove(f).is_some());
        }
        let before = old.to_string();
        old["phone"] = "950 000 000".into();
        apply(&mut snap, &[Change { field: "config".into(), key: None, before: Some(before), after: Some(old.to_string()) }]).unwrap();
        let now: ClinicConfig = serde_json::from_str(snap.get("config", None).unwrap()).unwrap();
        assert_eq!((now.phone.as_str(), now.logo.as_str()), ("950 000 000", "iVBORw0KGgo="));
        assert!(hidden(&now, Screen::Bancos));
    }
}
