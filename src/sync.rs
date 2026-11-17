//! Keeps the catalog up to date with the job server, on a thread of its
//! own, so a slow network never stops the window.
//!
//! The thread reads the change stamp of the server every 2 seconds. When it
//! changes (another computer saved something), or each 30 seconds, it reads
//! the changed records and sends the new catalog to the window.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use eframe::egui;
use shop_job::{Catalog, JobServer};

const POLL: Duration = Duration::from_secs(2);
const FULL: Duration = Duration::from_secs(30);

pub enum Msg {
    /// The records changed.
    Catalog(Box<Catalog>),
    /// The server folder can be reached (true) or not (false).
    Online(bool),
}

pub struct Sync {
    wake: Sender<()>,
    pub rx: Receiver<Msg>,
}

impl Sync {
    pub fn start(server: JobServer, ctx: egui::Context) -> Self {
        let (wake, wake_rx) = mpsc::channel::<()>();
        let (tx, rx) = mpsc::channel::<Msg>();
        std::thread::Builder::new()
            .name("job-server-sync".into())
            .spawn(move || run(server, ctx, wake_rx, tx))
            .expect("start the sync thread");
        Sync { wake, rx }
    }

    /// Read the server now (after a save on this computer).
    pub fn refresh_now(&self) {
        let _ = self.wake.send(());
    }
}

fn run(server: JobServer, ctx: egui::Context, wake: Receiver<()>, tx: Sender<Msg>) {
    let mut catalog = Catalog::default();
    let mut token: Option<String> = None;
    let mut last_full: Option<Instant> = None;
    let mut online: Option<bool> = None;
    let mut forced = true;
    loop {
        let reachable = JobServer::is_server(server.root());
        if online != Some(reachable) {
            online = Some(reachable);
            if tx.send(Msg::Online(reachable)).is_err() {
                return;
            }
            ctx.request_repaint();
            forced = true;
        }
        if reachable {
            let now_token = server.change_token();
            let due = last_full.is_none_or(|t| t.elapsed() >= FULL);
            if forced || due || now_token != token {
                token = now_token;
                last_full = Some(Instant::now());
                if catalog.refresh(&server) {
                    if tx.send(Msg::Catalog(Box::new(catalog.clone()))).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            }
        }
        forced = false;
        match wake.recv_timeout(POLL) {
            Ok(()) => {
                forced = true;
                // Take the other wake-ups that came at the same time.
                while wake.try_recv().is_ok() {}
            }
            Err(RecvTimeoutError::Timeout) => {}
            // The window closed.
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}
