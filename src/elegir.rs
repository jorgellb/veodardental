//! Elegir ficheros y carpetas con la ventana del sistema, en vez de escribir
//! la ruta a mano, y recibir los que se arrastran a la ventana del programa.
//!
//! La ventana del sistema se abre sin parar el programa: se espera en otro hilo
//! y lo elegido se recoge en el siguiente dibujo, por el nombre del campo.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};

/// Clase de ficheros que se ofrece: nombre y extensiones.
pub type Kind = (&'static str, &'static [&'static str]);

pub const IMAGES: Kind = ("Imágenes, radiografías y modelos", &["png", "jpg", "jpeg", "bmp", "tif", "tiff", "dcm", "dicom", "stl", "ply", "obj", "pdf"]);
pub const LOGO: Kind = ("Imágenes", &["png", "jpg", "jpeg", "bmp"]);
pub const TABLES: Kind = ("Hojas de datos", &["xlsx", "xls", "xlsm", "ods", "csv", "txt"]);
pub const STATEMENTS: Kind = ("Extractos del banco", &["n43", "q43", "aeb", "txt", "csv", "xlsx", "xls", "ods"]);
pub const CERTIFICATES: Kind = ("Certificados", &["p12", "pfx"]);
pub const AUDIO: Kind = ("Grabaciones", &["wav", "mp3", "m4a", "ogg", "opus", "flac", "webm", "aac"]);
/// Ficheros de clase conocida solo por quien los guarda (programas, claves).
pub const ANY: Kind = ("Todos los ficheros", &["*"]);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    /// Un fichero que ya está.
    File(Kind),
    /// Una carpeta.
    Folder,
    /// Dónde guardar un fichero nuevo, con el nombre que se propone.
    Save(&'static str),
}

/// La ventana que está abierta para un campo.
#[derive(Clone, Default)]
struct Waiting(Option<Arc<Mutex<Receiver<Option<PathBuf>>>>>);

/// Botón «Elegir…» para un campo de ruta. Devuelve si la ruta ha cambiado.
pub fn button(ui: &mut egui::Ui, name: &str, path: &mut String, what: What) -> bool {
    let id = egui::Id::unique(("elegir", name));
    let waiting = ui.data(|d| d.get_temp::<Waiting>(id)).and_then(|w| w.0);
    let mut changed = false;
    if let Some(w) = &waiting {
        let got = w.lock().map(|rx| rx.try_recv()).unwrap_or(Err(TryRecvError::Disconnected));
        match got {
            Ok(chosen) => {
                ui.data_mut(|d| d.remove_temp::<Waiting>(id));
                if let Some(p) = chosen {
                    *path = p.display().to_string();
                    changed = true;
                }
            }
            Err(TryRecvError::Disconnected) => {
                ui.data_mut(|d| d.remove_temp::<Waiting>(id));
            }
            Err(TryRecvError::Empty) => {}
        }
    }
    let label = match what {
        What::File(_) => "📂 Elegir…",
        What::Folder => "📂 Elegir carpeta…",
        What::Save(_) => "📂 Guardar en…",
    };
    let tip = match what {
        What::File(_) => "Busca el fichero en este ordenador",
        What::Folder => "Busca la carpeta en este ordenador",
        What::Save(_) => "Elige dónde guardarlo",
    };
    if ui.add_enabled(waiting.is_none() || changed, egui::Button::new(label)).on_hover_text(tip).clicked() {
        let rx = open(ui.ctx(), what, start_dir(path));
        ui.data_mut(|d| d.insert_temp(id, Waiting(Some(Arc::new(Mutex::new(rx))))));
    }
    changed
}

/// Campo con etiqueta para una ruta, con su botón «Elegir…» al lado. Devuelve si
/// ha cambiado (escribiendo o eligiendo).
pub fn field(ui: &mut egui::Ui, name: &str, label: &str, path: &mut String, width: f32, what: What) -> bool {
    // en una fila que se parte, el campo y su botón bajan juntos
    if ui.layout().main_wrap && ui.available_size_before_wrap().x < width * 1.1 + 150.0 && ui.min_rect().width() > 1.0 {
        ui.end_row();
    }
    ui.horizontal(|ui| {
        let w = width.min((ui.available_width() - 150.0) / 1.1).max(120.0);
        let mut changed = crate::theme::field(ui, label, path, w).changed();
        ui.vertical(|ui| {
            // a la altura del campo, no de su etiqueta
            ui.add_space(19.0);
            changed |= button(ui, name, path, what);
        });
        changed
    })
    .inner
}

/// Carpeta en la que se abre la ventana: la de lo que ya hay escrito, si existe.
fn start_dir(path: &str) -> Option<PathBuf> {
    let p = Path::new(path.trim().trim_matches('"'));
    if p.as_os_str().is_empty() {
        return None;
    }
    if p.is_dir() {
        return Some(p.to_path_buf());
    }
    p.parent().filter(|d| d.is_dir()).map(Path::to_path_buf)
}

/// Las extensiones como las pide el sistema: en Linux «JPG» y «jpg» no son lo
/// mismo, y las cámaras escriben en mayúsculas.
fn extensions(list: &[&str], case_sensitive: bool) -> Vec<String> {
    let mut v: Vec<String> = list.iter().map(|e| e.to_string()).collect();
    if case_sensitive {
        v.extend(list.iter().map(|e| e.to_uppercase()).filter(|e| !list.contains(&e.as_str())));
    }
    v
}

#[cfg(not(test))]
fn open(ctx: &egui::Context, what: What, dir: Option<PathBuf>) -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    let mut d = rfd::AsyncFileDialog::new();
    if let Some(dir) = dir {
        d = d.set_directory(dir);
    }
    // la ventana se pide aquí (macOS solo la abre desde el hilo principal) y se
    // espera en otro hilo
    let wait: std::pin::Pin<Box<dyn std::future::Future<Output = Option<rfd::FileHandle>> + Send>> = match what {
        What::File((name, list)) => {
            d = d.set_title("Elegir fichero").add_filter(name, &extensions(list, cfg!(target_os = "linux")));
            if list != ANY.1 {
                d = d.add_filter(ANY.0, &extensions(ANY.1, false));
            }
            Box::pin(d.pick_file())
        }
        What::Folder => Box::pin(d.set_title("Elegir carpeta").pick_folder()),
        What::Save(name) => Box::pin(d.set_title("Guardar como").set_file_name(name).save_file()),
    };
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(pollster::block_on(wait).map(|f| f.path().to_path_buf()));
        ctx.request_repaint();
    });
    rx
}

/// En las pruebas no se abre ninguna ventana: contesta lo que diga la prueba.
#[cfg(test)]
fn open(_ctx: &egui::Context, what: What, _dir: Option<PathBuf>) -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    let _ = tx.send(tests::answer(what));
    rx
}

/// Los ficheros que se acaban de soltar sobre la ventana.
pub fn dropped(ctx: &egui::Context) -> Vec<PathBuf> {
    ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect())
}

/// ¿Se están arrastrando ficheros sobre la ventana?
pub fn dragging(ctx: &egui::Context) -> bool {
    ctx.input(|i| !i.raw.hovered_files.is_empty())
}

/// ¿Está en una carpeta de red (de otro ordenador o de un NAS)? Los demás
/// puestos también la ven, así que no hace falta copiarla a este. En macOS no se
/// sabe distinguir de un USB: se dice que no.
pub fn on_network(p: &Path) -> bool {
    // en Windows, una unidad de red (Z:) da aquí su dirección (\\?\UNC\servidor\…)
    let real = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    if is_unc(&real.to_string_lossy()) {
        return true;
    }
    cfg!(target_os = "linux") && std::fs::read_to_string("/proc/self/mounts").is_ok_and(|m| on_network_mount(&m, &real))
}

pub fn is_unc(p: &str) -> bool {
    p.starts_with(r"\\?\UNC\") || p.starts_with(r"\\") && !p.starts_with(r"\\?\") && !p.starts_with(r"\\.\")
}

/// Lo mismo, con la lista de unidades montadas de Linux: manda la más cercana.
fn on_network_mount(mounts: &str, p: &Path) -> bool {
    const NET: [&str; 9] = ["cifs", "smb3", "smbfs", "nfs", "nfs4", "davfs", "fuse.sshfs", "fuse.davfs2", "fuse.gvfsd-fuse"];
    mounts
        .lines()
        .filter_map(|l| {
            let mut w = l.split(' ');
            let (at, kind) = (w.nth(1)?.replace("\\040", " "), w.next()?);
            p.starts_with(&at).then_some((at.len(), NET.contains(&kind)))
        })
        .max_by_key(|x| x.0)
        .is_some_and(|x| x.1)
}

/// Carpeta, dentro de la del paciente, con lo que se ha quitado de su galería. Lo
/// que empieza por un punto no se mira al buscar imágenes nuevas.
pub const REMOVED: &str = ".quitadas";

/// Aparta de la carpeta de un paciente una imagen quitada de su galería: si se
/// quedara ahí, volvería a entrar sola. No se borra. Devuelve si estaba en ella.
pub fn set_aside(file: &Path, dir: &Path) -> Result<bool, String> {
    let (Ok(from), Ok(base)) = (file.canonicalize(), dir.canonicalize()) else { return Ok(false) };
    let Some(name) = from.file_name().filter(|_| from != base && from.starts_with(&base)) else { return Ok(false) };
    let to = base.join(REMOVED);
    if from.starts_with(&to) {
        return Ok(true);
    }
    std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
    let free = (1..10_000u32).map(|n| if n == 1 { to.join(name) } else { to.join(format!("{n}-{}", name.to_string_lossy())) }).find(|p| !p.exists());
    std::fs::rename(&from, free.ok_or("no queda ningún nombre libre")?).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Copia un fichero (o la carpeta de una serie DICOM) a una carpeta sin pisar lo
/// que haya: si el nombre está cogido, le añade un número. Lo que ya está dentro
/// se queda donde está. Se escribe con otro nombre y se cambia al final: a medias
/// nunca parece entero.
pub fn copy_into(from: &Path, dir: &Path) -> Result<PathBuf, String> {
    let name = from.file_name().ok_or("No es un fichero.")?.to_string_lossy().to_string();
    if !from.exists() {
        return Err(format!("No se encuentra «{name}»."));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("No se puede crear la carpeta del paciente: {e}"))?;
    if let (Ok(a), Ok(b)) = (from.canonicalize(), dir.canonicalize())
        && a.starts_with(&b)
    {
        return Ok(from.to_path_buf());
    }
    let whole = from.is_dir();
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !whole => (s.to_string(), format!(".{e}")),
        _ => (name.clone(), String::new()),
    };
    // (cada copia, con su nombre: puede haber varias a la vez)
    static COPY: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let part = dir.join(format!(".{}-{}.parte", std::process::id(), COPY.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let clean = || {
        let _ = if whole { std::fs::remove_dir_all(&part) } else { std::fs::remove_file(&part) };
    };
    let fail = |e: std::io::Error| {
        clean();
        format!("No se pudo copiar «{name}»: {e}")
    };
    if whole {
        copy_files(from, &part).map_err(fail)?;
    } else {
        std::fs::copy(from, &part).map_err(fail)?;
    }
    for n in 1..10_000u32 {
        let to = dir.join(if n == 1 { name.clone() } else { format!("{stem} ({n}){ext}") });
        // reserva el nombre: dos copias a la vez no se pisan
        let taken = if whole { std::fs::create_dir(&to) } else { std::fs::OpenOptions::new().write(true).create_new(true).open(&to).map(|_| ()) };
        match taken {
            Ok(()) => {
                // en Windows no se cambia el nombre encima de una carpeta, aunque esté vacía
                if whole {
                    std::fs::remove_dir(&to).map_err(fail)?;
                }
                std::fs::rename(&part, &to).map_err(fail)?;
                return Ok(to);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(fail(e)),
        }
    }
    clean();
    Err(format!("Hay demasiados ficheros llamados «{name}»."))
}

/// Los ficheros de una carpeta (los cortes de una serie), sin las de dentro.
fn copy_files(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir(to)?;
    for f in std::fs::read_dir(from)? {
        let f = f?;
        if f.file_type()?.is_file() {
            std::fs::copy(f.path(), to.join(f.file_name()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static NEXT: RefCell<(Option<PathBuf>, Vec<What>)> = const { RefCell::new((None, vec![])) };
    }

    /// Lo que «elige» la persona en la próxima ventana (`None` = Cancelar).
    pub fn will_choose(p: Option<PathBuf>) {
        NEXT.with(|n| n.borrow_mut().0 = p);
    }

    /// Las ventanas que se han pedido desde la última vez.
    pub fn asked() -> Vec<What> {
        NEXT.with(|n| std::mem::take(&mut n.borrow_mut().1))
    }

    pub fn answer(what: What) -> Option<PathBuf> {
        NEXT.with(|n| {
            let mut n = n.borrow_mut();
            n.1.push(what);
            n.0.take()
        })
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vd_elegir_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_shared_folder_is_told_from_a_disk() {
        assert!(is_unc(r"\\?\UNC\servidor\img\a.png") && is_unc(r"\\servidor\img\a.png"));
        assert!(!is_unc(r"\\?\C:\Users\a.png") && !is_unc(r"C:\a.png") && !is_unc("/home/a.png"));
        let mounts = "/dev/sda1 / ext4 rw 0 0\n//nas/rx /mnt/rx\\040nas cifs rw 0 0\n/dev/sdb1 /mnt/rx\\040nas/usb vfat rw 0 0\n";
        assert!(on_network_mount(mounts, Path::new("/mnt/rx nas/1002/a.png")));
        assert!(!on_network_mount(mounts, Path::new("/mnt/rx nas/usb/a.png")), "manda la más cercana");
        assert!(!on_network_mount(mounts, Path::new("/home/ana/a.png")));
    }

    #[test]
    fn what_is_removed_is_set_aside_and_not_deleted() {
        let d = std::env::temp_dir().join(format!("vd_aparta_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("1001")).unwrap();
        let (own, out) = (d.join("1001"), d.join("fuera.png"));
        std::fs::write(&out, "x").unwrap();
        assert_eq!(set_aside(&out, &own), Ok(false), "lo de otra carpeta no se toca");
        assert!(out.exists());
        for text in ["uno", "dos"] {
            std::fs::write(own.join("a.png"), text).unwrap();
            assert_eq!(set_aside(&own.join("a.png"), &own), Ok(true));
            assert!(!own.join("a.png").exists());
        }
        let read = |n: &str| std::fs::read_to_string(own.join(REMOVED).join(n)).unwrap();
        assert_eq!((read("a.png"), read("2-a.png")), ("uno".into(), "dos".into()), "no se pisan");
        assert_eq!(set_aside(&own, &own), Ok(false), "la carpeta entera, nunca");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Dos fotos con el mismo nombre (IMG_0001.JPG de dos cámaras) se quedan las dos.
    #[test]
    fn copying_never_overwrites_and_keeps_the_original() {
        let d = dir("copia");
        let (usb, dest) = (d.join("usb"), d.join("paciente"));
        std::fs::create_dir_all(&usb).unwrap();
        let from = usb.join("IMG_0001.JPG");
        std::fs::write(&from, b"una").unwrap();
        let a = copy_into(&from, &dest).unwrap();
        assert_eq!(a, dest.join("IMG_0001.JPG"));
        std::fs::write(&from, b"otra").unwrap();
        let b = copy_into(&from, &dest).unwrap();
        assert_eq!(b, dest.join("IMG_0001 (2).JPG"));
        assert_eq!((std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap()), (b"una".to_vec(), b"otra".to_vec()));
        assert!(from.is_file(), "el original no se toca");
        // lo que ya está en la carpeta del paciente no se duplica
        assert_eq!(copy_into(&a, &dest).unwrap(), a);
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 2, "ni copias a medias ni repetidas");
        assert!(copy_into(&usb.join("no está.png"), &dest).unwrap_err().contains("No se encuentra"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Un TAC guardado como carpeta de cortes entra entero, como una sola imagen.
    #[test]
    fn a_folder_of_slices_is_copied_whole() {
        let d = dir("serie");
        let from = d.join("usb").join("TAC 2026.01");
        std::fs::create_dir_all(from.join("otra")).unwrap();
        for i in 0..3 {
            std::fs::write(from.join(format!("c{i}.dcm")), [i as u8]).unwrap();
        }
        let dest = d.join("p");
        let a = copy_into(&from, &dest).unwrap();
        let b = copy_into(&from, &dest).unwrap();
        assert_eq!((a.clone(), b), (dest.join("TAC 2026.01"), dest.join("TAC 2026.01 (2)")));
        assert_eq!(std::fs::read_dir(&a).unwrap().count(), 3);
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 2, "sin restos a medias");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn names_without_extension_and_capital_extensions() {
        let d = dir("nombres");
        std::fs::write(d.join("IM0001"), b"DICM").unwrap();
        let dest = d.join("p");
        assert_eq!(copy_into(&d.join("IM0001"), &dest).unwrap(), dest.join("IM0001"));
        assert_eq!(copy_into(&d.join("IM0001"), &dest).unwrap(), dest.join("IM0001 (2)"));
        assert_eq!(extensions(&["jpg", "n43"], true), ["jpg", "n43", "JPG", "N43"]);
        assert_eq!(extensions(ANY.1, true), ["*"]);
        assert_eq!(extensions(&["jpg"], false), ["jpg"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_window_opens_where_the_last_file_was() {
        let d = dir("inicio");
        std::fs::write(d.join("a.csv"), b"x").unwrap();
        assert_eq!(start_dir(&format!("\"{}\"", d.join("a.csv").display())), Some(d.clone()));
        assert_eq!(start_dir(&d.display().to_string()), Some(d.clone()));
        assert_eq!(start_dir("  "), None);
        assert_eq!(start_dir("/no/existe/nada.csv"), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
