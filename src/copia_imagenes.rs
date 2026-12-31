//! Copia de seguridad de las imágenes (radiografías, fotos, TAC y escaneados).
//!
//! Van aparte de las copias de los datos, que son un fichero por día: las
//! imágenes ocupan mucho y casi nunca cambian, así que solo se copia lo nuevo.
//!
//! - **En este ordenador**, junto a las copias de los datos, con enlaces: no
//!   ocupan más, y protegen de borrar la carpeta por error. Las que están en
//!   otro disco no se pueden enlazar, y copiarlas podría llenar este.
//! - **En la segunda copia** (disco USB o nube), enteras y **siempre cifradas**
//!   con la contraseña de las copias. Sin contraseña no se mandan.
//!
//! De la copia no se borra nada. Si una imagen cambia, queda la de antes con
//! `.anterior`. Al recuperar, nunca se pisa lo que ya hay, y lo que se quitó de
//! una galería no vuelve a ella.
//!
//! Con los datos en una carpeta compartida, cada ordenador hace la suya en
//! `equipos/<nombre>`: sus imágenes pueden tener la misma ruta que las de otro.
//!
//! Formato de una imagen cifrada: `DSIMAGE1` · sal (32) · trozos de 1 MiB, cada
//! uno con AES-256-GCM. La clave de cada fichero sale (HKDF-SHA256) de su sal y
//! de la clave de las imágenes; el nonce es el número del trozo y si es el
//! último, y la cabecera va como datos asociados: no se puede cambiar, mezclar
//! ni cortar sin que se note. Lo primero que va dentro es la ruta, así que se
//! recupera sin ninguna lista. La clave de las imágenes es aleatoria y va en la
//! misma carpeta, en `clave.dscopia`, cifrada con la contraseña de las copias:
//! al cambiarla no hay que volver a cifrar las imágenes.

use crate::cifrado::BackupKey;
use chrono::{NaiveDate, NaiveDateTime};
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Carpeta de las imágenes dentro de la de las copias.
pub const DIR: &str = "imagenes_copia";
const EXT: &str = "dsimagen";
const MAGIC: &[u8; 8] = b"DSIMAGE1";
const SALT: usize = 32;
const HEAD: usize = MAGIC.len() + SALT;
const CHUNK: usize = 1 << 20;
const TAG: usize = 16;
const PREVIOUS: &str = "anterior";
/// Cuántas versiones de antes se guardan de una imagen que cambia mucho.
const OLDER: usize = 9;
const STATIONS: &str = "equipos";
/// Mientras un programa copia en la carpeta, el otro (la ventana o el servidor
/// de este ordenador) espera.
const LOCK: &str = ".copiando";
/// Si otro ordenador copió hace menos de esto las imágenes de la carpeta
/// compartida, este no las repite.
const SHARED_DAYS: i64 = 3;
/// La fecha de un fichero en un disco USB (FAT) va de dos en dos segundos.
const SLACK: Duration = Duration::from_secs(2);

/// Clave de las imágenes de las copias.
type DataKey = [u8; 32];

// ───────────────────────────── cifrado ─────────────────────────────

struct Info;
impl ring::hkdf::KeyType for Info {
    fn len(&self) -> usize {
        32
    }
}

fn file_key(key: &DataKey, salt: &[u8]) -> Option<LessSafeKey> {
    let prk = ring::hkdf::Salt::new(ring::hkdf::HKDF_SHA256, salt).extract(key);
    let mut k = [0u8; 32];
    prk.expand(&[b"veodardental imagen"], Info).ok()?.fill(&mut k).ok()?;
    Some(LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &k).ok()?))
}

fn nonce(n: u64, last: bool) -> Nonce {
    let mut b = [0u8; NONCE_LEN];
    b[0] = u8::from(last);
    b[4..].copy_from_slice(&n.to_be_bytes());
    Nonce::assume_unique_for_key(b)
}

/// Llena `buf` todo lo que se pueda (menos, solo al final).
fn fill(r: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

fn broken() -> std::io::Error {
    std::io::Error::other("la copia de la imagen está dañada o es de otra contraseña")
}

/// Cifra `src` en `out`, con su ruta dentro.
fn seal(src: &mut impl Read, rel: &str, key: &DataKey, out: &mut impl Write) -> std::io::Result<()> {
    let mut head = [0u8; HEAD];
    head[..MAGIC.len()].copy_from_slice(MAGIC);
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut head[MAGIC.len()..]).map_err(|_| std::io::Error::other("el sistema no ha dado números aleatorios"))?;
    let k = file_key(key, &head[MAGIC.len()..]).ok_or_else(broken)?;
    out.write_all(&head)?;
    let name = u16::try_from(rel.len()).map_err(|_| std::io::Error::other("la ruta es demasiado larga"))?;
    let mut src = std::io::Cursor::new([&name.to_be_bytes()[..], rel.as_bytes()].concat()).chain(src);
    let (mut now, mut next) = (vec![0u8; CHUNK], vec![0u8; CHUNK]);
    let mut n = fill(&mut src, &mut now)?;
    for i in 0u64.. {
        // hay que saber si es el último antes de cerrarlo
        let m = if n == CHUNK { fill(&mut src, &mut next)? } else { 0 };
        now.truncate(n);
        k.seal_in_place_append_tag(nonce(i, m == 0), Aad::from(&head), &mut now).map_err(|_| broken())?;
        out.write_all(&now)?;
        if m == 0 {
            break;
        }
        now.clear();
        now.resize(CHUNK, 0);
        std::mem::swap(&mut now, &mut next);
        n = m;
    }
    Ok(())
}

/// Lo que ocupa cifrado un fichero de `len` bytes.
fn sealed_len(rel: &str, len: u64) -> u64 {
    let plain = 2 + rel.len() as u64 + len;
    HEAD as u64 + plain + plain.div_ceil(CHUNK as u64).max(1) * TAG as u64
}

/// Abre una imagen cifrada: su ruta y, después, lo que contiene.
struct Opened<R> {
    src: R,
    key: LessSafeKey,
    head: [u8; HEAD],
    n: u64,
    now: Vec<u8>,
    at: usize,
    next: Vec<u8>,
    done: bool,
}

impl<R: Read> Opened<R> {
    fn new(mut src: R, key: &DataKey) -> std::io::Result<(String, Self)> {
        let mut head = [0u8; HEAD];
        src.read_exact(&mut head)?;
        if &head[..MAGIC.len()] != MAGIC {
            return Err(broken());
        }
        let k = file_key(key, &head[MAGIC.len()..]).ok_or_else(broken)?;
        let mut o = Opened { src, key: k, head, n: 0, now: vec![], at: 0, next: vec![], done: false };
        o.next = o.sealed()?;
        let mut len = [0u8; 2];
        o.read_exact(&mut len)?;
        let mut rel = vec![0u8; u16::from_be_bytes(len) as usize];
        o.read_exact(&mut rel)?;
        Ok((String::from_utf8(rel).map_err(|_| broken())?, o))
    }

    fn sealed(&mut self) -> std::io::Result<Vec<u8>> {
        let mut b = vec![0u8; CHUNK + TAG];
        let n = fill(&mut self.src, &mut b)?;
        b.truncate(n);
        Ok(b)
    }
}

impl<R: Read> Read for Opened<R> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        while self.at == self.now.len() {
            if self.done {
                return Ok(0);
            }
            let mut b = std::mem::take(&mut self.next);
            self.next = if b.len() == CHUNK + TAG { self.sealed()? } else { vec![] };
            self.done = self.next.is_empty();
            let n = self.key.open_in_place(nonce(self.n, self.done), Aad::from(&self.head), &mut b).map_err(|_| broken())?.len();
            b.truncate(n);
            (self.now, self.at, self.n) = (b, 0, self.n + 1);
        }
        let n = out.len().min(self.now.len() - self.at);
        out[..n].copy_from_slice(&self.now[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

// ───────────────────────────── la clave de las imágenes ─────────────────────────────

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn to_key(b: &[u8]) -> Option<DataKey> {
    let t = std::str::from_utf8(b).ok()?.trim();
    (t.len() == 64).then(|| (0..32).map(|i| u8::from_str_radix(t.get(i * 2..i * 2 + 2)?, 16).ok()).collect::<Option<Vec<u8>>>()).flatten()?.try_into().ok()
}

/// La clave de las imágenes de este ordenador (como la de las copias, para no
/// preguntar cada día).
fn own_key_path() -> PathBuf {
    crate::paths::config().join(crate::brand::DIR).join("copias_imagenes.clave")
}

fn wrapped(dir: &Path) -> PathBuf {
    dir.join(format!("clave.{}", crate::cifrado::EXT))
}

fn write_whole(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("parte");
    crate::paths::write_private(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| e.to_string())
}

/// La clave con la que van las imágenes de `dir`, y la deja en la carpeta
/// cifrada con la contraseña de ahora. `own`: dónde la guarda este ordenador.
fn key_for(dir: &Path, own: &Path, pass: &BackupKey) -> Result<DataKey, String> {
    let w = wrapped(dir);
    let there = std::fs::read(&w).ok();
    if let Some(k) = there.as_deref().and_then(|b| crate::cifrado::decrypt_with_key(b, pass)).and_then(|p| to_key(&p)) {
        return Ok(k);
    }
    let mine = std::fs::read(own).ok().and_then(|b| to_key(&b));
    let k = match mine {
        Some(k) => k,
        None => {
            let mut k = [0u8; 32];
            ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut k).map_err(|_| "El sistema no ha dado números aleatorios.")?;
            if let Some(d) = own.parent() {
                std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
            }
            write_whole(own, hex(&k).as_bytes())?;
            k
        }
    };
    if there.is_some() {
        // la de otra contraseña no se pierde: puede abrir lo que hay en la carpeta
        let n = (1..).find(|n| !dir.join(format!("clave_{n}.{}", crate::cifrado::EXT)).exists()).unwrap_or(1);
        std::fs::rename(&w, dir.join(format!("clave_{n}.{}", crate::cifrado::EXT))).map_err(|e| e.to_string())?;
    }
    write_whole(&w, &crate::cifrado::encrypt(hex(&k).as_bytes(), pass)?)?;
    Ok(k)
}

/// Al poner o cambiar la contraseña de las copias: las claves de la carpeta que
/// se abran con la de antes, o con esta misma puesta en otro ordenador, pasan a
/// la nueva. Si el disco no está, se hace la próxima vez que se copie en él.
pub fn rekey(extra: &Path, old: Option<&BackupKey>, new: &BackupKey, password: &str) -> Result<(), String> {
    rekey_in(&place_of(extra, here().as_deref()), &own_key_path(), old, new, password)
}

fn rekey_in(dir: &Path, own: &Path, old: Option<&BackupKey>, new: &BackupKey, password: &str) -> Result<(), String> {
    for p in key_files(dir) {
        let Ok(b) = std::fs::read(&p) else { continue };
        let k = old.and_then(|o| crate::cifrado::decrypt_with_key(&b, o)).or_else(|| crate::cifrado::decrypt(&b, password).ok()).and_then(|p| to_key(&p));
        let Some(k) = k else { continue };
        write_whole(&p, &crate::cifrado::encrypt(hex(&k).as_bytes(), new)?)?;
        // con la que ya hay en la carpeta no hay que volver a copiarlo todo
        if p == wrapped(dir) {
            if let Some(d) = own.parent() {
                std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
            }
            write_whole(own, hex(&k).as_bytes())?;
        }
    }
    Ok(())
}

fn key_files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == crate::cifrado::EXT)).collect()
}

/// Las claves de una carpeta que se abren con la contraseña (o con la clave de
/// las copias de este ordenador).
fn keys_in(dir: &Path, password: Option<&str>, pass: Option<&BackupKey>) -> Vec<DataKey> {
    key_files(dir).into_iter().filter_map(|p| std::fs::read(p).ok()).filter_map(|b| pass.and_then(|k| crate::cifrado::decrypt_with_key(&b, k)).or_else(|| crate::cifrado::decrypt(&b, password?).ok())).filter_map(|p| to_key(&p)).collect()
}

// ───────────────────────────── qué se copia ─────────────────────────────

/// Una imagen fuera de la carpeta de imágenes que apunta una ficha.
#[derive(Clone, Debug)]
pub struct Outside {
    pub id: u32,
    pub path: PathBuf,
}

/// Las imágenes de las fichas que no están en la carpeta de imágenes. `net`: hay
/// más ordenadores, y la misma ruta puede ser aquí la imagen de otro paciente:
/// solo las que se sabe que son.
fn outside(images: &[crate::model::PatientImage], net: bool) -> Vec<Outside> {
    let root = crate::model::images_dir();
    let own = |i: &&crate::model::PatientImage| !net || !i.sha.is_empty() && crate::compartidas::find_to_send(i).is_some_and(|p| p == Path::new(&i.path));
    images.iter().filter(|i| !i.demo && !i.path.trim().is_empty() && !Path::new(&i.path).starts_with(&root)).filter(own).map(|i| Outside { id: i.id, path: PathBuf::from(&i.path) }).collect()
}

fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, PathBuf)>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        // (los enlaces simbólicos no se siguen: pueden llevar fuera, o dar vueltas)
        match e.file_type() {
            Ok(t) if t.is_dir() && !name.ends_with(".parte") && !name.ends_with(".serie") => walk(&e.path(), &r, out),
            Ok(t) if t.is_file() && !name.ends_with(".parte") && !(rel.is_empty() && name == ".huellas.txt") => out.push((r, e.path())),
            _ => {}
        }
    }
}

/// Lo que hay que copiar de este ordenador: ruta dentro de la carpeta de
/// imágenes y fichero.
fn sources(images: &Path, outside: &[Outside]) -> Vec<(String, PathBuf)> {
    let mut v = vec![];
    walk(images, "", &mut v);
    for o in outside {
        let rel = format!(".otras/{}-{}", o.id, crate::compartidas::base_name(&o.path.to_string_lossy()));
        if o.path.is_dir() {
            walk(&o.path, &rel, &mut v);
        } else if o.path.is_file() {
            v.push((rel, o.path.clone()));
        }
    }
    v
}

// ───────────────────────────── copiar ─────────────────────────────

/// Cómo fue la última copia de una carpeta (se guarda en ella).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Last {
    #[serde(rename = "cuando")]
    pub when: Option<NaiveDateTime>,
    #[serde(rename = "ficheros")]
    pub files: usize,
    #[serde(rename = "fallos")]
    pub failed: usize,
    /// Las que no se han podido enlazar por estar en otro disco.
    #[serde(rename = "en_otro_disco", default)]
    pub elsewhere: usize,
    /// Lleva también las de la carpeta compartida.
    #[serde(rename = "comunes", default)]
    pub shared: bool,
}

const LAST: &str = "ultima.json";

/// El nombre de este ordenador en las copias, con los datos en una carpeta compartida.
fn here() -> Option<String> {
    crate::shared::shared().then(|| crate::compartidas::base_name(&crate::screens::cita_online::me()))
}

/// Dónde va la copia de un ordenador dentro de una carpeta de copias.
fn place_of(copies: &Path, station: Option<&str>) -> PathBuf {
    let d = copies.join(DIR);
    station.map_or(d.clone(), |s| d.join(STATIONS).join(s))
}

/// Cómo fue la última copia hecha en esa carpeta.
fn last(dir: &Path) -> Option<Last> {
    serde_json::from_slice(&std::fs::read(dir.join(LAST)).ok()?).ok()
}

/// ¿Copia este ordenador las de la carpeta compartida, o ya las lleva otro?
fn takes_shared(copies: &Path, station: Option<&str>, now: NaiveDateTime) -> bool {
    let Some(me) = station else { return true };
    let others = std::fs::read_dir(copies.join(DIR).join(STATIONS)).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy() != me);
    last(&place_of(copies, station)).is_some_and(|l| l.shared) || !others.filter_map(|e| last(&e.path())).any(|l| l.shared && l.when.is_some_and(|w| (now - w).num_days() < SHARED_DAYS))
}

/// Que solo copie uno a la vez. Donde no se puede bloquear, se sigue igual.
fn lock(dir: &Path) -> Option<std::fs::File> {
    std::fs::create_dir_all(dir).ok()?;
    let f = std::fs::File::options().create(true).truncate(false).write(true).open(dir.join(LOCK)).ok()?;
    f.lock().ok().map(|_| f)
}

/// ¿Es la copia de este fichero, tal como está ahora?
fn current(dest: &Path, len: u64, when: Option<SystemTime>) -> bool {
    std::fs::metadata(dest).is_ok_and(|m| m.len() == len && when.is_none_or(|w| m.modified().is_ok_and(|d| d + SLACK >= w)))
}

/// Pone `tmp` en su sitio, guardando lo que hubiera.
fn place(tmp: &Path, dest: &Path) -> std::io::Result<()> {
    if dest.exists() {
        let old = |n: usize| {
            let mut o = dest.as_os_str().to_owned();
            o.push(if n == 1 { format!(".{PREVIOUS}") } else { format!(".{n}.{PREVIOUS}") });
            PathBuf::from(o)
        };
        std::fs::rename(dest, (1..OLDER).map(old).find(|p| !p.exists()).unwrap_or_else(|| old(OLDER)))?;
    }
    std::fs::rename(tmp, dest)
}

/// ¿No se puede enlazar porque está en otro disco, o porque este no sabe?
fn no_link(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::CrossesDevices | std::io::ErrorKind::Unsupported) || e.raw_os_error() == Some(1)
}

/// Copia en `dir` lo que falte. Con clave, cifrado; sin ella, con enlaces.
fn sync(dir: &Path, list: &[(String, PathBuf)], key: Option<&DataKey>, shared: bool, now: NaiveDateTime) -> Result<Last, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("No se puede crear la carpeta de las imágenes: {e}"))?;
    let mut first = None;
    let mut done = Last { when: Some(now), shared, ..Default::default() };
    let names = key.map(|k| ring::hmac::Key::new(ring::hmac::HMAC_SHA256, k));
    for (rel, src) in list {
        let one = || -> std::io::Result<bool> {
            let m = std::fs::metadata(src)?;
            let when = m.modified().ok();
            let (dest, len) = match &names {
                Some(k) => {
                    let n = hex(ring::hmac::sign(k, rel.as_bytes()).as_ref());
                    (dir.join(&n[..2]).join(format!("{}.{EXT}", &n[..40])), sealed_len(rel, m.len()))
                }
                None => (rel.split('/').fold(dir.to_path_buf(), |d, c| d.join(c)), m.len()),
            };
            if current(&dest, len, when) {
                return Ok(true);
            }
            if let Some(d) = dest.parent() {
                std::fs::create_dir_all(d)?;
            }
            let mut tmp = dest.as_os_str().to_owned();
            tmp.push(".parte");
            let tmp = PathBuf::from(tmp);
            if tmp.exists() {
                std::fs::remove_file(&tmp)?;
            }
            let wrote = match key {
                Some(k) => crate::paths::create_private(&tmp).and_then(|f| {
                    let mut w = std::io::BufWriter::new(f);
                    seal(&mut std::fs::File::open(src)?, rel, k, &mut w)?;
                    let f = w.into_inner().map_err(|e| e.into_error())?;
                    if let Some(w) = when {
                        let _ = f.set_modified(w);
                    }
                    f.sync_all()
                }),
                None => match std::fs::hard_link(src, &tmp) {
                    Err(e) if no_link(&e) => return Ok(false),
                    r => r,
                },
            };
            wrote.and_then(|_| place(&tmp, &dest)).inspect_err(|_| {
                let _ = std::fs::remove_file(&tmp);
            })?;
            Ok(true)
        };
        match one() {
            Ok(true) => done.files += 1,
            Ok(false) => done.elsewhere += 1,
            // la han quitado mientras se copiaba
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !src.exists() => {}
            Err(e) => {
                done.failed += 1;
                let full = e.kind() == std::io::ErrorKind::StorageFull;
                first.get_or_insert_with(|| format!("{}: {e}", src.display()));
                // sin sitio, o con el disco desconectado, no sirve seguir
                if full || !dir.is_dir() {
                    break;
                }
            }
        }
    }
    match first {
        Some(e) => Err(format!("{} imágenes no se han podido copiar ({e})", if done.files + done.elsewhere + done.failed < list.len() { list.len() - done.files - done.elsewhere } else { done.failed })),
        None => {
            write_whole(&dir.join(LAST), &serde_json::to_vec(&done).map_err(|e| e.to_string())?)?;
            Ok(done)
        }
    }
}

/// Lo que se va a copiar y dónde.
struct Job {
    images: PathBuf,
    shared: Option<PathBuf>,
    local: PathBuf,
    extra: Option<PathBuf>,
    own_key: PathBuf,
    pass: Option<BackupKey>,
    /// Aunque ya se haya hecho hoy.
    force: bool,
    /// Con los datos en una carpeta compartida, este ordenador.
    station: Option<String>,
}

/// Hace las que toquen. `None`: no tocaba ninguna.
fn run(job: &Job, outside: &[Outside], now: NaiveDateTime) -> Option<Result<(), String>> {
    let station = job.station.as_deref();
    let due = |d: &Path| job.force || last(&place_of(d, station)).and_then(|l| l.when).is_none_or(|w| w.date() != now.date());
    let local = due(&job.local);
    // si el disco no está, no se crea la carpeta: sería en este ordenador
    let extra = job.extra.as_deref().zip(job.pass.as_ref()).filter(|(e, _)| e.is_dir() && due(e));
    if !local && extra.is_none() {
        return None;
    }
    let own = sources(&job.images, outside);
    let copy = |to: &Path, pass: Option<&BackupKey>| -> Result<(), String> {
        let dir = place_of(to, station);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let _one = lock(&dir);
        // la ha hecho el otro programa mientras se esperaba
        if !due(to) {
            return Ok(());
        }
        let key = pass.map(|p| key_for(&dir, &job.own_key, p)).transpose()?;
        let mut list = own.clone();
        let shared = job.shared.as_deref().filter(|_| takes_shared(to, station, now));
        if let Some(s) = shared {
            walk(s, ".compartidas", &mut list);
        }
        sync(&dir, &list, key.as_ref(), shared.is_some(), now).map(|_| ())
    };
    let a = if local { copy(&job.local, None).map_err(|e| format!("Copia de las imágenes en este ordenador: {e}")) } else { Ok(()) };
    let b = extra.map_or(Ok(()), |(e, p)| copy(e, Some(p)).map_err(|e| format!("Segunda copia de las imágenes: {e}")));
    // la segunda es la que salva si se estropea el disco: su fallo va delante
    Some(b.and(a))
}

/// Cada cuánto se mira si toca copiar.
const EVERY: Duration = Duration::from_secs(600);

/// La copia de las imágenes, en otro hilo.
#[derive(Default)]
pub struct ImageCopy {
    checked: Option<Instant>,
    job: Option<std::sync::mpsc::Receiver<Option<Result<(), String>>>>,
    asked: bool,
    by_user: bool,
}

impl ImageCopy {
    /// Que se haga ahora, aunque ya se haya hecho hoy.
    pub fn now(&mut self) {
        self.asked = true;
    }

    /// ¿La que se está haciendo la ha pedido alguien?
    pub fn by_user(&self) -> bool {
        self.by_user
    }

    /// ¿Se está haciendo, o se ha pedido?
    pub fn working(&self) -> bool {
        self.asked || self.job.is_some()
    }

    /// Se llama a menudo; no espera a nada. Devuelve cómo ha ido cuando termina
    /// una. `images`, las de las fichas, solo se piden si hay que mirar; `net`:
    /// hay más ordenadores con estos datos.
    pub fn poll(&mut self, extra: &str, net: bool, images: impl FnOnce() -> Vec<crate::model::PatientImage>) -> Option<Result<(), String>> {
        if let Some(rx) = &self.job {
            let r = match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => return None,
                Err(_) => Some(Err("La copia de las imágenes se ha interrumpido.".into())),
                Ok(r) => r,
            };
            self.job = None;
            self.by_user = false;
            return r;
        }
        if !self.asked && self.checked.is_some_and(|t| t.elapsed() < EVERY) {
            return None;
        }
        self.checked = Some(Instant::now());
        self.by_user = std::mem::take(&mut self.asked);
        let extra = extra.trim();
        let job = Job {
            images: crate::model::images_dir(),
            shared: crate::compartidas::folder_store(),
            local: crate::tools::backup_dir(),
            extra: (!extra.is_empty()).then(|| PathBuf::from(extra)),
            own_key: own_key_path(),
            pass: crate::cifrado::current_key(),
            force: self.by_user,
            station: here(),
        };
        let images = images();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(run(&job, &outside(&images, net), crate::model::now())));
        self.job = Some(rx);
        None
    }
}

/// Una línea con cómo va la copia de las imágenes, y si está todo bien.
pub fn describe(local: &Path, extra: &str, password: bool, today: NaiveDate) -> (String, bool) {
    let station = here();
    let when = |copies: &Path| last(&place_of(copies, station.as_deref())).and_then(|l| Some((l.when?, l)));
    let day = |d: NaiveDateTime| if d.date() == today { "hoy".to_string() } else { format!("el {}", d.format("%d/%m/%Y")) };
    let first = when(local).map_or("Imágenes: todavía no se han copiado.".to_string(), |(d, l)| {
        let apart = if l.elsewhere > 0 { format!(" ({} están en otro disco y solo van en la segunda copia)", l.elsewhere) } else { String::new() };
        format!("Imágenes: {} ficheros, copiados {} en este ordenador{apart}", l.files, day(d))
    });
    if extra.trim().is_empty() {
        return (format!("{}. Si se estropea su disco se pierden: elija una carpeta para la segunda copia.", first.trim_end_matches('.')), false);
    }
    if !password {
        return (format!("{}. La segunda copia no las lleva: ponga una contraseña de las copias, porque fuera de este ordenador van siempre cifradas.", first.trim_end_matches('.')), false);
    }
    match when(Path::new(extra.trim())) {
        Some((d, _)) => (format!("{} y {} en la segunda copia, cifradas.", first.trim_end_matches('.'), day(d)), (today - d.date()).num_days() <= 7),
        None => (format!("{}. Falta la segunda copia: se hará cuando esté su disco.", first.trim_end_matches('.')), false),
    }
}

// ───────────────────────────── recuperar ─────────────────────────────

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Restored {
    pub back: usize,
    /// Las que ya estaban.
    pub there: usize,
    pub failed: usize,
    /// Las que se habían quitado de su galería: siguen quitadas.
    pub removed: usize,
    pub error: Option<String>,
}

/// ¿Se quitó de la galería de su paciente? Está, igual, entre las quitadas de
/// su carpeta. `now`: dónde está escrita ahora; `to`: dónde iría.
fn was_removed(root: &Path, to: &Path, now: &Path) -> bool {
    let Ok(rel) = to.strip_prefix(root) else { return false };
    let mut c = rel.components();
    let (Some(patient), Some(Component::Normal(name))) = (c.next(), c.next()) else { return false };
    let (rest, name) = (c.as_path(), name.to_string_lossy());
    let aside = root.join(patient).join(crate::elegir::REMOVED);
    let Ok(m) = std::fs::metadata(now) else { return false };
    let same =
        |p: PathBuf| std::fs::metadata(if rest.as_os_str().is_empty() { p } else { p.join(rest) }).is_ok_and(|x| x.is_file() && x.len() == m.len() && x.modified().ok().zip(m.modified().ok()).is_some_and(|(a, b)| a <= b + SLACK && b <= a + SLACK));
    std::fs::read_dir(aside).into_iter().flatten().flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_string();
        (n == name || n.split_once('-').is_some_and(|(i, r)| r == name && i.parse::<u32>().is_ok())) && same(e.path())
    })
}

/// Dónde va dentro de la carpeta de imágenes, si es una ruta que no se sale.
fn target(root: &Path, rel: &str) -> Option<PathBuf> {
    // (lo que dice qué imágenes son de este ordenador no viene de fuera)
    let list = rel.trim_end_matches(['.', ' ']).eq_ignore_ascii_case(".huellas.txt");
    let ok = !rel.is_empty() && !list && !rel.contains(['\\', '\0']) && rel.split('/').all(|c| !matches!(c, "" | "." | "..") && !(cfg!(windows) && c.contains(':'))) && Path::new(rel).components().all(|c| matches!(c, Component::Normal(_)));
    ok.then(|| rel.split('/').fold(root.to_path_buf(), |d, c| d.join(c)))
}

/// Quita un fichero recién recuperado y, si se queda vacía, la carpeta de su serie.
fn discard(p: &Path) -> std::io::Result<()> {
    std::fs::remove_file(p)?;
    // (la de una serie guardada por su huella tiene otra por encima)
    for d in p.ancestors().skip(1).take(2) {
        if std::fs::remove_dir(d).is_err() {
            break;
        }
    }
    Ok(())
}

/// Recupera en `root` las imágenes que falten, de una carpeta de copias (o de la
/// de las imágenes que hay dentro). Lo que ya está no se toca.
pub fn restore(copies: &Path, password: Option<&str>, pass: Option<&BackupKey>, root: &Path, going: impl FnMut(usize, usize)) -> Result<Restored, String> {
    let home = crate::tools::backup_dir();
    let same = |a: &Path, b: &Path| a.canonicalize().ok().zip(b.canonicalize().ok()).is_some_and(|(a, b)| a == b);
    restore_from(copies, same(copies, &home) || same(copies, &home.join(DIR)), password, pass, root, going)
}

/// `at_home`: es la carpeta de las copias de este ordenador, que van sin cifrar.
fn restore_from(copies: &Path, at_home: bool, password: Option<&str>, pass: Option<&BackupKey>, root: &Path, mut going: impl FnMut(usize, usize)) -> Result<Restored, String> {
    let inner = copies.join(DIR);
    let dir = if inner.is_dir() { inner } else { copies.to_path_buf() };
    let mut all = vec![];
    walk(&dir, "", &mut all);
    // las de cada ordenador, primero este, y las más nuevas antes: lo que ya está
    // no se pisa
    let me = here();
    let mut all: Vec<(bool, std::cmp::Reverse<Option<SystemTime>>, String, PathBuf)> = all
        .into_iter()
        .filter_map(|(r, p)| {
            let (station, rel) = match r.strip_prefix(STATIONS).and_then(|r| r.strip_prefix('/')) {
                Some(r) => r.split_once('/').map(|(s, r)| (Some(s.to_string()), r.to_string()))?,
                None => (None, r),
            };
            let ours = !rel.ends_with(&format!(".{PREVIOUS}")) && ![LAST, LOCK].contains(&rel.as_str()) && !(rel.starts_with("clave") && !rel.contains('/'));
            ours.then(|| (station != me, std::cmp::Reverse(std::fs::metadata(&p).and_then(|m| m.modified()).ok()), rel, p))
        })
        .collect();
    all.sort();
    if all.is_empty() || dir == copies && !dir.ends_with(DIR) {
        return Err("En esa carpeta no hay una copia de las imágenes: elija la carpeta en la que se guardan las copias.".into());
    }
    // fuera de la carpeta de copias de este ordenador van siempre cifradas: lo que
    // no lo está lo ha podido poner cualquiera que llegue a ella
    if !at_home {
        let sealed = |p: &Path| p.extension().is_some_and(|x| x == EXT);
        if all.iter().any(|(.., p)| sealed(p)) {
            all.retain(|(.., p)| sealed(p));
        } else {
            return Err("Las imágenes de esa carpeta no están cifradas, y las de la segunda copia lo están siempre: no se recuperan, porque ha podido ponerlas otra persona. Si son las de la copia de un ordenador suyo, copie esa carpeta en la de copias de este y elija esta.".into());
        }
    }
    let stations = std::fs::read_dir(dir.join(STATIONS)).into_iter().flatten().flatten().map(|e| e.path());
    let keys: Vec<DataKey> = std::iter::once(dir.clone()).chain(stations).flat_map(|d| keys_in(&d, password, pass)).collect();
    if keys.is_empty() && all.iter().any(|(.., p)| p.extension().is_some_and(|x| x == EXT)) {
        return Err(if password.is_some() { "La contraseña no es la de esta copia.".into() } else { crate::tools::NEEDS_PASSWORD.to_string() });
    }
    let mut done = Restored::default();
    let mut written = vec![];
    for (n, (_, _, rel, p)) in all.iter().enumerate() {
        going(n + 1, all.len());
        let one = || -> std::io::Result<Result<PathBuf, bool>> {
            let sealed = p.extension().is_some_and(|x| x == EXT);
            let (rel, mut src): (String, Box<dyn Read>) = if sealed {
                let (rel, o) = keys.iter().find_map(|k| Opened::new(std::io::BufReader::new(std::fs::File::open(p).ok()?), k).ok()).ok_or_else(broken)?;
                (rel, Box::new(o))
            } else {
                (rel.clone(), Box::new(std::fs::File::open(p)?))
            };
            let to = target(root, &rel).ok_or_else(broken)?;
            if to.exists() {
                return Ok(Err(false));
            }
            if let Some(d) = to.parent() {
                std::fs::create_dir_all(d)?;
            }
            let mut tmp = to.as_os_str().to_owned();
            tmp.push(".parte");
            let tmp = PathBuf::from(tmp);
            let r = crate::paths::create_private(&tmp).and_then(|mut f| {
                std::io::copy(&mut src, &mut f)?;
                if let Ok(w) = std::fs::metadata(p).and_then(|m| m.modified()) {
                    let _ = f.set_modified(w);
                }
                f.sync_all()
            });
            if r.is_ok() && was_removed(root, &to, &tmp) {
                discard(&tmp)?;
                return Ok(Err(true));
            }
            r.and_then(|_| std::fs::rename(&tmp, &to)).inspect_err(|_| {
                let _ = std::fs::remove_file(&tmp);
            })?;
            Ok(Ok(to))
        };
        match one() {
            Ok(Ok(to)) => written.push(to),
            Ok(Err(false)) => done.there += 1,
            Ok(Err(true)) => done.removed += 1,
            Err(e) => {
                done.failed += 1;
                done.error.get_or_insert_with(|| e.to_string());
                if e.kind() == std::io::ErrorKind::StorageFull {
                    break;
                }
            }
        }
    }
    // una guardada por su huella tiene que ser la de esa huella
    let store = root.join(".compartidas");
    let id_of = |p: &Path| p.strip_prefix(&store).ok()?.components().next().map(|c| store.join(c));
    let bad: std::collections::HashSet<PathBuf> = written.iter().filter_map(|p| id_of(p)).collect::<std::collections::HashSet<_>>().into_iter().filter(|d| !crate::compartidas::is_kept_right(d)).collect();
    written.retain(|p| {
        let wrong = id_of(p).is_some_and(|d| bad.contains(&d));
        if wrong && discard(p).is_ok() {
            done.failed += 1;
            done.error.get_or_insert_with(|| "una imagen no es la que dice su huella, o está incompleta".into());
        }
        !wrong
    });
    // las que se recuperaron antes que su quitada
    for to in &written {
        if was_removed(root, to, to) && discard(to).is_ok() {
            done.removed += 1;
        } else {
            done.back += 1;
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(d: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(9, 0, 0).unwrap()
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vd_copia_img_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for x in ["imagenes/1001", "copias", "usb", "otro"] {
            std::fs::create_dir_all(d.join(x)).unwrap();
        }
        d
    }

    fn job(d: &Path, pass: Option<BackupKey>) -> Job {
        Job { images: d.join("imagenes"), shared: None, local: d.join("copias"), extra: Some(d.join("usb")), own_key: d.join("ajustes/clave"), pass, force: false, station: None }
    }

    fn files(d: &Path) -> Vec<(String, PathBuf)> {
        let mut v = vec![];
        walk(d, "", &mut v);
        v.sort();
        v
    }

    /// Lo cifrado vuelve igual, sea del tamaño que sea, y no se puede tocar.
    #[test]
    fn a_sealed_image_opens_whole_or_not_at_all() {
        let key = [7u8; 32];
        for len in [0usize, 1, CHUNK - 12, CHUNK - 11, CHUNK - 10, CHUNK, 2 * CHUNK + 5] {
            let data: Vec<u8> = (0..len).map(|i| (i % 253) as u8).collect();
            let mut c = vec![];
            seal(&mut &data[..], "1001/a.jpg", &key, &mut c).unwrap();
            assert_eq!(c.len() as u64, sealed_len("1001/a.jpg", len as u64), "{len}");
            let (rel, mut o) = Opened::new(&c[..], &key).unwrap();
            let mut back = vec![];
            o.read_to_end(&mut back).unwrap();
            assert!(rel == "1001/a.jpg" && back == data, "{len}");
            let bad = |c: &[u8], k: &DataKey| Opened::new(c, k).and_then(|(_, mut o)| std::io::copy(&mut o, &mut std::io::sink())).is_err();
            assert!(bad(&c, &[8u8; 32]) && bad(&c[..c.len() - 1], &key));
            let mut x = c.clone();
            *x.last_mut().unwrap() ^= 1;
            assert!(bad(&x, &key));
            // sin el último trozo, o con los trozos cambiados de orden
            if len > CHUNK {
                assert!(bad(&c[..HEAD + CHUNK + TAG], &key));
                let (a, b) = (HEAD, HEAD + CHUNK + TAG);
                if len > 2 * CHUNK {
                    let swapped = [&c[..a], &c[b..b + CHUNK + TAG], &c[a..b], &c[b + CHUNK + TAG..]].concat();
                    assert!(bad(&swapped, &key));
                }
            }
        }
    }

    /// La copia de cada día: solo lo nuevo, cifrado fuera, y se recupera en otro
    /// ordenador con la contraseña.
    #[test]
    fn only_what_is_new_is_copied_and_it_comes_back() {
        let d = tmp("diaria");
        let img = d.join("imagenes/1001");
        std::fs::write(img.join("pano.jpg"), b"panoramica de Ana").unwrap();
        std::fs::create_dir_all(img.join("TAC")).unwrap();
        std::fs::write(img.join("TAC/0.dcm"), vec![3u8; 3000]).unwrap();
        std::fs::write(img.join("a medias.jpg.parte"), b"x").unwrap();
        std::fs::write(d.join("otro/escaner.stl"), b"solid").unwrap();
        let out = [Outside { id: 9, path: d.join("otro/escaner.stl") }, Outside { id: 10, path: d.join("otro/no esta.stl") }];
        let key = BackupKey::with_iterations("Sonrisa-2026", 1000, at(1)).unwrap();
        let j = job(&d, Some(key.clone()));
        run(&j, &out, at(1)).unwrap().unwrap();
        assert!(run(&j, &out, at(1)).is_none(), "una vez al día");
        assert_eq!(last(&place_of(&j.local, None)).unwrap().files, 3);
        assert_eq!(std::fs::read(d.join("copias").join(DIR).join("1001/pano.jpg")).unwrap(), b"panoramica de Ana");
        let usb = d.join("usb").join(DIR);
        let before = files(&usb);
        assert_eq!(before.iter().filter(|(r, _)| r.ends_with(EXT)).count(), 3);
        for (r, p) in &before {
            assert!(!r.contains("pano") && !r.contains("1001") && !std::fs::read(p).unwrap().windows(10).any(|w| w == b"panoramica"), "{r}");
        }
        // al día siguiente, solo lo nuevo; lo cambiado guarda lo de antes
        let stamp = |v: &[(String, PathBuf)]| v.iter().filter(|(r, _)| r.ends_with(EXT)).map(|(_, p)| std::fs::read(p).unwrap()).collect::<Vec<_>>();
        run(&j, &out, at(2)).unwrap().unwrap();
        assert_eq!(stamp(&files(&usb)), stamp(&before), "lo de ayer no se vuelve a escribir");
        std::fs::remove_file(img.join("pano.jpg")).unwrap();
        std::fs::write(img.join("pano.jpg"), b"otra panoramica de Ana").unwrap();
        run(&j, &out, at(3)).unwrap().unwrap();
        assert_eq!(files(&usb).iter().filter(|(r, _)| r.ends_with(PREVIOUS)).count(), 1);
        // borrada aquí, sigue en las dos
        std::fs::remove_dir_all(d.join("imagenes")).unwrap();
        run(&j, &[], at(4)).unwrap().unwrap();
        let root = d.join("nuevo");
        assert_eq!(restore(&d.join("usb"), None, None, &root, |_, _| {}).unwrap_err(), crate::tools::NEEDS_PASSWORD);
        assert!(restore(&d.join("usb"), Some("otra"), None, &root, |_, _| {}).is_err());
        std::fs::create_dir_all(root.join("1001")).unwrap();
        std::fs::write(root.join("1001/pano.jpg"), b"la que ya hay").unwrap();
        let r = restore(&d.join("usb"), Some("Sonrisa-2026"), None, &root, |_, _| {}).unwrap();
        assert_eq!((r.back, r.there, r.failed), (2, 1, 0), "{r:?}");
        assert_eq!(std::fs::read(root.join("1001/pano.jpg")).unwrap(), b"la que ya hay");
        assert_eq!(std::fs::read(root.join("1001/TAC/0.dcm")).unwrap(), vec![3u8; 3000]);
        assert_eq!(std::fs::read(root.join(".otras/9-escaner.stl")).unwrap(), b"solid");
        // y de la de este ordenador, sin contraseña
        let r = restore_from(&d.join("copias"), true, None, None, &d.join("otra vez"), |_, _| {}).unwrap();
        assert_eq!((r.back, r.failed), (3, 0));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Cambiar la contraseña no obliga a copiarlo todo otra vez, ni con el disco
    /// desconectado ese día; y sin contraseña no sale nada de este ordenador.
    #[test]
    fn the_password_can_change_and_without_one_nothing_leaves() {
        let d = tmp("clave");
        std::fs::write(d.join("imagenes/1001/a.jpg"), b"imagen a").unwrap();
        run(&job(&d, None), &[], at(1)).unwrap().unwrap();
        assert!(files(&d.join("usb")).is_empty());
        let k = |p: &str| BackupKey::with_iterations(p, 1000, at(1)).unwrap();
        let (one, two, three) = (k("Primera-1"), k("Segunda-2"), k("Tercera-3"));
        run(&job(&d, Some(one.clone())), &[], at(1)).unwrap().unwrap();
        let sealed = || files(&d.join("usb")).into_iter().filter(|(r, _)| r.ends_with(EXT)).map(|(_, p)| std::fs::read(p).unwrap()).collect::<Vec<_>>();
        let was = sealed();
        rekey_in(&place_of(&d.join("usb"), None), &d.join("ajustes/clave"), Some(&one), &two, "Segunda-2").unwrap();
        run(&job(&d, Some(two)), &[], at(2)).unwrap().unwrap();
        // esta vez, sin avisar a la carpeta
        run(&job(&d, Some(three)), &[], at(3)).unwrap().unwrap();
        assert!(was.len() == 1 && sealed() == was);
        for (n, pw) in ["Segunda-2", "Tercera-3"].into_iter().enumerate() {
            let r = restore(&d.join("usb"), Some(pw), None, &d.join(format!("r{n}")), |_, _| {}).unwrap();
            assert_eq!((r.back, r.failed), (1, 0), "{pw}");
        }
        assert!(restore(&d.join("usb"), Some("Primera-1"), None, &d.join("r9"), |_, _| {}).is_err());
        // un disco que no está: ni se crea ni es un fallo
        let mut j = job(&d, Some(one));
        j.extra = Some(d.join("no conectado"));
        run(&j, &[], at(4)).unwrap().unwrap();
        assert!(!d.join("no conectado").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Una copia preparada para salirse de la carpeta no escribe fuera.
    #[test]
    fn a_crafted_copy_does_not_write_outside() {
        let root = Path::new("/raiz");
        for bad in ["", "/etc/x", "../x", "a/../../x", "a//b", "./a", "a\\..\\b", "a/."] {
            assert_eq!(target(root, bad), None, "{bad}");
        }
        assert_eq!(target(root, "1001/.quitadas/a b.jpg"), Some(root.join("1001/.quitadas/a b.jpg")));
        let d = tmp("mala");
        let key = BackupKey::with_iterations("Sonrisa-2026", 1000, at(1)).unwrap();
        let dir = d.join("usb").join(DIR);
        std::fs::create_dir_all(&dir).unwrap();
        let k = key_for(&dir, &d.join("c"), &key).unwrap();
        let mut c = vec![];
        seal(&mut &b"malo"[..], "../fuera.txt", &k, &mut c).unwrap();
        std::fs::write(dir.join(format!("x.{EXT}")), c).unwrap();
        let r = restore(&d.join("usb"), None, Some(&key), &d.join("raiz"), |_, _| {}).unwrap();
        assert_eq!((r.back, r.failed), (0, 1));
        assert!(!d.join("fuera.txt").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// La ventana y el servidor de un ordenador pueden copiar a la vez: no se
    /// estorban ni dejan huecos.
    #[test]
    fn two_programs_copying_at_once_leave_no_gaps() {
        let d = tmp("a_la_vez");
        for i in 0..60u8 {
            std::fs::write(d.join(format!("imagenes/1001/{i}.jpg")), vec![i; 20_000]).unwrap();
        }
        let key = BackupKey::with_iterations("Sonrisa-2026", 1000, at(1)).unwrap();
        std::thread::scope(|s| {
            let all: Vec<_> = (0..4)
                .map(|_| {
                    let j = Job { force: true, ..job(&d, Some(key.clone())) };
                    s.spawn(move || run(&j, &[], at(1)))
                })
                .collect();
            for h in all {
                h.join().unwrap().unwrap().unwrap();
            }
        });
        let all = files(&d.join("usb"));
        assert_eq!(all.iter().filter(|(r, _)| r.ends_with(EXT)).count(), 60);
        assert!(!all.iter().any(|(r, _)| r.ends_with(PREVIOUS)));
        let r = restore(&d.join("usb"), Some("Sonrisa-2026"), None, &d.join("nuevo"), |_, _| {}).unwrap();
        assert_eq!((r.back, r.failed), (60, 0));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Lo que se quitó de una galería no vuelve a ella; una nueva con el mismo
    /// nombre, sí.
    #[test]
    fn a_removed_image_is_not_brought_back_to_the_record() {
        let d = tmp("quitada");
        let img = d.join("imagenes/1001");
        std::fs::write(img.join("ajena.jpg"), b"de otro paciente").unwrap();
        std::fs::create_dir_all(img.join("TAC")).unwrap();
        std::fs::write(img.join("TAC/0.dcm"), b"corte").unwrap();
        let key = BackupKey::with_iterations("Sonrisa-2026", 1000, at(1)).unwrap();
        let j = job(&d, Some(key));
        run(&j, &[], at(1)).unwrap().unwrap();
        for n in ["ajena.jpg", "TAC"] {
            assert!(crate::elegir::set_aside(&img.join(n), &img).unwrap());
        }
        run(&j, &[], at(2)).unwrap().unwrap();
        // en este ordenador, y en uno nuevo
        for (from, root) in [("copias", "imagenes"), ("usb", "imagenes"), ("copias", "nuevo1"), ("usb", "nuevo2")] {
            let r = restore_from(&d.join(from), from == "copias", (from == "usb").then_some("Sonrisa-2026"), None, &d.join(root), |_, _| {}).unwrap();
            assert!(r.removed == 2 && r.failed == 0, "{from} → {root}: {r:?}");
            let there = d.join(root).join("1001");
            assert!(!there.join("ajena.jpg").exists() && !there.join("TAC").exists() && there.join(".quitadas/ajena.jpg").exists(), "{from} → {root}");
        }
        std::fs::write(img.join("ajena.jpg"), b"esta si es suya").unwrap();
        run(&j, &[], at(3)).unwrap().unwrap();
        restore(&d.join("usb"), Some("Sonrisa-2026"), None, &d.join("nuevo3"), |_, _| {}).unwrap();
        assert_eq!(std::fs::read(d.join("nuevo3/1001/ajena.jpg")).unwrap(), b"esta si es suya");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Cambiar dos veces no pierde la primera.
    #[test]
    fn every_version_before_is_kept() {
        let d = tmp("versiones");
        let f = d.join("imagenes/1001/a.jpg");
        let j = job(&d, None);
        for (n, text) in ["buena", "dañada", "peor, dañada"].iter().enumerate() {
            let _ = std::fs::remove_file(&f);
            std::fs::write(&f, text).unwrap();
            run(&j, &[], at(n as u32 + 1)).unwrap().unwrap();
        }
        let kept = |n: &str| std::fs::read_to_string(d.join("copias").join(DIR).join("1001").join(n)).unwrap();
        assert_eq!((kept("a.jpg.anterior"), kept("a.jpg.2.anterior"), kept("a.jpg")), ("buena".into(), "dañada".into(), "peor, dañada".into()));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Con los datos en una carpeta compartida, cada ordenador copia lo suyo
    /// aunque otro ya haya copiado hoy, y lo común se copia una vez.
    #[test]
    fn each_computer_of_a_shared_folder_has_its_own_copy() {
        let (a, b) = (tmp("equipo_a"), tmp("equipo_b"));
        let common = a.join("comunes");
        std::fs::write(a.join("pano.jpg"), b"de todos").unwrap();
        let id = crate::compartidas::fingerprint(&a.join("pano.jpg")).unwrap();
        crate::compartidas::put_in_folder(&common, &id, "pano.jpg", &a.join("pano.jpg")).unwrap();
        for (d, text) in [(&a, "la de A"), (&b, "la de B, otra")] {
            std::fs::write(d.join("imagenes/1001/foto.jpg"), text).unwrap();
            let key = BackupKey::with_iterations("Sonrisa-2026", 1000, at(1)).unwrap();
            let name = d.file_name().unwrap().to_string_lossy().to_string();
            let j = Job { shared: Some(common.clone()), local: a.join("copias"), extra: Some(a.join("usb")), station: Some(name), ..job(d, Some(key)) };
            for day in [1, 2] {
                run(&j, &[], at(day)).unwrap().unwrap();
            }
        }
        let all = files(&a.join("usb"));
        assert_eq!(all.iter().filter(|(r, _)| r.ends_with(EXT)).count(), 3, "{all:?}");
        assert!(!all.iter().any(|(r, _)| r.ends_with(PREVIOUS) || r.contains("clave_")));
        let r = restore(&a.join("usb"), Some("Sonrisa-2026"), None, &b.join("nuevo"), |_, _| {}).unwrap();
        assert_eq!((r.back, r.there, r.failed), (2, 1, 0));
        let _ = (std::fs::remove_dir_all(&a), std::fs::remove_dir_all(&b));
    }

    /// Un ordenador nuevo, con la misma contraseña, sigue con la copia que había.
    #[test]
    fn a_new_computer_goes_on_with_the_same_copy() {
        let d = tmp("relevo");
        std::fs::write(d.join("imagenes/1001/a.jpg"), b"imagen a").unwrap();
        let k = |day| BackupKey::with_iterations("Sonrisa-2026", 1000, at(day)).unwrap();
        run(&job(&d, Some(k(1))), &[], at(1)).unwrap().unwrap();
        let (new, dir) = (k(5), place_of(&d.join("usb"), None));
        rekey_in(&dir, &d.join("otro/clave"), None, &new, "Sonrisa-2026").unwrap();
        run(&Job { own_key: d.join("otro/clave"), ..job(&d, Some(new.clone())) }, &[], at(5)).unwrap().unwrap();
        assert_eq!(files(&dir).iter().filter(|(r, _)| r.ends_with(EXT)).count(), 1, "no se copia todo otra vez");
        assert_eq!(key_files(&dir).len(), 1);
        // una contraseña que no es la de la carpeta no toca nada
        let was = std::fs::read(wrapped(&dir)).unwrap();
        rekey_in(&dir, &d.join("otro/clave2"), None, &k(6), "Otra-2026").unwrap();
        assert!(std::fs::read(wrapped(&dir)).unwrap() == was && !d.join("otro/clave2").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Lo que está en otro disco no se puede enlazar: se dice, y no es un fallo.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_is_in_another_disk_goes_only_to_the_second_copy() {
        use std::os::unix::fs::MetadataExt;
        let d = tmp("otro_disco");
        let far = Path::new("/dev/shm").join(format!("vd_copia_{}.stl", std::process::id()));
        if std::fs::write(&far, b"solid").is_err() || std::fs::metadata(&far).unwrap().dev() == std::fs::metadata(&d).unwrap().dev() {
            return;
        }
        let key = BackupKey::with_iterations("Sonrisa-2026", 1000, at(1)).unwrap();
        run(&job(&d, Some(key)), &[Outside { id: 9, path: far.clone() }], at(1)).unwrap().unwrap();
        let l = last(&place_of(&d.join("copias"), None)).unwrap();
        assert_eq!((l.files, l.elsewhere, l.failed), (0, 1, 0));
        assert_eq!(last(&place_of(&d.join("usb"), None)).unwrap().files, 1);
        assert!(describe(&d.join("copias"), "", false, at(1).date()).0.contains("1 están en otro disco"));
        let _ = (std::fs::remove_file(&far), std::fs::remove_dir_all(&d));
    }

    /// Lo que alguien ponga sin cifrar en la segunda copia no entra en las fichas,
    /// ni una imagen que no sea la de su huella.
    #[test]
    fn what_someone_leaves_in_the_second_copy_is_not_restored() {
        let d = tmp("puesta");
        std::fs::write(d.join("imagenes/1001/a.jpg"), b"imagen a").unwrap();
        let (good, bad) = ("6".repeat(64), "7".repeat(64));
        let real = crate::compartidas::fingerprint(&d.join("imagenes/1001/a.jpg")).unwrap();
        for (id, text) in [(&real, "imagen a"), (&bad, "otra")] {
            std::fs::create_dir_all(d.join("imagenes/.compartidas").join(id)).unwrap();
            std::fs::write(d.join("imagenes/.compartidas").join(id).join("a.jpg"), text).unwrap();
        }
        let key = BackupKey::with_iterations("Sonrisa-2026", 1000, at(1)).unwrap();
        run(&job(&d, Some(key.clone())), &[], at(1)).unwrap().unwrap();
        let usb = d.join("usb").join(DIR);
        std::fs::create_dir_all(usb.join("1001")).unwrap();
        std::fs::write(usb.join("1001/puesta.jpg"), b"de nadie").unwrap();
        std::fs::create_dir_all(usb.join("equipos/x")).unwrap();
        std::fs::write(usb.join("equipos/x/.huellas.txt"), format!("{good}\t/x")).unwrap();
        let root = d.join("nuevo");
        let r = restore(&d.join("usb"), Some("Sonrisa-2026"), None, &root, |_, _| {}).unwrap();
        assert_eq!((r.back, r.failed), (2, 1), "{r:?}");
        assert!(!root.join("1001/puesta.jpg").exists() && !root.join(".huellas.txt").exists());
        assert!(root.join(".compartidas").join(&real).join("a.jpg").exists() && !root.join(".compartidas").join(&bad).exists());
        // si han quitado las buenas y solo quedan esas, se dice
        for (r, p) in files(&usb) {
            if r.ends_with(EXT) || r.starts_with("clave") {
                std::fs::remove_file(p).unwrap();
            }
        }
        for (pw, k) in [(Some("Sonrisa-2026"), None), (None, Some(&key)), (None, None)] {
            assert!(restore(&d.join("usb"), pw, k, &d.join("otro nuevo"), |_, _| {}).unwrap_err().contains("no están cifradas"));
        }
        assert!(!d.join("otro nuevo").exists());
        for bad in [".huellas.txt", ".HUELLAS.txt", ".huellas.txt. "] {
            assert_eq!(target(&root, bad), None, "{bad}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// En red, la misma ruta puede ser aquí la imagen de otro paciente: no entra
    /// en la copia como si fuera la de la ficha.
    #[test]
    fn another_image_with_the_same_path_is_not_copied_as_this_one() {
        let d = tmp("misma_ruta");
        let f = d.join("otro/001.jpg");
        std::fs::write(&f, b"la de este ordenador").unwrap();
        let mine = crate::compartidas::tests::image(910_001, &f, &crate::compartidas::fingerprint(&f).unwrap());
        let theirs = crate::compartidas::tests::image(910_002, &f, &"a".repeat(64));
        let old = crate::compartidas::tests::image(910_003, &f, "");
        crate::compartidas::remember(&[(mine.sha.clone(), mine.path.clone())]).unwrap();
        let all = [mine, theirs, old];
        let ids = |net| outside(&all, net).iter().map(|o| o.id).collect::<Vec<_>>();
        assert_eq!(ids(true), [910_001]);
        assert_eq!(ids(false), [910_001, 910_002, 910_003], "en un ordenador solo, la ruta es la que es");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn it_says_how_the_copy_is_going() {
        let d = tmp("dice");
        let (c, u) = (d.join("copias"), d.join("usb").display().to_string());
        let say = |extra: &str, pw: bool| describe(&c, extra, pw, at(2).date());
        assert!(say("", false).0.contains("todavía no se han copiado") && !say("", false).1);
        run(&job(&d, None), &[], at(2)).unwrap().unwrap();
        assert!(say(&u, false).0.contains("ponga una contraseña") && !say(&u, false).1);
        assert!(say(&u, true).0.contains("Falta la segunda copia") && !say(&u, true).1);
        run(&job(&d, Some(BackupKey::with_iterations("Sonrisa-2026", 1000, at(1)).unwrap())), &[], at(2)).unwrap().unwrap();
        let (t, ok) = say(&u, true);
        assert!(ok && t.contains("hoy en este ordenador y hoy en la segunda copia, cifradas"), "{t}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
