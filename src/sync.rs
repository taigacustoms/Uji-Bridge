//! Keeps the catalog up to date with the job server, on a thread of its
//! own, so a slow network never stops the window.
//!
//! The thread reads the change stamp of the server every 2 seconds. When it
//! changes (another computer saved something), or each 30 seconds, it reads
//! the changed records. It sends the catalog to the window when a record
//! changed, and also each time the stamp moved: a part status, a floor
//! request or a quote is no record of the catalog, but the window shows
//! them and reads them again when the catalog comes.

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
            let moved = now_token != token;
            if forced || due || moved {
                token = now_token;
                last_full = Some(Instant::now());
                // Not `moved || refresh`: the catalog must be read in any case.
                if catalog.refresh(&server) | moved {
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

#[cfg(test)]
mod tests {
    use super::*;
    use shop_job::{Job, Part, PartState, ServerInfo, WorkType};

    fn next_catalog(rx: &Receiver<Msg>, wait: Duration) -> bool {
        let end = Instant::now() + wait;
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(Msg::Catalog(_)) => return true,
                Ok(Msg::Online(_)) => {}
                Err(_) => return false,
            }
        }
        false
    }

    /// At the shop the vinyl computer marked a part Done, and Uji-Bridge
    /// went on showing "In production": a part status is no record of the
    /// catalog, so the window was not told. Now a moved stamp tells it.
    #[test]
    fn a_status_from_the_floor_reaches_the_window() {
        let root = std::env::temp_dir().join(format!(
            "uji-sync-status-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let office = JobServer::create(&root, ServerInfo::default())
            .unwrap()
            .with_name("DESIGN-1");
        let job = office
            .new_job(Job {
                parts: vec![Part {
                    number: 1,
                    work: WorkType::Vinyl,
                    quantity: 1,
                    ..Default::default()
                }],
                ..Default::default()
            })
            .unwrap();
        let sync = Sync::start(office.clone(), egui::Context::default());
        assert!(
            next_catalog(&sync.rx, Duration::from_secs(10)),
            "the first catalog"
        );

        // The vinyl computer: only the status of the part changes.
        let floor = JobServer::open(&root).unwrap().with_name("VINYL-PC");
        floor
            .set_part_status(job.number, &job.parts[0], PartState::Done, "")
            .unwrap();
        assert!(
            next_catalog(&sync.rx, Duration::from_secs(6)),
            "the window hears of the new status"
        );
        drop(sync);
        let _ = std::fs::remove_dir_all(&root);
    }
}
