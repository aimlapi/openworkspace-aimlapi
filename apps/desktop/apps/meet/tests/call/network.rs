//! The way of one client to a workspace that runs, both the signals and the sound and pictures: what a computer that
//! loses its network loses. The first are what `Relay` is for. The others go to the port the media service names, so
//! that name is changed on the way to one of this file.

use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};

const HOME: Ipv4Addr = Ipv4Addr::LOCALHOST;

pub struct Media {
    /// Where the workspace is found with the other port in what it says.
    pub workspace: String,
    cut: Arc<AtomicBool>,
}
impl Media {
    /// `media` is the port of the media service of `workspace`, by which clients reach it.
    pub fn to(workspace: &str, media: u16) -> Self {
        // As many digits as the port had: what was written around it stays as long as it was said to be.
        let long = media.to_string().len() as u32;
        let ports = 10_u32.pow(long - 1).max(1024)..10_u32.pow(long).min(65_536);
        let near = ports
            .rev()
            .find_map(|port| UdpSocket::bind((HOME, port as u16)).ok())
            .expect("a port with as many digits");
        let port = near.local_addr().unwrap().port();
        let cut = Arc::new(AtomicBool::new(false));
        carry(near, (HOME, media).into(), cut.clone());
        let listener = TcpListener::bind((HOME, 0)).unwrap();
        let own = listener.local_addr().unwrap().to_string();
        let says = |port: u16| format!("\"port\":{port}").into_bytes();
        let (from, to, workspace) = (says(media), says(port), workspace.to_owned());
        std::thread::spawn(move || {
            for near in listener.incoming().flatten() {
                let Ok(far) = TcpStream::connect(&workspace) else {
                    continue;
                };
                let (mut asks, mut takes) = (near.try_clone().unwrap(), far.try_clone().unwrap());
                std::thread::spawn(move || {
                    let _ = std::io::copy(&mut asks, &mut takes);
                    let _ = takes.shutdown(Shutdown::Write);
                });
                let (from, to) = (from.clone(), to.clone());
                std::thread::spawn(move || rewrite(far, near, &from, &to));
            }
        });
        Self {
            workspace: own,
            cut,
        }
    }
    pub fn cut(&self, cut: bool) {
        self.cut.store(cut, Relaxed);
    }
}

/// Hands on what arrives with other words of the same length in it, wherever it was cut into pieces.
fn rewrite(mut from: TcpStream, mut to: TcpStream, old: &[u8], new: &[u8]) {
    let (mut held, mut piece) = (Vec::new(), [0; 16 * 1024]);
    while let Ok(long @ 1..) = from.read(&mut piece) {
        held.extend_from_slice(&piece[..long]);
        while let Some(at) = held.windows(old.len()).position(|part| part == old) {
            held[at..at + old.len()].copy_from_slice(new);
        }
        // The end may be the beginning of the words, whose rest is still to come.
        let begun = (1..old.len())
            .rev()
            .find(|long| held.ends_with(&old[..*long]));
        let ready = held.len() - begun.unwrap_or(0);
        if to.write_all(&held[..ready]).is_err() {
            break;
        }
        held.drain(..ready);
    }
    let _ = to.write_all(&held);
    let _ = to.shutdown(Shutdown::Write);
}

/// Carries packets both ways, each end that sends by a way of its own.
fn carry(near: UdpSocket, media: SocketAddr, cut: Arc<AtomicBool>) {
    let near = Arc::new(near);
    std::thread::spawn(move || {
        let (mut ways, mut packet) = (HashMap::<SocketAddr, Arc<UdpSocket>>::new(), [0; 2048]);
        while let Ok((long, from)) = near.recv_from(&mut packet) {
            let way = ways.entry(from).or_insert_with(|| {
                let far = Arc::new(UdpSocket::bind((HOME, 0)).unwrap());
                far.connect(media).unwrap();
                far.set_read_timeout(Some(Duration::from_secs(120)))
                    .unwrap();
                let (back, home, cut) = (far.clone(), near.clone(), cut.clone());
                std::thread::spawn(move || {
                    let mut packet = [0; 2048];
                    while let Ok(long) = back.recv(&mut packet) {
                        if !cut.load(Relaxed) {
                            let _ = home.send_to(&packet[..long], from);
                        }
                    }
                });
                far
            });
            if !cut.load(Relaxed) {
                let _ = way.send(&packet[..long]);
            }
        }
    });
}
