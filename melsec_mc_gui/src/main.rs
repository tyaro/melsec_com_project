use eframe::egui;
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};
use std::sync::mpsc as std_mpsc;
use std::time::Duration;

use anyhow::Result;

// reuse the MockServer from workspace
use melsec_mc_mock::MockServer;

#[derive(Debug)]
enum BackendCommand {
    StartMock { listen: String, admin: Option<String> },
    StopMock,
    SetWords { key: String, addr: usize, words: Vec<u16>, resp: std_mpsc::Sender<Result<()>> },
    GetWords { key: String, addr: usize, count: usize, resp: std_mpsc::Sender<Result<Vec<u16>>> },
}

#[derive(Clone)]
struct BackendHandle {
    tx: mpsc::Sender<BackendCommand>,
}

impl BackendHandle {
}

struct App {
    backend: BackendHandle,
    listen: String,
    admin: String,
    running: bool,
    // simple device controls
    key: String,
    addr: usize,
    value: u16,
    last_read: Vec<u16>,
}

impl Default for App {
    fn default() -> Self {
        // create mpsc channel and spawn backend tokio runtime
        let (tx, mut rx) = mpsc::channel::<BackendCommand>(32);
        let backend_tx = tx.clone();

        // create tokio runtime in background thread
        let rt = tokio::runtime::Runtime::new().expect("create tokio runtime");
        // MockServer instance shared inside backend
        let server = MockServer::new();
        let server = Arc::new(RwLock::new(server));

        std::thread::spawn(move || {
            let server = server.clone();
            rt.block_on(async move {
                // state for running tasks
                let mut listener_handle: Option<tokio::task::JoinHandle<()>> = None;
                let mut admin_handle: Option<tokio::task::JoinHandle<()>> = None;

                while let Some(cmd) = rx.recv().await {
                    match cmd {
                        BackendCommand::StartMock { listen, admin } => {
                            // spawn listener
                            let srv = server.read().await.clone();
                            let l = listen.clone();
                            let h = tokio::spawn(async move {
                                let _ = srv.run_listener(&l).await;
                            });
                            listener_handle = Some(h);
                            if let Some(admin_addr) = admin {
                                let srv2 = server.read().await.clone();
                                let a = admin_addr.clone();
                                let ah = tokio::spawn(async move {
                                    let _ = srv2.run_admin(&a).await;
                                });
                                admin_handle = Some(ah);
                            }
                        }
                        BackendCommand::StopMock => {
                            if let Some(h) = listener_handle.take() {
                                h.abort();
                            }
                            if let Some(h) = admin_handle.take() {
                                h.abort();
                            }
                        }
                        BackendCommand::SetWords { key, addr, words, resp } => {
                            let mut s = server.write().await;
                            s.set_words(&key, addr, &words).await;
                            let _ = resp.send(Ok(()));
                        }
                        BackendCommand::GetWords { key, addr, count, resp } => {
                            let s = server.read().await;
                            let v = s.get_words(&key, addr, count).await;
                            let _ = resp.send(Ok(v));
                        }
                    }
                }
            })
        });

        Self {
            backend: BackendHandle { tx: backend_tx },
            listen: "127.0.0.1:5000".to_string(),
            admin: "127.0.0.1:8000".to_string(),
            running: false,
            key: "D".to_string(),
            addr: 0,
            value: 0,
            last_read: Vec::new(),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("melsec_mc GUI Prototype");
            ui.horizontal(|ui| {
                ui.label("Mock listen:");
                ui.text_edit_singleline(&mut self.listen);
                ui.label("Admin:");
                ui.text_edit_singleline(&mut self.admin);
                if ui.button("Start").clicked() {
                    let listen = self.listen.clone();
                    let admin = if self.admin.trim().is_empty() { None } else { Some(self.admin.clone()) };
                    let tx = self.backend.tx.clone();
                    // send start command (non-blocking)
                    let _ = tx.try_send(BackendCommand::StartMock { listen, admin });
                    self.running = true;
                }
                if ui.button("Stop").clicked() {
                    let tx = self.backend.tx.clone();
                    let _ = tx.try_send(BackendCommand::StopMock);
                    self.running = false;
                }
            });

            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Device key:");
                ui.text_edit_singleline(&mut self.key);
                ui.label("Addr:");
                ui.add(egui::DragValue::new(&mut self.addr));
                ui.label("Value:");
                ui.add(egui::DragValue::new(&mut self.value));
                if ui.button("Write").clicked() {
                    let key = self.key.clone();
                    let addr = self.addr;
                    let words = vec![self.value];
                    let tx = self.backend.tx.clone();
                    // create std response channel
                    let (resp_tx, resp_rx) = std_mpsc::channel();
                    let _ = tx.try_send(BackendCommand::SetWords { key, addr, words, resp: resp_tx });
                    // wait briefly in background and ignore result (prototype)
                    std::thread::spawn(move || {
                        let _ = resp_rx.recv_timeout(Duration::from_millis(500));
                    });
                }
                if ui.button("Read").clicked() {
                    let key = self.key.clone();
                    let addr = self.addr;
                    let tx = self.backend.tx.clone();
                    let (resp_tx, resp_rx) = std_mpsc::channel();
                    let _ = tx.try_send(BackendCommand::GetWords { key, addr, count: 1, resp: resp_tx });
                    // blocking wait with timeout (simple prototype)
                    if let Ok(res) = resp_rx.recv_timeout(Duration::from_millis(500)) {
                        if let Ok(v) = res {
                            self.last_read = v;
                        }
                    }
                }
            });

            ui.separator();
            ui.label(format!("Running: {}", self.running));
            ui.label(format!("Last read: {:?}", self.last_read));

            ui.separator();
            ui.label("Notes: This is a lightweight prototype. For production, consider a richer UI and better error handling.");
        });
    }
}

fn main() {
    let options = eframe::NativeOptions::default();
    if let Err(e) = eframe::run_native("melsec_mc GUI Prototype", options, Box::new(|_cc| Box::new(App::default()))) {
        eprintln!("eframe error: {}", e);
    }
}
