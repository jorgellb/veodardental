//! Lo que hace la ventana con las imágenes de los demás ordenadores (ver
//! `compartidas`): pone la huella a las de este, las manda al servidor o a la
//! carpeta compartida, y trae las de los demás cuando se abren. Todo en otros
//! hilos: la pantalla no espera a la red ni al disco.

use crate::app::App;
use crate::compartidas as co;
use crate::model::PatientImage;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// Cómo va una imagen que se trae del servidor.
#[derive(Clone, Debug, PartialEq)]
pub enum Bringing {
    Waiting,
    /// Lo traído, de 0 a 1.
    Going(f32),
    Failed(String),
}

/// Huellas calculadas: registro, ruta y huella (o nada, si no se puede leer).
type Hashed = Vec<(u32, String, Option<String>)>;

enum Sent {
    Going(usize, usize),
    Done(Vec<String>, Vec<Changed>, Option<String>),
}

enum Got {
    Going(f32),
    Done(Result<(), String>),
}

#[derive(Default)]
pub struct Share {
    /// Ya se ha vaciado la carpeta de paso de lo viejo.
    cleaned: bool,
    hashing: Option<Receiver<Hashed>>,
    unreadable: HashSet<String>,
    next_hash: f64,
    /// Se ha pedido compartir las de antes de la 0.2.4, y cuántas van.
    old: Option<usize>,
    sending: Option<Receiver<Sent>>,
    /// Las que ya se sabe que tienen los demás.
    sent: HashSet<String>,
    next_send: f64,
    /// Las que se están mandando: por cuál va y cuántas son.
    pub progress: Option<(usize, usize)>,
    /// Por qué no se han podido mandar.
    pub problem: Option<String>,
    fetching: Option<(String, Receiver<Got>)>,
    queue: VecDeque<(String, String)>,
    got: HashMap<String, Bringing>,
    /// Dónde está cada imagen: se mira en el disco de vez en cuando, no en cada fotograma.
    files: HashMap<u32, (String, Option<PathBuf>, Instant)>,
}

/// ¿Hay más ordenadores trabajando con estos datos?
pub fn in_network(app: &App) -> bool {
    app.remote.is_some() || crate::shared::shared()
}

impl Share {
    /// El fichero de una imagen en este ordenador, si está.
    pub fn file(&mut self, net: bool, img: &PatientImage) -> Option<PathBuf> {
        let key = format!("{}\n{}", img.sha, img.path);
        if let Some((k, p, when)) = self.files.get(&img.id)
            && *k == key
            && when.elapsed() < Duration::from_secs(if p.is_some() { 30 } else { 2 })
        {
            return p.clone();
        }
        let p = co::find(img, net);
        self.files.insert(img.id, (key, p.clone(), Instant::now()));
        p
    }

    /// La imagen con la ruta de su fichero aquí, y si está.
    pub fn shown(&mut self, net: bool, img: &PatientImage) -> (PatientImage, bool) {
        match self.file(net, img) {
            Some(p) => (PatientImage { path: p.display().to_string(), ..img.clone() }, true),
            None => (img.clone(), img.demo),
        }
    }

    /// Cómo va, si se ha pedido.
    pub fn bringing(&self, img: &PatientImage) -> Option<&Bringing> {
        self.got.get(&img.sha)
    }

    /// Pide una imagen al servidor (una sola vez, salvo que se vuelva a pedir).
    pub fn want(&mut self, img: &PatientImage, again: bool) {
        if co::valid_id(&img.sha) && (again || !self.got.contains_key(&img.sha)) {
            self.got.insert(img.sha.clone(), Bringing::Waiting);
            // la última que se abre es la que se está mirando
            self.queue.push_front((img.sha.clone(), co::base_name(&img.path)));
        }
    }

    /// Se ha pedido compartir las que ya había.
    pub fn sharing_old(&self) -> bool {
        self.old.is_some()
    }
}

/// Comparte las imágenes de antes de las huellas. Solo puede pedirse en el
/// ordenador en el que se añadieron: en otro, la misma ruta puede ser otra imagen.
pub fn share_old(app: &mut App) {
    app.share.old = Some(0);
    app.share.unreadable.clear();
    app.share.next_hash = 0.0;
}

pub fn tick(app: &mut App, ctx: &egui::Context, time: f64) {
    if app.remote.is_some() && !std::mem::replace(&mut app.share.cleaned, true) {
        std::thread::spawn(|| {
            co::clean_parts(&co::cache());
            co::clean_cache(std::time::SystemTime::now());
        });
    }
    fetch_tick(app, ctx);
    if !app.persist || app.user_id.is_none() || !app.data_ready() || app.screenshot.is_some() {
        return;
    }
    hash_tick(app, time);
    send_tick(app, time);
}

/// Pone la huella: en un ordenador solo, a todas; en red, a lo que acaba de
/// entrar de un aparato y a las que se haya pedido.
fn hash_tick(app: &mut App, time: f64) {
    if let Some(rx) = &app.share.hashing {
        let done = match rx.try_recv() {
            Ok(v) => v,
            Err(TryRecvError::Empty) => return,
            Err(_) => vec![],
        };
        app.share.hashing = None;
        let mut mine = vec![];
        for (id, path, sha) in done {
            let Some(sha) = sha else {
                app.share.unreadable.insert(path);
                continue;
            };
            if let Some(i) = app.db.images.iter_mut().find(|i| i.id == id && i.path == path && i.sha.is_empty()) {
                i.sha.clone_from(&sha);
                mine.push((sha, path));
            }
        }
        if !mine.is_empty() {
            if let Some(n) = &mut app.share.old {
                *n += mine.len();
            }
            if let Err(e) = co::remember(&mine) {
                app.share.problem = Some(format!("No se ha podido apuntar qué imágenes son de este ordenador: {e}"));
            }
            app.share.next_send = 0.0;
            app.changed();
        }
        app.share.next_hash = time;
        return;
    }
    if time < app.share.next_hash {
        return;
    }
    app.share.next_hash = time + 5.0;
    let every = !in_network(app) || app.share.old.is_some();
    let fresh: HashSet<String> = if every { HashSet::new() } else { co::all_mine().into_iter().filter(|(h, _)| h == co::PENDING).map(|(_, p)| p).collect() };
    let s = &app.share;
    let todo: Vec<(u32, String)> = app.db.images.iter().filter(|i| !i.demo && i.sha.is_empty() && !i.path.is_empty() && (every || fresh.contains(&i.path)) && !s.unreadable.contains(&i.path)).take(40).map(|i| (i.id, i.path.clone())).collect();
    if todo.is_empty() {
        if let Some(n) = app.share.old.take() {
            app.notify(match n {
                0 => "Las imágenes que faltan por compartir no están en este ordenador, o no son ficheros de imagen: púlselo en el que se añadieron.".to_string(),
                n => format!("{n} imágenes de este ordenador se están mandando a los demás."),
            });
        }
        return;
    }
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(
            todo.into_iter()
                .map(|(id, p)| {
                    let f = PathBuf::from(&p);
                    let sha = co::shareable(&f).then(|| co::fingerprint(&f).ok()).flatten();
                    (id, p, sha)
                })
                .collect(),
        );
    });
    app.share.hashing = Some(rx);
}

/// Manda las de este ordenador que los demás no tienen.
fn send_tick(app: &mut App, time: f64) {
    if let Some(rx) = &app.share.sending {
        loop {
            match rx.try_recv() {
                Ok(Sent::Going(n, of)) => app.share.progress = Some((n, of)),
                Err(TryRecvError::Empty) => return,
                end => {
                    let (ok, changed, problem) = if let Ok(Sent::Done(ok, c, p)) = end { (ok, c, p) } else { (vec![], vec![], Some("Se ha interrumpido el envío.".into())) };
                    app.share.sent.extend(ok);
                    app.share.next_send = time + if problem.is_some() { 300.0 } else { 60.0 };
                    if let Some(p) = &problem
                        && app.share.problem.is_none()
                    {
                        app.warn(format!("No se han podido mandar todas las imágenes de este ordenador a los demás: {p} Se volverá a intentar."));
                    }
                    app.share.problem = problem;
                    app.share.progress = None;
                    app.share.sending = None;
                    changed_here(app, changed);
                    return;
                }
            }
        }
    }
    // la ficha tiene que llegar antes que su imagen
    if time < app.share.next_send || app.dirty || !in_network(app) {
        return;
    }
    app.share.next_send = time + 60.0;
    let mine = co::all_mine();
    let mut seen = HashSet::new();
    let list: Vec<(String, String)> =
        app.db.images.iter().filter(|i| co::valid_id(&i.sha) && !app.share.sent.contains(&i.sha) && mine.contains(&(i.sha.clone(), i.path.clone())) && seen.insert(i.sha.clone())).map(|i| (i.sha.clone(), i.path.clone())).collect();
    if list.is_empty() {
        return;
    }
    let (tx, rx) = channel();
    let remote = app.remote.clone();
    std::thread::spawn(move || {
        let r = send_all(remote.as_ref(), co::folder_store(), list, |n, of| {
            let _ = tx.send(Sent::Going(n, of));
        });
        let _ = tx.send(Sent::Done(r.0, r.1, r.2));
    });
    app.share.sending = Some(rx);
}

/// Otro programa ha cambiado estas imágenes en su sitio (huella de antes, ruta y
/// la de ahora): la ficha pasa a la de ahora, que es la que se manda.
fn changed_here(app: &mut App, changed: Vec<Changed>) {
    if changed.is_empty() {
        return;
    }
    if let Err(e) = co::remember(&changed.iter().map(|(_, p, new)| (new.clone(), p.clone())).collect::<Vec<_>>()) {
        app.share.problem = Some(format!("No se ha podido apuntar qué imágenes son de este ordenador: {e}"));
        return;
    }
    for (was, path, new) in changed {
        app.db.images.iter_mut().filter(|i| i.sha == was && i.path == path).for_each(|i| i.sha.clone_from(&new));
    }
    app.share.next_send = 0.0;
    app.changed();
}

type Changed = (String, String, String);

/// Manda la lista (huella y ruta). Devuelve las que ya tienen los demás, las que
/// han cambiado desde que se calculó su huella y, si alguna no se ha podido, por qué.
fn send_all(remote: Option<&crate::server::Remote>, folder: Option<PathBuf>, list: Vec<(String, String)>, going: impl Fn(usize, usize)) -> (Vec<String>, Vec<Changed>, Option<String>) {
    // las que ya están en una carpeta de red las ven todos desde ella
    let (there, list): (Vec<_>, Vec<_>) = list.into_iter().partition(|(_, p)| crate::elegir::on_network(&PathBuf::from(p)));
    let mut ok: Vec<String> = there.into_iter().map(|x| x.0).collect();
    let missing: HashSet<String> = match (remote, &folder) {
        (Some(r), _) => match r.images_missing(&list.iter().map(|x| x.0.clone()).collect::<Vec<_>>()) {
            Ok((missing, known)) => {
                let missing: HashSet<String> = missing.into_iter().collect();
                ok.extend(known.into_iter().filter(|k| !missing.contains(k)));
                missing
            }
            Err(e) => return (ok, vec![], Some(e)),
        },
        (None, Some(f)) => {
            let (have, not): (Vec<String>, Vec<String>) = list.iter().map(|x| x.0.clone()).partition(|h| co::in_folder(f, h));
            ok.extend(have);
            not.into_iter().collect()
        }
        _ => return (ok, vec![], None),
    };
    let todo: Vec<_> = list.into_iter().filter(|x| missing.contains(&x.0)).collect();
    let (mut problem, mut changed) = (None, vec![]);
    for (n, (sha, path)) in todo.iter().enumerate() {
        going(n + 1, todo.len());
        let path = PathBuf::from(path);
        // la han borrado o movido de su sitio: aquí no hay nada que mandar
        if !path.exists() {
            continue;
        }
        if !co::shareable(&path) {
            problem = Some(format!("«{}» no es una imagen que se pueda leer.", co::base_name(&path.to_string_lossy())));
            continue;
        }
        let r = match (remote, &folder) {
            (Some(r), _) => r.image_send(sha, &path),
            (None, Some(f)) => co::put_in_folder(f, sha, &co::base_name(&path.to_string_lossy()), &path),
            _ => Ok(()),
        };
        match r {
            Ok(()) => ok.push(sha.clone()),
            Err(e) => {
                // una que no se puede mandar no deja sin mandar las demás
                match co::fingerprint(&path) {
                    Ok(now) if now != *sha => changed.push((sha.clone(), path.display().to_string(), now)),
                    _ => problem = Some(e),
                }
                let up = match (remote, &folder) {
                    (Some(r), _) => r.images_missing(std::slice::from_ref(sha)).is_ok(),
                    (None, f) => f.as_ref().and_then(|f| f.parent()).is_some_and(|d| d.is_dir()),
                };
                if !up {
                    problem.get_or_insert_with(|| "se ha perdido la conexión.".into());
                    break;
                }
            }
        }
    }
    (ok, changed, problem)
}

fn fetch_tick(app: &mut App, ctx: &egui::Context) {
    let s = &mut app.share;
    if let Some((sha, rx)) = &s.fetching {
        loop {
            match rx.try_recv() {
                Ok(Got::Going(f)) => {
                    s.got.insert(sha.clone(), Bringing::Going(f));
                }
                Err(TryRecvError::Empty) => return,
                end => {
                    match if let Ok(Got::Done(r)) = end { r } else { Err("Se ha interrumpido.".into()) } {
                        Ok(()) => s.got.remove(sha),
                        Err(e) => s.got.insert(sha.clone(), Bringing::Failed(e)),
                    };
                    s.files.clear();
                    s.fetching = None;
                    break;
                }
            }
        }
    }
    let Some(r) = app.remote.clone().filter(|_| app.user_id.is_some()) else {
        s.queue.clear();
        s.got.clear();
        return;
    };
    let Some((sha, base)) = s.queue.pop_front() else { return };
    let (tx, rx) = channel();
    let (id, ctx) = (sha.clone(), ctx.clone());
    std::thread::spawn(move || {
        let r = r.image_fetch(&id, &base, &co::cache(), |n, of| {
            let _ = tx.send(Got::Going(n as f32 / of.max(1) as f32));
            ctx.request_repaint();
        });
        let _ = tx.send(Got::Done(r));
        ctx.request_repaint();
    });
    s.fetching = Some((sha, rx));
}

/// Por qué no se ve una imagen que no está en este ordenador.
pub fn why_missing(app: &App, img: &PatientImage) -> String {
    if in_network(app) && crate::elegir::is_unc(&img.path) {
        return format!("Está en una carpeta de red a la que este ordenador no llega: {}", img.path);
    }
    match app.share.bringing(img) {
        Some(Bringing::Waiting) => "Trayendo la imagen del servidor…".into(),
        Some(Bringing::Going(f)) => format!("Trayendo la imagen del servidor… {:.0} %", f * 100.0),
        Some(Bringing::Failed(e)) if e == crate::server::NO_IMAGE => "Se añadió en otro ordenador, que todavía no la ha mandado: ábralo con el programa.".into(),
        Some(Bringing::Failed(e)) => format!("No se ha podido traer: {e}"),
        None if in_network(app) && img.sha.is_empty() => "Solo está en el ordenador en el que se añadió. En él, pulse «Compartir las imágenes de este ordenador» en «Imágenes y enlaces».".into(),
        None if app.remote.is_some() => String::new(),
        None if in_network(app) => "Se añadió en otro ordenador, que todavía no la ha compartido: ábralo con el programa.".into(),
        None => "(el fichero ya no existe en esta ruta)".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tres que han cambiado en su sitio, y una carpeta que ya no se puede
    /// mandar, no dejan sin mandar las que van detrás.
    #[test]
    fn some_images_that_cannot_be_sent_do_not_stop_the_rest() {
        let d = co::tests::tmp("atasco");
        let shared = d.join("comunes");
        let mut list = vec![];
        for n in 0..6 {
            let p = d.join(format!("{n}.jpg"));
            std::fs::write(&p, format!("imagen {n}")).unwrap();
            list.push((co::fingerprint(&p).unwrap(), p.display().to_string()));
        }
        for n in 0..3 {
            std::fs::write(d.join(format!("{n}.jpg")), format!("retocada {n}")).unwrap();
        }
        // en el sitio de esta hay ahora una carpeta vacía: no se puede leer
        std::fs::remove_file(d.join("3.jpg")).unwrap();
        std::fs::create_dir(d.join("3.jpg")).unwrap();
        let (ok, changed, problem) = send_all(None, Some(shared.clone()), list.clone(), |_, _| {});
        assert_eq!(ok, [list[4].0.clone(), list[5].0.clone()]);
        assert_eq!(changed.iter().map(|c| c.0.clone()).collect::<Vec<_>>(), list[..3].iter().map(|x| x.0.clone()).collect::<Vec<_>>());
        assert!(problem.is_some(), "la que no se puede leer se dice");
        // con su huella de ahora, las cambiadas se mandan
        let again = changed.into_iter().map(|(_, p, now)| (now, p)).collect();
        let (ok, changed, problem) = send_all(None, Some(shared), again, |_, _| {});
        assert_eq!((ok.len(), changed.len(), problem), (3, 0, None));
    }
}
