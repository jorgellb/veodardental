//! Datos en este ordenador (sin servidor ni carpeta compartida).
//!
//! Al guardar no se reescribe el fichero de datos entero: se apunta en el
//! diario (`clinica.cambios`, ver [`crate::sync`]) cómo han quedado los
//! registros que han cambiado, en el disco antes de seguir, y el fichero
//! entero se reescribe cada cierto tiempo y al cerrar. Al abrir los datos, lo
//! del diario se pone en ellos ([`crate::model::Db::load_or_sample`]).
//!
//! Solo una ventana de VeodarDental (o el servidor de datos) puede guardar en
//! los mismos datos a la vez: los bloquea al abrirlos, y el sistema quita el
//! bloqueo si el programa se cierra o se cae. Las demás los abren sin guardar.

use crate::model::Db;
use crate::sync::{self, Snapshot};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Reescribir el fichero entero cada tantas líneas o bytes del diario.
const REWRITE_LINES: usize = 1000;
const REWRITE_BYTES: usize = 64 << 20;

/// Mensaje cuando otra ventana (o el servidor) tiene los datos abiertos.
pub const IN_USE: &str = "Los datos ya están abiertos en otra ventana de VeodarDental (o en el servidor de datos de este ordenador): esta ventana no guarda. Ciérrela y use la otra.";

/// Bloquea los datos de `data` para este programa mientras viva el fichero devuelto.
pub fn lock(data: &Path) -> Result<File, String> {
    if let Some(d) = data.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let f = OpenOptions::new().create(true).truncate(false).write(true).open(data.with_extension("bloqueo")).map_err(|e| e.to_string())?;
    match f.try_lock() {
        Ok(()) => Ok(f),
        Err(std::fs::TryLockError::WouldBlock) => Err(IN_USE.into()),
        Err(std::fs::TryLockError::Error(e)) => Err(format!("No se pueden bloquear los datos: {e}")),
    }
}

/// Los datos de este ordenador abiertos para guardar.
pub struct LocalStore {
    path: PathBuf,
    _lock: File,
    journal: Option<File>,
    lines: usize,
    bytes: usize,
    /// Falló al escribir en el diario (disco lleno): puede haber quedado media
    /// línea, y lo que se pegara detrás no se leería. Lo siguiente se guarda
    /// reescribiendo el fichero entero.
    broken: bool,
    /// Historias tocadas en el último guardado (para el registro de accesos).
    pub touched: std::collections::BTreeMap<u32, std::collections::BTreeSet<String>>,
    /// Revisión de lo que hay en el disco (fichero y diario).
    rev: u64,
    /// Cómo están los datos en el disco, registro a registro.
    synced: Snapshot,
}

impl LocalStore {
    /// Con los datos recién abiertos (y bloqueados). Si aún no hay fichero
    /// (la primera vez), lo crea: el diario solo vale junto a él.
    pub fn new(path: PathBuf, lock: File, db: &mut Db) -> Result<LocalStore, String> {
        if !path.exists() {
            Db::write_full(db, &path)?;
        }
        let synced = Snapshot::from_db(db);
        sync::mark_synced(db);
        // un diario que no se pudo borrar al abrir puede acabar en media línea:
        // no se pega nada detrás, lo primero reescribe el fichero entero
        let broken = sync::journal_path(&path).metadata().is_ok_and(|m| m.len() > 0);
        Ok(LocalStore { path, _lock: lock, journal: None, lines: 0, bytes: 0, broken, rev: db.rev, synced, touched: Default::default() })
    }

    /// Guarda lo que ha cambiado en `db` (si nada, no escribe nada). Devuelve
    /// cuántos registros o campos han cambiado.
    pub fn save(&mut self, db: &mut Db) -> Result<usize, String> {
        let changes = sync::diff_db(&self.synced, db);
        if changes.is_empty() {
            sync::mark_synced(db);
            return Ok(0);
        }
        self.touched = crate::accesos::patients_touched(&changes);
        // la revisión nunca baja (aunque se haya restaurado una copia antigua):
        // si no, al abrir se descartaría lo apuntado
        let rev = self.rev.max(db.rev) + 1;
        let whole = self.broken;
        if whole {
            let before = std::mem::replace(&mut db.rev, rev);
            if let Err(e) = self.rewrite(db) {
                db.rev = before;
                return Err(format!("No se pudo guardar: {e}"));
            }
        } else {
            let mut line = crate::datos_cifrados::line_to_disk(&sync::journal_line_of(rev, &changes))?;
            line.push('\n');
            if let Err(e) = self.append(line.as_bytes()) {
                self.journal = None;
                self.broken = true;
                return Err(format!("No se pudo guardar: {e}"));
            }
            self.lines += 1;
            self.bytes += line.len();
        }
        db.rev = rev;
        self.rev = rev;
        // lo borrado, a la papelera (lo guardado ya está guardado: si falla, solo se avisa)
        if let Err(e) = crate::papelera::note(&self.path, &changes, &db.config.current_user, crate::model::now()) {
            eprintln!("Papelera: {e}");
        }
        for ch in &changes {
            self.synced.set(&ch.field, ch.key.as_deref(), ch.after.clone());
        }
        sync::mark_synced(db);
        if self.lines >= REWRITE_LINES || self.bytes > REWRITE_BYTES {
            self.rewrite(db)?;
        }
        Ok(changes.len())
    }

    /// Añade una línea al diario (y al disco antes de darla por guardada).
    fn append(&mut self, line: &[u8]) -> std::io::Result<()> {
        let f = match self.journal.as_mut() {
            Some(f) => f,
            None => self.journal.insert(crate::paths::append_private(&sync::journal_path(&self.path))?),
        };
        f.write_all(line)?;
        f.sync_data()
    }

    /// Reescribe el fichero de datos entero y vacía el diario.
    pub fn rewrite(&mut self, db: &Db) -> Result<(), String> {
        Db::write_full(db, &self.path)?;
        self.journal = Some(crate::paths::create_private(&sync::journal_path(&self.path)).map_err(|e| format!("No se puede vaciar el diario de cambios: {e}"))?);
        self.lines = 0;
        self.bytes = 0;
        self.broken = false;
        Ok(())
    }

    /// Al cerrar: el fichero queda completo (si había algo en el diario).
    pub fn close(&mut self, db: &Db) -> Result<(), String> {
        if self.lines > 0 { self.rewrite(db) } else { Ok(()) }
    }
}

/// Vuelve a abrir para guardar los datos que esta ventana había soltado para el
/// servidor. Espera a que se cierre y, si llegó a escribir, manda lo del disco.
pub fn reopen(path: &Path, db: &mut Db) -> Result<LocalStore, String> {
    let mut tries = 0;
    let l = loop {
        match lock(path) {
            Err(e) if e == IN_USE && tries < 40 => tries += 1,
            r => break r?,
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let (disk, err) = Db::load_from(path, true);
    if let Some(e) = err {
        return Err(e);
    }
    if disk.rev != db.rev {
        let (user, center) = (db.config.current_user.clone(), db.config.current_center);
        *db = disk;
        (db.config.current_user, db.config.current_center) = (user, center);
    }
    LocalStore::new(path.to_path_buf(), l, db)
}

/// Restaura una copia cuando los datos de `path` no se han podido abrir: los
/// ficheros que hay se apartan con otro nombre, sin borrarlos, y `db` pasa a
/// ser los datos de este ordenador. Si algo falla, todo queda como estaba.
/// Devuelve también dónde han quedado los apartados.
pub fn restore_over(path: &Path, db: &mut Db) -> Result<(LocalStore, Vec<PathBuf>), String> {
    let l = lock(path)?;
    let stamp = crate::model::now().format("%Y%m%d_%H%M%S");
    let mut moved: Vec<(PathBuf, PathBuf)> = vec![];
    let undo = |moved: &[(PathBuf, PathBuf)]| moved.iter().for_each(|(from, to)| drop(std::fs::rename(to, from)));
    for p in [path.to_path_buf(), sync::journal_path(path), path.with_extension("json.nuevo")] {
        if !p.exists() {
            continue;
        }
        let to = p.with_file_name(format!("{}.apartado_{stamp}", p.file_name().unwrap_or_default().to_string_lossy()));
        if let Err(e) = std::fs::rename(&p, &to) {
            undo(&moved);
            return Err(format!("No se puede apartar {}: {e}", p.display()));
        }
        moved.push((p, to));
    }
    match LocalStore::new(path.to_path_buf(), l, db) {
        Ok(st) => Ok((st, moved.into_iter().map(|(_, to)| to).collect())),
        Err(e) => {
            let _ = std::fs::remove_file(path);
            undo(&moved);
            Err(e)
        }
    }
}

/// `--restablecer-direccion [NOMBRE]`: en el ordenador que guarda los datos y
/// con el programa cerrado, Dirección vuelve a la contraseña inicial.
pub fn reset_director_cli(name: Option<&str>) -> Result<String, String> {
    if crate::shared::remote_mode() && !crate::server::is_local(&crate::shared::station().server) {
        return Err("Este ordenador es un puesto: los datos y las contraseñas están en el servidor de la clínica. Hágalo en ese ordenador.".into());
    }
    reset_director_at(&Db::path(), name, crate::shared::shared())
}

fn reset_director_at(path: &Path, name: Option<&str>, shared: bool) -> Result<String, String> {
    if !path.exists() {
        return Err(format!("No hay datos de la clínica en este ordenador ({}). Hágalo en el que los guarda y con el mismo usuario del sistema con el que se abre VeodarDental.", path.display()));
    }
    let who = if shared {
        // como guardan los puestos: con su bloqueo y combinando lo de los demás
        let (mut db, err) = Db::load_from(path, false);
        if let Some(e) = err {
            return Err(e);
        }
        let mut base = serde_json::to_value(&db).map_err(|e| e.to_string())?;
        crate::shared::save_synced_with(&mut db, &mut base, path, |db| db.reset_director(name))?.1?
    } else {
        let l = lock(path).map_err(|e| if e == IN_USE { "VeodarDental está abierto con estos datos. Ciérrelo (y, si este ordenador es el servidor de la clínica, párelo antes con --parar-servidor) y repita la orden.".to_string() } else { e })?;
        let (mut db, err) = Db::load_from(path, true);
        if let Some(e) = err {
            return Err(e);
        }
        let mut st = LocalStore::new(path.to_path_buf(), l, &mut db)?;
        let who = db.reset_director(name)?;
        // las sesiones de los puestos se cierran: podría haber una de Dirección de quien no debe
        match std::fs::remove_file(crate::server::sessions_path(path)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("No se pueden cerrar las sesiones de los puestos: {e}. No se ha restablecido nada.")),
            _ => {}
        }
        st.save(&mut db)?;
        st.close(&db)?;
        who
    };
    Ok(format!("«{who}» vuelve a tener la contraseña inicial: 0000. Entre con ella y elija una nueva. Los datos de la clínica no han cambiado."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ds_local_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("clinica.json")
    }

    /// T-F3-02. Datos de una versión más nueva del programa: se leen, pero ni
    /// se reescriben ni se quita su diario (se perderían sus campos nuevos).
    /// De una versión anterior: copia de seguridad antes de completarlos.
    #[test]
    fn newer_data_is_never_rewritten_and_older_data_is_backed_up_first() {
        let path = dir("versiones");
        let db = Db::sample(NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        let mut v: serde_json::Value = serde_json::to_value(&db).unwrap();
        v["data_version"] = (crate::model::DATA_VERSION + 1).into();
        v["patients"][0]["campo_de_la_version_nueva"] = "no se pierde".into();
        let text = serde_json::to_string(&v).unwrap();
        std::fs::write(&path, &text).unwrap();
        let journal = crate::sync::journal_path(&path);
        std::fs::write(&journal, "").unwrap();
        let (read, err) = Db::load_from(&path, true);
        assert!(err.as_deref().is_some_and(|e| e.contains("versión más nueva")), "{err:?}");
        assert_eq!(read.patients.len(), db.patients.len(), "se pueden ver");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "el fichero no se toca");
        assert!(journal.exists(), "ni su diario");
        // de una versión anterior: copia antes de completarlos
        let mut old = serde_json::to_value(&db).unwrap();
        old["data_version"] = 0.into();
        std::fs::write(&path, serde_json::to_string(&old).unwrap()).unwrap();
        let before: Vec<_> = crate::tools::list_backups(&crate::tools::backup_dir()).into_iter().map(|b| b.path).collect();
        let (read, err) = Db::load_from(&path, true);
        assert_eq!((err, read.data_version), (None, crate::model::DATA_VERSION));
        let made: Vec<_> = crate::tools::list_backups(&crate::tools::backup_dir()).into_iter().filter(|b| !before.contains(&b.path) && b.path.to_string_lossy().contains("antes_de_actualizar")).collect();
        assert_eq!(made.len(), 1, "una copia previa");
        assert_eq!(crate::tools::read_backup(&made[0].path, None).unwrap().data_version, 0, "con los datos como estaban");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// T-F4-02, un solo ordenador: cada guardado dice qué historias tocó y en
    /// qué parte (para el registro de accesos), sin su contenido.
    #[test]
    fn each_save_tells_which_histories_it_touched() {
        let path = dir("historias");
        let mut db = Db::sample(NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        Db::write_full(&db, &path).unwrap();
        let mut st = LocalStore::new(path.clone(), lock(&path).unwrap(), &mut db).unwrap();
        db.patients.iter_mut().find(|p| p.id == 101).unwrap().allergies = "Látex".into();
        let e = db.entries.iter_mut().find(|e| e.patient_id == 102).unwrap();
        e.notes = "revisar".into();
        db.expenses.clear();
        st.save(&mut db).unwrap();
        let t: Vec<(u32, Vec<String>)> = st.touched.iter().map(|(p, s)| (*p, s.iter().cloned().collect())).collect();
        assert_eq!(t, vec![(101, vec!["ficha".to_string()]), (102, vec!["tratamientos".to_string()])]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// Repite mientras los datos sigan bloqueados. Otra prueba que lanza un
    /// programa a la vez hereda el bloqueo un instante, aunque aquí ya se haya
    /// soltado.
    fn when_free<T>(f: impl Fn() -> Result<T, String>) -> Result<T, String> {
        for _ in 0..300 {
            match f() {
                Err(e) if e == IN_USE || e.contains("Ciérrelo (y") => std::thread::sleep(std::time::Duration::from_millis(10)),
                r => return r,
            }
        }
        f()
    }

    /// `--restablecer-direccion`: con el programa cerrado, Dirección vuelve a
    /// 0000 y lo demás queda igual; con los datos abiertos, no toca nada.
    #[test]
    fn the_director_is_reset_only_with_the_program_closed() {
        let path = dir("restablecer");
        assert!(reset_director_at(&path, None, false).unwrap_err().contains("No hay datos"));
        assert!(!path.exists(), "no crea datos de ejemplo");
        let mut db = Db::sample(NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        db.set_pin(1, "olvidada9").unwrap();
        Db::write_full(&db, &path).unwrap();
        let open = lock(&path).unwrap();
        let before = std::fs::read(&path).unwrap();
        let e = reset_director_at(&path, None, false).unwrap_err();
        assert!(e.contains("Ciérrelo") && e.contains("--parar-servidor"), "{e}");
        assert_eq!(std::fs::read(&path).unwrap(), before);
        drop(open);
        // lo que quedó en el diario tras un cierre brusco no se pierde
        let mut st = LocalStore::new(path.clone(), when_free(|| lock(&path)).unwrap(), &mut db).unwrap();
        db.appointments[0].notes = "sin cerrar".into();
        st.save(&mut db).unwrap();
        drop(st);
        // las sesiones abiertas en los puestos no sobreviven al restablecimiento
        let sessions = path.with_file_name("sesiones.json");
        std::fs::write(&sessions, "{}").unwrap();
        let m = when_free(|| reset_director_at(&path, None, false)).unwrap();
        assert!(!sessions.exists(), "quedan sesiones de antes");
        assert!(m.contains("0000") && m.contains("Dirección"), "{m}");
        let (mut back, err) = Db::load_from(&path, true);
        assert!(err.is_none(), "{err:?}");
        assert_eq!(back.login(1, "0000"), Ok(crate::users::LoginStep::Done));
        assert!(back.user(1).unwrap().must_change);
        assert_eq!(back.appointments[0].notes, "sin cerrar");
        assert_eq!((back.patients.len(), back.payments.len(), back.invoices.len()), (db.patients.len(), db.payments.len(), db.invoices.len()));
        assert!(back.access_log.iter().any(|l| l.event.contains("restablecida")));
        // un nombre que no es de Dirección: se dice y no se toca nada
        let before = std::fs::read(&path).unwrap();
        assert!(when_free(|| reset_director_at(&path, Some("Recepción"), false)).unwrap_err().contains("Hay: «Dirección»"));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// Con la carpeta compartida se guarda como lo hacen los puestos (con su
    /// bloqueo y combinando), sin dejar un diario que ellos no usan.
    #[test]
    fn the_director_is_reset_in_a_shared_folder() {
        let path = dir("restablecer_compartida");
        let mut db = Db::sample(NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        db.set_pin(1, "olvidada9").unwrap();
        std::fs::write(&path, serde_json::to_string(&db).unwrap()).unwrap();
        reset_director_at(&path, None, true).unwrap();
        assert!(!sync::journal_path(&path).exists());
        let back: Db = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(crate::users::pin_matches(back.user(1).unwrap(), "0000"));
        assert_eq!(back.patients.len(), db.patients.len());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn saves_only_what_changed_and_comes_back_after_a_crash() {
        let path = dir("save");
        let mut db = Db::sample(NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        Db::write_full(&db, &path).unwrap();
        let size = std::fs::metadata(&path).unwrap().len();
        let mut st = LocalStore::new(path.clone(), lock(&path).unwrap(), &mut db).unwrap();
        assert_eq!(st.save(&mut db).unwrap(), 0, "sin cambios no se escribe nada");
        db.appointments[0].notes = "llamar antes".into();
        let pays = db.payments.len();
        db.add_payment(100, 30.0, "Efectivo", "");
        assert!(st.save(&mut db).unwrap() >= 2);
        // el fichero no se ha reescrito: el cambio está en el diario, que es pequeño
        assert_eq!(std::fs::metadata(&path).unwrap().len(), size);
        assert!(std::fs::metadata(sync::journal_path(&path)).unwrap().len() < 4000);
        // el programa se cae sin cerrar: al abrir, todo está
        drop(st);
        let (back, err) = Db::load_from(&path, true);
        assert!(err.is_none(), "{err:?}");
        assert_eq!(back.appointments[0].notes, "llamar antes");
        assert_eq!(back.payments.len(), pays + 1);
        assert!(!sync::journal_path(&path).exists(), "al abrir, el fichero queda completo y el diario se quita");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn restoring_an_old_backup_is_not_lost() {
        let path = dir("restore");
        let mut db = Db::sample(NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        db.rev = 100;
        Db::write_full(&db, &path).unwrap();
        let mut st = LocalStore::new(path.clone(), lock(&path).unwrap(), &mut db).unwrap();
        // se restaura una copia antigua (revisión más baja) sin cerrar después
        let mut old: Db = serde_json::from_str(&serde_json::to_string(&db).unwrap()).unwrap();
        old.rev = 40;
        old.patients[0].first_name = "De la copia".into();
        let mut db = old;
        st.save(&mut db).unwrap();
        assert!(db.rev > 100);
        drop(st);
        let (back, _) = Db::load_from(&path, true);
        assert_eq!(back.patients[0].first_name, "De la copia");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn the_first_time_the_file_is_created() {
        let path = dir("first");
        let mut db = Db::sample(NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        let mut st = LocalStore::new(path.clone(), lock(&path).unwrap(), &mut db).unwrap();
        assert!(path.exists());
        db.patients[0].first_name = "Primera".into();
        st.save(&mut db).unwrap();
        drop(st);
        assert_eq!(Db::load_from(&path, true).0.patients[0].first_name, "Primera");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn only_one_window_saves() {
        let path = dir("lock");
        let first = lock(&path).unwrap();
        assert_eq!(lock(&path).unwrap_err(), IN_USE);
        drop(first);
        // (otra prueba de este proceso puede estar lanzando un programa: hasta que
        // arranca, el hijo tiene una copia de los ficheros abiertos, también este;
        // fuera de las pruebas no pasa, pero aquí se espera un poco)
        let reopened = (0..100).find_map(|_| {
            lock(&path).ok().or_else(|| {
                std::thread::sleep(std::time::Duration::from_millis(10));
                None
            })
        });
        assert!(reopened.is_some(), "al cerrarse la primera, se puede abrir");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn closing_leaves_the_file_complete() {
        let path = dir("close");
        let mut db = Db::sample(NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        Db::write_full(&db, &path).unwrap();
        let mut st = LocalStore::new(path.clone(), lock(&path).unwrap(), &mut db).unwrap();
        db.patients[0].mobile = "600000000".into();
        st.save(&mut db).unwrap();
        st.close(&db).unwrap();
        assert_eq!(std::fs::metadata(sync::journal_path(&path)).unwrap().len(), 0);
        let on_file: Db = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(on_file.patients[0].mobile, "600000000");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// Con el disco lleno puede quedar media línea en el diario. Lo siguiente
    /// no se pega detrás (al abrir no se leería nada más): se reescribe entero.
    #[test]
    fn nothing_is_lost_after_a_failed_write() {
        let dir = std::env::temp_dir().join(format!("ds_diario_roto_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("clinica.json");
        let _ = std::fs::remove_file(sync::journal_path(&path));
        let mut db = Db::sample(chrono::NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        let mut st = LocalStore::new(path.clone(), lock(&path).unwrap(), &mut db).unwrap();
        db.config.name = "Uno".into();
        st.save(&mut db).unwrap();
        // como si se hubiera llenado el disco a media línea
        st.journal.as_mut().unwrap().write_all(br#"{"rev":99,"camb"#).unwrap();
        st.journal = None;
        st.broken = true;
        db.config.name = "Dos".into();
        st.save(&mut db).unwrap();
        db.config.name = "Tres".into();
        st.save(&mut db).unwrap();
        assert_eq!(sync::on_disk(&path).config.name, "Tres");
        // y si el diario no se puede abrir, lo dice, y se guarda cuando se puede
        st.journal = None;
        let j = sync::journal_path(&path);
        let aside = dir.join("aparte");
        std::fs::rename(&j, &aside).unwrap();
        std::fs::create_dir(&j).unwrap();
        db.config.name = "Cuatro".into();
        assert!(st.save(&mut db).is_err());
        std::fs::remove_dir(&j).unwrap();
        std::fs::rename(&aside, &j).unwrap();
        st.save(&mut db).unwrap();
        assert_eq!(sync::on_disk(&path).config.name, "Cuatro");
    }

    /// Unos datos que están y no se leen nunca son «no hay datos»: si no, el
    /// programa empezaría con los de ejemplo y guardaría encima.
    #[test]
    fn data_that_cannot_be_read_is_an_error() {
        let dir = std::env::temp_dir().join(format!("ds_ilegibles_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // no hay nada: datos de ejemplo, sin error
        let none = dir.join("nada.json");
        assert!(Db::load_from(&none, false).1.is_none());
        // no se puede leer (es una carpeta)
        let folder = dir.join("carpeta.json");
        std::fs::create_dir_all(&folder).unwrap();
        assert!(Db::load_from(&folder, false).1.is_some());
        // falta el fichero, pero está su diario
        let lost = dir.join("perdido.json");
        std::fs::write(sync::journal_path(&lost), "algo\n").unwrap();
        assert!(Db::load_from(&lost, true).1.is_some_and(|e| e.contains("diario de cambios")));
        assert!(sync::journal_path(&lost).exists(), "el diario no se toca");
        // el diario no se puede leer
        let mut db = Db::sample(chrono::NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        let odd = dir.join("diario.json");
        Db::write_full(&db, &odd).unwrap();
        std::fs::create_dir_all(sync::journal_path(&odd)).unwrap();
        assert!(Db::load_from(&odd, false).1.is_some());
        assert!(sync::replay_journal(&mut db, &odd).is_err());
    }

    /// Con los datos dañados, restaurar una copia aparta los ficheros que hay
    /// (sin borrarlos) y a partir de ahí se guarda; si no puede, nada cambia.
    #[test]
    fn a_backup_replaces_data_that_cannot_be_opened_without_deleting_it() {
        let path = dir("restaurar");
        let journal = crate::sync::journal_path(&path);
        std::fs::write(&path, "{ dañado").unwrap();
        std::fs::write(&journal, "lo apuntado").unwrap();
        assert!(Db::load_from(&path, true).1.is_some());
        let mut db = Db::sample(NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        // con los datos abiertos en otra ventana no se toca nada
        let other = lock(&path).unwrap();
        assert_eq!(restore_over(&path, &mut db).err().as_deref(), Some(IN_USE));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ dañado");
        drop(other);
        let (mut st, aside) = restore_over(&path, &mut db).unwrap();
        let kept: Vec<String> = aside.iter().map(|p| std::fs::read_to_string(p).unwrap()).collect();
        assert_eq!(kept, ["{ dañado", "lo apuntado"]);
        // el trabajo de después se guarda
        db.patients[0].notes = "después de restaurar".into();
        st.save(&mut db).unwrap();
        drop(st);
        let (read, err) = Db::load_from(&path, true);
        assert_eq!((err, read.patients[0].notes.as_str()), (None, "después de restaurar"));
    }

    /// Al volver a abrir los datos que se soltaron para el servidor manda lo del
    /// disco, y si no se pueden leer no se escribe encima.
    #[test]
    fn reopening_never_writes_over_what_it_cannot_read() {
        let path = dir("reabrir");
        let mut db = Db::sample(NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        let mut st = LocalStore::new(path.clone(), lock(&path).unwrap(), &mut db).unwrap();
        db.patients[0].notes = "guardado".into();
        st.save(&mut db).unwrap();
        st.close(&db).unwrap();
        drop(st);
        // el servidor llegó a guardar algo antes de cerrarse
        let (mut theirs, _) = Db::load_from(&path, true);
        let mut st = LocalStore::new(path.clone(), lock(&path).unwrap(), &mut theirs).unwrap();
        theirs.patients[0].notes = "del servidor".into();
        st.save(&mut theirs).unwrap();
        drop(st);
        let st = reopen(&path, &mut db).unwrap();
        assert_eq!(db.patients[0].notes, "del servidor");
        drop(st);
        std::fs::write(&path, "{ dañado").unwrap();
        assert!(reopen(&path, &mut db).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ dañado");
    }

    /// Un diario que no se pudo borrar y acaba en media línea no se traga lo siguiente.
    #[test]
    fn nothing_is_added_after_a_journal_left_behind() {
        let path = dir("resto");
        let mut db = Db::sample(NaiveDate::from_ymd_opt(2026, 11, 4).unwrap());
        Db::write_full(&db, &path).unwrap();
        std::fs::write(crate::sync::journal_path(&path), "{\"rev\": 1, \"cam").unwrap();
        let mut st = LocalStore::new(path.clone(), lock(&path).unwrap(), &mut db).unwrap();
        db.patients[0].notes = "no se pierde".into();
        st.save(&mut db).unwrap();
        drop(st);
        let (read, err) = Db::load_from(&path, false);
        assert_eq!((err, read.patients[0].notes.as_str()), (None, "no se pierde"));
    }
}
