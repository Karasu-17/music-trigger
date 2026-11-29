//! 应用入口：托盘、窗口管理、LoL 轮询数据源 + 触发引擎

mod config;
mod shortcut;

use config::{Condition, Config};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, LogicalPosition, Manager, PhysicalPosition, State, WindowEvent};

/// 每条规则触发后的冷却时间（规则级，互不影响）
const COOLDOWN: Duration = Duration::from_secs(60);
/// 滞回回差：触发后血量须回升到阈值+10% 才重新待命
const HYSTERESIS: f64 = 10.0;
/// 轮询间隔
const POLL_INTERVAL: Duration = Duration::from_secs(1);

pub struct AppState {
    config: RwLock<Config>,
    /// 每条规则的运行时状态（armed / last_fired），对局结束时清空
    states: Mutex<HashMap<String, RuleRt>>,
    cfg_path: std::path::PathBuf,
    master_item: OnceLock<CheckMenuItem<tauri::Wry>>,
    ct_item: OnceLock<CheckMenuItem<tauri::Wry>>,
}

/// 血量类规则的待命状态；死亡类规则只关心 last_fired
struct RuleRt {
    armed: bool,
    last_fired: Option<Instant>,
}

impl Default for RuleRt {
    fn default() -> Self {
        Self { armed: true, last_fired: None }
    }
}

struct Gs {
    in_game: bool,
    hp_pct: f64,
    dead: bool,
    /// 己方存活人数（含你）
    ally_alive: usize,
    /// 敌方存活人数
    enemy_alive: usize,
    /// 事件列表总长（游标去重用）
    total_events: usize,
    /// 本轮新增多杀事件的击杀者名
    multikills: Vec<String>,
    /// 你的游戏内名称（事件归属比对用）
    my_names: Vec<String>,
}

/// 本轮轮询计算出的各类状态边沿
struct Edges {
    dead_edge: bool,
    respawn_edge: bool,
    solo_edge: bool,
    ally_wipe: bool,
    enemy_wipe: bool,
}

#[tauri::command]
fn get_config(state: State<AppState>) -> Config {
    state.config.read().unwrap().clone()
}

#[tauri::command]
fn save_config(app: AppHandle, state: State<AppState>, config: Config) -> Result<(), String> {
    let _ = config.save(&state.cfg_path).map_err(|e| e.to_string());
    *state.config.write().unwrap() = config.clone();
    // 同步托盘勾选与卡片穿透状态
    if let Some(item) = state.master_item.get() {
        let _ = item.set_checked(config.master_enabled);
    }
    if let Some(item) = state.ct_item.get() {
        let _ = item.set_checked(config.card_click_through);
    }
    apply_click_through(&app);
    // 广播给歌词卡（音量等实时生效）
    let _ = app.emit("config-changed", &config);
    Ok(())
}

/// 按当前配置同步歌词卡的鼠标穿透
fn apply_click_through(app: &AppHandle) {
    let ct = app.state::<AppState>().config.read().unwrap().card_click_through;
    if let Some(win) = app.get_webview_window("card") {
        let _ = win.set_ignore_cursor_events(ct);
    }
}

#[tauri::command]
fn save_card_position(state: State<AppState>, x: i32, y: i32) -> Result<(), String> {
    let cfg = {
        let mut c = state.config.write().unwrap();
        c.card_pos = Some((x, y));
        c.clone()
    };
    cfg.save(&state.cfg_path).map_err(|e| e.to_string())
}

/// 摆位（首次自动右上角）后显示歌词卡；卡片窗口 focusable=false，不会抢游戏焦点
#[tauri::command]
fn show_card(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let win = app.get_webview_window("card").ok_or("card 窗口不存在")?;
    // 读锁只在本行存活，后续写锁（保存位置）不会自锁
    let pos = state.config.read().unwrap().card_pos;
    match pos {
        Some((x, y)) => {
            let _ = win.set_position(PhysicalPosition::new(x, y));
        }
        None => {
            if let Ok(Some(mon)) = win.primary_monitor() {
                let scale = mon.scale_factor();
                let card = win.outer_size().unwrap_or_default();
                // 主屏右上角留 24px 边距（逻辑像素）
                let x = mon.size().width as f64 / scale - card.width as f64 / scale - 24.0;
                let y = 24.0;
                let _ = win.set_position(LogicalPosition::new(x, y));
                if let Ok(p) = win.outer_position() {
                    let cfg = {
                        let mut c = state.config.write().unwrap();
                        c.card_pos = Some((p.x, p.y));
                        c.clone()
                    };
                    let _ = cfg.save(&state.cfg_path);
                }
            }
        }
    }
    win.show().map_err(|e| e.to_string())?;
    apply_click_through(&app);
    Ok(())
}

/// 试触发：绕过总开关/冷却/滞回，直接走完整播放管线
#[tauri::command]
fn test_trigger(app: AppHandle, state: State<AppState>, rule_id: String) -> Result<(), String> {
    let cfg = state.config.read().unwrap().clone();
    let rule = cfg.rules.iter().find(|r| r.id == rule_id).ok_or("规则不存在")?;
    let song = rule.song_path.clone().ok_or("该规则未配置歌曲文件")?;
    fire(app, rule.id.clone(), song, rule.title.clone(), rule.icon_path.clone());
    Ok(())
}

/// 文件选择：绕开 dialog 插件的 JS 命令（其响应在本机不返回），直接用 Rust API
#[tauri::command]
async fn pick_file(app: AppHandle, kind: String) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = std::sync::mpsc::channel::<Option<tauri_plugin_dialog::FilePath>>();
    let dialog = app.dialog().file();
    let dialog = if kind == "image" {
        dialog.add_filter("图片", &["webp", "png", "jpg", "jpeg", "gif"])
    } else {
        dialog.add_filter("音频", &["mp3", "flac", "wav", "ogg", "m4a", "aac"])
    };
    dialog.pick_file(move |p| {
        let _ = tx.send(p);
    });
    let path = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| e.to_string())?;
    Ok(path.map(|p| p.to_string()))
}

fn fire(app: AppHandle, id: String, song: String, title: Option<String>, icon: Option<String>) {
    let _ = app.emit("trigger-fired", serde_json::json!({ "ruleId": id, "songPath": song, "title": title, "iconPath": icon }));
}

/// LoL 官方 Live Client Data API 轮询 + 触发引擎主循环
fn spawn_poller(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        // ponytail: 单例 client，证书为 localhost 自签名，忽略校验
        let client = match reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .timeout(Duration::from_secs(2))
            .build()
        {
            Ok(c) => c,
            Err(_) => return,
        };
        let mut in_game = false;
        let mut dead = false;
        let mut ally_alive = 0usize;
        let mut enemy_alive = 0usize;
        let mut solo = false;
        let mut events_seen = 0usize;
        loop {
            let gs = poll_once(&client, &mut events_seen).await;
            // 对局边界：进入/离开对局都清空规则状态（下一局重新武装）
            if gs.in_game != in_game {
                app.state::<AppState>().states.lock().unwrap().clear();
                // 以首拍快照重置边沿基准与事件游标，避免跨局历史误触发
                events_seen = gs.total_events;
                solo = gs.in_game && !gs.dead && gs.ally_alive == 1;
                let _ = app.emit("game-state", serde_json::json!({ "inGame": gs.in_game }));
            }
            if gs.in_game && app.state::<AppState>().config.read().unwrap().master_enabled {
                let edges = Edges {
                    dead_edge: gs.dead && !dead,
                    respawn_edge: !gs.dead && dead,
                    solo_edge: (!gs.dead && gs.ally_alive == 1) && !solo,
                    ally_wipe: gs.ally_alive == 0 && ally_alive > 0,
                    enemy_wipe: gs.enemy_alive == 0 && enemy_alive > 0,
                };
                evaluate(&app, &gs, &edges);
                solo = !gs.dead && gs.ally_alive == 1;
            }
            in_game = gs.in_game;
            dead = gs.dead;
            ally_alive = gs.ally_alive;
            enemy_alive = gs.enemy_alive;
            tokio::time::sleep(POLL_INTERVAL).await;
        }
    });
}

async fn poll_once(client: &reqwest::Client, events_seen: &mut usize) -> Gs {
    let url = "https://127.0.0.1:2999/liveclientdata/allgamedata";
    let empty = Gs {
        in_game: false,
        hp_pct: 100.0,
        dead: false,
        ally_alive: 0,
        enemy_alive: 0,
        total_events: 0,
        multikills: Vec::new(),
        my_names: Vec::new(),
    };
    if let Ok(resp) = client.get(url).send().await {
        if let Ok(v) = resp.json::<serde_json::Value>().await {
            // 国服/新版 API 字段为 currentHealth，旧版为 health，两者兼容
            let hp = v
                .pointer("/activePlayer/championStats/currentHealth")
                .or_else(|| v.pointer("/activePlayer/championStats/health"))
                .and_then(|x| x.as_f64());
            let mx = v.pointer("/activePlayer/championStats/maxHealth").and_then(|x| x.as_f64());
            let Some((hp, mx)) = hp.zip(mx) else {
                return empty;
            };
            // 身份与队伍
            let my = v.pointer("/activePlayer/summonerName").and_then(|x| x.as_str()).unwrap_or("");
            let riot = v.pointer("/activePlayer/riotIdGameName").and_then(|x| x.as_str()).unwrap_or("");
            let mut my_names: Vec<String> = [my, riot].iter().map(|s| s.to_string()).collect();
            my_names.retain(|n| !n.is_empty());
            let players = v.pointer("/allPlayers").and_then(|x| x.as_array()).cloned().unwrap_or_default();
            let my_team = players
                .iter()
                .find(|p| p.get("summonerName").and_then(|x| x.as_str()) == Some(my))
                .and_then(|p| p.get("team"))
                .and_then(|x| x.as_str())
                .map(|s| s.to_string());
            let mut ally_alive = 0usize;
            let mut enemy_alive = 0usize;
            for p in &players {
                let t = p.get("team").and_then(|x| x.as_str()).unwrap_or("");
                let is_dead = p.get("isDead").and_then(|x| x.as_bool()).unwrap_or(false);
                if is_dead {
                    continue;
                }
                if my_team.as_deref() == Some(t) {
                    ally_alive += 1;
                } else {
                    enemy_alive += 1;
                }
            }
            // 事件游标去重：只处理本轮新增事件
            let events = v.pointer("/events/Events").and_then(|x| x.as_array()).cloned().unwrap_or_default();
            let total = events.len();
            let mut multikills = Vec::new();
            if *events_seen < total {
                for e in &events[*events_seen..] {
                    if e.get("EventName").and_then(|x| x.as_str()).map(|s| s.eq_ignore_ascii_case("multikill")).unwrap_or(false) {
                        if let Some(k) = e.get("KillerName").and_then(|x| x.as_str()) {
                            multikills.push(k.to_string());
                        }
                    }
                }
                *events_seen = total;
            }
            return Gs {
                in_game: true,
                hp_pct: if mx > 0.0 { hp / mx * 100.0 } else { 0.0 },
                dead: hp <= 0.0,
                ally_alive,
                enemy_alive,
                total_events: total,
                multikills,
                my_names,
            };
        }
    }
    empty
}

/// 事件/边沿类条件的公共触发：命中且冷却已过 → 记冷却并播放
fn fire_edge(app: &AppHandle, rt: &mut RuleRt, r: &config::Rule, edges_hit: bool, cd_ok: bool, now: Instant) {
    if edges_hit && cd_ok {
        rt.last_fired = Some(now);
        fire(
            app.clone(),
            r.id.clone(),
            r.song_path.clone().unwrap(),
            r.title.clone(),
            r.icon_path.clone(),
        );
    }
}

fn evaluate(app: &AppHandle, gs: &Gs, edges: &Edges) {
    let st = app.state::<AppState>();
    let cfg = st.config.read().unwrap().clone();
    let mut states = st.states.lock().unwrap();
    let now = Instant::now();
    for r in &cfg.rules {
        if !r.enabled || r.game != "lol" || r.song_path.is_none() {
            continue;
        }
        let rt = states.entry(r.id.clone()).or_default();
        let cd_ok = rt.last_fired.map(|t| now - t >= COOLDOWN).unwrap_or(true);
        match &r.condition {
            Condition::Hp { threshold } => {
                // 死亡交给死亡规则处理，血量规则不在此刻触发
                if !gs.dead {
                    if gs.hp_pct <= *threshold {
                        if rt.armed && cd_ok {
                            rt.armed = false;
                            rt.last_fired = Some(now);
                            fire(app.clone(), r.id.clone(), r.song_path.clone().unwrap(), r.title.clone(), r.icon_path.clone());
                        }
                    } else if gs.hp_pct > threshold + HYSTERESIS {
                        rt.armed = true; // 滞回：回升足够多才重新待命
                    }
                }
            }
            Condition::Death => {
                // 边沿触发：仅在死→活的下一次死亡时再次触发，再叠加冷却
                fire_edge(app, rt, r, edges.dead_edge, cd_ok, now);
            }
            Condition::Respawn => {
                // 边沿触发：死亡→复活瞬间（血量从 0 回到正值的下一拍）
                fire_edge(app, rt, r, edges.respawn_edge, cd_ok, now);
            }
            Condition::SoloStanding => {
                // 边沿触发：队友全灭、仅你存活的瞬间
                fire_edge(app, rt, r, edges.solo_edge, cd_ok, now);
            }
            Condition::EnemyAce => {
                // 边沿触发：敌方全灭的瞬间（无论你是否存活）
                fire_edge(app, rt, r, edges.enemy_wipe, cd_ok, now);
            }
            Condition::AllyAce => {
                // 边沿触发：我方全灭的瞬间
                fire_edge(app, rt, r, edges.ally_wipe, cd_ok, now);
            }
            Condition::MultiKill => {
                // 事件触发：你打出多杀（双杀及以上），叠加冷却
                let mine = gs
                    .multikills
                    .iter()
                    .any(|k| gs.my_names.iter().any(|n| n.eq_ignore_ascii_case(k)));
                fire_edge(app, rt, r, mine, cd_ok, now);
            }
        }
    }
}

fn show_settings(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("settings") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let cfg = app.state::<AppState>().config.read().unwrap().clone();
    let settings = MenuItem::with_id(app, "settings", "打开设置", true, None::<&str>)?;
    let master = CheckMenuItem::with_id(app, "master", "触发总开关", true, cfg.master_enabled, None::<&str>)?;
    app.state::<AppState>().master_item.set(master.clone()).ok();
    let ct = CheckMenuItem::with_id(app, "ct", "歌词卡鼠标穿透", true, cfg.card_click_through, None::<&str>)?;
    app.state::<AppState>().ct_item.set(ct.clone()).ok();
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings, &PredefinedMenuItem::separator(app)?, &master, &ct, &PredefinedMenuItem::separator(app)?, &quit])?;
    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("音乐触发器")
        .menu(&menu)
        .on_menu_event(|app, ev| match ev.id().as_ref() {
            "settings" => show_settings(app),
            "master" => toggle_master(app),
            "ct" => toggle_click_through(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

fn toggle_master(app: &AppHandle) {
    let cfg = {
        let st = app.state::<AppState>();
        let mut c = st.config.write().unwrap();
        c.master_enabled = !c.master_enabled;
        c.clone()
    };
    let _ = cfg.save(&app.state::<AppState>().cfg_path);
    if let Some(item) = app.state::<AppState>().master_item.get() {
        let _ = item.set_checked(cfg.master_enabled);
    }
}

fn toggle_click_through(app: &AppHandle) {
    let cfg = {
        let st = app.state::<AppState>();
        let mut c = st.config.write().unwrap();
        c.card_click_through = !c.card_click_through;
        c.clone()
    };
    let _ = cfg.save(&app.state::<AppState>().cfg_path);
    if let Some(item) = app.state::<AppState>().ct_item.get() {
        let _ = item.set_checked(cfg.card_click_through);
    }
    apply_click_through(app);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // 二次启动时唤出设置窗口
            show_settings(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let cfg_path = dir.join("config.json");
            let cfg = Config::load(&cfg_path);
            app.manage(AppState {
                config: RwLock::new(cfg),
                states: Mutex::new(HashMap::new()),
                cfg_path,
                master_item: OnceLock::new(),
                ct_item: OnceLock::new(),
            });
            spawn_poller(app.handle().clone());
            build_tray(app.handle())?;
            shortcut::spawn_stop_shortcut(app.handle().clone());
            // 窗口在 manage 之后创建，避免 webview 抢先调用未注册状态的命令（release 内嵌资源秒加载）
            use tauri::{WebviewUrl, WebviewWindowBuilder};
            WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("/".into()))
                .title("音乐触发器")
                .inner_size(820.0, 620.0)
                .min_inner_size(720.0, 520.0)
                .build()?;
            WebviewWindowBuilder::new(app, "card", WebviewUrl::App("/".into()))
                .inner_size(380.0, 116.0)
                .transparent(true)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .focusable(false)
                .shadow(false)
                .resizable(false)
                .visible(false)
                .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
                .build()?;
            Ok(())
        })
        .on_window_event(|window, event| {
            // 设置窗口点关闭 = 隐藏到托盘
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "settings" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![get_config, save_config, save_card_position, show_card, test_trigger, pick_file])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
