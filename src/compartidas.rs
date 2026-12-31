//! Dónde está el fichero de cada imagen, y cómo llega a los demás ordenadores.
//!
//! La ficha apunta la ruta del ordenador en el que se hizo la imagen. En otro
//! puesto esa ruta no existe o, peor, es la de otra imagen que se llama igual.
//! Por eso cada imagen lleva su huella (SHA-256 del contenido): solo se enseña
//! un fichero si es el suyo.
//!
//! - **Huella:** la pone, en otro hilo, el ordenador en el que se añadió.
//! - **Reparto:** ese ordenador la manda al servidor (o a la carpeta compartida),
//!   que la guarda por su huella. Los demás la piden al abrirla y la guardan
//!   unos días en su propia carpeta de paso.
//! - **Permisos:** el servidor solo da y admite la imagen de un registro que el
//!   usuario de la sesión puede ver.

use crate::model::{Db, PatientImage, images_dir};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// Trozo en el que viaja una imagen: así un TAC no ocupa la memoria del servidor
/// ni hace esperar a los demás puestos.
pub const CHUNK: usize = 4 << 20;
/// Días que un puesto guarda las imágenes que ha traído para verlas.
const CACHE_DAYS: u64 = 7;

/// Las que otros puestos han mandado a este ordenador, por su huella.
pub fn store() -> PathBuf {
    images_dir().join(".compartidas")
}

/// Las recuperadas de una copia que estaban fuera de la carpeta de imágenes.
pub fn others() -> PathBuf {
    images_dir().join(".otras")
}

/// Las traídas del servidor para verlas aquí (se pueden borrar: se vuelven a pedir).
pub fn cache() -> PathBuf {
    crate::paths::data().join(crate::brand::DIR).join("imagenes_vistas")
}

/// Con los datos en una carpeta compartida, las imágenes van al lado.
pub fn folder_store() -> Option<PathBuf> {
    crate::shared::shared().then(|| Db::path().with_file_name("imagenes_compartidas"))
}

/// El nombre del fichero (o de la carpeta de la serie) de una ruta de cualquier
/// sistema, sin nada que en otro no valga como nombre.
pub fn base_name(path: &str) -> String {
    let last = path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or("");
    let s: String = last.chars().map(|c| if c.is_control() || r#"<>:"|?*"#.contains(c) { '_' } else { c }).collect();
    let s = s.trim_end_matches(['.', ' ']);
    // (lo que empieza por un punto se toma por algo a medias)
    let s = s.strip_prefix('.').map_or(s.to_string(), |r| format!("_{r}"));
    if s.is_empty() { "imagen".into() } else { s }
}

/// ¿Es un nombre suelto, que no puede salirse de su carpeta?
fn plain_name(n: &str) -> bool {
    !n.is_empty() && n == base_name(n) && !n.starts_with('.')
}

/// Una huella bien escrita (la de una serie de cortes empieza por «s»).
pub fn valid_id(id: &str) -> bool {
    let h = id.strip_prefix('s').unwrap_or(id);
    h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Los ficheros de una imagen: ella misma o, de una serie, sus cortes por orden
/// (lo demás que haya en la carpeta no es de la imagen: ni se cuenta ni se manda).
pub fn parts(path: &Path) -> std::io::Result<Vec<(String, PathBuf)>> {
    if !path.is_dir() {
        return Ok(vec![(base_name(&path.to_string_lossy()), path.to_path_buf())]);
    }
    let mut v = vec![];
    for e in std::fs::read_dir(path)? {
        let e = e?;
        if e.file_type()?.is_file() && !e.file_name().to_string_lossy().starts_with('.') && crate::entrada::is_dicom(&e.path()) {
            v.push((base_name(&e.file_name().to_string_lossy()), e.path()));
        }
    }
    v.sort();
    Ok(v)
}

fn sha_of(path: &Path) -> std::io::Result<(u64, [u8; 32])> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(std::io::Error::other("no es un fichero"));
    }
    let mut f = std::fs::File::open(path)?;
    let (mut h, mut n, mut buf) = (Sha256::new(), 0u64, vec![0u8; 1 << 20]);
    loop {
        let k = f.read(&mut buf)?;
        if k == 0 {
            return Ok((n, h.finalize().into()));
        }
        h.update(&buf[..k]);
        n += k as u64;
    }
}

/// La huella de una serie, con el nombre, el tamaño y la huella de cada corte.
fn series_id<'a>(cuts: impl Iterator<Item = (&'a str, u64, [u8; 32])>) -> String {
    let mut h = Sha256::new();
    for (name, bytes, sha) in cuts {
        h.update(format!("{name}\n{bytes}\n{}\n", hex(&sha)).as_bytes());
    }
    format!("s{}", hex(&h.finalize()))
}

/// La huella de una imagen (o de la carpeta de una serie).
pub fn fingerprint(path: &Path) -> std::io::Result<String> {
    if !path.is_dir() {
        return Ok(hex(&sha_of(path)?.1));
    }
    let cuts = parts(path)?;
    if cuts.is_empty() {
        return Err(std::io::Error::other("la carpeta está vacía"));
    }
    let shas = cuts.iter().map(|(n, p)| sha_of(p).map(|(b, s)| (n.as_str(), b, s))).collect::<std::io::Result<Vec<_>>>()?;
    Ok(series_id(shas.into_iter()))
}

/// ¿Una ruta completa y sin «..»? Lo que se lee en ella es donde está de verdad.
fn plain_path(p: &Path) -> bool {
    p.is_absolute() && !p.components().any(|c| c == std::path::Component::ParentDir)
}

/// Las imágenes sin huella (de antes de compartirlas): cuántas son y, menos la
/// de las imágenes de los pacientes, de qué carpetas.
pub fn unshared<'a>(images: impl Iterator<Item = &'a PatientImage>) -> (usize, Vec<String>) {
    let (mut n, mut folders) = (0, std::collections::BTreeSet::new());
    for i in images.filter(|i| !i.demo && i.sha.is_empty() && !i.path.is_empty()) {
        n += 1;
        folders.insert(i.path.rfind(['/', '\\']).map_or(i.path.as_str(), |n| &i.path[..n]));
    }
    let own = images_dir();
    (n, folders.into_iter().filter(|f| !(plain_path(Path::new(f)) && Path::new(f).starts_with(&own))).map(String::from).collect())
}

/// ¿Se puede mandar este fichero a los demás ordenadores? Solo una imagen o un
/// documento de los de la galería (o la carpeta de una serie), y nada de la
/// configuración, los datos ni las copias del programa: la ruta la escribe quien
/// añade la imagen, quizá en otro puesto, y no debe servir para sacar de este
/// otra cosa.
pub fn shareable(path: &Path) -> bool {
    if !plain_path(path) {
        return false;
    }
    let (Ok(m), Ok(real)) = (std::fs::symlink_metadata(path), path.canonicalize()) else { return false };
    let inside = |d: PathBuf| d.canonicalize().is_ok_and(|d| real.starts_with(d));
    let ours = [crate::paths::config(), crate::paths::data()].map(|d| d.join(crate::brand::DIR));
    if !inside(images_dir()) && (ours.into_iter().any(inside) || inside(crate::tools::backup_dir())) {
        return false;
    }
    if m.is_dir() { parts(path).is_ok_and(|v| !v.is_empty()) } else { m.is_file() && crate::entrada::wanted(path) }
}

// ───────────────────────────── las de este ordenador ─────────────────────────────

/// Las imágenes que se añadieron en este ordenador: huella y ruta.
fn mine_file() -> PathBuf {
    images_dir().join(".huellas.txt")
}

type Mine = (Option<SystemTime>, HashSet<(String, String)>);
static MINE: Mutex<Option<Mine>> = Mutex::new(None);

/// Lo apuntado, leído otra vez si ha cambiado (lo escribe la ventana y lo lee
/// también el servidor de este ordenador).
fn with_mine<T>(f: impl FnOnce(&mut HashSet<(String, String)>) -> T) -> T {
    let mut g = MINE.lock().unwrap_or_else(|e| e.into_inner());
    let when = std::fs::metadata(mine_file()).and_then(|m| m.modified()).ok();
    if g.as_ref().is_none_or(|(t, _)| *t != when) {
        let read = std::fs::read_to_string(mine_file()).unwrap_or_default();
        *g = Some((when, read.lines().filter_map(|l| l.split_once('\t')).map(|(h, p)| (h.to_string(), p.to_string())).collect()));
    }
    f(&mut g.get_or_insert_with(Default::default).1)
}

/// ¿Se añadió en este ordenador, con esta ruta?
pub fn is_mine(sha: &str, path: &str) -> bool {
    !sha.is_empty() && with_mine(|m| m.contains(&(sha.to_string(), path.to_string())))
}

/// Todo lo apuntado, para mirar muchas de una vez.
pub fn all_mine() -> HashSet<(String, String)> {
    with_mine(|m| m.clone())
}

/// En vez de la huella, mientras no se ha calculado: la imagen acaba de entrar en
/// este ordenador desde un aparato.
pub const PENDING: &str = "pendiente";

/// Apunta que esta imagen es de este ordenador.
pub fn remember(new: &[(String, String)]) -> Result<(), String> {
    let new: Vec<&(String, String)> = with_mine(|m| new.iter().filter(|x| !m.contains(*x)).collect());
    if new.is_empty() {
        return Ok(());
    }
    let text: String = new.iter().filter(|(_, p)| !p.contains(['\n', '\r'])).map(|(h, p)| format!("{h}\t{p}\n")).collect();
    std::fs::create_dir_all(images_dir()).map_err(|e| e.to_string())?;
    let r = crate::paths::append_private(&mine_file()).and_then(|mut f| f.write_all(text.as_bytes())).map_err(|e| e.to_string());
    with_mine(|m| m.extend(new.into_iter().cloned()));
    r
}

/// Ficheros ya comprobados: huella, ruta, tamaño y fecha.
type Seen = HashMap<(String, PathBuf), (u64, Option<SystemTime>, bool)>;
static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

/// ¿Es de verdad la imagen de esta huella? Se lee una vez; después se mira solo
/// si ha cambiado.
fn verified(path: &Path, sha: &str) -> bool {
    let Ok(m) = std::fs::metadata(path) else { return false };
    let (len, when) = (m.len(), m.modified().ok());
    let key = (sha.to_string(), path.to_path_buf());
    let known = |g: &Option<Seen>| g.as_ref().and_then(|s| s.get(&key)).filter(|x| x.0 == len && x.1 == when).map(|x| x.2);
    if let Some(r) = known(&SEEN.lock().unwrap_or_else(|e| e.into_inner())) {
        return r;
    }
    let ok = fingerprint(path).is_ok_and(|h| h == sha);
    SEEN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(key, (len, when, ok));
    ok
}

// ───────────────────────────── dónde está ─────────────────────────────

/// Una ruta de la carpeta de imágenes de otro ordenador (o de otro usuario),
/// en la de este.
pub fn portable(path: &str) -> Option<PathBuf> {
    let mark = format!("/{}/imagenes/", crate::brand::DIR);
    let p = path.replace('\\', "/");
    let rest = &p[p.rfind(&mark)? + mark.len()..];
    let ok = !rest.is_empty() && rest.split('/').all(|c| !c.is_empty() && c != "." && c != "..");
    ok.then(|| rest.split('/').fold(images_dir(), |d, c| d.join(c)))
}

/// Lo guardado con esta huella en una de las carpetas por huella.
fn kept(root: &Path, id: &str) -> Option<PathBuf> {
    if !valid_id(id) {
        return None;
    }
    std::fs::read_dir(root.join(id)).ok()?.flatten().find(|e| !e.file_name().to_string_lossy().starts_with('.')).map(|e| e.path())
}

/// El fichero de una imagen en este ordenador. `net`: hay más ordenadores con
/// estos datos, así que la ruta de la ficha puede ser la de otro.
pub fn find(img: &PatientImage, net: bool) -> Option<PathBuf> {
    look(img, net, true)
}

/// `raw`: se puede abrir la ruta de la ficha tal como está escrita.
fn look(img: &PatientImage, net: bool, raw: bool) -> Option<PathBuf> {
    if img.demo || img.path.trim().is_empty() {
        return None;
    }
    let own = PathBuf::from(&img.path);
    let own_there = || raw && own.exists();
    let restored = || Some(others().join(format!("{}-{}", img.id, base_name(&img.path)))).filter(|p| p.exists());
    if img.sha.is_empty() {
        // de antes de las huellas: lo que diga la ruta, como siempre
        let moved = || if net { None } else { portable(&img.path).filter(|p| p.exists()) };
        return own_there().then(|| own.clone()).or_else(restored).or_else(moved);
    }
    // una dirección de red es la misma desde cualquier puesto; una unidad (Z:) o
    // una carpeta montada, no siempre
    if own_there() && (!net || is_mine(&img.sha, &img.path) || crate::elegir::is_unc(&img.path)) {
        return Some(own);
    }
    [Some(store()), folder_store(), Some(cache())]
        .into_iter()
        .flatten()
        .find_map(|d| kept(&d, &img.sha))
        .or_else(|| (net && own_there() && verified(&own, &img.sha)).then(|| own.clone()))
        .or_else(|| restored().filter(|p| verified(p, &img.sha)))
        .or_else(|| portable(&img.path).filter(|p| p.exists() && verified(p, &img.sha)))
}

/// El fichero de una imagen que este ordenador puede dar a otro, o llevar a la
/// copia: lo que ha recibido, lo que añadió él y lo de su carpeta de imágenes. La
/// ruta de la ficha la escribe un puesto, y si no es de aquí ni se mira: abrir
/// una dirección de red ajena ya le daría a su dueño la cuenta de Windows.
pub fn find_to_send(img: &PatientImage) -> Option<PathBuf> {
    look(img, true, is_mine(&img.sha, &img.path))
}

impl Db {
    /// ¿Trabajan más ordenadores con estos datos?
    pub fn in_network(&self) -> bool {
        self.station > 0
    }

    /// La imagen con la ruta de su fichero en este ordenador (si no está, la que
    /// tiene, que no existirá).
    pub fn on_disk(&self, img: &PatientImage) -> PatientImage {
        let mut i = img.clone();
        match find(img, self.in_network()) {
            Some(p) => i.path = p.display().to_string(),
            // la ruta existe, pero es la de otra imagen
            None if !img.sha.is_empty() && Path::new(&img.path).exists() => i.path = cache().join(&img.sha).join(base_name(&img.path)).display().to_string(),
            None => {}
        }
        i
    }
}

// ───────────────────────────── recibir una imagen ─────────────────────────────

struct Upload {
    dir: PathBuf,
    last: std::time::Instant,
    /// Nombre, lo escrito y su huella hasta ahora.
    parts: Vec<(String, u64, Sha256)>,
}

/// Las imágenes que se están recibiendo, trozo a trozo.
#[derive(Default)]
pub struct Intake {
    open: HashMap<String, Upload>,
}

/// Lo que se dejó a medias hace más de esto se olvida.
const ABANDONED: Duration = Duration::from_secs(15 * 60);

/// Quita lo que se quedó a medias de recibir la última vez.
pub fn clean_parts(root: &Path) {
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.strip_prefix('.').and_then(|n| n.strip_suffix(".parte").or(n.strip_suffix(".serie"))).is_some_and(valid_id) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

impl Intake {
    fn part_dir(root: &Path, id: &str) -> PathBuf {
        root.join(format!(".{id}.parte"))
    }

    /// Un trozo de `name` que empieza en `from`. Cada fichero va seguido; el
    /// primero de todos, desde cero, empieza la imagen otra vez. Devuelve por
    /// dónde va.
    pub fn put(&mut self, root: &Path, id: &str, base: &str, name: &str, from: u64, bytes: &[u8]) -> Result<u64, String> {
        if !valid_id(id) || !plain_name(name) || !plain_name(base) || (!id.starts_with('s') && name != base) {
            return Err("Imagen no válida.".into());
        }
        let bad = |e: std::io::Error| format!("El servidor no puede guardar la imagen: {e}");
        let fresh = from == 0 && self.open.get(id).is_none_or(|u| u.parts.first().is_some_and(|p| p.0 == name));
        if fresh {
            let dir = Self::part_dir(root, id);
            self.open.remove(id);
            if dir.exists() {
                std::fs::remove_dir_all(&dir).map_err(bad)?;
            }
            std::fs::create_dir_all(&dir).map_err(bad)?;
            self.open.retain(|_, u| u.last.elapsed() < ABANDONED || std::fs::remove_dir_all(&u.dir).is_err() && u.dir.exists());
            self.open.insert(id.into(), Upload { dir, last: std::time::Instant::now(), parts: vec![] });
        }
        let u = self.open.get_mut(id).ok_or("Hay que mandar la imagen desde el principio.")?;
        u.last = std::time::Instant::now();
        if from == 0 {
            if u.parts.iter().any(|p| p.0 == name) {
                return Err("Ese fichero ya se había mandado.".into());
            }
            u.parts.push((name.into(), 0, Sha256::new()));
        }
        let p = u.parts.last_mut().filter(|p| p.0 == name && p.1 == from).ok_or("Falta un trozo de la imagen.")?;
        let mut f = crate::paths::append_private(&u.dir.join(name)).map_err(bad)?;
        f.write_all(bytes).map_err(bad)?;
        p.2.update(bytes);
        p.1 += bytes.len() as u64;
        Ok(p.1)
    }

    /// Ya está entera: si es la de su huella, queda guardada; si no, se tira.
    pub fn finish(&mut self, root: &Path, id: &str, base: &str) -> Result<(), String> {
        let u = self.open.remove(id).ok_or("No se está recibiendo esa imagen.")?;
        let mut cuts: Vec<(String, u64, [u8; 32])> = u.parts.into_iter().map(|(n, b, h)| (n, b, h.finalize().into())).collect();
        cuts.sort_by(|a, b| a.0.cmp(&b.0));
        let series = id.starts_with('s');
        let got = if series { series_id(cuts.iter().map(|c| (c.0.as_str(), c.1, c.2))) } else { cuts.first().map(|c| hex(&c.2)).unwrap_or_default() };
        let bad = |e: std::io::Error| format!("El servidor no puede guardar la imagen: {e}");
        if got != id {
            let _ = std::fs::remove_dir_all(&u.dir);
            return Err("La imagen ha llegado distinta: se volverá a mandar.".into());
        }
        keep(&u.dir, root, id, base, series).map_err(bad)
    }
}

/// Pone lo recibido (`dir`) en su sitio de `root`, de una vez.
fn keep(dir: &Path, root: &Path, id: &str, base: &str, series: bool) -> std::io::Result<()> {
    let to = root.join(id);
    if kept(root, id).is_some() {
        return std::fs::remove_dir_all(dir);
    }
    if series {
        // …/huella/nombre-de-la-serie/cortes
        let outer = dir.with_extension("serie");
        if outer.exists() {
            std::fs::remove_dir_all(&outer)?;
        }
        std::fs::create_dir_all(&outer)?;
        std::fs::rename(dir, outer.join(base))?;
        return std::fs::rename(&outer, &to);
    }
    std::fs::rename(dir, &to)
}

/// Copia una imagen a la carpeta compartida, por su huella.
pub fn put_in_folder(root: &Path, id: &str, base: &str, from: &Path) -> Result<(), String> {
    let mut intake = Intake::default();
    send_parts(from, |name, at, bytes| intake.put(root, id, base, name, at, bytes).map(|_| ()))?;
    intake.finish(root, id, base)
}

/// ¿Es de verdad la imagen de su huella lo que hay en `dir` (…/huella)?
pub fn is_kept_right(dir: &Path) -> bool {
    let id = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    dir.parent().and_then(|root| kept(root, &id)).is_some_and(|p| fingerprint(&p).is_ok_and(|h| h == id))
}

/// La imagen ya está en la carpeta compartida.
pub fn in_folder(root: &Path, id: &str) -> bool {
    kept(root, id).is_some()
}

/// Lee una imagen trozo a trozo y los va dando a `put`.
pub fn send_parts(from: &Path, mut put: impl FnMut(&str, u64, &[u8]) -> Result<(), String>) -> Result<(), String> {
    let bad = |e: std::io::Error| format!("No se puede leer {}: {e}", from.display());
    let mut buf = vec![0u8; CHUNK];
    for (name, p) in parts(from).map_err(bad)? {
        let mut f = std::fs::File::open(&p).map_err(bad)?;
        let mut at = 0u64;
        loop {
            let mut n = 0;
            while n < buf.len() {
                match f.read(&mut buf[n..]).map_err(bad)? {
                    0 => break,
                    k => n += k,
                }
            }
            if n == 0 && at > 0 {
                break;
            }
            put(&name, at, &buf[..n])?;
            at += n as u64;
            if n < buf.len() {
                break;
            }
        }
    }
    Ok(())
}

/// Un trozo de una imagen de este ordenador, para mandarlo: de una serie, el del
/// corte `name`.
pub fn read_chunk(path: &Path, name: &str, from: u64) -> Result<Vec<u8>, String> {
    use std::io::{Seek, SeekFrom};
    let file = if path.is_dir() { parts(path).map_err(|e| e.to_string())?.into_iter().find(|p| p.0 == name).ok_or("la imagen no tiene ese fichero")?.1 } else { path.to_path_buf() };
    let mut f = std::fs::File::open(file).map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(from)).map_err(|e| e.to_string())?;
    let mut out = vec![];
    f.take(CHUNK as u64).read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Quita de la carpeta de paso lo que se trajo hace más de una semana.
pub fn clean_cache(now: SystemTime) {
    for e in std::fs::read_dir(cache()).into_iter().flatten().flatten() {
        let old = e.metadata().and_then(|m| m.modified()).is_ok_and(|t| now.duration_since(t).is_ok_and(|d| d > Duration::from_secs(CACHE_DAYS * 86_400)));
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::model::ImageKind;

    pub fn image(id: u32, path: &Path, sha: &str) -> PatientImage {
        PatientImage {
            id,
            patient_id: 101,
            kind: ImageKind::Periapical,
            date: chrono::NaiveDate::from_ymd_opt(2026, 11, 4).unwrap(),
            teeth: vec![],
            path: path.display().to_string(),
            source: "Importada".into(),
            notes: String::new(),
            demo: false,
            sha: sha.into(),
        }
    }

    pub fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vd_compartidas_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Dos puestos con la misma ruta y distinta imagen: nunca se enseña la otra.
    #[test]
    fn another_image_with_the_same_path_is_never_shown() {
        let f = tmp("misma").join("001.jpg");
        std::fs::write(&f, b"la de este puesto").unwrap();
        let theirs = hex(&Sha256::digest(b"la del otro puesto"));
        let img = image(900_001, &f, &theirs);
        assert_eq!(find(&img, true), None);
        assert!(!Path::new(&Db { station: 3, ..Db::sample(img.date) }.on_disk(&img).path).exists());
        // la suya, sí; y la apuntada como de este ordenador, sin volver a leerla
        let mut mine = image(900_002, &f, &fingerprint(&f).unwrap());
        assert_eq!(find(&mine, true).as_deref(), Some(f.as_path()));
        mine.sha = theirs.clone();
        remember(&[(theirs, mine.path.clone())]).unwrap();
        assert_eq!(find(&mine, true).as_deref(), Some(f.as_path()));
        // de antes de las huellas, como siempre
        assert_eq!(find(&image(900_003, &f, ""), true).as_deref(), Some(f.as_path()));
    }

    /// Una imagen y una serie llegan enteras, por trozos, y se encuentran por su huella.
    #[test]
    fn images_arrive_whole_or_not_at_all() {
        let d = tmp("llega");
        let one = d.join("pano.jpg");
        std::fs::write(&one, vec![7u8; CHUNK + 10]).unwrap();
        let serie = d.join("TAC 1");
        std::fs::create_dir_all(&serie).unwrap();
        for i in 0..3u8 {
            std::fs::write(serie.join(format!("{i}.dcm")), vec![i; 100]).unwrap();
        }
        std::fs::write(serie.join("vacio.dcm"), b"").unwrap();
        for p in [&one, &serie] {
            let id = fingerprint(p).unwrap();
            assert_eq!(p.is_dir(), id.starts_with('s'));
            let base = base_name(&p.display().to_string());
            put_in_folder(&store(), &id, &base, p).unwrap();
            let mut img = image(900_010, Path::new("C:\\otro\\ordenador").join(&base).as_path(), &id);
            img.path = format!("C:\\otro\\ordenador\\{base}");
            let here = find(&img, true).unwrap();
            assert!(here.starts_with(store()) && fingerprint(&here).unwrap() == id);
            put_in_folder(&store(), &id, &base, p).unwrap();
        }
        // cambiada por el camino, a medias o con un nombre que se sale: no se guarda
        let id = fingerprint(&one).unwrap().chars().rev().collect::<String>();
        let mut i = Intake::default();
        assert_eq!(i.put(&store(), &id, "a.jpg", "a.jpg", 0, b"otra").unwrap(), 4);
        assert!(i.put(&store(), &id, "a.jpg", "a.jpg", 9, b"x").is_err());
        assert!(i.finish(&store(), &id, "a.jpg").unwrap_err().contains("distinta"));
        assert!(!store().join(&id).exists() && !Intake::part_dir(&store(), &id).exists());
        for bad in ["../x.jpg", "", "..", "a/b.jpg", "a\\b", ".oculto"] {
            assert!(i.put(&store(), &id, bad, bad, 0, b"x").is_err(), "{bad}");
        }
        assert!(i.put(&store(), "../../x", "a", "a", 0, b"x").is_err());
    }

    /// Lo que se dejó a medias hace rato se puede volver a mandar a la primera.
    #[test]
    fn an_abandoned_upload_starts_again() {
        let d = tmp("abandonada");
        let id = hex(&Sha256::digest(b"entera"));
        let mut i = Intake::default();
        i.put(&d, &id, "a.jpg", "a.jpg", 0, b"ent").unwrap();
        let Some(before) = std::time::Instant::now().checked_sub(ABANDONED + Duration::from_secs(1)) else { return };
        i.open.get_mut(&id).unwrap().last = before;
        i.put(&d, &id, "a.jpg", "a.jpg", 0, b"entera").unwrap();
        i.finish(&d, &id, "a.jpg").unwrap();
        assert!(in_folder(&d, &id));
    }

    /// Lo recuperado de una copia, y lo que da el servidor, es la imagen de la
    /// ficha o no es nada.
    #[test]
    fn neither_a_copy_nor_the_server_give_another_image() {
        let d = tmp("comprobada");
        let real = hex(&Sha256::digest(b"la de la ficha"));
        let mut img = image(900_030, Path::new("/no/existe/rx.jpg"), &real);
        let back = others().join("900030-rx.jpg");
        std::fs::create_dir_all(others()).unwrap();
        std::fs::write(&back, b"la de otro paciente").unwrap();
        assert_eq!(find(&img, true), None);
        std::fs::remove_file(&back).unwrap();
        std::fs::write(&back, b"la de la ficha").unwrap();
        assert_eq!(find(&img, true).as_deref(), Some(back.as_path()));
        let _ = std::fs::remove_file(&back);
        // una ruta escrita por otro puesto no se abre, ni con su huella buena
        let there = d.join("rx.jpg");
        std::fs::write(&there, b"una de este ordenador").unwrap();
        (img.path, img.sha) = (there.display().to_string(), fingerprint(&there).unwrap());
        assert_eq!(find_to_send(&img), None);
        remember(&[(img.sha.clone(), img.path.clone())]).unwrap();
        assert_eq!(find_to_send(&img).as_deref(), Some(there.as_path()), "la que añadió él, sí");
    }

    /// Una ficha con la ruta de otro fichero no sirve para sacarlo de este ordenador.
    #[test]
    fn only_images_can_be_shared() {
        let d = tmp("compartibles");
        let put = |p: PathBuf| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, b"algo").unwrap();
            p
        };
        assert!(shareable(&put(d.join("rx.jpg"))) && shareable(&put(d.join("informe.pdf"))));
        assert!(shareable(&put(images_dir().join("990044").join("rx.png"))));
        for bad in [
            put(d.join("claves.txt")),
            put(d.join("sin extension")),
            put(crate::tools::backup_dir().join("x.pdf")),
            put(crate::paths::config().join(crate::brand::DIR).join("x.pdf")),
            put(crate::paths::data().join(crate::brand::DIR).join("x.pdf")),
            d.join("no_esta.jpg"),
        ] {
            assert!(!shareable(&bad), "{}", bad.display());
        }
        put(d.join("TAC/0.dcm"));
        put(d.join("papeles/nota.txt"));
        assert!(shareable(&d.join("TAC")) && !shareable(&d.join("papeles")));
        // de la carpeta de una serie, solo los cortes
        let alone = fingerprint(&d.join("TAC")).unwrap();
        put(d.join("TAC/claves.txt"));
        assert_eq!(parts(&d.join("TAC")).unwrap().iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["0.dcm"]);
        assert_eq!(fingerprint(&d.join("TAC")).unwrap(), alone);
        // una ruta que da rodeos no dice de dónde sale: ni se manda ni se esconde
        let round = images_dir().join("990044").join("..").join("..").join("rx.jpg");
        put(images_dir().with_file_name("rx.jpg"));
        assert!(round.exists() && !shareable(&round) && !shareable(Path::new("rx.jpg")));
        let near = images_dir().with_file_name("imagenes_otra").join("a.pdf");
        let all = [image(1, &round, ""), image(2, &near, ""), image(3, &images_dir().join("990044").join("rx.png"), "")];
        let dir = |p: &Path| p.parent().unwrap().display().to_string();
        assert_eq!(unshared(all.iter()), (3, vec![dir(&round), dir(&near)]));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(d.join("claves.txt"), d.join("enlace.jpg")).unwrap();
            assert!(!shareable(&d.join("enlace.jpg")));
        }
    }

    /// La carpeta de imágenes recuperada en otro ordenador o con otro usuario.
    #[test]
    fn a_restored_folder_works_in_another_computer() {
        let there = format!(r"C:\Users\Ana\AppData\Roaming\{}\imagenes\990001\foto.jpg", crate::brand::DIR);
        let here = images_dir().join("990001").join("foto.jpg");
        std::fs::create_dir_all(here.parent().unwrap()).unwrap();
        std::fs::write(&here, b"foto").unwrap();
        let mut img = image(900_020, Path::new(&there), "");
        img.path = there;
        assert_eq!(find(&img, false).as_deref(), Some(here.as_path()));
        assert_eq!(find(&img, true), None, "en red, sin huella, no se sabe si es la suya");
        img.sha = fingerprint(&here).unwrap();
        assert_eq!(find(&img, true).as_deref(), Some(here.as_path()));
        img.path = img.path.replace("990001", "..");
        assert_eq!(find(&img, false), None);
        assert_eq!((base_name(r"\\nas\rx\a:b.jpg"), base_name("/x/TAC 1/"), base_name("/x/.foto.jpg")), ("a_b.jpg".to_string(), "TAC 1".to_string(), "_foto.jpg".to_string()));
    }
}
