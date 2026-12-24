//! A telephone network on this computer, for the tour of telephone calls: one end that speaks SIP over UDP on the
//! loopback interface and sends the sound back it hears, as the page's own test has it (`tests/support/phone-peer.ts`).
//! It never follows an address out of a message, so nothing of it leaves this computer.

use std::{
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    thread::JoinHandle,
    time::Duration,
};

const HOME: Ipv4Addr = Ipv4Addr::LOCALHOST;
const PCMU: u8 = 0;

/// What came here so far.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub invites: usize,
    pub accepted: usize,
    pub challenged: usize,
    /// Calls from here that were answered there.
    pub answered: usize,
    pub released: usize,
    pub sounds: usize,
    /// The keys whose notes were heard in the sound.
    pub keys: String,
}

struct Shared {
    sip: UdpSocket,
    media: UdpSocket,
    service: SocketAddr,
    seen: Mutex<Seen>,
    refuses: AtomicBool,
    ends: AtomicBool,
    /// The call from here: its id and where it goes, with the tag of the other end once that answered.
    call: Mutex<(String, String, String)>,
    count: AtomicU32,
}

pub struct Peer {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}
impl Drop for Peer {
    fn drop(&mut self) {
        self.shared.ends.store(true, Relaxed);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

impl Peer {
    /// Listens on `port` for the service that listens on `service`.
    pub fn new(port: u16, service: u16) -> Self {
        let open = |port| {
            let socket = UdpSocket::bind((HOME, port)).unwrap();
            let pause = Some(Duration::from_millis(100));
            socket.set_read_timeout(pause).unwrap();
            socket
        };
        let shared = Arc::new(Shared {
            sip: open(port),
            media: open(0),
            service: (HOME, service).into(),
            seen: Mutex::default(),
            refuses: AtomicBool::new(false),
            ends: AtomicBool::new(false),
            call: Mutex::default(),
            count: AtomicU32::new(0),
        });
        let (signals, sounds) = (shared.clone(), shared.clone());
        let threads = vec![
            std::thread::spawn(move || signals.listen(&signals.sip, |text, _| signals.take(text))),
            std::thread::spawn(move || {
                let ear = Mutex::new(Ear::default());
                sounds.listen(&sounds.media, |packet, from| {
                    sounds.hear(packet, from, &mut ear.lock().unwrap());
                });
            }),
        ];
        Self { shared, threads }
    }
    pub fn seen(&self) -> Seen {
        self.shared.seen.lock().unwrap().clone()
    }
    pub fn refuses(&self, refuses: bool) {
        self.shared.refuses.store(refuses, Relaxed);
    }
    /// Calls a number of the workspace.
    pub fn rings(&self, number: &str) {
        // A number no earlier walk has used: the service knows a call by it for a while.
        let since = std::time::SystemTime::UNIX_EPOCH.elapsed();
        let id = format!("from-outside-{}", since.unwrap().as_millis());
        let to = format!("sip:{number}@{}", self.shared.service);
        *self.shared.call.lock().unwrap() = (id, to.clone(), format!("<{to}>"));
        self.shared.ask("INVITE", 1, &self.shared.sound());
    }
    pub fn hangs_up(&self) {
        self.shared.ask("BYE", 2, "");
    }
}

fn field<'a>(message: &'a str, name: &str) -> &'a str {
    let mut lines = message
        .split("\r\n")
        .filter_map(|line| line.split_once(':'));
    let found = lines.find(|(key, _)| key.eq_ignore_ascii_case(name));
    found.map_or("", |(_, value)| value.trim())
}

impl Shared {
    fn next(&self) -> u32 {
        self.count.fetch_add(1, Relaxed)
    }
    fn port(&self) -> u16 {
        self.sip.local_addr().unwrap().port()
    }
    fn listen(&self, socket: &UdpSocket, take: impl Fn(&mut [u8], SocketAddr)) {
        let mut buffer = [0; 4096];
        while !self.ends.load(Relaxed) {
            if let Ok((long, from)) = socket.recv_from(&mut buffer)
                && from.ip() == HOME
            {
                take(&mut buffer[..long], from);
            }
        }
    }
    fn sound(&self) -> String {
        let port = self.media.local_addr().unwrap().port();
        format!(
            "v=0\r\no=phone 1 1 IN IP4 {HOME}\r\ns=Phone\r\nc=IN IP4 {HOME}\r\nt=0 0\r\n\
             m=audio {port} RTP/AVP {PCMU} 101\r\na=rtpmap:{PCMU} PCMU/8000\r\n\
             a=rtpmap:101 telephone-event/8000\r\na=fmtp:101 0-16\r\na=sendrecv\r\n"
        )
    }
    fn send(&self, mut lines: Vec<String>, body: &str) {
        if !body.is_empty() {
            lines.push("Content-Type: application/sdp".into());
        }
        lines.push(format!("Content-Length: {}\r\n\r\n{body}", body.len()));
        let _ = self
            .sip
            .send_to(lines.join("\r\n").as_bytes(), self.service);
    }
    fn ask(&self, method: &str, count: u32, body: &str) {
        let (id, to, answered) = self.call.lock().unwrap().clone();
        let (port, branch) = (self.port(), self.next());
        let lines = vec![
            format!("{method} {to} SIP/2.0"),
            format!("Via: SIP/2.0/UDP {HOME}:{port};branch=z9hG4bK-{id}-{branch}"),
            "Max-Forwards: 70".into(),
            format!("From: <sip:+12025550144@{HOME}>;tag=outside"),
            format!("To: {answered}"),
            format!("Call-ID: {id}"),
            format!("CSeq: {count} {method}"),
            format!("Contact: <sip:office@{HOME}:{port}>"),
        ];
        self.send(lines, body);
    }
    fn answer(&self, message: &str, status: &str, more: &[&str], body: &str) {
        let mut to = field(message, "To").to_owned();
        if !to.contains("tag=") {
            to.push_str(";tag=outside");
        }
        let mut lines = vec![format!("SIP/2.0 {status}")];
        for name in ["Via", "From", "Call-ID", "CSeq"] {
            lines.push(format!("{name}: {}", field(message, name)));
        }
        lines.push(format!("To: {to}"));
        lines.push(format!("Contact: <sip:office@{HOME}:{}>", self.port()));
        lines.extend(more.iter().map(|line| (*line).to_owned()));
        self.send(lines, body);
    }
    fn take(&self, message: &[u8]) {
        let message = String::from_utf8_lossy(message);
        let message = message.as_ref();
        let mut seen = self.seen.lock().unwrap();
        match message.split(' ').next().unwrap_or_default() {
            "OPTIONS" => self.answer(message, "200 OK", &[], ""),
            "INVITE" => {
                seen.invites += 1;
                if self.refuses.load(Relaxed) {
                    return self.answer(message, "403 Restricted by provider D60", &[], "");
                }
                // The way a provider asks who calls. That the answer is right is not this end's to check.
                if field(message, "Proxy-Authorization").is_empty() {
                    seen.challenged += 1;
                    let asks = "Proxy-Authenticate: Digest realm=\"phone.test\", nonce=\"outbound\", algorithm=MD5";
                    let status = "407 Proxy Authentication Required";
                    return self.answer(message, status, &[asks], "");
                }
                seen.accepted += 1;
                self.answer(message, "180 Ringing", &[], "");
                std::thread::sleep(Duration::from_millis(1200));
                self.answer(message, "200 OK", &[], &self.sound());
            }
            "BYE" => {
                seen.released += 1;
                self.answer(message, "200 OK", &[], "");
            }
            "SIP/2.0" if message.starts_with("SIP/2.0 200") => {
                if field(message, "CSeq").ends_with("INVITE") {
                    seen.answered += 1;
                    field(message, "To").clone_into(&mut self.call.lock().unwrap().2);
                    self.ask("ACK", 1, "");
                }
            }
            _ => {}
        }
    }
    /// Sends a sound back, as somebody who repeats what they hear.
    fn hear(&self, packet: &mut [u8], from: SocketAddr, ear: &mut Ear) {
        if packet.len() <= 12 || packet[1] & 127 != PCMU {
            return;
        }
        let key = ear.hears(&packet[12..]);
        let mut seen = self.seen.lock().unwrap();
        seen.sounds += 1;
        seen.keys.extend(key);
        packet[8..12].copy_from_slice(&4321_u32.to_be_bytes());
        let _ = self.media.send_to(packet, from);
    }
}

/// Hears the keys of a telephone in what is said, as a switchboard does.
#[derive(Default)]
struct Ear {
    heard: Vec<f32>,
    before: Option<char>,
    told: Option<char>,
}
impl Ear {
    const WINDOW: usize = 240;

    fn hears(&mut self, sound: &[u8]) -> Option<char> {
        self.heard.extend(sound.iter().map(|byte| loud(*byte)));
        let mut new = None;
        while self.heard.len() >= Self::WINDOW {
            let window: Vec<_> = self.heard.drain(..Self::WINDOW).collect();
            let key = key_in(&window);
            // Twice the same is a key, and one that goes on is still the same one.
            if key == self.before && key != self.told {
                self.told = key;
                new = new.or(key);
            }
            self.before = key;
        }
        new
    }
}

/// One value of G.711 in the way of North America.
fn loud(byte: u8) -> f32 {
    let byte = !byte;
    let size = ((i32::from(byte & 15) << 3) + 132) << (byte >> 4 & 7);
    let size = (size - 132) as f32 / 32768.;
    if byte & 128 == 0 { size } else { -size }
}

fn key_in(window: &[f32]) -> Option<char> {
    let all: f32 = window.iter().map(|value| value * value).sum();
    if all < 0.05 {
        return None;
    }
    let power = |tone: f32| {
        let turn = 2. * (std::f32::consts::TAU * tone / 8000.).cos();
        let (mut one, mut two) = (0., 0.);
        for value in window {
            (one, two) = (value + turn * one - two, one);
        }
        (one * one + two * two - turn * one * two) * 2. / window.len() as f32
    };
    let strongest = |tones: [f32; 4]| {
        let tones = tones.map(power).into_iter().enumerate();
        tones
            .max_by(|one, other| one.1.total_cmp(&other.1))
            .unwrap()
    };
    let (row, low) = strongest([697., 770., 852., 941.]);
    let (column, high) = strongest([1209., 1336., 1477., 1633.]);
    let clear = low + high > all * 0.7 && low.min(high) > all * 0.15;
    clear.then(|| "123A456B789C*0#D".chars().nth(row * 4 + column).unwrap())
}
