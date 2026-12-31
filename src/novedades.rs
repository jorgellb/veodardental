//! Aviso de versión nueva. Si la clínica lo activa, el programa mira una vez al
//! día cuál es la última versión publicada. No manda nada de la clínica ni de
//! los pacientes, y no descarga ni instala nada: solo avisa.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

/// La última versión publicada, sin borradores ni versiones de prueba.
const URL: &str = "https://api.github.com/repos/jorgellb/veodardental/releases/latest";
const DAY: f64 = 24.0 * 3600.0;
/// Si falla (sin internet), se vuelve a intentar al cabo de una hora.
const RETRY: f64 = 3600.0;

#[derive(Default)]
pub struct News {
    job: Option<Receiver<Result<String, String>>>,
    /// Cuándo toca volver a mirar (reloj del programa).
    next: f64,
    /// La última publicada, la tenga ya este ordenador o no.
    pub latest: Option<String>,
    pub error: Option<String>,
}

impl News {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// La versión que hay para descargar, si es más nueva que esta.
    pub fn available(&self) -> Option<&str> {
        self.latest.as_deref().filter(|v| newer(v, crate::declaracion::VERSION))
    }

    /// Mira ahora (en otro hilo).
    pub fn check(&mut self, ctx: &egui::Context) {
        self.start(ctx, || fetch(URL));
    }

    fn start(&mut self, ctx: &egui::Context, job: impl FnOnce() -> Result<String, String> + Send + 'static) {
        if self.busy() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
        self.job = Some(rx);
    }

    /// Recoge lo pedido y, si está activado, mira cuando toca.
    pub fn poll(&mut self, ctx: &egui::Context, time: f64, on: bool) {
        if on && !self.busy() && time >= self.next {
            self.check(ctx);
        }
        self.collect(time);
    }

    fn collect(&mut self, time: f64) {
        let Some(rx) = &self.job else { return };
        let done = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("La consulta se ha interrumpido.".into()),
        };
        self.job = None;
        self.next = time + if done.is_ok() { DAY } else { RETRY };
        match done {
            Ok(v) => (self.latest, self.error) = (Some(v), None),
            Err(e) => self.error = Some(e),
        }
    }
}

fn numbers(v: &str) -> Option<[u32; 3]> {
    let mut p = v.trim().trim_start_matches('v').split('.');
    let mut n = || p.next()?.parse::<u32>().ok();
    let r = [n()?, n()?, n()?];
    p.next().is_none().then_some(r)
}

pub fn newer(latest: &str, current: &str) -> bool {
    matches!((numbers(latest), numbers(current)), (Some(l), Some(c)) if l > c)
}

/// La versión de la respuesta: solo se acepta «v1.2.3», que es lo que se enseña.
fn parse(json: &str) -> Result<String, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| "La respuesta no se entiende.".to_string())?;
    if v["draft"] == true || v["prerelease"] == true {
        return Err("Todavía no hay una versión publicada.".into());
    }
    let n = v["tag_name"].as_str().and_then(numbers).ok_or("La respuesta no trae el número de versión.")?;
    Ok(format!("{}.{}.{}", n[0], n[1], n[2]))
}

fn fetch(url: &str) -> Result<String, String> {
    use std::io::Read;
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(5)).timeout(Duration::from_secs(20)).build();
    // solo el nombre del programa: ni la versión instalada ni nada de la clínica
    let resp = agent.get(url).set("User-Agent", "VeodarDental").set("Accept", "application/vnd.github+json").call().map_err(|e| match e {
        ureq::Error::Status(code, _) => format!("No se ha podido consultar la última versión (error {code})."),
        ureq::Error::Transport(_) => "No se ha podido consultar la última versión: compruebe la conexión a internet.".to_string(),
    })?;
    let mut text = String::new();
    resp.into_reader().take(1024 * 1024).read_to_string(&mut text).map_err(|e| e.to_string())?;
    parse(&text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn versions_are_compared_by_number() {
        assert!(newer("0.2.10", "0.2.9") && newer("v1.0.0", "0.9.9"));
        assert!(!newer("0.2.3", "0.2.3") && !newer("0.2.2", "0.2.3"));
        assert!(!newer("0.3", "0.2.3") && !newer("nueva", "0.2.3") && !newer("0.2.4.1", "0.2.3"), "lo que no se entiende no avisa");
    }

    #[test]
    fn only_a_published_version_number_is_accepted() {
        assert_eq!(parse(r#"{"tag_name":"v0.3.0","draft":false,"prerelease":false}"#), Ok("0.3.0".into()));
        for bad in [r#"{"tag_name":"v0.3.0","draft":true}"#, r#"{"tag_name":"v0.3.0","prerelease":true}"#, r#"{"tag_name":"<b>9.9.9</b>"}"#, r#"{"message":"Not Found"}"#, "<html>"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    /// Lo que sale por internet es solo la petición: ni la clínica ni la versión.
    #[test]
    fn the_request_says_nothing_about_the_clinic() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/latest", l.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut buf = vec![0; 4096];
            let n = s.read(&mut buf).unwrap();
            let body = r#"{"tag_name":"v9.0.0"}"#;
            write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            String::from_utf8_lossy(&buf[..n]).to_string()
        });
        assert_eq!(fetch(&url), Ok("9.0.0".into()));
        let req = server.join().unwrap();
        assert!(req.starts_with("GET /latest HTTP/1.1\r\n") && req.contains("User-Agent: VeodarDental\r\n"), "{req}");
        assert!(!req.contains(crate::declaracion::VERSION) && !req.to_lowercase().contains("cookie"), "{req}");
        assert!(fetch(&url).unwrap_err().contains("conexión"), "sin servidor, lo dice");
    }

    #[test]
    fn it_looks_once_a_day_and_retries_after_an_hour() {
        let ctx = egui::Context::default();
        let mut n = News::default();
        let wait = |n: &mut News, t: f64| {
            while n.busy() {
                n.collect(t);
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        n.poll(&ctx, 5.0, false);
        assert!(!n.busy(), "apagado no consulta nada");
        n.start(&ctx, || Err("sin red".into()));
        wait(&mut n, 5.0);
        assert_eq!((n.error.as_deref(), n.available(), n.next), (Some("sin red"), None, 5.0 + RETRY));
        n.start(&ctx, || Ok("99.0.0".into()));
        wait(&mut n, 10.0);
        assert_eq!((n.error.as_deref(), n.available(), n.next), (None, Some("99.0.0"), 10.0 + DAY));
        // ya instalada: no avisa
        n.latest = Some(crate::declaracion::VERSION.into());
        assert_eq!(n.available(), None);
    }
}
