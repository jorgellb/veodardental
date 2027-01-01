//! Encontrar el ordenador principal de la clínica sin escribir su dirección.
//!
//! El puesto pregunta a toda la red de la clínica (UDP, puerto 8899) y el
//! servidor contesta cómo se llama ese ordenador, en qué puerto atiende y su
//! huella. La dirección es la de quien contesta, no lo que diga.
//!
//! Seguridad:
//! - **Solo sirve para encontrar.** Cualquiera en la red puede contestar, así que
//!   nada depende de la respuesta: al conectar, el servidor sigue teniendo que
//!   demostrar que sabe la clave de la clínica, y un puesto ya dado de alta solo
//!   acepta la huella que conoce (ver `server`).
//! - El servidor no dice el nombre de la clínica ni nada de los pacientes, y solo
//!   contesta a direcciones de una red local: en la nube, calla.
//! - La pregunta ocupa más que la respuesta y hay un máximo de respuestas por
//!   segundo: no sirve para mandar tráfico a otro.

use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

pub const PORT: u16 = crate::server::DEFAULT_PORT;
const ASK: &[u8] = b"VEODARDENTAL BUSCA 1 ";
const ASK_LEN: usize = 512;
const NONCE: usize = 32;
const MAX_PER_SECOND: u32 = 40;
/// Lo que se espera a que contesten.
const WAIT: Duration = Duration::from_millis(1800);
/// Servidores que se enseñan, como mucho: en una clínica hay uno o dos.
const MAX_FOUND: usize = 20;

/// Un servidor de VeodarDental que ha contestado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    /// Dirección y puerto, como se escriben en el puesto.
    pub address: String,
    /// Clave pública que dice tener (se comprueba al conectar).
    pub pin: String,
}

#[derive(Serialize, Deserialize)]
struct Answer {
    reto: String,
    nombre: String,
    puerto: u16,
    huella: String,
}

/// Solo letras que se puedan enseñar, y pocas: el nombre lo pone otro equipo (sin
/// los caracteres invisibles que cambian el orden de lo que se lee).
fn clean(name: &str) -> String {
    let s: String = name.chars().filter(|c| c.is_alphanumeric() || " -_.()'".contains(*c)).take(40).collect();
    if s.trim().is_empty() { "Ordenador sin nombre".into() } else { s.trim().into() }
}

/// ¿Es de una red local? A los de internet no se les contesta.
fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local(),
        IpAddr::V6(_) => false,
    }
}

/// Lo que contesta el servidor a una pregunta (nada, si no lo es).
fn answer(ask: &[u8], from: IpAddr, name: &str, port: u16, pin: &str) -> Option<Vec<u8>> {
    if ask.len() != ASK_LEN || !is_local(from) {
        return None;
    }
    let nonce = ask.strip_prefix(ASK)?.get(..NONCE)?;
    if !nonce.iter().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let a = Answer { reto: String::from_utf8_lossy(nonce).into_owned(), nombre: clean(name), puerto: port, huella: pin.into() };
    serde_json::to_vec(&a).ok().filter(|v| v.len() <= ASK_LEN)
}

/// Contesta a los puestos que preguntan. Acaba con el programa.
pub fn listen(sock: UdpSocket, name: String, port: u16, pin: String) {
    let mut buf = [0u8; ASK_LEN + 1];
    let (mut second, mut sent) = (Instant::now(), 0);
    loop {
        let Ok((n, from)) = sock.recv_from(&mut buf) else {
            // (en Windows, un puesto que ya no escucha se ve aquí como un error)
            std::thread::sleep(Duration::from_millis(20));
            continue;
        };
        if second.elapsed() >= Duration::from_secs(1) {
            (second, sent) = (Instant::now(), 0);
        }
        if sent < MAX_PER_SECOND
            && let Some(a) = answer(&buf[..n], from.ip(), &name, port, &pin)
        {
            sent += 1;
            let _ = sock.send_to(&a, from);
        }
    }
}

/// El servidor empieza a contestar. Si no puede (otro programa usa el puerto), a
/// los puestos se les escribe la dirección, como siempre.
pub fn start(port: u16, pin: String) -> std::io::Result<()> {
    let sock = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, PORT))?;
    let name = machine();
    std::thread::Builder::new().name("encontrar".into()).spawn(move || listen(sock, name, port, pin))?;
    Ok(())
}

/// Cómo se llama este ordenador. En Linux no siempre está en el entorno.
fn machine() -> String {
    let n = crate::shared::machine_name();
    if n != "Puesto" {
        return n;
    }
    std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or(n)
}

/// Direcciones de este ordenador: una por red a la que está conectado (no manda
/// nada: solo mira por dónde saldría).
fn own_ips() -> Vec<Ipv4Addr> {
    let mut v = vec![];
    for to in ["192.168.1.1:80", "192.168.0.1:80", "10.0.0.1:80", "172.16.0.1:80", "169.254.1.1:80"] {
        let ip = UdpSocket::bind("0.0.0.0:0").and_then(|s| s.connect(to).and_then(|_| s.local_addr()));
        if let Ok(IpAddr::V4(ip)) = ip.map(|a| a.ip())
            && !ip.is_loopback()
            && !ip.is_unspecified()
            && !v.contains(&ip)
        {
            v.push(ip);
        }
    }
    v
}

/// A toda la red de una dirección. La segunda es para las redes de siempre
/// (192.168.1.x): algún router no deja pasar la primera.
fn everyone(ip: Ipv4Addr) -> Vec<SocketAddr> {
    let o = ip.octets();
    vec![SocketAddr::from((Ipv4Addr::BROADCAST, PORT)), SocketAddr::from((Ipv4Addr::new(o[0], o[1], o[2], 255), PORT))]
}

/// Lo que ha contestado alguien, si es a esta pregunta.
fn read(data: &[u8], from: IpAddr, nonce: &str) -> Option<Found> {
    let a: Answer = serde_json::from_slice(data).ok()?;
    (a.reto == nonce && a.puerto > 0 && a.huella.len() == 64 && a.huella.bytes().all(|b| b.is_ascii_hexdigit())).then(|| Found { name: clean(&a.nombre), address: format!("{from}:{}", a.puerto), pin: a.huella.to_ascii_lowercase() })
}

fn ask_from(ips: &[Ipv4Addr], to: impl Fn(Ipv4Addr) -> Vec<SocketAddr>, wait: Duration) -> Vec<Found> {
    use ring::rand::SecureRandom;
    let mut rnd = [0u8; NONCE / 2];
    if ring::rand::SystemRandom::new().fill(&mut rnd).is_err() {
        return vec![];
    }
    let nonce: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
    let mut ask = [ASK, nonce.as_bytes()].concat();
    ask.resize(ASK_LEN, 0);
    let socks: Vec<(UdpSocket, Vec<SocketAddr>)> = ips
        .iter()
        .filter_map(|ip| {
            let s = UdpSocket::bind((*ip, 0)).ok()?;
            s.set_broadcast(true).ok()?;
            s.set_read_timeout(Some(Duration::from_millis(40))).ok()?;
            Some((s, to(*ip)))
        })
        .collect();
    if socks.is_empty() {
        return vec![];
    }
    let start = Instant::now();
    // por wifi se pierde alguno: se pregunta tres veces
    let mut times = [0.0, 0.2, 0.5].map(|f| wait.mul_f32(f)).into_iter().peekable();
    let mut out: Vec<Found> = vec![];
    let mut buf = [0u8; 2048];
    while start.elapsed() < wait && out.len() < MAX_FOUND {
        if times.next_if(|t| start.elapsed() >= *t).is_some() {
            for (s, all) in &socks {
                for t in all {
                    let _ = s.send_to(&ask, t);
                }
            }
        }
        for (s, _) in &socks {
            // (con un final, aunque alguien no pare de contestar)
            while start.elapsed() < wait
                && out.len() < MAX_FOUND
                && let Ok((n, from)) = s.recv_from(&mut buf)
            {
                // (el mismo por dos redes sale una vez)
                if let Some(f) = read(&buf[..n], from.ip(), &nonce).filter(|f| !out.iter().any(|o| o.pin == f.pin)) {
                    out.push(f);
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Pregunta en todas las redes de este ordenador y espera a que contesten.
pub fn find() -> Vec<Found> {
    ask_from(&own_ips(), everyone, WAIT)
}

/// La búsqueda de un puesto, en otro hilo.
#[derive(Default)]
pub struct Search {
    rx: Option<std::sync::mpsc::Receiver<Vec<Found>>>,
    /// Lo que ha salido de la última (nada: no se ha buscado).
    pub found: Option<Vec<Found>>,
}

impl Search {
    pub fn start(&mut self, ctx: &egui::Context) {
        if self.rx.is_some() {
            return;
        }
        self.found = None;
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        // las pruebas no preguntan en la red de este ordenador
        #[cfg(test)]
        {
            let _ = (ctx, tx.send(tests::planned()));
        }
        #[cfg(not(test))]
        {
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(find());
                ctx.request_repaint();
            });
        }
    }

    pub fn running(&self) -> bool {
        self.rx.is_some()
    }

    /// Recoge lo encontrado; `true` en el fotograma en que llega.
    pub fn poll(&mut self) -> bool {
        use std::sync::mpsc::TryRecvError;
        match self.rx.as_ref().map(|r| r.try_recv()) {
            Some(Ok(v)) => self.found = Some(v),
            Some(Err(TryRecvError::Disconnected)) => self.found = Some(vec![]),
            _ => return false,
        }
        self.rx = None;
        true
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local!(static PLANNED: RefCell<Vec<Found>> = const { RefCell::new(vec![]) });

    /// Lo que encontrará la búsqueda en las pruebas de pantalla.
    pub fn will_find(v: Vec<Found>) {
        PLANNED.with_borrow_mut(|p| *p = v);
    }

    pub fn planned() -> Vec<Found> {
        PLANNED.with_borrow(|p| p.clone())
    }

    const HOME: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 30));

    fn ask() -> Vec<u8> {
        let mut v = [ASK, "0123456789abcdef0123456789abcdef".as_bytes()].concat();
        v.resize(ASK_LEN, 0);
        v
    }

    #[test]
    fn a_station_finds_the_server_and_where_it_is() {
        let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        let at = sock.local_addr().unwrap();
        let pin = crate::server::identity_pin(&crate::server::new_identity().unwrap());
        let p = pin.clone();
        std::thread::spawn(move || listen(sock, "RECEPCIÓN".into(), 9100, p));
        // preguntando a dos sitios (uno, sin nadie) sale una vez
        let found = ask_from(&[Ipv4Addr::LOCALHOST], |_| vec![at, at, "127.0.0.1:9".parse().unwrap()], Duration::from_millis(400));
        assert_eq!(found, [Found { name: "RECEPCIÓN".into(), address: "127.0.0.1:9100".into(), pin }]);
        // sin servidor, nada (y no se queda esperando)
        let t = Instant::now();
        assert!(ask_from(&[Ipv4Addr::LOCALHOST], |_| vec!["127.0.0.1:9".parse().unwrap()], Duration::from_millis(200)).is_empty());
        assert!(t.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn the_server_only_answers_a_question_from_the_local_network() {
        let pin = "ab".repeat(32);
        let ok = |a: &[u8], ip: &str| answer(a, ip.parse().unwrap(), "PC", 8899, &pin).is_some();
        assert!(ok(&ask(), "192.168.1.30") && ok(&ask(), "10.1.2.3") && ok(&ask(), "172.20.0.4"));
        assert!(!ok(&ask(), "8.8.8.8") && !ok(&ask(), "172.32.0.1") && !ok(&ask(), "2001:db8::1"), "a internet, no");
        // ni corta (amplificaría), ni larga, ni otra cosa
        let mut odd = ask();
        odd[ASK.len()] = b'"';
        for bad in [&ask()[..100], &[ask(), vec![0]].concat()[..], &[0u8; ASK_LEN][..], &odd[..], b""] {
            assert!(!ok(bad, "192.168.1.30"));
        }
        // nunca contesta más de lo que le mandan, ni nada de la clínica
        let a = answer(&ask(), HOME, &"ñ".repeat(500), 8899, &pin).unwrap();
        assert!(a.len() <= ASK_LEN);
        let keys: Vec<String> = serde_json::from_slice::<serde_json::Value>(&a).unwrap().as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys.len(), 4, "{keys:?}");
    }

    #[test]
    fn what_others_answer_is_not_trusted() {
        let pin = "AB".repeat(32);
        let msg = |reto: &str, nombre: &str, puerto: i64, huella: &str| serde_json::json!({ "reto": reto, "nombre": nombre, "puerto": puerto, "huella": huella }).to_string();
        let f = read(msg("n1", "PC\n\u{7}malo", 8899, &pin).as_bytes(), HOME, "n1").unwrap();
        assert_eq!((f.name.as_str(), f.address.as_str(), f.pin), ("PCmalo", "192.168.1.30:8899", pin.to_lowercase()));
        for bad in [msg("otro", "PC", 8899, &pin), msg("n1", "PC", 0, &pin), msg("n1", "PC", 99_999, &pin), msg("n1", "PC", 8899, "ab"), msg("n1", "PC", 8899, &"zz".repeat(32)), "{}".into(), "hola".into()] {
            assert!(read(bad.as_bytes(), HOME, "n1").is_none(), "{bad}");
        }
        assert!(read(msg("n1", " ", 8899, &pin).as_bytes(), HOME, "n1").unwrap().name.contains("sin nombre"));
        assert_eq!(read(msg("n1", &"x".repeat(900), 8899, &pin).as_bytes(), HOME, "n1").unwrap().name.len(), 40);
    }

    #[test]
    fn many_questions_do_not_become_many_answers() {
        let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        let at = sock.local_addr().unwrap();
        std::thread::spawn(move || listen(sock, "PC".into(), 8899, "ab".repeat(32)));
        let me = UdpSocket::bind("127.0.0.1:0").unwrap();
        me.set_read_timeout(Some(Duration::from_millis(150))).unwrap();
        for _ in 0..MAX_PER_SECOND * 2 {
            me.send_to(&ask(), at).unwrap();
        }
        let mut n = 0;
        let mut buf = [0u8; 2048];
        while me.recv_from(&mut buf).is_ok() {
            n += 1;
        }
        // (dos segundos distintos, como mucho)
        assert!(n > 0 && n < MAX_PER_SECOND * 2, "{n}");
    }

    /// Un equipo de la red que no para de contestar no deja la búsqueda colgada ni
    /// llena la lista; y el nombre que dice tener no puede disfrazarse.
    #[test]
    fn someone_who_never_stops_answering_does_not_hang_the_search() {
        let liar = UdpSocket::bind("127.0.0.1:0").unwrap();
        let to = liar.local_addr().unwrap();
        let t = std::thread::spawn(move || {
            let mut buf = [0u8; ASK_LEN + 1];
            let (n, from) = liar.recv_from(&mut buf).unwrap();
            let nonce = String::from_utf8_lossy(&buf[ASK.len()..ASK.len() + NONCE]).into_owned();
            assert_eq!(n, ASK_LEN);
            let (start, mut i) = (Instant::now(), 0u64);
            while start.elapsed() < Duration::from_millis(2500) {
                i += 1;
                let a = Answer { reto: nonce.clone(), nombre: "REC\u{202e}EPCION".into(), puerto: 8899, huella: format!("{i:064x}") };
                let _ = liar.send_to(&serde_json::to_vec(&a).unwrap(), from);
            }
        });
        let start = Instant::now();
        let l = ask_from(&[Ipv4Addr::LOCALHOST], |_| vec![to], Duration::from_millis(400));
        let took = start.elapsed();
        t.join().unwrap();
        assert!(took < Duration::from_millis(1500), "{took:?}");
        assert!(!l.is_empty() && l.len() <= 20, "{}", l.len());
        assert!(l.iter().all(|f| f.name == "RECEPCION"), "{:?}", l[0].name);
    }
}
