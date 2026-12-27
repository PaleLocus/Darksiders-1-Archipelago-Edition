#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod overlay;
mod theme;
mod yaml;

use eframe::egui::{self, Color32, RichText, Stroke};
use futures_util::SinkExt;
use overlay::{FeedKind, OverlayHandle};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use yawc::{close::CloseCode, CompressionLevel, Frame, OpCode, Options, WebSocket};
use yaml::{ChestShuffle, Goal, YamlOptions};

const DEFAULT_GAME_DIR: &str = r"D:\SteamLibrary\steamapps\common\Darksiders Warmastered Edition";
const DEFAULT_IPC_ADDR: &str = "127.0.0.1:38282";
const GAME_EXE: &str = "darksiders1.exe";
const PROXY_NAME: &str = "dinput8.dll";
const PROXY_MARKER_FILE: &str = ".ds1_ap_proxy";
const AP_GAME_NAME: &str = "Darksiders Warmastered Edition";
const STEAM_APP_ID: &str = "462780";
const EMBEDDED_CORE_DLL: &[u8] = include_bytes!("../../../target/release/ds1_core.dll");
const SECRET_CHIME_MP3: &[u8] = include_bytes!("../assets/secret_chime.mp3");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Play,
    Tracker,
    Yaml,
    Debug,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrackerFilter {
    Remaining,
    All,
    Checked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct LauncherConfig {
    server: String,
    slot: String,
    password: String,
    game_dir: String,
    overlay_visible: bool,
    overlay_debug: bool,
    overlay_x: i32,
    overlay_y: i32,
    auto_save_on_grant: bool,
    yaml: YamlOptions,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            server: "archipelago.gg:38281".to_string(),
            slot: "War".to_string(),
            password: String::new(),
            game_dir: DEFAULT_GAME_DIR.to_string(),
            overlay_visible: true,
            overlay_debug: true,
            overlay_x: 18,
            overlay_y: 18,
            auto_save_on_grant: true,
            yaml: YamlOptions::default(),
        }
    }
}

enum UiEvent {
    Log(String),
    ApState(String),
    CoreState(String),
    InGame(bool),
    CoverLoaded { image: egui::ColorImage, is_banner: bool },
    CoverMissing,
    ApStopped,
}

#[derive(Default)]
struct LiveBridge {
    seed_key: String,
    killsanity_targets: Vec<u32>,
    location_ids: HashMap<String, i64>,
    location_regions: HashMap<String, String>,
    by_rid_lid_oid: HashMap<(u16, u16, u32), (String, i64)>,
    by_rid_oid: HashMap<(u16, u32), (String, i64)>,
    artifact_locs: HashMap<String, Vec<(String, i64)>>,
    boss_locs: Vec<(String, i64)>,
    sword_shard_locs: Vec<(String, i64)>,
    sent_checks: HashSet<i64>,
    outgoing_checks: Vec<i64>,
    outgoing_chat: Vec<String>,
    death_link_enabled: bool,
    has_armageddon_blade: bool,
    outgoing_deathlink: bool,
    deathlink_suppress_until: Option<std::time::Instant>,
    pending_actions: VecDeque<(Option<usize>, String, String)>,
    auto_save_on_grant: bool,
    autosave_due_at: Option<std::time::Instant>,
    autosave_retries: u8,
}

struct LauncherApp {
    tab: Tab,
    debug_unlocked: bool,
    secret_buf: String,
    tracker_filter: TrackerFilter,
    tracker_search: String,
    config: LauncherConfig,
    logs: VecDeque<String>,
    chat_input: String,
    ap_state: String,
    core_state: String,
    in_game: bool,
    ap_cancel: Option<Arc<AtomicBool>>,
    poll_stop: Arc<AtomicBool>,
    bridge: Arc<Mutex<LiveBridge>>,
    overlay: OverlayHandle,
    cover_tex: Option<egui::TextureHandle>,
    cover_is_banner: bool,
    cover_loading: bool,
    loaded_cover_dir: String,
    tx: Sender<UiEvent>,
    rx: Receiver<UiEvent>,
}

impl LauncherApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_darksiders_theme(&cc.egui_ctx);
        let (tx, rx) = mpsc::channel();
        let config = load_config();
        let overlay = OverlayHandle::spawn();
        overlay.set_visible(config.overlay_visible);
        overlay.set_show_debug(config.overlay_debug);
        overlay.set_pos(config.overlay_x, config.overlay_y);
        let poll_stop = Arc::new(AtomicBool::new(false));
        let bridge = Arc::new(Mutex::new(LiveBridge {
            auto_save_on_grant: config.auto_save_on_grant,
            ..Default::default()
        }));
        spawn_core_poller(
            tx.clone(),
            cc.egui_ctx.clone(),
            overlay.clone(),
            bridge.clone(),
            poll_stop.clone(),
        );
        let mut app = Self {
            tab: Tab::Play,
            debug_unlocked: false,
            secret_buf: String::new(),
            tracker_filter: TrackerFilter::Remaining,
            tracker_search: String::new(),
            config,
            logs: VecDeque::with_capacity(250),
            chat_input: String::new(),
            ap_state: "Disconnected".to_string(),
            core_state: "Offline".to_string(),
            in_game: false,
            ap_cancel: None,
            poll_stop,
            bridge,
            overlay,
            cover_tex: None,
            cover_is_banner: false,
            cover_loading: false,
            loaded_cover_dir: String::new(),
            tx,
            rx,
        };
        app.push_log("Darksiders Warmastered AP Launcher ready. (F8 HUD, F9 Debug)");
        app.overlay.push(FeedKind::Info, "Overlay active (F8 hide, F9 debug)");
        app.trigger_cover_load(&cc.egui_ctx);
        app
    }

    fn trigger_cover_load(&mut self, ctx: &egui::Context) {
        let dir = self.config.game_dir.trim().to_string();
        if self.cover_loading || dir == self.loaded_cover_dir {
            return;
        }
        self.loaded_cover_dir = dir.clone();
        self.cover_loading = true;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            if let Some(img) = theme::load_banner_image() {
                let _ = tx.send(UiEvent::CoverLoaded { image: img, is_banner: true });
            } else if let Some(img) = theme::load_cover_image(Path::new(&dir)) {
                let _ = tx.send(UiEvent::CoverLoaded { image: img, is_banner: false });
            } else {
                let _ = tx.send(UiEvent::CoverMissing);
            }
            ctx.request_repaint();
        });
    }

    fn push_log(&mut self, line: impl Into<String>) {
        if self.logs.len() >= 250 {
            self.logs.pop_front();
        }
        self.logs.push_back(line.into());
    }

    fn game_dir(&self) -> PathBuf {
        PathBuf::from(self.config.game_dir.trim())
    }

    fn game_exe_valid(&self) -> bool {
        self.game_dir().join(GAME_EXE).is_file()
    }

    fn proxy_status(&self) -> (&'static str, Color32) {
        let dll = self.game_dir().join(PROXY_NAME);
        let marker = self.game_dir().join(PROXY_MARKER_FILE);
        if dll.is_file() && marker.is_file() {
            if proxy_needs_update(&dll) {
                ("Update available", theme::EMBER)
            } else {
                ("Installed", theme::OK_GREEN)
            }
        } else if dll.is_file() {
            ("Foreign DLL present", theme::CRIMSON_BRIGHT)
        } else {
            ("Not installed", theme::ASH)
        }
    }

    fn install_proxy(&mut self) {
        if !self.game_exe_valid() {
            self.push_log("Cannot install: darksiders1.exe not found in game folder.");
            return;
        }
        let target = self.game_dir().join(PROXY_NAME);
        let marker = self.game_dir().join(PROXY_MARKER_FILE);
        if target.is_file() && !marker.is_file() {
            self.push_log("Refusing to overwrite an existing dinput8.dll not installed by us.");
            return;
        }
        match fs::write(&target, EMBEDDED_CORE_DLL) {
            Ok(_) => {
                let _ = fs::write(&marker, "ds1-core\n");
                self.push_log(format!(
                    "Installed embedded proxy ({} bytes) -> {}",
                    EMBEDDED_CORE_DLL.len(),
                    target.display()
                ));
            }
            Err(err) if err.kind() == ErrorKind::PermissionDenied => {
                self.push_log("Failed to install proxy: file is locked. Close Darksiders first and retry.");
            }
            Err(err) => self.push_log(format!("Failed to install proxy DLL: {err}")),
        }
    }

    fn uninstall_proxy(&mut self) {
        let target = self.game_dir().join(PROXY_NAME);
        let marker = self.game_dir().join(PROXY_MARKER_FILE);
        if !marker.is_file() {
            self.push_log("No managed dinput8.dll proxy found to remove.");
            return;
        }
        match fs::remove_file(&target) {
            Ok(_) => {
                let _ = fs::remove_file(&marker);
                self.push_log("Removed dinput8.dll proxy cleanly.");
            }
            Err(err) if err.kind() == ErrorKind::PermissionDenied => {
                self.push_log("Failed to remove proxy: file is locked. Close Darksiders first and retry.");
            }
            Err(err) => self.push_log(format!("Failed to remove proxy DLL: {err}")),
        }
    }

    fn launch_game(&mut self, ctx: &egui::Context) {
        if self.proxy_status().0 == "Update available" {
            self.install_proxy();
        }
        ctx.open_url(egui::OpenUrl::new_tab(format!("steam://rungameid/{STEAM_APP_ID}")));
        self.push_log(format!("Requested Steam launch (AppID {STEAM_APP_ID})."));
    }

    fn send_core_cmd(&self, ctx: &egui::Context, cmd_json: &'static str) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let overlay = self.overlay.clone();
        thread::spawn(move || {
            let Ok(mut stream) = TcpStream::connect_timeout(
                &DEFAULT_IPC_ADDR.parse().expect("valid ipc addr"),
                Duration::from_millis(800),
            ) else {
                let _ = tx.send(UiEvent::CoreState("Offline".into()));
                let _ = tx.send(UiEvent::Log("ds1-core IPC offline (game not running or proxy not loaded).".into()));
                overlay.update_debug(|d| d.core_state = "Offline".into());
                ctx.request_repaint();
                return;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(8)));
            if let Err(err) = stream.write_all(format!("{cmd_json}\n").as_bytes()) {
                let _ = tx.send(UiEvent::Log(format!("CORE write error: {err}")));
                ctx.request_repaint();
                return;
            }
            let _ = stream.flush();
            let mut line = String::new();
            let _ = BufReader::new(stream).read_line(&mut line);
            let trimmed = line.trim();
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                let base = val.get("game_base_hex").and_then(|v| v.as_str()).map(str::to_string);
                let build = val.get("build").and_then(|v| v.as_str()).map(str::to_string);
                let hooks = val.get("hooks_installed").and_then(|v| v.as_bool());
                overlay.update_debug(|d| {
                    d.core_state = "Online".into();
                    if let Some(b) = base {
                        d.base_addr = b;
                    }
                    if let Some(id) = build {
                        d.build_id = id;
                    }
                    if let Some(h) = hooks {
                        d.hooks_status = if h { "attached".into() } else { "pending".into() };
                    }
                });
                if val.get("event").and_then(|v| v.as_str()) == Some("symbols") {
                    let c_ok = val.get("classes").and_then(|v| v.as_array()).map(|a| {
                        a.iter().filter(|e| e.get("looks_valid").and_then(|b| b.as_bool()) == Some(true)).count()
                    }).unwrap_or(0);
                    let c_tot = val.get("classes").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                    overlay.push(FeedKind::Info, format!("Symbols verified: {c_ok}/{c_tot} class vtables OK"));
                }
            }
            let _ = tx.send(UiEvent::CoreState("Online".into()));
            let _ = tx.send(UiEvent::Log(format!("CORE << {trimmed}")));
            ctx.request_repaint();
        });
    }

    fn disconnect_ap(&mut self) {
        if let Some(flag) = self.ap_cancel.take() {
            flag.store(true, Ordering::SeqCst);
            self.ap_state = "Disconnecting...".to_string();
            self.push_log("Disconnecting from Archipelago server...");
        }
    }

    fn connect_ap(&mut self, ctx: &egui::Context) {
        if !self.in_game {
            self.push_log("Load into a save in Darksiders before connecting to Archipelago.");
            return;
        }
        if self.ap_cancel.is_some() {
            self.push_log("Already connected or connecting. Disconnect first.");
            return;
        }
        let server = self.config.server.trim().to_string();
        let slot = self.config.slot.trim().to_string();
        let password = self.config.password.clone();
        if server.is_empty() || slot.is_empty() {
            self.push_log("Server address and player slot are required.");
            return;
        }
        save_config(&self.config);
        let cancel = Arc::new(AtomicBool::new(false));
        self.ap_cancel = Some(cancel.clone());
        self.ap_state = "Connecting...".to_string();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let overlay = self.overlay.clone();
        let bridge = self.bridge.clone();
        let my_slot = slot.clone();
        let initial_death_link = self.config.yaml.death_link;
        overlay.update_debug(|d| d.ap_state = "Connecting...".into());

        thread::spawn(move || {
            let emit_overlay = overlay.clone();
            let emit = |evt: UiEvent| {
                if let UiEvent::ApState(ref st) = evt {
                    emit_overlay.update_debug(|d| d.ap_state = st.clone());
                }
                let _ = tx.send(evt);
                ctx.request_repaint();
            };
            let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(rt) => rt,
                Err(err) => {
                    emit(UiEvent::Log(format!("Tokio init error: {err}")));
                    emit(UiEvent::ApState("Failed".into()));
                    emit(UiEvent::ApStopped);
                    return;
                }
            };
            rt.block_on(async move {
                let url = resolve_ws_url(&server);
                emit(UiEvent::Log(format!("Connecting to {url} as {slot}...")));
                let Ok(parsed_url) = url.parse() else {
                    emit(UiEvent::Log(format!("Invalid WebSocket URL: {url}")));
                    emit(UiEvent::ApState("Disconnected".into()));
                    emit(UiEvent::ApStopped);
                    return;
                };
                let ws_opts = Options::default()
                    .with_compression_level(CompressionLevel::fast())
                    .client_no_context_takeover();
                let Ok(mut ws) = WebSocket::connect(parsed_url)
                    .with_options(ws_opts)
                    .await
                    .map_err(|e| {
                        emit(UiEvent::Log(format!("WebSocket error: {e}")));
                        emit(UiEvent::ApState("Disconnected".into()));
                        emit(UiEvent::ApStopped);
                    }) else {
                    return;
                };
                emit(UiEvent::ApState("Awaiting RoomInfo".into()));
                let mut sent_connect = false;
                let mut seed_name = String::from("default");
                let mut applied_indices = HashSet::<usize>::new();
                let mut player_names = HashMap::<String, String>::new();
                let mut player_games = HashMap::<i64, String>::new();
                let mut item_names = HashMap::<(String, String), String>::new();
                let mut location_names = HashMap::<(String, String), String>::new();
                let mut pending_prints = Vec::<serde_json::Value>::new();
                let mut got_datapackage = false;
                let mut got_connected = false;
                let mut my_slot_id: i64 = 0;
                loop {
                    if cancel.load(Ordering::SeqCst) {
                        let _ = ws.send(Frame::close(CloseCode::Normal, "")).await;
                        emit(UiEvent::Log("Disconnected from AP server.".into()));
                        break;
                    }
                    let checks_to_send: Vec<i64> = {
                        bridge
                            .lock()
                            .map(|mut b| b.outgoing_checks.drain(..).collect())
                            .unwrap_or_default()
                    };
                    if !checks_to_send.is_empty() && got_connected {
                        let pkt = serde_json::json!([{
                            "cmd": "LocationChecks",
                            "locations": checks_to_send
                        }])
                        .to_string();
                        if let Err(err) = ws.send(Frame::text(pkt)).await {
                            emit(UiEvent::Log(format!("Failed to send LocationChecks: {err}")));
                        }
                    }
                    let chats_to_send: Vec<String> = {
                        bridge
                            .lock()
                            .map(|mut b| b.outgoing_chat.drain(..).collect())
                            .unwrap_or_default()
                    };
                    if got_connected {
                        for text in chats_to_send {
                            let pkt = serde_json::json!([{
                                "cmd": "Say",
                                "text": text
                            }])
                            .to_string();
                            if let Err(err) = ws.send(Frame::text(pkt)).await {
                                emit(UiEvent::Log(format!("Failed to send chat: {err}")));
                            }
                        }
                        let send_dl = bridge
                            .lock()
                            .ok()
                            .and_then(|mut b| {
                                if b.outgoing_deathlink {
                                    b.outgoing_deathlink = false;
                                    Some(b.death_link_enabled)
                                } else {
                                    None
                                }
                            })
                            .unwrap_or(false);
                        if send_dl {
                            let now_secs = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs_f64())
                                .unwrap_or(0.0);
                            let pkt = serde_json::json!([{
                                "cmd": "Bounce",
                                "tags": ["DeathLink"],
                                "data": {
                                    "time": now_secs,
                                    "cause": format!("{my_slot} fell in Darksiders."),
                                    "source": my_slot,
                                }
                            }])
                            .to_string();
                            if let Err(err) = ws.send(Frame::text(pkt)).await {
                                emit(UiEvent::Log(format!("Failed to send DeathLink: {err}")));
                            } else {
                                emit(UiEvent::Log("DeathLink sent to multiworld!".into()));
                                overlay.push(FeedKind::Error, "DeathLink SENT!");
                            }
                        }
                    }
                    let next_msg = tokio::time::timeout(Duration::from_millis(200), ws.next_frame()).await;
                    let msg = match next_msg {
                        Ok(Ok(frame)) => frame,
                        Ok(Err(err)) => {
                            emit(UiEvent::Log(format!("AP error: {err}")));
                            break;
                        }
                        Err(_) => continue,
                    };
                    match msg.opcode() {
                        OpCode::Text => {
                            let txt = String::from_utf8_lossy(msg.payload()).into_owned();
                            if let Ok(packets) = serde_json::from_str::<Vec<serde_json::Value>>(&txt) {
                                for pkt in packets {
                                    match pkt.get("cmd").and_then(|v| v.as_str()) {
                                        Some("RoomInfo") if !sent_connect => {
                                            sent_connect = true;
                                            if let Some(sn) = pkt.get("seed_name").and_then(|v| v.as_str()) {
                                                seed_name = sn.to_string();
                                            }
                                            let key = format!("{seed_name}:{my_slot}");
                                            applied_indices = load_ledger(&key);
                                            if let Ok(mut b) = bridge.lock() {
                                                b.seed_key = key;
                                                b.sent_checks.clear();
                                                b.outgoing_checks.clear();
                                                b.pending_actions.clear();
                                                b.has_armageddon_blade = false;
                                            }
                                            let games: Vec<String> = pkt
                                                .get("games")
                                                .and_then(|v| v.as_array())
                                                .map(|arr| {
                                                    arr.iter().filter_map(|g| g.as_str().map(str::to_string)).collect()
                                                })
                                                .unwrap_or_default();
                                            let dp_pkt = if games.is_empty() {
                                                serde_json::json!([{"cmd": "GetDataPackage"}]).to_string()
                                            } else {
                                                serde_json::json!([{"cmd": "GetDataPackage", "games": games}]).to_string()
                                            };
                                            let _ = ws.send(Frame::text(dp_pkt)).await;
                                            let connect_pkt = build_connect_packet(&slot, &password, initial_death_link);
                                            if let Err(err) = ws.send(Frame::text(connect_pkt)).await {
                                                emit(UiEvent::Log(format!("Send Connect failed: {err}")));
                                                break;
                                            }
                                            emit(UiEvent::ApState("Authenticating...".into()));
                                        }
                                        Some("DataPackage") => {
                                            if let Some(games) = pkt.get("data").and_then(|d| d.get("games")).and_then(|g| g.as_object()) {
                                                for (game_name, gval) in games {
                                                    if let Some(items) = gval.get("item_name_to_id").and_then(|v| v.as_object()) {
                                                        for (iname, iid) in items {
                                                            if let Some(id) = iid.as_i64() {
                                                                item_names.insert((game_name.clone(), id.to_string()), iname.clone());
                                                            }
                                                        }
                                                    }
                                                    if let Some(locs) = gval.get("location_name_to_id").and_then(|v| v.as_object()) {
                                                        for (lname, lid) in locs {
                                                            if let Some(id) = lid.as_i64() {
                                                                location_names.insert((game_name.clone(), id.to_string()), lname.clone());
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                            got_datapackage = true;
                                            if got_connected {
                                                for queued in pending_prints.drain(..) {
                                                    let (kind, line) = format_print_json(
                                                        &queued,
                                                        &my_slot,
                                                        &player_names,
                                                        &player_games,
                                                        &item_names,
                                                        &location_names,
                                                    );
                                                    if !line.is_empty() {
                                                        emit(UiEvent::Log(line.clone()));
                                                        overlay.push(kind, line);
                                                    }
                                                }
                                            }
                                        }
                                        Some("Connected") => {
                                            got_connected = true;
                                            if let Some(s) = pkt.get("slot").and_then(|v| v.as_i64()) {
                                                my_slot_id = s;
                                            }
                                            if let Some(players) = pkt.get("players").and_then(|v| v.as_array()) {
                                                for p in players {
                                                    if let (Some(slot_id), Some(alias)) = (
                                                        p.get("slot").and_then(|v| v.as_i64()),
                                                        p.get("alias").or_else(|| p.get("name")).and_then(|v| v.as_str()),
                                                    ) {
                                                        player_names.insert(slot_id.to_string(), alias.to_string());
                                                    }
                                                }
                                            }
                                            if let Some(slot_info) = pkt.get("slot_info").and_then(|v| v.as_object()) {
                                                for (slot_key, info) in slot_info {
                                                    if let (Ok(sid), Some(gname)) = (
                                                        slot_key.parse::<i64>(),
                                                        info.get("game").and_then(|v| v.as_str()),
                                                    ) {
                                                        player_games.insert(sid, gname.to_string());
                                                    }
                                                }
                                            }
                                            if let Some(slot_data) = pkt.get("slot_data").and_then(|v| v.as_object()) {
                                                if let Ok(mut b) = bridge.lock() {
                                                    b.killsanity_targets = slot_data
                                                        .get("killsanity_targets")
                                                        .and_then(|v| v.as_array())
                                                        .map(|arr| {
                                                            arr.iter().filter_map(|n| n.as_u64().map(|x| x as u32)).collect()
                                                        })
                                                        .unwrap_or_default();
                                                    b.location_ids.clear();
                                                    b.location_regions.clear();
                                                    b.by_rid_lid_oid.clear();
                                                    b.by_rid_oid.clear();
                                                    b.artifact_locs.clear();
                                                    b.boss_locs.clear();
                                                    b.sword_shard_locs.clear();
                                                    b.outgoing_deathlink = false;
                                                    b.death_link_enabled = slot_data
                                                        .get("death_link")
                                                        .and_then(|v| v.as_bool())
                                                        .unwrap_or(initial_death_link);
                                                    if let Some(locs) = slot_data.get("locations").and_then(|v| v.as_object()) {
                                                        for (lname, linfo) in locs {
                                                            if let Some(id) = linfo.get("id").and_then(|v| v.as_i64()) {
                                                                b.location_ids.insert(lname.clone(), id);
                                                                let region = linfo
                                                                    .get("region")
                                                                    .and_then(|v| v.as_str())
                                                                    .map(str::to_string)
                                                                    .unwrap_or_else(|| {
                                                                        lname
                                                                            .split(" - ")
                                                                            .next()
                                                                            .unwrap_or("Other")
                                                                            .to_string()
                                                                    });
                                                                b.location_regions.insert(lname.clone(), region);
                                                                let kind = linfo.get("kind").and_then(|v| v.as_str()).unwrap_or("");
                                                                if kind == "artifact" {
                                                                    let tier = if lname.contains("Master") {
                                                                        "Overlord Artifact"
                                                                    } else if lname.contains("General") {
                                                                        "Champion Artifact"
                                                                    } else {
                                                                        "Soldier Artifact"
                                                                    };
                                                                    b.artifact_locs
                                                                        .entry(tier.to_string())
                                                                        .or_default()
                                                                        .push((lname.clone(), id));
                                                                } else if kind == "boss" && lname.contains("Demon Heart") {
                                                                    b.boss_locs.push((lname.clone(), id));
                                                                } else if lname.contains("Armageddon Blade Shard") {
                                                                    b.sword_shard_locs.push((lname.clone(), id));
                                                                }
                                                                if let Some(o) = linfo.get("oid").and_then(|v| v.as_u64()).map(|x| x as u32) {
                                                                    let r = linfo.get("rid").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
                                                                    let l = linfo.get("lid").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
                                                                    b.by_rid_lid_oid.entry((r, l, o)).or_insert_with(|| (lname.clone(), id));
                                                                    b.by_rid_oid.entry((r, o)).or_insert_with(|| (lname.clone(), id));
                                                                }
                                                            }
                                                        }
                                                    }
                                                    if let Some(checked) = pkt.get("checked_locations").and_then(|v| v.as_array()) {
                                                        for id in checked.iter().filter_map(|v| v.as_i64()) {
                                                            b.sent_checks.insert(id);
                                                        }
                                                    }
                                                    let mut claimed_shop_hashes = Vec::new();
                                                    for (loc_name, hash) in [
                                                        ("Vulgrim - Stoneskin Purchase", "0x09904A7B70EA1DFF"),
                                                        ("Vulgrim - Immolation Purchase", "0x50386D3BCCFC37FB"),
                                                        ("Vulgrim - Affliction Purchase", "0x5982B7E47AF7107B"),
                                                        ("Vulgrim - Scythe Purchase", "0x1254DC408F858045"),
                                                        ("Vulgrim - Harvester Purchase", "0xA85C422215D8A938"),
                                                    ] {
                                                        if let Some(&loc_id) = b.location_ids.get(loc_name) {
                                                            if b.sent_checks.contains(&loc_id) {
                                                                claimed_shop_hashes.push(hash);
                                                            }
                                                        }
                                                    }
                                                    b.pending_actions.push_back((
                                                        None,
                                                        "Vanilla Item Blocker".to_string(),
                                                        randomized_suppression_cmd(&claimed_shop_hashes),
                                                    ));
                                                    if !b.killsanity_targets.is_empty() {
                                                        emit(UiEvent::Log(format!(
                                                            "Loaded {} Killsanity target(s).",
                                                            b.killsanity_targets.len()
                                                        )));
                                                    }
                                                }
                                            }
                                            emit(UiEvent::ApState("Connected".into()));
                                            emit(UiEvent::Log(format!("Connected as {my_slot}!")));
                                            overlay.push(FeedKind::Info, format!("Connected to Archipelago as {my_slot}"));
                                            let dl_on = bridge.lock().map(|b| b.death_link_enabled).unwrap_or(false);
                                            if dl_on {
                                                let upd = serde_json::json!([{
                                                    "cmd": "ConnectUpdate",
                                                    "tags": ["AP", "DeathLink"]
                                                }])
                                                .to_string();
                                                let _ = ws.send(Frame::text(upd)).await;
                                                emit(UiEvent::Log("DeathLink enabled.".into()));
                                            }
                                            let scout_ids: Vec<i64> = bridge
                                                .lock()
                                                .map(|b| {
                                                    b.location_ids
                                                        .iter()
                                                        .filter(|(n, _)| n.starts_with("Vulgrim - "))
                                                        .map(|(_, &id)| id)
                                                        .collect()
                                                })
                                                .unwrap_or_default();
                                            if !scout_ids.is_empty() {
                                                let scout_pkt = serde_json::json!([{
                                                    "cmd": "LocationScouts",
                                                    "locations": scout_ids,
                                                    "create_as_hint": 0
                                                }])
                                                .to_string();
                                                let _ = ws.send(Frame::text(scout_pkt)).await;
                                            }
                                            if got_datapackage {
                                                for queued in pending_prints.drain(..) {
                                                    let (kind, line) = format_print_json(
                                                        &queued,
                                                        &my_slot,
                                                        &player_names,
                                                        &player_games,
                                                        &item_names,
                                                        &location_names,
                                                    );
                                                    if !line.is_empty() {
                                                        emit(UiEvent::Log(line.clone()));
                                                        overlay.push(kind, line);
                                                    }
                                                }
                                            }
                                        }
                                        Some("ConnectionRefused") => {
                                            let reasons = pkt.get("errors").map(|v| v.to_string()).unwrap_or_default();
                                            emit(UiEvent::ApState("Refused".into()));
                                            emit(UiEvent::Log(format!("Connection refused: {reasons}")));
                                            overlay.push(FeedKind::Error, format!("AP refused: {reasons}"));
                                        }
                                        Some("Bounced") => {
                                            let is_dl = pkt
                                                .get("tags")
                                                .and_then(|v| v.as_array())
                                                .map(|arr| arr.iter().any(|t| t.as_str() == Some("DeathLink")))
                                                .unwrap_or(false);
                                            if is_dl {
                                                let source = pkt
                                                    .get("data")
                                                    .and_then(|d| d.get("source"))
                                                    .and_then(|v| v.as_str())
                                                    .unwrap_or("unknown");
                                                let cause = pkt
                                                    .get("data")
                                                    .and_then(|d| d.get("cause"))
                                                    .and_then(|v| v.as_str())
                                                    .unwrap_or("DeathLink triggered");
                                                if source != my_slot {
                                                    let dl_active = bridge
                                                        .lock()
                                                        .map(|b| b.death_link_enabled)
                                                        .unwrap_or(false);
                                                    if dl_active {
                                                        if let Ok(mut b) = bridge.lock() {
                                                            b.deathlink_suppress_until = Some(
                                                                std::time::Instant::now() + Duration::from_secs(10),
                                                            );
                                                            b.pending_actions.push_back((
                                                                None,
                                                                format!("DeathLink ({source})"),
                                                                "{\"cmd\":\"kill_player\"}".to_string(),
                                                            ));
                                                        }
                                                        let msg = format!("DeathLink from {source}: {cause}");
                                                        emit(UiEvent::Log(msg.clone()));
                                                        overlay.push(FeedKind::Error, msg);
                                                    }
                                                }
                                            }
                                        }
                                        Some("PrintJSON") => {
                                            if !got_datapackage || !got_connected {
                                                pending_prints.push(pkt);
                                            } else {
                                                let (kind, line) = format_print_json(
                                                    &pkt,
                                                    &my_slot,
                                                    &player_names,
                                                    &player_games,
                                                    &item_names,
                                                    &location_names,
                                                );
                                                if !line.is_empty() {
                                                    emit(UiEvent::Log(line.clone()));
                                                    overlay.push(kind, line);
                                                }
                                            }
                                        }
                                        Some("LocationInfo") => {
                                            if let Some(locs) = pkt.get("locations").and_then(|v| v.as_array()) {
                                                let rev_locs: HashMap<i64, String> = bridge
                                                    .lock()
                                                    .map(|b| b.location_ids.iter().map(|(k, &v)| (v, k.clone())).collect())
                                                    .unwrap_or_default();
                                                let mut entries: HashMap<String, String> = HashMap::new();
                                                let mut scouted = 0usize;
                                                for entry in locs {
                                                    let Some(loc_id) = entry.get("location").and_then(|v| v.as_i64()) else {
                                                        continue;
                                                    };
                                                    let Some(item_id) = entry.get("item").and_then(|v| v.as_i64()) else {
                                                        continue;
                                                    };
                                                    let pid = entry.get("player").and_then(|v| v.as_i64()).unwrap_or(my_slot_id);
                                                    let Some(loc_name) = rev_locs.get(&loc_id) else {
                                                        continue;
                                                    };
                                                    let Some((title_key, desc_keys)) = vulgrim_loc_keys(loc_name) else {
                                                        continue;
                                                    };
                                                    let target_game = player_games
                                                        .get(&pid)
                                                        .map(String::as_str)
                                                        .unwrap_or(AP_GAME_NAME);
                                                    let item_name = item_names
                                                        .get(&(target_game.to_string(), item_id.to_string()))
                                                        .cloned()
                                                        .unwrap_or_else(|| format!("Item #{item_id}"));
                                                    let player_name = player_names
                                                        .get(&pid.to_string())
                                                        .cloned()
                                                        .unwrap_or_else(|| format!("P{pid}"));
                                                    let label = if pid == my_slot_id {
                                                        item_name.clone()
                                                    } else {
                                                        format!("{item_name} ({player_name})")
                                                    };
                                                    let desc = format!("AP: {item_name} for {player_name}\n{loc_name}");
                                                    entries.insert(title_key.to_string(), label);
                                                    for &dk in desc_keys {
                                                        entries.insert(dk.to_string(), desc.clone());
                                                    }
                                                    scouted += 1;
                                                }
                                                if !entries.is_empty() {
                                                    let cmd = serde_json::json!({
                                                        "cmd": "set_loc_overrides",
                                                        "entries": entries,
                                                    })
                                                    .to_string();
                                                    if let Ok(mut b) = bridge.lock() {
                                                        b.pending_actions.push_back((
                                                            None,
                                                            format!("Vulgrim Shop Labels ({scouted})"),
                                                            cmd,
                                                        ));
                                                    }
                                                    emit(UiEvent::Log(format!(
                                                        "Scouted {scouted} Vulgrim shop slot(s) for in-game labels."
                                                    )));
                                                }
                                            }
                                        }
                                        Some("ReceivedItems") => {
                                            if let Some(items) = pkt.get("items").and_then(|v| v.as_array()) {
                                                let base_index = pkt.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                                                if !items.is_empty() {
                                                    let my_game = player_games
                                                        .get(&my_slot_id)
                                                        .map(String::as_str)
                                                        .unwrap_or(AP_GAME_NAME);
                                                    let mut queued_names = Vec::new();
                                                    for (offset, it) in items.iter().enumerate() {
                                                        let Some(id) = it.get("item").and_then(|v| v.as_i64()) else {
                                                            continue;
                                                        };
                                                        let name = item_names
                                                            .get(&(my_game.to_string(), id.to_string()))
                                                            .cloned()
                                                            .unwrap_or_else(|| id.to_string());
                                                        let item_index = base_index + offset;
                                                        queued_names.push(name.clone());
                                                        if name == "Armageddon Blade" {
                                                            if let Ok(mut b) = bridge.lock() {
                                                                if !b.has_armageddon_blade {
                                                                    b.has_armageddon_blade = true;
                                                                    emit(UiEvent::Log(
                                                                        "Armageddon Blade acquired — adaptive traps jumped to at least Pre-Hardest (Tier 2)!".into(),
                                                                    ));
                                                                }
                                                            }
                                                        }
                                                        let auto_locs: &[&str] = match name.as_str() {
                                                            "Scythe" => &["Vulgrim - Scythe Purchase"],
                                                            "Harvester" => &["Vulgrim - Harvester Purchase", "Vulgrim - Scythe Purchase"],
                                                            _ => &[],
                                                        };
                                                        for &auto_loc in auto_locs {
                                                            if let Ok(mut b) = bridge.lock() {
                                                                if let Some(&loc_id) = b.location_ids.get(auto_loc) {
                                                                    if b.sent_checks.insert(loc_id) {
                                                                        b.outgoing_checks.push(loc_id);
                                                                        let msg = format!("Auto-checked {auto_loc} (shop slot locked once {name} is owned)");
                                                                        emit(UiEvent::Log(msg.clone()));
                                                                        overlay.push(FeedKind::ItemSent, msg);
                                                                    }
                                                                }
                                                            }
                                                        }
                                                        if !applied_indices.contains(&item_index) {
                                                            let tier = bridge
                                                                .lock()
                                                                .map(|b| {
                                                                    adaptive_trap_tier(
                                                                        b.sent_checks.len(),
                                                                        b.location_ids.len(),
                                                                        b.has_armageddon_blade,
                                                                    )
                                                                })
                                                                .unwrap_or(0);
                                                            if let Some(cmd) = item_to_core_cmd(&name, tier) {
                                                                if matches!(name.as_str(), "Soul Drain Trap" | "Damage Trap" | "Ambush Trap") {
                                                                    emit(UiEvent::Log(format!(
                                                                        "Adaptive {name} triggered at Tier {tier} ({}).",
                                                                        trap_tier_label(tier)
                                                                    )));
                                                                }
                                                                if let Ok(mut b) = bridge.lock() {
                                                                    b.pending_actions.push_back((Some(item_index), name, cmd));
                                                                }
                                                                applied_indices.insert(item_index);
                                                            }
                                                        }
                                                    }
                                                    let msg = if queued_names.len() == 1 {
                                                        format!("Received: {}", queued_names[0])
                                                    } else if queued_names.len() <= 3 {
                                                        format!("Received: {}", queued_names.join(", "))
                                                    } else {
                                                        format!("Received {} items (incl. {})", queued_names.len(), queued_names[0])
                                                    };
                                                    emit(UiEvent::Log(msg.clone()));
                                                    overlay.push(FeedKind::ItemReceived, msg);
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            } else {
                                let preview: String = txt.chars().take(180).collect();
                                emit(UiEvent::Log(format!("AP << {preview}")));
                            }
                        }
                        OpCode::Close => break,
                        _ => {}
                    }
                }
                emit(UiEvent::ApState("Disconnected".into()));
                emit(UiEvent::ApStopped);
            });
        });
    }

    fn draw_header(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.trigger_cover_load(ctx);
        let full_w = ui.available_width();
        let (accent_rect, _) = ui.allocate_exact_size(egui::vec2(full_w, 2.5), egui::Sense::hover());
        ui.painter().rect_filled(accent_rect, 1.0, theme::ICE_BLUE);
        let right_half = egui::Rect::from_min_max(
            egui::pos2(accent_rect.center().x, accent_rect.min.y),
            accent_rect.max,
        );
        ui.painter().rect_filled(right_half, 1.0, theme::CRIMSON);
        egui::Frame::new()
            .fill(theme::CHARCOAL)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(egui::CornerRadius { nw: 0, ne: 0, sw: 6, se: 6 })
            .inner_margin(egui::Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if let Some(tex) = &self.cover_tex {
                        if self.cover_is_banner {
                            let h = 132.0;
                            let size = tex.size_vec2();
                            let w = if size.y > 0.0 { h * (size.x / size.y) } else { 234.0 };
                            let image = egui::Image::new(tex)
                                .fit_to_exact_size(egui::vec2(w, h))
                                .corner_radius(4.0);
                            ui.add(image);
                        } else {
                            let image = egui::Image::new(tex)
                                .fit_to_exact_size(egui::vec2(84.0, 84.0))
                                .corner_radius(4.0);
                            ui.add(image);
                        }
                    } else {
                        egui::Frame::new()
                            .fill(theme::PANEL_DARK)
                            .stroke(Stroke::new(1.0_f32, theme::ICE_BLUE))
                            .corner_radius(6.0)
                            .inner_margin(12.0)
                            .show(ui, |ui| {
                                ui.set_min_size(egui::vec2(64.0, 64.0));
                                ui.centered_and_justified(|ui| {
                                    ui.label(RichText::new("DS1").size(22.0).strong().color(theme::GOLD));
                                });
                            });
                    }
                    ui.add_space(16.0);
                    let (proxy_label, proxy_color) = self.proxy_status();
                    let exe_color = if self.game_exe_valid() { theme::OK_GREEN } else { theme::CRIMSON_BRIGHT };
                    let exe_label = if self.game_exe_valid() { "Found" } else { "Missing" };
                    let core_color = if self.core_state == "Online" { theme::OK_GREEN } else { theme::ASH };
                    let ap_color = if self.ap_state == "Connected" {
                        theme::OK_GREEN
                    } else if self.ap_state == "Disconnected" {
                        theme::EMBER
                    } else {
                        theme::ICE_BLUE
                    };
                    ui.vertical(|ui| {
                        if !self.cover_is_banner {
                            ui.label(
                                RichText::new("DARKSIDERS: WARMASTERED")
                                    .size(22.0)
                                    .strong()
                                    .color(theme::GOLD),
                            );
                            ui.label(
                                RichText::new("ARCHIPELAGO MULTIWORLD LAUNCHER")
                                    .size(11.5)
                                    .color(theme::ICE_BLUE),
                            );
                            ui.add_space(8.0);
                        } else {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("MULTIWORLD LIVE BRIDGE")
                                    .size(11.0)
                                    .strong()
                                    .color(theme::ICE_BLUE),
                            );
                            ui.label(
                                RichText::new("Darksiders Warmastered Edition  ·  cs:4334")
                                    .size(11.5)
                                    .color(theme::ASH),
                            );
                            ui.add_space(14.0);
                        }
                        egui::Grid::new("status_pills_grid")
                            .num_columns(2)
                            .spacing([8.0, 8.0])
                            .show(ui, |ui| {
                                status_badge(ui, "Game", exe_label, exe_color);
                                status_badge(ui, "Proxy", proxy_label, proxy_color);
                                ui.end_row();
                                status_badge(ui, "Core", &self.core_state, core_color);
                                status_badge(ui, "AP", &self.ap_state, ap_color);
                                ui.end_row();
                            });
                    });
                });
            });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (checked_n, total_n) = self
                .bridge
                .lock()
                .map(|b| (b.sent_checks.len(), b.location_ids.len()))
                .unwrap_or((0, 0));
            let tracker_label = if total_n > 0 {
                format!("TRACKER ({checked_n}/{total_n})")
            } else {
                "TRACKER".to_string()
            };
            let mut tabs = vec![
                (Tab::Play, "PLAY & CONNECT".to_string()),
                (Tab::Tracker, tracker_label),
                (Tab::Yaml, "CREATE PLAYER YAML".to_string()),
            ];
            if self.debug_unlocked {
                tabs.push((Tab::Debug, "DEBUG".to_string()));
            }
            for (tab, label) in tabs {
                let active = self.tab == tab;
                let btn = egui::Button::new(
                    RichText::new(label)
                        .size(12.5)
                        .strong()
                        .color(if active { Color32::WHITE } else { theme::ASH }),
                )
                .fill(if active { theme::ICE_DARK } else { theme::CHARCOAL })
                .stroke(Stroke::new(
                    1.0_f32,
                    if active { theme::ICE_BLUE } else { theme::BORDER_SUBTLE },
                ))
                .corner_radius(5.0);
                if ui.add(btn).clicked() {
                    self.tab = tab;
                }
            }
        });
        ui.add_space(6.0);
    }

    fn draw_play_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Frame::new()
            .fill(theme::CHARCOAL)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("CONNECTION").size(10.5).strong().color(theme::ICE_BLUE));
                ui.add_space(4.0);
                let field_w = (ui.available_width() - 108.0).max(200.0);
                egui::Grid::new("config_grid")
                    .num_columns(2)
                    .spacing([12.0, 7.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Game folder").color(theme::ASH));
                        if ui.add(egui::TextEdit::singleline(&mut self.config.game_dir).desired_width(field_w)).changed() {
                            self.loaded_cover_dir.clear();
                        }
                        ui.end_row();
                        ui.label(RichText::new("Server").color(theme::ASH));
                        ui.add(egui::TextEdit::singleline(&mut self.config.server).desired_width(field_w));
                        ui.end_row();
                        ui.label(RichText::new("Player slot").color(theme::ASH));
                        ui.add(egui::TextEdit::singleline(&mut self.config.slot).desired_width(field_w));
                        ui.end_row();
                        ui.label(RichText::new("Password").color(theme::ASH));
                        ui.add(egui::TextEdit::singleline(&mut self.config.password).password(true).desired_width(field_w));
                        ui.end_row();
                    });
            });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let launch_btn = egui::Button::new(RichText::new("Launch Game").strong().color(Color32::WHITE))
                .fill(theme::ICE_DARK)
                .stroke(Stroke::new(1.0_f32, theme::ICE_BLUE))
                .min_size(egui::vec2(130.0, 34.0));
            if ui.add(launch_btn).clicked() {
                self.launch_game(ctx);
            }
            if self.ap_cancel.is_none() {
                let fill = if self.in_game { theme::CRIMSON } else { theme::PANEL_DARK };
                let border = if self.in_game { theme::GOLD } else { theme::BORDER_SUBTLE };
                let text_color = if self.in_game { Color32::WHITE } else { theme::ASH };
                let connect = egui::Button::new(RichText::new("Connect AP").strong().color(text_color))
                    .fill(fill)
                    .stroke(Stroke::new(1.0_f32, border))
                    .min_size(egui::vec2(130.0, 34.0));
                let resp = ui.add_enabled(self.in_game, connect);
                if resp.clicked() {
                    self.connect_ap(ctx);
                }
                if !self.in_game {
                    resp.on_disabled_hover_text("Launch Darksiders and load into a save first.");
                }
            } else {
                let disc = egui::Button::new(RichText::new("Disconnect").strong().color(Color32::WHITE))
                    .fill(theme::CRIMSON_DARK)
                    .stroke(Stroke::new(1.0_f32, theme::CRIMSON_BRIGHT))
                    .min_size(egui::vec2(130.0, 34.0));
                if ui.add(disc).clicked() {
                    self.disconnect_ap();
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Force Autosave").clicked() {
                    self.send_core_cmd(ctx, "{\"cmd\":\"auto_save\"}");
                }
                if ui.small_button("Remove Proxy").clicked() {
                    self.uninstall_proxy();
                }
                let install_label = match self.proxy_status().0 {
                    "Update available" => "Update Proxy",
                    "Installed" => "Reinstall Proxy",
                    _ => "Install Proxy",
                };
                if ui.small_button(install_label).clicked() {
                    self.install_proxy();
                }
            });
        });

        ui.add_space(6.0);
        egui::Frame::new()
            .fill(theme::CHARCOAL)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let mut hud_on = self.overlay.is_visible();
                    if ui.checkbox(&mut hud_on, "Overlay (F8)").changed() {
                        self.overlay.set_visible(hud_on);
                        self.config.overlay_visible = hud_on;
                        save_config(&self.config);
                    }
                    let mut dbg_on = self.overlay.is_debug_shown();
                    if ui.checkbox(&mut dbg_on, "Debug (F9)").changed() {
                        self.overlay.set_show_debug(dbg_on);
                        self.config.overlay_debug = dbg_on;
                        save_config(&self.config);
                    }
                    let mut moving = self.overlay.is_repositioning();
                    if ui.checkbox(&mut moving, "Move HUD (F10)").changed() {
                        self.overlay.set_repositioning(moving);
                    }
                    if ui.checkbox(&mut self.config.auto_save_on_grant, "Auto-save on grant").changed() {
                        if let Ok(mut b) = self.bridge.lock() {
                            b.auto_save_on_grant = self.config.auto_save_on_grant;
                        }
                        save_config(&self.config);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Reset HUD Pos").clicked() {
                            self.config.overlay_x = 18;
                            self.config.overlay_y = 18;
                            self.overlay.set_pos(18, 18);
                            save_config(&self.config);
                            self.push_log("Reset overlay position to (18, 18).");
                        }
                    });
                });
            });

        ui.add_space(8.0);
        ui.label(RichText::new("EVENT LOG").size(10.5).strong().color(theme::EMBER));
        let log_h = (ui.available_height() - 72.0).max(90.0);
        egui::Frame::new()
            .fill(theme::SURFACE_DEEP)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(6.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(log_h);
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for line in &self.logs {
                            ui.label(
                                RichText::new(line)
                                    .monospace()
                                    .size(12.0)
                                    .color(log_line_color(line)),
                            );
                        }
                    });
            });
        ui.add_space(6.0);
        let connected = self.ap_state == "Connected";
        ui.horizontal(|ui| {
            let send_w = 76.0;
            let input_w = (ui.available_width() - send_w - ui.spacing().item_spacing.x).max(160.0);
            let input = ui.add_enabled_ui(connected, |ui| {
                ui.add_sized(
                    [input_w, 30.0],
                    egui::TextEdit::singleline(&mut self.chat_input)
                        .margin(egui::Margin::symmetric(10, 6))
                        .hint_text(if connected { "Type !hint Shadowflight, !help, or chat..." } else { "Connect to AP first..." }),
                )
            }).inner;
            let enter_pressed = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let can_send = connected && !self.chat_input.trim().is_empty();
            let send_btn = ui.add_enabled(
                can_send,
                egui::Button::new(RichText::new("Send").strong().color(if can_send { Color32::WHITE } else { theme::ASH }))
                    .fill(if can_send { theme::ICE_DARK } else { theme::PANEL_DARK })
                    .stroke(Stroke::new(1.0_f32, if can_send { theme::ICE_BLUE } else { theme::BORDER_SUBTLE }))
                    .min_size(egui::vec2(send_w, 30.0)),
            );
            if connected && (enter_pressed || send_btn.clicked()) {
                let text = self.chat_input.trim().to_string();
                if !text.is_empty() {
                    if let Ok(mut b) = self.bridge.lock() {
                        b.outgoing_chat.push(text);
                    }
                    self.chat_input.clear();
                    if enter_pressed {
                        input.request_focus();
                    }
                }
            }
        });
    }

    fn draw_tracker_tab(&mut self, ui: &mut egui::Ui) {
        let (rows, region_totals, checked_total, all_total, dl_on, trap_tier, has_blade) = self
            .bridge
            .lock()
            .map(|b| {
                let mut reg_map: std::collections::BTreeMap<String, (usize, usize)> = std::collections::BTreeMap::new();
                let mut list: Vec<(String, String, bool)> = Vec::with_capacity(b.location_ids.len());
                for (name, &id) in &b.location_ids {
                    let is_checked = b.sent_checks.contains(&id);
                    let region = b
                        .location_regions
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| name.split(" - ").next().unwrap_or("Other").to_string());
                    let entry = reg_map.entry(region.clone()).or_insert((0, 0));
                    entry.1 += 1;
                    if is_checked {
                        entry.0 += 1;
                    }
                    list.push((region, name.clone(), is_checked));
                }
                list.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
                let checked = list.iter().filter(|r| r.2).count();
                let total = list.len();
                let tier = adaptive_trap_tier(checked, total, b.has_armageddon_blade);
                (list, reg_map, checked, total, b.death_link_enabled, tier, b.has_armageddon_blade)
            })
            .unwrap_or_default();

        egui::Frame::new()
            .fill(theme::CHARCOAL)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("PROGRESS").size(10.5).strong().color(theme::ICE_BLUE));
                    ui.add_space(10.0);
                    if all_total == 0 {
                        ui.label(RichText::new("Connect to Archipelago to load checks.").color(theme::ASH));
                    } else {
                        let rem = all_total.saturating_sub(checked_total);
                        let pct = (checked_total as f32 / all_total as f32) * 100.0;
                        ui.label(
                            RichText::new(format!("{checked_total}/{all_total} checked  ·  {rem} remaining  ({pct:.1}%)"))
                                .strong()
                                .color(theme::GOLD),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (dl_label, dl_col) = if dl_on {
                                ("DeathLink: ON", theme::CRIMSON_BRIGHT)
                            } else {
                                ("DeathLink: OFF", theme::ASH)
                            };
                            ui.label(RichText::new(dl_label).size(11.0).strong().color(dl_col));
                            ui.add_space(10.0);
                            let blade_note = if has_blade { " (Blade)" } else { "" };
                            let tier_col = match trap_tier {
                                3 => theme::CRIMSON_BRIGHT,
                                2 => theme::EMBER,
                                1 => theme::GOLD,
                                _ => theme::ICE_BLUE,
                            };
                            ui.label(
                                RichText::new(format!("Traps: T{trap_tier} {}{blade_note}", trap_tier_label(trap_tier)))
                                    .size(11.0)
                                    .strong()
                                    .color(tier_col),
                            );
                        });
                    }
                });
                if all_total > 0 {
                    ui.add_space(4.0);
                    let frac = checked_total as f32 / all_total as f32;
                    ui.add(egui::ProgressBar::new(frac).fill(theme::ICE_BLUE).desired_height(6.0));
                    ui.add_space(6.0);
                    egui::ScrollArea::horizontal().id_salt("tracker_regions").show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (region, (done, tot)) in &region_totals {
                                let col = if done == tot { theme::OK_GREEN } else { theme::BONE };
                                let btn = egui::Button::new(
                                    RichText::new(format!("{region} {done}/{tot}")).size(11.0).color(col),
                                )
                                .fill(if self.tracker_search == *region { theme::ICE_DARK } else { theme::PANEL_DARK })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if done == tot { theme::OK_GREEN } else { theme::BORDER_SUBTLE },
                                ));
                                if ui.add(btn).clicked() {
                                    if self.tracker_search == *region {
                                        self.tracker_search.clear();
                                    } else {
                                        self.tracker_search = region.clone();
                                    }
                                }
                            }
                        });
                    });
                }
            });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for (filt, label) in [
                (TrackerFilter::Remaining, "Remaining"),
                (TrackerFilter::All, "All"),
                (TrackerFilter::Checked, "Checked"),
            ] {
                let active = self.tracker_filter == filt;
                let btn = egui::Button::new(
                    RichText::new(label).size(11.5).color(if active { Color32::WHITE } else { theme::ASH }),
                )
                .fill(if active { theme::ICE_DARK } else { theme::PANEL_DARK })
                .stroke(Stroke::new(1.0_f32, if active { theme::ICE_BLUE } else { theme::BORDER_SUBTLE }));
                if ui.add(btn).clicked() {
                    self.tracker_filter = filt;
                }
            }
            ui.add_space(6.0);
            let search_w = (ui.available_width() - 60.0).max(120.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.tracker_search)
                    .desired_width(search_w)
                    .hint_text("Filter by region or check name..."),
            );
            if !self.tracker_search.is_empty() && ui.small_button("Clear").clicked() {
                self.tracker_search.clear();
            }
        });

        ui.add_space(6.0);
        let q = self.tracker_search.trim().to_ascii_lowercase();
        let list_h = (ui.available_height() - 12.0).max(100.0);
        egui::Frame::new()
            .fill(theme::SURFACE_DEEP)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(6.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(list_h);
                egui::ScrollArea::vertical()
                    .id_salt("tracker_list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut shown = 0usize;
                        for (region, name, is_checked) in &rows {
                            match self.tracker_filter {
                                TrackerFilter::Remaining if *is_checked => continue,
                                TrackerFilter::Checked if !*is_checked => continue,
                                _ => {}
                            }
                            if !q.is_empty()
                                && !name.to_ascii_lowercase().contains(&q)
                                && !region.to_ascii_lowercase().contains(&q)
                            {
                                continue;
                            }
                            let (mark, col) = if *is_checked {
                                ("[x]", theme::OK_GREEN)
                            } else {
                                ("[ ]", theme::BONE)
                            };
                            ui.label(
                                RichText::new(format!("{mark}  [{region}]  {name}"))
                                    .monospace()
                                    .size(11.5)
                                    .color(col),
                            );
                            shown += 1;
                            if shown >= 400 {
                                ui.label(RichText::new("...showing first 400 matches").color(theme::ASH));
                                break;
                            }
                        }
                        if shown == 0 {
                            let msg = if all_total == 0 {
                                "No locations loaded yet."
                            } else {
                                "No checks match this filter."
                            };
                            ui.label(RichText::new(msg).color(theme::ASH));
                        }
                    });
            });
    }

    fn draw_debug_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let can_send = self.core_state == "Online";
        let in_game = self.in_game;
        let header_color = if can_send { theme::OK_GREEN } else { theme::CRIMSON_BRIGHT };
        egui::Frame::new()
            .fill(theme::CHARCOAL)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("LIVE TEST BENCH").size(10.5).strong().color(theme::EMBER));
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(format!(
                            "Core: {}  ·  In-Game: {}",
                            self.core_state,
                            if in_game { "Yes" } else { "No" }
                        ))
                        .size(11.5)
                        .color(header_color),
                    );
                });
            });
        ui.add_space(6.0);
        let scroll_h = (ui.available_height() - 120.0).max(160.0);
        egui::ScrollArea::vertical()
            .id_salt("debug_scroll")
            .max_height(scroll_h)
            .show(ui, |ui| {
                egui::Frame::new()
                    .fill(theme::CHARCOAL)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .corner_radius(6.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new("CORE & HOOKS").size(10.5).strong().color(theme::ICE_BLUE));
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Ping").clicked() {
                                self.send_core_cmd(ctx, "{\"cmd\":\"ping\"}");
                            }
                            if ui.button("Status").clicked() {
                                self.send_core_cmd(ctx, "{\"cmd\":\"status\"}");
                            }
                            if ui.button("Verify Symbols").clicked() {
                                self.send_core_cmd(ctx, "{\"cmd\":\"verify_symbols\"}");
                            }
                            if ui.button("Debug Player").clicked() {
                                self.send_core_cmd(ctx, "{\"cmd\":\"debug_player\"}");
                            }
                            if ui.button("Probe Packages").clicked() {
                                self.send_core_cmd(ctx, "{\"cmd\":\"probe_packages\"}");
                            }
                            if ui.button("Force Autosave").clicked() {
                                self.send_core_cmd(ctx, "{\"cmd\":\"auto_save\"}");
                            }
                            if ui.button("Test Overlay Toast").clicked() {
                                self.overlay.push(FeedKind::ItemReceived, "Test Toast: Darksiders AP HUD OK");
                                self.push_log("Sent test overlay toast.");
                            }
                        });
                    });
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(theme::CHARCOAL)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .corner_radius(6.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new("DEATHLINK & TRAPS").size(10.5).strong().color(theme::CRIMSON_BRIGHT));
                        ui.horizontal_wrapped(|ui| {
                            let dl_btn = egui::Button::new(RichText::new("Kill Player (DeathLink)").color(Color32::WHITE))
                                .fill(theme::CRIMSON_DARK)
                                .stroke(Stroke::new(1.0_f32, theme::CRIMSON_BRIGHT));
                            if ui.add_enabled(in_game, dl_btn).clicked() {
                                self.send_core_cmd(ctx, "{\"cmd\":\"kill_player\"}");
                            }
                            if ui.add_enabled(in_game, egui::Button::new("-150 Health")).clicked() {
                                self.send_core_cmd(ctx, "{\"cmd\":\"add_health\",\"amount\":-150.0}");
                            }
                            if ui.add_enabled(in_game, egui::Button::new("+200 Health")).clicked() {
                                self.send_core_cmd(ctx, "{\"cmd\":\"add_health\",\"amount\":200.0}");
                            }
                            if ui.add_enabled(in_game, egui::Button::new("+500 Souls")).clicked() {
                                self.send_core_cmd(ctx, "{\"cmd\":\"add_souls\",\"amount\":500.0}");
                            }
                            if ui.add_enabled(in_game, egui::Button::new("-500 Souls")).clicked() {
                                self.send_core_cmd(ctx, "{\"cmd\":\"remove_souls\",\"amount\":500}");
                            }
                            if ui.add_enabled(in_game, egui::Button::new("Wrath 100")).clicked() {
                                self.send_core_cmd(ctx, "{\"cmd\":\"set_wrath\",\"amount\":100.0}");
                            }
                            if ui.add_enabled(in_game, egui::Button::new("Wrath 0")).clicked() {
                                self.send_core_cmd(ctx, "{\"cmd\":\"set_wrath\",\"amount\":0.0}");
                            }
                            if ui.add_enabled(in_game, egui::Button::new("Reset Chaos")).clicked() {
                                self.send_core_cmd(ctx, "{\"cmd\":\"reset_chaos\"}");
                            }
                        });
                    });
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(theme::CHARCOAL)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .corner_radius(6.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new("AMBUSH SPAWN VARIETY").size(10.5).strong().color(theme::GOLD));
                        ui.horizontal_wrapped(|ui| {
                            const SPAWNS: [(&str, &str); 12] = [
                                ("Random x5", "{\"cmd\":\"spawn_ambush\",\"enemy_class\":\"random\",\"count\":5}"),
                                ("T0 Early (x3)", "{\"cmd\":\"spawn_ambush\",\"enemy_class\":\"tier0\",\"count\":3}"),
                                ("T1 Mid (x5)", "{\"cmd\":\"spawn_ambush\",\"enemy_class\":\"tier1\",\"count\":5}"),
                                ("T2 Pre-Max (x7)", "{\"cmd\":\"spawn_ambush\",\"enemy_class\":\"tier2\",\"count\":7}"),
                                ("T3 Torment (x9)", "{\"cmd\":\"spawn_ambush\",\"enemy_class\":\"tier3\",\"count\":9}"),
                                ("Wicked K x1", "{\"cmd\":\"spawn_ambush\",\"enemy_class\":\"wicked_k/wicked_k1\",\"count\":1}"),
                                ("wicked_male x2", "{\"cmd\":\"spawn_ambush\",\"enemy_class\":\"wicked_male/wicked_male\",\"count\":2}"),
                                ("wicked_female x2", "{\"cmd\":\"spawn_ambush\",\"enemy_class\":\"wicked_female/wicked_female\",\"count\":2}"),
                                ("wicked_fat x2", "{\"cmd\":\"spawn_ambush\",\"enemy_class\":\"wicked_fat/wicked_fat\",\"count\":2}"),
                                ("fallen_dog x2", "{\"cmd\":\"spawn_ambush\",\"enemy_class\":\"fallen_dog/fallen_dog\",\"count\":2}"),
                                ("wraith_soldier x2", "{\"cmd\":\"spawn_ambush\",\"enemy_class\":\"wraith_soldier/wraith_soldier\",\"count\":2}"),
                                ("phantomguard x2", "{\"cmd\":\"spawn_ambush\",\"enemy_class\":\"phantomguard_medium/phantomguard_medium\",\"count\":2}"),
                            ];
                            for (label, cmd) in SPAWNS {
                                if ui.add_enabled(in_game, egui::Button::new(label)).clicked() {
                                    self.send_core_cmd(ctx, cmd);
                                }
                            }
                        });
                    });
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(theme::CHARCOAL)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .corner_radius(6.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new("ARTIFACTS (POPUP TEXT TEST)").size(10.5).strong().color(theme::EMBER));
                        ui.horizontal_wrapped(|ui| {
                            const ARTIFACTS: [(&str, &str); 3] = [
                                ("Soldier Artifact", "{\"cmd\":\"grant_item\",\"item_class\":\"items/artifact_pawn\"}"),
                                ("Champion Artifact", "{\"cmd\":\"grant_item\",\"item_class\":\"items/artifact_general\"}"),
                                ("Overlord Artifact", "{\"cmd\":\"grant_item\",\"item_class\":\"items/artifact_master\"}"),
                            ];
                            for (label, cmd) in ARTIFACTS {
                                if ui.add_enabled(in_game, egui::Button::new(label)).clicked() {
                                    self.send_core_cmd(ctx, cmd);
                                }
                            }
                        });
                    });
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(theme::CHARCOAL)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .corner_radius(6.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new("LEGENDARY & KEY ITEMS").size(10.5).strong().color(theme::OK_GREEN));
                        ui.horizontal_wrapped(|ui| {
                            const ITEMS: [(&str, &str); 14] = [
                                ("Armageddon Blade", "{\"cmd\":\"grant_item\",\"item_class\":\"items/item_armageddonsword\"}"),
                                ("Scythe", "{\"cmd\":\"grant_item\",\"item_class\":\"hellraiser/hellraiser\"}"),
                                ("Harvester", "{\"cmd\":\"grant_item\",\"item_class\":\"harvester/harvester\"}"),
                                ("Death's Blessing", "{\"cmd\":\"grant_item\",\"item_class\":\"weapon_enhancements/legendary_deathsblessing\"}"),
                                ("Fury's Madness", "{\"cmd\":\"grant_item\",\"item_class\":\"weapon_enhancements/legendary_furysmadness\"}"),
                                ("Strife's Prowess", "{\"cmd\":\"grant_item\",\"item_class\":\"weapon_enhancements/legendary_strifesprowess\"}"),
                                ("War's Wrath", "{\"cmd\":\"grant_item\",\"item_class\":\"weapon_enhancements/legendary_warswrath\"}"),
                                ("Desecration", "{\"cmd\":\"grant_item\",\"item_class\":\"weapon_enhancements/common_desecration\"}"),
                                ("Beholder's Key", "{\"cmd\":\"grant_item\",\"item_class\":\"items/item_dungeonkey\"}"),
                                ("Demon Heart", "{\"cmd\":\"grant_item\",\"item_class\":\"items/item_demonheart\"}"),
                                ("Blade Shard", "{\"cmd\":\"grant_item\",\"item_class\":\"items/item_swordpiece\"}"),
                                ("Wrath Core", "{\"cmd\":\"grant_item\",\"item_class\":\"items/item_wrathstone\"}"),
                                ("Wrath Shard", "{\"cmd\":\"grant_item\",\"item_class\":\"items/item_wrathshard\"}"),
                                ("Lifestone Shard", "{\"cmd\":\"grant_item\",\"item_class\":\"items/item_healthshard\"}"),
                            ];
                            for (label, cmd) in ITEMS {
                                if ui.add_enabled(in_game, egui::Button::new(label)).clicked() {
                                    self.send_core_cmd(ctx, cmd);
                                }
                            }
                        });
                    });
            });
        ui.add_space(6.0);
        ui.label(RichText::new("RECENT OUTPUT").size(10.5).strong().color(theme::ASH));
        egui::Frame::new()
            .fill(theme::SURFACE_DEEP)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(6.0)
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height((ui.available_height() - 6.0).max(70.0));
                egui::ScrollArea::vertical()
                    .id_salt("debug_log")
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let start = self.logs.len().saturating_sub(20);
                        for line in self.logs.iter().skip(start) {
                            ui.label(RichText::new(line).monospace().size(11.5).color(log_line_color(line)));
                        }
                    });
            });
    }

    fn draw_yaml_tab(&mut self, ui: &mut egui::Ui) {
        ui.columns(2, |cols| {
            cols[0].group(|ui| {
                ui.label(RichText::new("PLAYER OPTIONS").size(12.0).strong().color(theme::GOLD));
                ui.add_space(4.0);
                egui::ScrollArea::vertical().id_salt("yaml_opts_scroll").max_height(315.0).show(ui, |ui| {
                    egui::Grid::new("yaml_grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label(RichText::new("Player name").color(theme::ASH));
                    ui.text_edit_singleline(&mut self.config.slot);
                    ui.end_row();
                    ui.label(RichText::new("Description").color(theme::ASH));
                    ui.text_edit_singleline(&mut self.config.yaml.description);
                    ui.end_row();
                    ui.label(RichText::new("Goal").color(theme::ASH));
                    egui::ComboBox::from_id_salt("goal_combo")
                        .selected_text(self.config.yaml.goal.label())
                        .show_ui(ui, |ui| {
                            for &g in Goal::ALL {
                                ui.selectable_value(&mut self.config.yaml.goal, g, g.label());
                            }
                        });
                    ui.end_row();
                    ui.label(RichText::new("Chests").color(theme::ASH));
                    egui::ComboBox::from_id_salt("chest_combo")
                        .selected_text(self.config.yaml.shuffle_chests.label())
                        .show_ui(ui, |ui| {
                            for &c in ChestShuffle::ALL {
                                ui.selectable_value(&mut self.config.yaml.shuffle_chests, c, c.label());
                            }
                        });
                    ui.end_row();
                    ui.label(RichText::new("Starting Souls").color(theme::ASH));
                    ui.add(egui::Slider::new(&mut self.config.yaml.starting_souls, 0..=50_000));
                    ui.end_row();
                });
                ui.add_space(6.0);
                ui.checkbox(&mut self.config.yaml.randomize_gear, "Randomize Gear (Crossblade, Chain, etc.)");
                ui.checkbox(&mut self.config.yaml.randomize_weapons_and_abilities, "Randomize Mercy, Chaos Form & Blade Geyser");
                ui.checkbox(&mut self.config.yaml.shuffle_artifacts, "Shuffle Artifacts (27)");
                ui.checkbox(&mut self.config.yaml.shuffle_shards, "Shuffle Lifestone & Wrath Shards");
                ui.checkbox(&mut self.config.yaml.shuffle_enhancements, "Shuffle Weapon Enhancements (8)");
                ui.checkbox(&mut self.config.yaml.shuffle_abyssal_armor, "Shuffle Abyssal Armor (9)");
                ui.checkbox(&mut self.config.yaml.shuffle_dungeon_keys, "Shuffle Dungeon Keys (10)");
                ui.checkbox(&mut self.config.yaml.include_vulgrim_shop, "Include Vulgrim Shop Checks");
                ui.checkbox(&mut self.config.yaml.starting_shadowflight, "Start with Shadowflight");
                ui.checkbox(&mut self.config.yaml.death_link, "Enable DeathLink");
                ui.separator();
                ui.label(RichText::new("KILLSANITY").size(11.5).strong().color(theme::EMBER));
                ui.checkbox(&mut self.config.yaml.killsanity, "Enable Killsanity Checks");
                if self.config.yaml.killsanity {
                    ui.add(egui::Slider::new(&mut self.config.yaml.kills_per_check, 10..=100).step_by(10.0).text("kills / check"));
                    ui.add(egui::Slider::new(&mut self.config.yaml.killsanity_total, 50..=500).step_by(10.0).text("total kills"));
                }
                ui.separator();
                ui.label(RichText::new("TRAPS (NO WARP TRAP)").size(11.5).strong().color(theme::CRIMSON_BRIGHT));
                ui.add(egui::Slider::new(&mut self.config.yaml.trap_chance, 0..=100).text("trap chance %"));
                if self.config.yaml.trap_chance > 0 {
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut self.config.yaml.trap_soul_drain, "Soul Drain");
                        ui.checkbox(&mut self.config.yaml.trap_wrath_drain, "Wrath Drain");
                        ui.checkbox(&mut self.config.yaml.trap_chaos_wipe, "Chaos Wipe");
                        ui.checkbox(&mut self.config.yaml.trap_damage, "Damage");
                        ui.checkbox(&mut self.config.yaml.trap_ambush, "Ambush");
                    });
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let save_btn = egui::Button::new(RichText::new("Save Player YAML").strong().color(Color32::WHITE))
                        .fill(theme::CRIMSON);
                    if ui.add(save_btn).clicked() {
                        save_config(&self.config);
                        match yaml::save_player_yaml(&app_base_dir(), &self.config.slot, &self.config.yaml) {
                            Ok(path) => self.push_log(format!("Saved player YAML: {}", path.display())),
                            Err(err) => self.push_log(format!("Failed to save YAML: {err}")),
                        }
                    }
                    if ui.button("Reset Defaults").clicked() {
                        self.config.yaml = YamlOptions::default();
                        self.push_log("Reset YAML options to defaults.");
                    }
                });
                });
            });

            cols[1].group(|ui| {
                ui.label(RichText::new("LIVE YAML PREVIEW").size(12.0).strong().color(theme::EMBER));
                let preview = yaml::render_yaml(&self.config.slot, &self.config.yaml);
                egui::ScrollArea::vertical().id_salt("yaml_preview_scroll").max_height(315.0).show(ui, |ui| {
                    ui.monospace(preview);
                });
            });
        });
    }
}

impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(evt) = self.rx.try_recv() {
            match evt {
                UiEvent::Log(line) => self.push_log(line),
                UiEvent::ApState(state) => self.ap_state = state,
                UiEvent::CoreState(state) => {
                    if state == "Offline" && self.ap_cancel.is_some() {
                        self.push_log("Game closed — disconnecting from Archipelago.");
                        self.overlay.push(FeedKind::Info, "Game closed — AP disconnected");
                        self.disconnect_ap();
                    }
                    self.core_state = state;
                }
                UiEvent::InGame(active) => self.in_game = active,
                UiEvent::CoverLoaded { image, is_banner } => {
                    self.cover_tex = Some(ctx.load_texture("ds1_cover", image, egui::TextureOptions::LINEAR));
                    self.cover_is_banner = is_banner;
                    self.cover_loading = false;
                }
                UiEvent::CoverMissing => {
                    self.cover_tex = None;
                    self.cover_is_banner = false;
                    self.cover_loading = false;
                }
                UiEvent::ApStopped => self.ap_cancel = None,
            }
        }
        if let Some((x, y)) = self.overlay.take_saved_pos() {
            self.config.overlay_x = x;
            self.config.overlay_y = y;
            save_config(&self.config);
            self.push_log(format!("Saved overlay position: ({x}, {y})"));
        }
        if !ctx.wants_keyboard_input() {
            const SECRET: &str = "SUPERSECRETDEBUG";
            let typed: String = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Text(t) => Some(t.as_str()),
                        _ => None,
                    })
                    .collect()
            });
            if !typed.is_empty() {
                for ch in typed.chars().filter(|c| c.is_ascii_alphabetic()) {
                    self.secret_buf.push(ch.to_ascii_uppercase());
                }
                if self.secret_buf.len() > SECRET.len() {
                    let drop_n = self.secret_buf.len() - SECRET.len();
                    self.secret_buf.drain(..drop_n);
                }
                if self.secret_buf == SECRET {
                    self.secret_buf.clear();
                    self.debug_unlocked = true;
                    self.tab = Tab::Debug;
                    self.push_log("Debug tab unlocked.");
                    play_secret_chime();
                }
            }
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            self.draw_header(ui, ctx);
            match self.tab {
                Tab::Play => self.draw_play_tab(ui, ctx),
                Tab::Tracker => self.draw_tracker_tab(ui),
                Tab::Yaml => self.draw_yaml_tab(ui),
                Tab::Debug => self.draw_debug_tab(ui, ctx),
            }
        });
    }
}

fn log_line_color(line: &str) -> Color32 {
    if line.contains("FAIL") || line.contains("error") || line.contains("Refused") || line.contains("Offline") || line.contains("closed") {
        theme::CRIMSON_BRIGHT
    } else if line.contains("Received") || line.contains("Applied ") || line.contains("Connected") || line.contains("found their") {
        theme::OK_GREEN
    } else if line.contains("Check Sent") || line.contains("sent ") || line.contains("Vulgrim") {
        theme::GOLD
    } else if line.contains("[Hint]") || line.contains("Scouted") {
        theme::ICE_BLUE
    } else if line.contains("BLOCKED") || line.contains("Auto-save") || line.contains("autosave") {
        theme::EMBER
    } else {
        theme::ASH
    }
}

fn status_badge(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    egui::Frame::new()
        .fill(theme::PANEL_DARK)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .corner_radius(12.0)
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.set_min_width(146.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (dot_rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 14.0), egui::Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 3.8, color);
                ui.label(RichText::new(format!("{label}:")).size(11.5).color(theme::ASH));
                ui.label(RichText::new(value).size(11.5).strong().color(color));
            });
        });
}

fn resolve_ws_url(server: &str) -> String {
    if server.starts_with("ws://") || server.starts_with("wss://") {
        return server.to_string();
    }
    let host = server.split(':').next().unwrap_or(server).trim_matches(|c| c == '[' || c == ']');
    let is_local = host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1"
        || host == "::1"
        || host.starts_with("192.168.")
        || host.starts_with("10.");
    if is_local {
        format!("ws://{server}")
    } else {
        format!("wss://{server}")
    }
}

impl Drop for LauncherApp {
    fn drop(&mut self) {
        self.poll_stop.store(true, Ordering::SeqCst);
        self.config.overlay_visible = self.overlay.is_visible();
        self.config.overlay_debug = self.overlay.is_debug_shown();
        if let Some((x, y)) = self.overlay.take_saved_pos() {
            self.config.overlay_x = x;
            self.config.overlay_y = y;
        }
        save_config(&self.config);
        if let Some(flag) = self.ap_cancel.take() {
            flag.store(true, Ordering::SeqCst);
        }
        self.overlay.shutdown();
    }
}

fn spawn_core_poller(
    tx: Sender<UiEvent>,
    ctx: egui::Context,
    overlay: OverlayHandle,
    bridge: Arc<Mutex<LiveBridge>>,
    stop: Arc<AtomicBool>,
) {
    thread::spawn(move || {
        let mut last_online = false;
        let mut last_in_game = false;
        let mut last_held_count = 0usize;
        let mut last_chests_seen = 0u32;
        let mut last_artifacts_seen = 0u32;
        let mut last_deaths_seen: Option<u32> = None;
        let addr = DEFAULT_IPC_ADDR.parse().expect("valid ipc addr");

        while !stop.load(Ordering::SeqCst) {
            let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(450)) else {
                if last_online {
                    last_online = false;
                    last_in_game = false;
                    overlay.update_debug(|d| {
                        d.core_state = "Offline".into();
                        d.in_game = false;
                        d.hooks_status = "pending".into();
                    });
                    let _ = tx.send(UiEvent::CoreState("Offline".into()));
                    let _ = tx.send(UiEvent::InGame(false));
                    let _ = tx.send(UiEvent::Log("ds1-core disconnected.".into()));
                    ctx.request_repaint();
                }
                thread::sleep(Duration::from_millis(1500));
                continue;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
            let _ = stream.write_all(b"{\"cmd\":\"status\"}\n");
            let _ = stream.flush();
            let mut line = String::new();
            if BufReader::new(&stream).read_line(&mut line).is_ok() {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(line.trim()) {
                    let base = val.get("game_base_hex").and_then(|v| v.as_str()).unwrap_or("-").to_string();
                    let build = val.get("build").and_then(|v| v.as_str()).unwrap_or("cs:4334").to_string();
                    let hooks = val.get("hooks_installed").and_then(|v| v.as_bool()).unwrap_or(false);
                    let in_game = val.get("in_game").and_then(|v| v.as_bool()).unwrap_or(false);
                    let game_active = val.get("game_active").and_then(|v| v.as_bool()).unwrap_or(in_game);
                    let merchant_open = val.get("merchant_open").and_then(|v| v.as_bool()).unwrap_or(false);
                    let souls = val.get("souls").and_then(|v| v.as_f64()).unwrap_or(0.0) as u32;
                    let kills_total = val.get("kills_total").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let chests_total = val.get("chests_total").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let artifacts_total = val.get("artifacts_total").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let chests_seen = val.get("chests_seen").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let artifacts_seen = val.get("artifacts_seen").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let deaths_seen = val.get("deaths_seen").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let kills_next_target = bridge.lock().ok().and_then(|b| {
                        b.killsanity_targets
                            .iter()
                            .copied()
                            .filter(|&t| t > kills_total)
                            .min()
                    });

                    overlay.update_debug(|d| {
                        d.core_state = "Online".into();
                        d.base_addr = base.clone();
                        d.build_id = build.clone();
                        d.in_game = in_game;
                        d.souls = souls;
                        d.hooks_status = if hooks { "stat hooks live".into() } else { "pending".into() };
                        d.kills = kills_total;
                        d.kills_next_target = kills_next_target;
                        d.chests = chests_total;
                        d.artifacts = artifacts_total;
                    });
                    if !last_online {
                        last_online = true;
                        let _ = tx.send(UiEvent::CoreState("Online".into()));
                        let msg = format!("Core online ({build}) @ {base} | hooks={hooks}");
                        let _ = tx.send(UiEvent::Log(msg.clone()));
                        overlay.push(FeedKind::Info, msg);
                        ctx.request_repaint();
                    }
                    if in_game != last_in_game {
                        last_in_game = in_game;
                        let _ = tx.send(UiEvent::InGame(in_game));
                        ctx.request_repaint();
                    }
                    if chests_seen > last_chests_seen {
                        last_chests_seen = chests_seen;
                        let msg = format!("Chest opened! (total={chests_total}, session={chests_seen})");
                        let _ = tx.send(UiEvent::Log(msg.clone()));
                        overlay.push(FeedKind::ItemReceived, msg);
                        ctx.request_repaint();
                    }
                    if artifacts_seen > last_artifacts_seen {
                        last_artifacts_seen = artifacts_seen;
                        let msg = format!("Artifact collected! (total={artifacts_total}, session={artifacts_seen})");
                        let _ = tx.send(UiEvent::Log(msg.clone()));
                        overlay.push(FeedKind::Hint, msg);
                        ctx.request_repaint();
                    }
                    match last_deaths_seen {
                        None => last_deaths_seen = Some(deaths_seen),
                        Some(prev) if deaths_seen > prev => {
                            last_deaths_seen = Some(deaths_seen);
                            if in_game {
                                if let Ok(mut b) = bridge.lock() {
                                    let suppressed = b
                                        .deathlink_suppress_until
                                        .map(|t| std::time::Instant::now() < t)
                                        .unwrap_or(false);
                                    if b.death_link_enabled && !suppressed {
                                        b.outgoing_deathlink = true;
                                    }
                                }
                                let msg = format!("Death recorded! (session={deaths_seen})");
                                let _ = tx.send(UiEvent::Log(msg));
                                ctx.request_repaint();
                            }
                        }
                        _ => {}
                    }

                    if let Some(intercepts) = val.get("intercepts").and_then(|v| v.as_array()) {
                        for rec in intercepts {
                            let item = rec.get("item").and_then(|v| v.as_str()).unwrap_or("unknown");
                            let blocked = rec.get("blocked").and_then(|v| v.as_bool()).unwrap_or(false);
                            if blocked {
                                let msg = format!("BLOCKED vanilla: {item}");
                                let _ = tx.send(UiEvent::Log(msg.clone()));
                                overlay.push(FeedKind::Hint, msg);
                            }
                            if let Some(loc_name) = intercepted_item_location(item) {
                                if let Ok(mut b) = bridge.lock() {
                                    if let Some(&loc_id) = b.location_ids.get(loc_name) {
                                        if b.sent_checks.insert(loc_id) {
                                            b.outgoing_checks.push(loc_id);
                                            let check_msg = format!("AP Check Sent: {loc_name}");
                                            let _ = tx.send(UiEvent::Log(check_msg.clone()));
                                            overlay.push(FeedKind::ItemSent, check_msg);
                                        }
                                    }
                                }
                            } else if blocked && matches!(item, "Soldier Artifact" | "Champion Artifact" | "Overlord Artifact") {
                                if let Ok(mut b) = bridge.lock() {
                                    let next = b
                                        .artifact_locs
                                        .get(item)
                                        .and_then(|list| list.iter().find(|(_, id)| !b.sent_checks.contains(id)).cloned());
                                    if let Some((loc_name, loc_id)) = next {
                                        if b.sent_checks.insert(loc_id) {
                                            b.outgoing_checks.push(loc_id);
                                            let check_msg = format!("Artifact Check Sent: {loc_name}");
                                            let _ = tx.send(UiEvent::Log(check_msg.clone()));
                                            overlay.push(FeedKind::ItemSent, check_msg);
                                        }
                                    }
                                }
                            } else if blocked && item == "Demon Heart" {
                                if let Ok(mut b) = bridge.lock() {
                                    let next = b.boss_locs.iter().find(|(_, id)| !b.sent_checks.contains(id)).cloned();
                                    if let Some((loc_name, loc_id)) = next {
                                        if b.sent_checks.insert(loc_id) {
                                            b.outgoing_checks.push(loc_id);
                                            let check_msg = format!("Boss Check Sent: {loc_name}");
                                            let _ = tx.send(UiEvent::Log(check_msg.clone()));
                                            overlay.push(FeedKind::ItemSent, check_msg);
                                        }
                                    }
                                }
                            } else if blocked && item == "Armageddon Blade Shard" {
                                if let Ok(mut b) = bridge.lock() {
                                    let next = b.sword_shard_locs.iter().find(|(_, id)| !b.sent_checks.contains(id)).cloned();
                                    if let Some((loc_name, loc_id)) = next {
                                        if b.sent_checks.insert(loc_id) {
                                            b.outgoing_checks.push(loc_id);
                                            let check_msg = format!("Sword Shard Check Sent: {loc_name}");
                                            let _ = tx.send(UiEvent::Log(check_msg.clone()));
                                            overlay.push(FeedKind::ItemSent, check_msg);
                                        }
                                    }
                                }
                            }
                            ctx.request_repaint();
                        }
                    }

                    if let Some(triggers) = val.get("triggers").and_then(|v| v.as_array()) {
                        for trig in triggers {
                            let rid = trig.get("rid").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
                            let lid = trig.get("lid").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
                            let oid = trig.get("oid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                            if let Ok(mut b) = bridge.lock() {
                                let matched = b
                                    .by_rid_lid_oid
                                    .get(&(rid, lid, oid))
                                    .or_else(|| b.by_rid_oid.get(&(rid, oid)))
                                    .cloned();
                                if let Some((lname, loc_id)) = matched {
                                    if b.sent_checks.insert(loc_id) {
                                        b.outgoing_checks.push(loc_id);
                                        let msg = format!("Chest/World Check Sent: {lname}");
                                        let _ = tx.send(UiEvent::Log(msg.clone()));
                                        overlay.push(FeedKind::ItemSent, msg);
                                        ctx.request_repaint();
                                    }
                                }
                            }
                        }
                    }

                    if in_game && kills_total > 0 {
                        if let Ok(mut b) = bridge.lock() {
                            for target in b.killsanity_targets.clone() {
                                if kills_total >= target {
                                    let loc_name = format!("Killsanity - {target} Kills");
                                    if let Some(&loc_id) = b.location_ids.get(&loc_name) {
                                        if b.sent_checks.insert(loc_id) {
                                            b.outgoing_checks.push(loc_id);
                                            let msg = format!("Killsanity Check Sent: {target} Kills!");
                                            let _ = tx.send(UiEvent::Log(msg.clone()));
                                            overlay.push(FeedKind::Hint, msg);
                                            ctx.request_repaint();
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if in_game && game_active && !merchant_open {
                        let trigger_autosave = bridge.lock().ok().and_then(|mut b| {
                            if let Some(due) = b.autosave_due_at {
                                if std::time::Instant::now() >= due {
                                    b.autosave_due_at = None;
                                    return Some(());
                                }
                            }
                            None
                        });
                        if trigger_autosave.is_some() {
                            if let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) {
                                let _ = s.set_read_timeout(Some(Duration::from_millis(3200)));
                                let _ = s.write_all(b"{\"cmd\":\"auto_save\"}\n");
                                let _ = s.flush();
                                let mut reply = String::new();
                                let _ = BufReader::new(s).read_line(&mut reply);
                                let trimmed = reply.trim();
                                let should_retry = trimmed.is_empty()
                                    || trimmed.contains("timed out")
                                    || trimmed.contains("busy");
                                if should_retry {
                                    if let Ok(mut b) = bridge.lock() {
                                        if b.autosave_retries > 0 {
                                            b.autosave_retries -= 1;
                                            b.autosave_due_at = Some(
                                                std::time::Instant::now() + Duration::from_secs(3),
                                            );
                                        }
                                    }
                                } else if let Ok(mut b) = bridge.lock() {
                                    b.autosave_retries = 0;
                                }
                                let _ = tx.send(UiEvent::Log(format!("Auto-save -> {trimmed}")));
                                ctx.request_repaint();
                            }
                        }
                    }
                    if in_game {
                        let can_run_gameplay = game_active && !merchant_open;
                        let is_setup_cmd = |json: &str| {
                            json.contains("\"set_suppression\"") || json.contains("\"set_loc_overrides\"")
                        };
                        let (next_action, deferred_count) = bridge
                            .lock()
                            .ok()
                            .map(|mut b| {
                                let idx = if can_run_gameplay {
                                    if b.pending_actions.is_empty() { None } else { Some(0) }
                                } else {
                                    b.pending_actions.iter().position(|(_, _, cmd)| is_setup_cmd(cmd))
                                };
                                let picked = idx.and_then(|i| b.pending_actions.remove(i));
                                let remaining = if can_run_gameplay { 0 } else { b.pending_actions.len() };
                                (picked, remaining)
                            })
                            .unwrap_or((None, 0));
                        if !can_run_gameplay && deferred_count > 0 && deferred_count != last_held_count {
                            last_held_count = deferred_count;
                            let reason = if merchant_open { "shop open" } else { "game paused / Alt+Tabbed" };
                            let _ = tx.send(UiEvent::Log(format!(
                                "Holding {deferred_count} queued action(s) ({reason})."
                            )));
                            ctx.request_repaint();
                        } else if deferred_count == 0 {
                            last_held_count = 0;
                        }
                        if let Some((item_index, item_name, cmd_json)) = next_action {
                            if let Ok(mut action_stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) {
                                let _ = action_stream.set_read_timeout(Some(Duration::from_millis(12000)));
                                let _ = action_stream.write_all(format!("{cmd_json}\n").as_bytes());
                                let _ = action_stream.flush();
                                let mut reply = String::new();
                                let _ = BufReader::new(action_stream).read_line(&mut reply);
                                let trimmed = reply.trim();
                                let ok = serde_json::from_str::<serde_json::Value>(trimmed)
                                    .ok()
                                    .and_then(|v| v.get("event").and_then(|e| e.as_str()).map(|e| e == "ack"))
                                    .unwrap_or(false);
                                let retryable = trimmed.is_empty()
                                    || trimmed.contains("timed out")
                                    || trimmed.contains("not loaded in-game")
                                    || trimmed.contains("world is null")
                                    || trimmed.contains("not initialized")
                                    || trimmed.contains("unreadable")
                                    || trimmed.contains("busy");
                                if ok {
                                    if let Some(idx) = item_index {
                                        if let Ok(mut b) = bridge.lock() {
                                            record_ledger_index(&b.seed_key, idx);
                                            if b.auto_save_on_grant {
                                                b.autosave_due_at = Some(
                                                    std::time::Instant::now() + Duration::from_secs(5),
                                                );
                                                b.autosave_retries = 6;
                                            }
                                        }
                                    }
                                    overlay.push(FeedKind::ItemReceived, format!("Applied: {item_name}"));
                                } else if retryable {
                                    if let Ok(mut b) = bridge.lock() {
                                        b.pending_actions.push_front((item_index, item_name, cmd_json));
                                    }
                                    ctx.request_repaint();
                                    continue;
                                } else {
                                    overlay.push(FeedKind::Error, format!("Failed: {item_name}"));
                                }
                                let msg = format!("Applied {item_name} -> {trimmed}");
                                let _ = tx.send(UiEvent::Log(msg));
                                ctx.request_repaint();
                            } else if let Ok(mut b) = bridge.lock() {
                                b.pending_actions.push_front((item_index, item_name, cmd_json));
                            }
                        }
                    }
                }
            }
            thread::sleep(Duration::from_millis(1000));
        }
    });
}

fn randomized_suppression_cmd(claimed_shop_hashes: &[&str]) -> String {
    serde_json::json!({
        "cmd": "set_suppression",
        "enabled": true,
        "claimed_shop_hashes": claimed_shop_hashes,
        "hashes": [
            "0x5B542CC668A6FBD8",
            "0x1A845F9D1339174C",
            "0xE15961DCC70E4E7E",
            "0x61535D09E87BB263",
            "0xFD1C020FDF2A0790",
            "0x1F7B7BC3BC93168F",
            "0xB7F1D5CC74F1AAA2",
            "0x7A1BDDE8FC74F98C",
            "0x86B760B195C8DF33",
            "0x25A2E345A4E1844F",
            "0x753DCEAA7FD30093",
            "0x1254DC408F858045",
            "0xA85C422215D8A938",
            "0x09904A7B70EA1DFF",
            "0x50386D3BCCFC37FB",
            "0x5982B7E47AF7107B",
            "0x532E7F30706DCC95",
            "0xCD7BA6A2BFDA1B4D",
            "0x2E23083182341F2B",
            "0x7C1E86478C58D228",
            "0x2E2E672B2F1C16C6",
            "0x8F06451EABBAEEDB",
            "0x165FBF8DE9802E6C",
            "0x431D6E3A48DE03AD",
            "0x3EEB753FC4989C4F",
            "0xA5DE85B43DB0D020",
            "0x20E06E8566F07756",
            "0x220394A766FEF742",
            "0xCE4F8E81A1824DBE",
            "0x68DBF5021049F87A",
            "0x73381D2DDD3B5C17",
            "0x482442BA4AFEC80E",
            "0x28A5DE598D7D2438",
            "0x3ED97FCADAD7D28D",
            "0xD8FD8275288E072D",
            "0x8CB0D1F357ECC2C3",
            "0xEA654373E0A9197E",
            "0x0EA5C91459A66112",
            "0xB165D97438080F3A",
            "0x3F50E9AE44CD2370"
        ]
    })
    .to_string()
}

fn vulgrim_loc_keys(loc_name: &str) -> Option<(&'static str, &'static [&'static str])> {
    match loc_name {
        "Vulgrim - Scythe Purchase" => Some(("Scythe.PickupTitle", &["Scythe.PickupDetails"])),
        "Vulgrim - Harvester Purchase" => Some(("Harvester.PickupTitle", &["Harvester.PickupDetails"])),
        "Vulgrim - Stoneskin Purchase" => Some(("Stoneskin.PickupTitle", &["Stoneskin.PickupDetails"])),
        "Vulgrim - Immolation Purchase" => Some(("Immolation.PickupTitle", &["Immolation.PickupDetails"])),
        "Vulgrim - Affliction Purchase" => Some(("Affliction.PickupTitle", &["Affliction.PickupDetails"])),
        "Vulgrim - Weapon Master (Divination)" => Some((
            "Divination.PickupTitle",
            &[
                "WeaponEnhancement.Divination.Description",
                "Divination.PickupDetails",
                "WeapEnhance.Divination.Description.Slotted",
            ],
        )),
        "Vulgrim - Combat Lore (Transfixion)" => Some((
            "Transfixion.PickupTitle",
            &[
                "WeaponEnhancement.Transfixion.Description",
                "Transfixion.PickupDetails",
                "WeapEnhance.Transfixion.Description.Slotted",
            ],
        )),
        "Vulgrim - Bane Purchase" => Some((
            "Bane.PickupTitle",
            &[
                "WeaponEnhancement.Bane.Description",
                "Bane.PickupDetails",
                "WeapEnhance.Bane.Description.Slotted",
            ],
        )),
        "Vulgrim - Wrath Core Purchase" => Some(("WrathCore.PickupTitle", &["WrathCore.PickupDetails"])),
        "Vulgrim - Wrath Shard Purchase" => Some(("WrathShard.PickupTitle", &["WrathShard.PickupDetails"])),
        "Vulgrim - Inventory Slot Purchase" => Some(("StorageGem.PickupTitle", &["StorageGem.PickupDetails"])),
        "Vulgrim - Chaos Form Duration" => Some(("Item.ArmageddonRage.Title", &["Item.ArmageddonRage.Description"])),
        "Vulgrim - Crossblade Ricochet Lv1" => Some(("Item.RicochetBlade.Title", &["Item.RicochetBlade.Description"])),
        "Vulgrim - Crossblade Ricochet Lv2" => Some(("Item.RicochetHaze.Title", &["Item.RicochetHaze.Description"])),
        "Vulgrim - Crossblade Shredder" => Some(("ItemShredder.Title", &["ItemShredder.Description"])),
        "Vulgrim - Mercy Damage Upgrade" => Some(("Item.ImpactRounds.Title", &["Item.ImpactRounds.Description"])),
        _ => None,
    }
}

fn intercepted_item_location(item_name: &str) -> Option<&'static str> {
    match item_name {
        "Blade Geyser" => Some("Council - Blade Geyser"),
        "Earthcaller" => Some("Crossroads - Earthcaller Pedestal"),
        "Shadowflight" => Some("Crossroads - Shadowflight Reward"),
        "Crossblade" => Some("Twilight Cathedral - Crossblade"),
        "Abyssal Chain" => Some("Iron Canopy - Abyssal Chain"),
        "Voidwalker" => Some("Black Throne - Voidwalker"),
        "Tremor Gauntlet" => Some("The Hollows - Tremor Gauntlet"),
        "Mercy" => Some("Crossroads - Mercy Reward"),
        "Chaos Form" => Some("Crossroads - Chaos Form Awakening"),
        "Mask of Shadows" => Some("Black Throne - Azrael's Mask of Shadows"),
        "Armageddon Blade" => Some("Crossroads - Reforged Armageddon Blade"),
        "Scythe" => Some("Vulgrim - Scythe Purchase"),
        "Harvester" => Some("Vulgrim - Harvester Purchase"),
        "Stoneskin" => Some("Vulgrim - Stoneskin Purchase"),
        "Immolation" => Some("Vulgrim - Immolation Purchase"),
        "Affliction" => Some("Vulgrim - Affliction Purchase"),
        "Weapon Enhancement (Divination) (Shop)" => Some("Vulgrim - Weapon Master (Divination)"),
        "Weapon Enhancement (Transfixion) (Shop)" => Some("Vulgrim - Combat Lore (Transfixion)"),
        "Weapon Enhancement (Bane) (Shop)" => Some("Vulgrim - Bane Purchase"),
        "Wrath Core (Shop)" => Some("Vulgrim - Wrath Core Purchase"),
        "Wrath Shard (Shop)" => Some("Vulgrim - Wrath Shard Purchase"),
        "Chaos Form Duration" => Some("Vulgrim - Chaos Form Duration"),
        "Crossblade Ricochet Lv1" => Some("Vulgrim - Crossblade Ricochet Lv1"),
        "Crossblade Ricochet Lv2" => Some("Vulgrim - Crossblade Ricochet Lv2"),
        "Crossblade Shredder" => Some("Vulgrim - Crossblade Shredder"),
        "Mercy Upgrade" => Some("Vulgrim - Mercy Damage Upgrade"),
        "Inventory Slot (Shop)" => Some("Vulgrim - Inventory Slot Purchase"),
        _ => None,
    }
}

fn adaptive_trap_tier(checked: usize, total: usize, has_armageddon_blade: bool) -> u8 {
    let pct = if total == 0 {
        0
    } else {
        checked.saturating_mul(100) / total
    };
    let base_tier = if pct >= 80 {
        3
    } else if pct >= 55 {
        2
    } else if pct >= 25 {
        1
    } else {
        0
    };
    if has_armageddon_blade {
        base_tier.max(2)
    } else {
        base_tier
    }
}

fn trap_tier_label(tier: u8) -> &'static str {
    match tier {
        0 => "Early",
        1 => "Mid",
        2 => "Pre-Max",
        _ => "Torment",
    }
}

fn item_to_core_cmd(name: &str, trap_tier: u8) -> Option<String> {
    let grant = |cls: &str| {
        Some(serde_json::json!({ "cmd": "grant_item", "item_class": cls }).to_string())
    };
    match name {
        "Earthcaller" => grant("gear_horn/playergearhorn"),
        "Shadowflight" => grant("gear_tempestcloak/playergeartempestcloak"),
        "Crossblade" => grant("gear_crossblade/playergearcrossblade"),
        "Abyssal Chain" => grant("gear_ghosthook/playergearghosthook"),
        "Voidwalker" => grant("gear_voidwalker/playergearvoidwalker"),
        "Tremor Gauntlet" => grant("gauntlets/weapon_gauntlets"),
        "Mask of Shadows" => grant("gear_eyeoflilith/playergeareyeoflilith"),
        "Armageddon Blade" => grant("items/item_armageddonsword"),
        "Armageddon Blade Shard" => grant("items/item_swordpiece"),
        "Demon Heart" => grant("items/item_demonheart"),
        "Beholder's Key" => grant("items/item_dungeonkey"),
        "Mercy" => grant("weapon_strifesgun/strifes_gun"),
        "Chaos Form" => grant("item_havocform/item_havocform"),
        "Blade Geyser" => grant("wrath_bladegeyser/wrath_bladegeyser"),
        "Scythe" => grant("hellraiser/hellraiser"),
        "Harvester" => grant("harvester/harvester"),
        "Stoneskin" => grant("wrath_stoneskin/wrath_stoneskin"),
        "Immolation" => grant("wrath_immolation/wrath_immolation"),
        "Affliction" => grant("wrath_affliction/wrath_affliction"),
        "Abyssal Armor Piece" => grant("armor/item_armorpiece"),
        "Inventory Slot" => grant("items/item_consumableslot"),
        "Lifestone Shard" => grant("items/item_healthshard"),
        "Wrath Shard" => grant("items/item_wrathshard"),
        "Wrath Core" => grant("items/item_wrathstone"),
        "Ruin Shard" => grant("items/item_ruinshard"),
        "Chaos Form Duration" => grant("items/item_havokformduration"),
        "Crossblade Ricochet Lv1" => grant("items/item_crossbladericochetlv1"),
        "Crossblade Ricochet Lv2" => grant("items/item_crossbladericochetlv2"),
        "Crossblade Shredder" => grant("items/item_crossbladeshredder"),
        "Mercy Upgrade" => grant("items/item_mercygundamage"),
        "Weapon Enhancement (Bane)" => grant("weapon_enhancements/common_bane"),
        "Weapon Enhancement (Desecration)" => grant("weapon_enhancements/common_desecration"),
        "Weapon Enhancement (Divination)" => grant("weapon_enhancements/common_divination"),
        "Weapon Enhancement (Transfixion)" => grant("weapon_enhancements/common_transfixion"),
        "Weapon Enhancement (Death's Blessing)" => grant("weapon_enhancements/legendary_deathsblessing"),
        "Weapon Enhancement (Fury's Madness)" => grant("weapon_enhancements/legendary_furysmadness"),
        "Weapon Enhancement (Strife's Prowess)" => grant("weapon_enhancements/legendary_strifesprowess"),
        "Weapon Enhancement (War's Wrath)" => grant("weapon_enhancements/legendary_warswrath"),
        "Soldier Artifact" => grant("items/artifact_pawn"),
        "Champion Artifact" => grant("items/artifact_general"),
        "Overlord Artifact" => grant("items/artifact_master"),
        "Soul Cache (Small)" => Some("{\"cmd\":\"add_souls\",\"amount\":250.0}".into()),
        "Soul Cache (Medium)" => Some("{\"cmd\":\"add_souls\",\"amount\":500.0}".into()),
        "Soul Cache (Large)" => Some("{\"cmd\":\"add_souls\",\"amount\":1000.0}".into()),
        "Health Refill" => Some("{\"cmd\":\"add_health\",\"amount\":200.0}".into()),
        "Wrath Refill" => Some("{\"cmd\":\"set_wrath\",\"amount\":100.0}".into()),
        "Soul Drain Trap" => {
            let amount = match trap_tier {
                0 => 250,
                1 => 500,
                2 => 750,
                _ => 1000,
            };
            Some(format!("{{\"cmd\":\"remove_souls\",\"amount\":{amount}}}"))
        }
        "Wrath Drain Trap" => Some("{\"cmd\":\"set_wrath\",\"amount\":0.0}".into()),
        "Chaos Wipe Trap" => Some("{\"cmd\":\"reset_chaos\"}".into()),
        "Damage Trap" => {
            let dmg = match trap_tier {
                0 => -100.0,
                1 => -150.0,
                2 => -200.0,
                _ => -250.0,
            };
            Some(format!("{{\"cmd\":\"add_health\",\"amount\":{dmg:.1}}}"))
        }
        "Ambush Trap" => {
            let (tier_key, count) = match trap_tier {
                0 => ("tier0", 3),
                1 => ("tier1", 5),
                2 => ("tier2", 7),
                _ => ("tier3", 9),
            };
            Some(format!(
                "{{\"cmd\":\"spawn_ambush\",\"enemy_class\":\"{tier_key}\",\"count\":{count}}}"
            ))
        }
        "Ragdoll Trap" | "Unequip Trap" => {
            const RESOURCES: [&str; 5] = [
                "{\"cmd\":\"add_souls\",\"amount\":250.0}",
                "{\"cmd\":\"add_souls\",\"amount\":500.0}",
                "{\"cmd\":\"add_souls\",\"amount\":1000.0}",
                "{\"cmd\":\"add_health\",\"amount\":200.0}",
                "{\"cmd\":\"set_wrath\",\"amount\":100.0}",
            ];
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos() as usize)
                .unwrap_or(0);
            Some(RESOURCES[nanos % RESOURCES.len()].into())
        }
        _ => None,
    }
}

fn ledger_path() -> PathBuf {
    app_base_dir().join("ds1_ap_ledger.json")
}

fn load_ledger(seed_key: &str) -> HashSet<usize> {
    fs::read_to_string(ledger_path())
        .ok()
        .and_then(|s| serde_json::from_str::<HashMap<String, Vec<usize>>>(&s).ok())
        .and_then(|map| map.get(seed_key).cloned())
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

fn save_ledger(seed_key: &str, applied: &HashSet<usize>) {
    let mut map = fs::read_to_string(ledger_path())
        .ok()
        .and_then(|s| serde_json::from_str::<HashMap<String, Vec<usize>>>(&s).ok())
        .unwrap_or_default();
    let mut list: Vec<usize> = applied.iter().copied().collect();
    list.sort_unstable();
    map.insert(seed_key.to_string(), list);
    if let Ok(json) = serde_json::to_string_pretty(&map) {
        let _ = fs::write(ledger_path(), json);
    }
}

fn record_ledger_index(seed_key: &str, idx: usize) {
    if seed_key.is_empty() {
        return;
    }
    let mut set = load_ledger(seed_key);
    if set.insert(idx) {
        save_ledger(seed_key, &set);
    }
}

fn format_print_json(
    pkt: &serde_json::Value,
    my_slot: &str,
    player_names: &std::collections::HashMap<String, String>,
    player_games: &std::collections::HashMap<i64, String>,
    item_names: &std::collections::HashMap<(String, String), String>,
    location_names: &std::collections::HashMap<(String, String), String>,
) -> (FeedKind, String) {
    let mut text = String::new();
    if let Some(parts) = pkt.get("data").and_then(|v| v.as_array()) {
        for part in parts {
            let raw = part.get("text").and_then(|v| v.as_str()).unwrap_or("");
            match part.get("type").and_then(|v| v.as_str()) {
                Some("player_id") => {
                    if let Some(name) = player_names.get(raw) {
                        text.push_str(name);
                        continue;
                    }
                }
                Some("item_id") => {
                    if let Some(pid) = part.get("player").and_then(|v| v.as_i64()) {
                        if let Some(game) = player_games.get(&pid) {
                            if let Some(name) = item_names.get(&(game.clone(), raw.to_string())) {
                                text.push_str(name);
                                continue;
                            }
                        }
                    }
                }
                Some("location_id") => {
                    if let Some(pid) = part.get("player").and_then(|v| v.as_i64()) {
                        if let Some(game) = player_games.get(&pid) {
                            if let Some(name) = location_names.get(&(game.clone(), raw.to_string())) {
                                text.push_str(name);
                                continue;
                            }
                        }
                    }
                }
                _ => {}
            }
            text.push_str(raw);
        }
    }
    let msg_type = pkt.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let kind = match msg_type {
        "Hint" => FeedKind::Hint,
        "ItemSend" | "ItemCheat" => {
            if text.contains(&format!("to {my_slot}")) || text.contains(&format!("{my_slot} found")) {
                FeedKind::ItemReceived
            } else {
                FeedKind::ItemSent
            }
        }
        "Error" | "Trap" => FeedKind::Error,
        _ => FeedKind::Info,
    };
    (kind, text.trim().to_string())
}

fn build_connect_packet(slot: &str, password: &str, death_link: bool) -> String {
    let tags: &[&str] = if death_link { &["AP", "DeathLink"] } else { &["AP"] };
    serde_json::json!([{
        "cmd": "Connect",
        "password": if password.is_empty() { serde_json::Value::Null } else { serde_json::Value::String(password.to_string()) },
        "game": AP_GAME_NAME,
        "name": slot,
        "uuid": "ds1-ap-rust-0.1",
        "version": { "major": 0, "minor": 6, "build": 0, "class": "Version" },
        "items_handling": 7,
        "tags": tags,
        "slot_data": true
    }])
    .to_string()
}

fn play_secret_chime() {
    thread::spawn(|| {
        let Ok((_stream, handle)) = rodio::OutputStream::try_default() else {
            return;
        };
        let Ok(sink) = rodio::Sink::try_new(&handle) else {
            return;
        };
        let cursor = std::io::Cursor::new(SECRET_CHIME_MP3);
        let Ok(source) = rodio::Decoder::new(cursor) else {
            return;
        };
        sink.append(source);
        sink.sleep_until_end();
    });
}

fn proxy_needs_update(installed: &Path) -> bool {
    let Ok(meta) = fs::metadata(installed) else {
        return false;
    };
    if meta.len() != EMBEDDED_CORE_DLL.len() as u64 {
        return true;
    }
    match fs::read(installed) {
        Ok(bytes) => bytes != EMBEDDED_CORE_DLL,
        Err(_) => false,
    }
}

fn app_base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn config_path() -> PathBuf {
    app_base_dir().join("ds1_ap_config.json")
}

fn load_config() -> LauncherConfig {
    fs::read_to_string(config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_config(cfg: &LauncherConfig) {
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(config_path(), json);
    }
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([860.0, 680.0])
        .with_min_inner_size([740.0, 540.0]);
    if let Some(icon) = theme::load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let res = eframe::run_native(
        "Darksiders Warmastered — Archipelago Launcher",
        options,
        Box::new(|cc| Ok(Box::new(LauncherApp::new(cc)))),
    );
    if res.is_ok() {
        std::process::exit(0);
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_trap_tier_scales_and_jumps_on_blade() {
        assert_eq!(adaptive_trap_tier(0, 100, false), 0);
        assert_eq!(adaptive_trap_tier(24, 100, false), 0);
        assert_eq!(adaptive_trap_tier(25, 100, false), 1);
        assert_eq!(adaptive_trap_tier(55, 100, false), 2);
        assert_eq!(adaptive_trap_tier(80, 100, false), 3);
        assert_eq!(adaptive_trap_tier(0, 100, true), 2);
        assert_eq!(adaptive_trap_tier(30, 100, true), 2);
        assert_eq!(adaptive_trap_tier(85, 100, true), 3);
    }
}
