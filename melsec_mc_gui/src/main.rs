use eframe::egui;
use eframe::egui::{Color32, Vec2};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::{mpsc, RwLock};
use std::sync::mpsc as std_mpsc;
use std::time::Duration;

use anyhow::Result;

// reuse the MockServer from workspace
use melsec_mc_mock::MockServer;

#[derive(Debug)]
enum BackendCommand {
    StartMock { listen: String, admin: Option<String>, resp: std_mpsc::Sender<Result<()>> },
    StopMock,
    SetWords { key: String, addr: usize, words: Vec<u16>, protocol: ProtocolVariant, resp: std_mpsc::Sender<Result<()>> },
    GetWords { key: String, addr: usize, count: usize, protocol: ProtocolVariant, resp: std_mpsc::Sender<Result<Vec<u16>>> },
}

#[derive(Clone)]
struct BackendHandle {
    tx: mpsc::Sender<BackendCommand>,
}

impl BackendHandle {
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum ProtocolVariant {
    Mc3e,
    Mc4e,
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
    // UI: how many words to show when loading a range
    range_count: usize,
    // display format for values
    display_format: DisplayFormat,
    // polling controls
    poll_flag: Arc<AtomicBool>,
    poll_handle: Option<std::thread::JoinHandle<()>>,
    // channel from poll thread -> UI
    poll_rx: std_mpsc::Receiver<Vec<u16>>,
    poll_tx: std_mpsc::Sender<Vec<u16>>,
    // numeric format for when polling (right-side value)
    num_format: NumFormat,
    // protocol variant selection (MC3E / MC4E)
    protocol_variant: ProtocolVariant,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum DisplayFormat {
    Dec,
    Hex,
    Bits,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum NumFormat {
    Dec,
    Hex,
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

    // channel used by poll thread to send updated word vectors into UI
    let (ui_tx, ui_rx) = std_mpsc::channel::<Vec<u16>>();
    let poll_flag = Arc::new(AtomicBool::new(false));

        std::thread::spawn(move || {
            let server = server.clone();
            rt.block_on(async move {
                // state for running tasks
                let mut listener_handle: Option<tokio::task::JoinHandle<()>> = None;
                let mut admin_handle: Option<tokio::task::JoinHandle<()>> = None;

                while let Some(cmd) = rx.recv().await {
                    match cmd {
                        BackendCommand::StartMock { listen, admin, resp } => {
                            // try to bind listener first so we can report success/failure immediately
                            let srv_clone = server.read().await.clone();
                            match tokio::net::TcpListener::bind(&listen).await {
                                Ok(listener) => {
                                    // spawn accept loop using already-bound listener
                                    let srv_run = srv_clone.clone();
                                    let h = tokio::spawn(async move {
                                        let _ = srv_run.run_listener_on(listener).await;
                                    });
                                    listener_handle = Some(h);
                                    // start admin if requested
                                    if let Some(admin_addr) = admin {
                                        let srv2 = server.read().await.clone();
                                        let a = admin_addr.clone();
                                        let ah = tokio::spawn(async move {
                                            let _ = srv2.run_admin(&a).await;
                                        });
                                        admin_handle = Some(ah);
                                    }
                                    let _ = resp.send(Ok(()));
                                }
                                Err(e) => {
                                    let _ = resp.send(Err(anyhow::anyhow!(e)));
                                }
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
                        BackendCommand::SetWords { key, addr, words, protocol: _, resp } => {
                            let s = server.write().await;
                            s.set_words(&key, addr, &words).await;
                            let _ = resp.send(Ok(()));
                        }
                        BackendCommand::GetWords { key, addr, count, protocol: _, resp } => {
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
            range_count: 30,
            display_format: DisplayFormat::Dec,
            poll_flag: poll_flag.clone(),
            poll_handle: None,
            poll_rx: ui_rx,
            poll_tx: ui_tx,
            num_format: NumFormat::Dec,
            protocol_variant: ProtocolVariant::Mc4e,
        }
    }
}


impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // drain any polled updates from the poll thread
        while let Ok(v) = self.poll_rx.try_recv() {
            self.last_read = v;
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("melsec_mc GUI Prototype");
            ui.horizontal(|ui| {
                ui.label("Mock listen:");
                ui.text_edit_singleline(&mut self.listen);
                ui.label("Admin:");
                ui.text_edit_singleline(&mut self.admin);

                ui.separator();
                // running status pill
                let status_col = if self.running { Color32::from_rgb(0, 160, 60) } else { Color32::from_rgb(192, 40, 40) };
                ui.colored_label(status_col, if self.running { "Running" } else { "Stopped" });
                ui.add_space(6.0);

                // Start / Stop buttons: disable appropriately to avoid confusion
                let tx_clone = self.backend.tx.clone();
                let listen_clone = self.listen.clone();
                let admin_clone = if self.admin.trim().is_empty() { None } else { Some(self.admin.clone()) };
                let start_btn = ui.add_enabled(!self.running, egui::Button::new("Start"));
                if start_btn.clicked() {
                    let tx = tx_clone.clone();
                    let listen = listen_clone.clone();
                    let admin = admin_clone.clone();
                    // create std response channel to get bind result
                    let (resp_tx, resp_rx) = std_mpsc::channel();
                    let _ = tx.try_send(BackendCommand::StartMock { listen, admin, resp: resp_tx });
                    // wait briefly (blocking UI thread for small timeout) to get bind confirmation
                    if let Ok(res) = resp_rx.recv_timeout(Duration::from_millis(500)) {
                        if res.is_ok() {
                            self.running = true;
                        } else {
                            self.running = false;
                        }
                    } else {
                        // no response in time: mark as not running
                        self.running = false;
                    }
                }
                let stop_btn = ui.add_enabled(self.running, egui::Button::new("Stop"));
                if stop_btn.clicked() {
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
                ui.label("Count:");
                ui.add(egui::DragValue::new(&mut self.range_count));
                if !self.poll_flag.load(Ordering::SeqCst) {
                    if ui.button("Start Poll").clicked() {
                        // start poll thread
                        self.poll_flag.store(true, Ordering::SeqCst);
                        let flag = self.poll_flag.clone();
                        let tx = self.backend.tx.clone();
                        let ui_sender = self.poll_tx.clone();
                        let key = self.key.clone();
                        let addr = self.addr;
                        let count = self.range_count;
                        let protocol = self.protocol_variant;
                        let handle = std::thread::spawn(move || {
                            while flag.load(Ordering::SeqCst) {
                                let (resp_tx, resp_rx) = std_mpsc::channel();
                                let _ = tx.try_send(BackendCommand::GetWords { key: key.clone(), addr, count, protocol, resp: resp_tx });
                                if let Ok(res) = resp_rx.recv_timeout(Duration::from_millis(800)) {
                                    if let Ok(v) = res {
                                        let _ = ui_sender.send(v);
                                    }
                                }
                                std::thread::sleep(Duration::from_millis(300));
                            }
                        });
                        self.poll_handle = Some(handle);
                    }
                } else {
                    if ui.button("Stop Poll").clicked() {
                        self.poll_flag.store(false, Ordering::SeqCst);
                        if let Some(h) = self.poll_handle.take() {
                            let _ = h.join();
                        }
                    }
                }
                if ui.button("Write").clicked() {
                    let key = self.key.clone();
                    let addr = self.addr;
                    let words = vec![self.value];
                    let tx = self.backend.tx.clone();
                    // create std response channel
                    let (resp_tx, resp_rx) = std_mpsc::channel();
                    let _ = tx.try_send(BackendCommand::SetWords { key, addr, words, protocol: self.protocol_variant, resp: resp_tx });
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
                    let _ = tx.try_send(BackendCommand::GetWords { key, addr, count: 1, protocol: self.protocol_variant, resp: resp_tx });
                    // blocking wait with timeout (simple prototype)
                    if let Ok(res) = resp_rx.recv_timeout(Duration::from_millis(500)) {
                        if let Ok(v) = res {
                            self.last_read = v;
                        }
                    }
                }
            });

            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Display:");
                if ui.selectable_label(self.display_format == DisplayFormat::Dec, "Dec").clicked() {
                    self.display_format = DisplayFormat::Dec;
                }
                if ui.selectable_label(self.display_format == DisplayFormat::Hex, "Hex").clicked() {
                    self.display_format = DisplayFormat::Hex;
                }
                if ui.selectable_label(self.display_format == DisplayFormat::Bits, "Bits").clicked() {
                    self.display_format = DisplayFormat::Bits;
                }
                // when polling, show numeric format toggles for right-side values
                if self.poll_flag.load(Ordering::SeqCst) {
                    ui.separator();
                    ui.label("Num:");
                    if ui.selectable_label(self.num_format == NumFormat::Dec, "Dec").clicked() {
                        self.num_format = NumFormat::Dec;
                    }
                    if ui.selectable_label(self.num_format == NumFormat::Hex, "Hex").clicked() {
                        self.num_format = NumFormat::Hex;
                    }
                }
            });

            ui.separator();
            // device values table (Start addr .. Start+count-1)
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for (i, &w) in self.last_read.iter().enumerate() {
                    let addr = self.addr + i;
                    ui.horizontal(|ui| {
                        ui.label(format!("{}{}", self.key, addr));
                        // If polling is active, always show bits and numeric (left of bits) in selected num_format
                        if self.poll_flag.load(std::sync::atomic::Ordering::SeqCst) {
                            // numeric value left
                            match self.num_format {
                                NumFormat::Dec => { ui.label(format!("{}", w)); }
                                NumFormat::Hex => { ui.label(format!("0x{:04X}", w)); }
                            }
                            // then bits
                            for b in (0..16).rev() {
                                let bit = (w >> b) & 1;
                                let col = if bit == 1 { Color32::from_rgb(0, 122, 204) } else { Color32::WHITE };
                                let mut btn = egui::Button::new("");
                                btn = btn.fill(col).min_size(Vec2::new(14.0, 14.0));
                                let _ = ui.add(btn);
                            }
                        } else {
                            // Not polling: respect display_format selection
                            match self.display_format {
                                DisplayFormat::Dec => { ui.label(format!("{}", w)); }
                                DisplayFormat::Hex => { ui.label(format!("0x{:04X}", w)); }
                                DisplayFormat::Bits => {
                                    for b in (0..16).rev() {
                                        let bit = (w >> b) & 1;
                                        let col = if bit == 1 { Color32::from_rgb(0, 122, 204) } else { Color32::WHITE };
                                        let mut btn = egui::Button::new("");
                                        btn = btn.fill(col).min_size(Vec2::new(14.0, 14.0));
                                        let _ = ui.add(btn);
                                    }
                                }
                            }
                        }
                    });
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
