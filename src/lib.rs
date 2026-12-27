//! taiwan-gis-ai 整合層：RustGIS Hub 圖層 + 本機 Ollama 問答。
//! 原則：只依實際圖層資料回答、附來源、無資料明示無法判讀不編造；
//! 操作白名單，危險操作需 confirm=true。公開 MIT。
#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use axum::{extract::{Path, State}, http::StatusCode, response::{Html, IntoResponse}, routing::{get, post}, Json, Router};
mod i18n_layers;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::{Arc, Mutex}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

const HUB: &str = "http://127.0.0.1:18790";
const OLLAMA: &str = "http://127.0.0.1:11435";
const MODELS: [&str; 2] = ["qwen3.5:0.8b", "qwen3.5:2b"];
const ACTIONS: [&str; 4] = ["load_layer", "query_stats", "refresh_cache", "hub_refresh_basemaps"];
const DANGEROUS: [&str; 2] = ["refresh_cache", "hub_refresh_basemaps"];

#[derive(Clone)]
struct AppState { cache: Arc<Mutex<Option<(Instant, Value)>>>, last: Arc<Mutex<Instant>> }
impl AppState { fn touch(&self){ *self.last.lock().unwrap() = Instant::now(); } }

fn now_unix() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

async fn curl_fetch(url: &str, post_data: Option<&str>, timeout: u64) -> Result<(u16, String), String> {
    let mut cmd = tokio::process::Command::new("curl");
    cmd.args(["-sS","-m",&timeout.to_string(),"-w","\n%{http_code}","-H","Accept: application/json"]);
    if let Some(d) = post_data { cmd.args(["-H","Content-Type: application/json","--data-binary",d]); }
    cmd.arg(url);
    let out = cmd.output().await.map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, code) = text.rsplit_once('\n').unwrap_or((&text, "0"));
    Ok((code.trim().parse().unwrap_or(0), body.to_string()))
}
async fn fetch_json(url: &str, timeout: u64) -> Result<Value, String> {
    let (code, body) = curl_fetch(url, None, timeout).await?;
    if code != 200 { return Err(format!("HTTP {code}")); }
    serde_json::from_str(&body).map_err(|e| format!("JSON parse: {e}"))
}

/// 正規化圖層清單：即時圖層 + 桃園資料集（僅目錄，不預載 GeoJSON）
fn normalize_layers(realtime: &Value, tycg: &Value) -> Value {
    let mut layers = Vec::new();
    if let Some(cols) = realtime.get("collections").and_then(|v| v.as_array()) {
        for c in cols {
            let (lid,ltitle,lsrc,lcat)=(c.get("id").and_then(|v|v.as_str()).unwrap_or(""),c.get("title").and_then(|v|v.as_str()).unwrap_or(""),c.get("source_name").and_then(|v|v.as_str()).unwrap_or(""),c.get("category").and_then(|v|v.as_str()).unwrap_or(""));
            layers.push(json!({
                "id": c.get("id"), "title": c.get("title"), "title_en": i18n_layers::title_en(lid,ltitle),
                "category": c.get("category"), "category_en": i18n_layers::category_en(lcat),
                "kind": "realtime", "source": c.get("source_name"), "source_en": i18n_layers::source_en(lsrc), "source_url": c.get("source_url"),
                "description": c.get("description"), "auth": c.get("auth"),
                "geojson_url": c.get("geojson_url"), "geometry_type": c.get("geometry_type"),
            }));
        }
    }
    if let Some(ds) = tycg.get("datasets").and_then(|v| v.as_array()) {
        for d in ds {
            let pid = d.get("pid").and_then(|v| v.as_str()).unwrap_or("");
            let (ltitle,lsrc,lcat)=(d.get("title").and_then(|v|v.as_str()).unwrap_or(""),d.get("org").and_then(|v|v.as_str()).unwrap_or(""),d.get("group").and_then(|v|v.as_str()).unwrap_or(""));
            layers.push(json!({
                "id": format!("tycg:{pid}"), "title": d.get("title"), "title_en": i18n_layers::title_en(&format!("tycg:{pid}"),ltitle),
                "category": d.get("group"), "category_en": i18n_layers::category_en(lcat),
                "kind": "taoyuan", "source": d.get("org"), "source_en": i18n_layers::source_en(lsrc), "source_url": Value::Null,
                "description": format!("桃園開放資料，更新頻率 {}", d.get("update_freq").and_then(|v| v.as_str()).unwrap_or("")),
                "auth": "none",
                "geojson_url": format!("{HUB}/api/v1/tycg/{pid}.geojson"),
                "geometry_type": Value::Null,
            }));
        }
    }
    json!({"fetched_at_unix": now_unix(), "count": layers.len(), "layers": layers,
           "hub": HUB, "note_zh": "圖層來自 RustGIS Hub 目錄；統計為載入當下 GeoJSON 計算。",
           "note_en": "Layers from the RustGIS Hub catalog; stats computed from GeoJSON at load time."})
}

async fn get_layers(state: &AppState, force: bool) -> Result<Value, String> {
    if !force {
        if let Some((t, v)) = &*state.cache.lock().unwrap() {
            if t.elapsed() < Duration::from_secs(60) { return Ok(v.clone()); }
        }
    }
    let realtime = fetch_json(&format!("{HUB}/api/v1/tw/realtime/catalog"), 15).await?;
    let tycg = fetch_json(&format!("{HUB}/api/v1/tycg/catalog"), 15).await.unwrap_or(json!({"datasets":[]}));
    let v = normalize_layers(&realtime, &tycg);
    *state.cache.lock().unwrap() = Some((Instant::now(), v.clone()));
    Ok(v)
}

fn find_layer<'a>(layers: &'a Value, id: &str) -> Option<&'a Value> {
    layers.get("layers")?.as_array()?.iter().find(|l| l.get("id").and_then(|v| v.as_str()) == Some(id))
}

/// GeoJSON 統計：feature 數、幾何型別、bbox、屬性鍵、樣本（截斷）
fn geojson_stats(gj: &Value) -> Value {
    let features = gj.get("features").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut geom: BTreeMap<String, usize> = BTreeMap::new();
    let mut keys: BTreeMap<String, usize> = BTreeMap::new();
    let mut bbox = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    fn walk_coords(v: &Value, bbox: &mut [f64; 4]) {
        if let Some(a) = v.as_array() {
            if a.len() >= 2 && a[0].is_number() && a[1].is_number() {
                let (x, y) = (a[0].as_f64().unwrap(), a[1].as_f64().unwrap());
                if x.is_finite() && y.is_finite() && x.abs() <= 180.0 && y.abs() <= 90.0 {
                    bbox[0] = bbox[0].min(x); bbox[1] = bbox[1].min(y);
                    bbox[2] = bbox[2].max(x); bbox[3] = bbox[3].max(y);
                }
            } else { for c in a { walk_coords(c, bbox); } }
        }
    }
    for f in &features {
        let gt = f.pointer("/geometry/type").and_then(|v| v.as_str()).unwrap_or("None").to_string();
        *geom.entry(gt).or_default() += 1;
        if let Some(c) = f.pointer("/geometry/coordinates") { walk_coords(c, &mut bbox); }
        if let Some(p) = f.get("properties").and_then(|v| v.as_object()) {
            for k in p.keys() { *keys.entry(k.clone()).or_default() += 1; }
        }
    }
    let samples: Vec<Value> = features.iter().take(5).map(|f| {
        let mut p = f.get("properties").cloned().unwrap_or(json!({}));
        if let Some(o) = p.as_object_mut() {
            o.retain(|_, v| !v.is_null());
            for (_, v) in o.iter_mut() {
                if let Some(s) = v.as_str() { if s.chars().count() > 80 { *v = json!(s.chars().take(80).collect::<String>()); } }
            }
        }
        p
    }).collect();
    let has_bbox = bbox[0] != f64::MAX;
    json!({"feature_count": features.len(), "geometry_types": geom,
           "bbox": if has_bbox { json!(bbox) } else { Value::Null },
           "property_keys": keys.keys().collect::<Vec<_>>(), "samples": samples})
}

async fn layer_stats(state: &AppState, id: &str) -> Result<Value, String> {
    let layers = get_layers(state, false).await?;
    let layer = find_layer(&layers, id).cloned().ok_or_else(|| format!("unknown layer: {id}"))?;
    let url = layer.get("geojson_url").and_then(|v| v.as_str()).ok_or("layer has no geojson_url")?.to_string();
    // 白名單：只允許 Hub 本機 URL，防 SSRF
    if !url.starts_with(&format!("{HUB}/")) { return Err("geojson_url not in hub whitelist".into()); }
    let gj = fetch_json(&url, 30).await?;
    Ok(json!({"layer": layer, "stats": geojson_stats(&gj), "fetched_at_unix": now_unix(),
              "source": layer.get("source"), "source_url": layer.get("source_url")}))
}


async fn layer_geojson(state: &AppState, id: &str) -> Result<Value, String> {
    let layers = get_layers(state, false).await?;
    let layer = find_layer(&layers, id).cloned().ok_or_else(|| format!("unknown layer: {id}"))?;
    let url = layer.get("geojson_url").and_then(|v| v.as_str()).ok_or("layer has no geojson_url")?.to_string();
    if !url.starts_with(&format!("{HUB}/")) { return Err("geojson_url not in hub whitelist".into()); }
    let mut gj = fetch_json(&url, 30).await?;
    // Cap map payload; truncation is explicit, never silent.
    if let Some(feats) = gj.get_mut("features").and_then(|v| v.as_array_mut()) {
        if feats.len() > 20000 {
            feats.truncate(20000);
            if let Some(o) = gj.as_object_mut() { o.insert("_truncated".into(), json!(true)); }
        }
    }
    Ok(gj)
}

fn relevant_layers(layers: &Value, q: &str) -> Vec<Value> {
    let ql = q.to_lowercase();
    let terms: Vec<&str> = ["雨","水位","淹水","水庫","警","地震","颱風","空品","空氣","單車","youBike","cctv","地下水","閘門","桃園","rain","water","flood","alert","reservoir","air","bike"]
        .iter().filter(|t| ql.contains(&t.to_lowercase())).cloned().collect();
    let all = layers.get("layers").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if terms.is_empty() { return all.into_iter().take(10).collect(); }
    let mut hits: Vec<Value> = all.iter().filter(|l| {
        let hay = format!("{} {} {}", l.get("title").and_then(|v| v.as_str()).unwrap_or(""),
            l.get("category").and_then(|v| v.as_str()).unwrap_or(""),
            l.get("description").and_then(|v| v.as_str()).unwrap_or("")).to_lowercase();
        terms.iter().any(|t| hay.contains(&t.to_lowercase()))
    }).cloned().collect();
    hits.truncate(8);
    hits
}

fn build_prompt(question: &str, context: &Value) -> String {
    format!("你是台灣 GIS 資料助理。只能根據以下實際圖層資料回答，禁止編造數字、地點或狀態。\
資料不足或無法判讀時，必須明說「無法判讀」並說明缺什麼。回答附來源圖層名稱。用繁體中文，簡潔。\n\n\
【實際資料】\n{}\n\n【問題】{}\n\n【回答】", serde_json::to_string_pretty(context).unwrap_or_default(), question)
}

#[derive(Deserialize)]
struct AskReq { question: String, layer_id: Option<String>, model: Option<String> }
#[derive(Deserialize)]
struct ActionReq { action: String, layer_id: Option<String>, confirm: Option<bool> }

fn valid_model(m: &str) -> bool { MODELS.contains(&m) }
fn action_allowed(a: &str, confirm: bool) -> Result<(), String> {
    if !ACTIONS.contains(&a) { return Err(format!("action not in whitelist: {a}")); }
    if DANGEROUS.contains(&a) && !confirm { return Err("dangerous action requires confirm=true".into()); }
    Ok(())
}

async fn ask(State(state): State<AppState>, Json(req): Json<AskReq>) -> impl IntoResponse {
    state.touch();
    let model = req.model.clone().unwrap_or_else(|| MODELS[0].into());
    if !valid_model(&model) {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": format!("model not in whitelist: {model}"), "models": MODELS})));
    }
    if req.question.trim().is_empty() || req.question.chars().count() > 500 {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "question empty or >500 chars"})));
    }
    // 蒐集實際資料 context
    let context = if let Some(id) = &req.layer_id {
        match layer_stats(&state, id).await {
            Ok(v) => v,
            Err(e) => return (StatusCode::OK, Json(json!({
                "answer": format!("無法判讀：圖層 {id} 資料取得失敗（{e}），不編造回答。"),
                "model": model, "sources": [], "judgeable": false}))),
        }
    } else {
        match get_layers(&state, false).await {
            Ok(layers) => {
                let rel = relevant_layers(&layers, &req.question);
                // 取第一個相關圖層統計充實 context（失敗不編造）
                let mut ctx = json!({"relevant_layers": rel});
                if let Some(first) = rel.first().and_then(|l| l.get("id")).and_then(|v| v.as_str()) {
                    if let Ok(s) = layer_stats(&state, first).await { ctx["first_layer_stats"] = s; }
                }
                ctx
            }
            Err(e) => return (StatusCode::OK, Json(json!({
                "answer": format!("無法判讀：RustGIS Hub 圖層目錄取得失敗（{e}），不編造回答。"),
                "model": model, "sources": [], "judgeable": false}))),
        }
    };
    let sources: Vec<Value> = {
        let mut s = Vec::new();
        if let Some(l) = context.get("layer") { s.push(json!({"title": l.get("title"), "source": l.get("source"), "source_url": l.get("source_url")})); }
        if let Some(rel) = context.get("relevant_layers").and_then(|v| v.as_array()) {
            for l in rel.iter().take(8) { s.push(json!({"title": l.get("title"), "source": l.get("source"), "source_url": l.get("source_url")})); }
        }
        s
    };
    let payload = json!({"model": model, "stream": false, "think": false,
        "messages": [{"role": "user", "content": build_prompt(&req.question, &context)}],
        "options": {"temperature": 0.2, "num_predict": 400}});
    match curl_fetch(&format!("{OLLAMA}/api/chat"), Some(&payload.to_string()), 120).await {
        Ok((200, body)) => {
            let v: Value = serde_json::from_str(&body).unwrap_or(json!({}));
            let answer = v.pointer("/message/content").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
            if answer.is_empty() {
                (StatusCode::OK, Json(json!({"answer": "無法判讀：Ollama 回傳空內容。", "model": model, "sources": sources, "judgeable": false})))
            } else {
                (StatusCode::OK, Json(json!({"answer": answer, "model": model, "sources": sources, "judgeable": true,
                    "disclaimer_zh": "AI 依圖層資料摘要，需專業判斷；非官方警報。",
                    "disclaimer_en": "AI summary from layer data; professional judgement required; not an official alert."})))
            }
        }
        Ok((code, _)) => (StatusCode::OK, Json(json!({"answer": format!("無法判讀：Ollama HTTP {code}。"), "model": model, "sources": sources, "judgeable": false}))),
        Err(e) => (StatusCode::OK, Json(json!({"answer": format!("無法判讀：Ollama 連線失敗（{e}）。"), "model": model, "sources": sources, "judgeable": false}))),
    }
}

async fn action(State(state): State<AppState>, Json(req): Json<ActionReq>) -> impl IntoResponse {
    state.touch();
    if let Err(e) = action_allowed(&req.action, req.confirm.unwrap_or(false)) {
        let code = if e.contains("confirm") { StatusCode::FORBIDDEN } else { StatusCode::BAD_REQUEST };
        return (code, Json(json!({"error": e, "whitelist": ACTIONS, "dangerous": DANGEROUS})));
    }
    match req.action.as_str() {
        "load_layer" | "query_stats" => {
            let id = req.layer_id.clone().unwrap_or_default();
            match layer_stats(&state, &id).await {
                Ok(v) => (StatusCode::OK, Json(json!({"ok": true, "action": req.action, "result": v}))),
                Err(e) => (StatusCode::OK, Json(json!({"ok": false, "action": req.action, "error": e, "judgeable": false}))),
            }
        }
        "refresh_cache" => match get_layers(&state, true).await {
            Ok(v) => (StatusCode::OK, Json(json!({"ok": true, "action": req.action, "count": v.get("count")}))),
            Err(e) => (StatusCode::OK, Json(json!({"ok": false, "error": e}))),
        },
        "hub_refresh_basemaps" => match curl_fetch(&format!("{HUB}/api/v1/gis/basemaps/refresh"), Some("{}"), 30).await {
            Ok((code, _)) => (StatusCode::OK, Json(json!({"ok": code == 200, "action": req.action, "hub_status": code}))),
            Err(e) => (StatusCode::OK, Json(json!({"ok": false, "error": e}))),
        },
        _ => unreachable!(),
    }
}

const INDEX: &str = include_str!("index.html");

fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/", get(|| async { Html(INDEX) }))
        .route("/healthz", get(|State(s): State<AppState>| async move { s.touch();
            Json(json!({"status":"ok","service":"taiwan-gis-ai","version":env!("CARGO_PKG_VERSION"),"hub":HUB,"ollama":OLLAMA,"models":MODELS})) }))
        .route("/api/layers", get(|State(s): State<AppState>| async move { s.touch();
            match get_layers(&s, false).await {
                Ok(v) => (StatusCode::OK, Json(v)),
                Err(e) => (StatusCode::OK, Json(json!({"error": e, "judgeable": false, "layers": []}))),
            } }))
        .route("/api/layers/{id}/stats", get(|State(s): State<AppState>, Path(id): Path<String>| async move { s.touch();
            match layer_stats(&s, &id).await {
                Ok(v) => (StatusCode::OK, Json(v)),
                Err(e) => (StatusCode::OK, Json(json!({"error": e, "judgeable": false}))),
            } }))
        .route("/api/layers/{id}/geojson", get(|State(s): State<AppState>, Path(id): Path<String>| async move { s.touch();
            match layer_geojson(&s, &id).await { Ok(v) => Json(v).into_response(),
                Err(e) => (StatusCode::BAD_GATEWAY, Json(json!({"error": e, "judgeable": false}))).into_response() } }))
        .route("/api/ask", post(ask))
        .route("/api/action", post(action))
        .route("/api/report", post(report))
        .route("/api/snapshots", get(|State(s): State<AppState>| async move { s.touch(); Json(json!({"count": load_snapshots().len(), "snapshots": load_snapshots()})) }))
        .with_state(state)
}

fn new_state() -> AppState {
    AppState { cache: Arc::new(Mutex::new(None)), last: Arc::new(Mutex::new(Instant::now())) }
}

fn spawn_idle_watchdog(state: &AppState, idle_secs: u64) {
    if idle_secs > 0 {
        let last = state.last.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(30)).await;
                if last.lock().unwrap().elapsed() > Duration::from_secs(idle_secs) { std::process::exit(0); }
            }
        });
    }
}

/// PORT env parsing: unset/empty -> 8931 (service default); 0 = ephemeral.
pub fn parse_port(v: Option<&str>) -> Result<u16, String> {
    match v.map(str::trim) {
        None | Some("") => Ok(8931),
        Some(s) => s.parse::<u16>().map_err(|_| format!("invalid PORT={s:?}: expected 0-65535")),
    }
}

/// Server binary entry: systemd socket activation (LISTEN_FDS) wins,
/// otherwise binds 127.0.0.1:$PORT (default 8931). Bind/parse failures
/// exit gracefully with a message instead of panicking.
pub async fn run() {
    let state = new_state();
    let idle_secs: u64 = std::env::var("IDLE_TIMEOUT_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(600);
    spawn_idle_watchdog(&state, idle_secs);
    let app = build_router(state);
    #[cfg(unix)]
    let listener = if std::env::var("LISTEN_FDS").map(|v| v != "0").unwrap_or(false) {
        use std::os::unix::io::FromRawFd;
        let std_listener = unsafe { std::net::TcpListener::from_raw_fd(3) };
        if let Err(e) = std_listener.set_nonblocking(true) {
            eprintln!("taiwan-gis-ai: socket-activation listener error: {e}");
            std::process::exit(1);
        }
        match tokio::net::TcpListener::from_std(std_listener) {
            Ok(l) => l,
            Err(e) => { eprintln!("taiwan-gis-ai: socket-activation listener error: {e}"); std::process::exit(1); }
        }
    } else {
        let port = match parse_port(std::env::var("PORT").ok().as_deref()) {
            Ok(p) => p,
            Err(e) => { eprintln!("taiwan-gis-ai: {e}"); std::process::exit(2); }
        };
        let addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| format!("127.0.0.1:{port}"));
        match tokio::net::TcpListener::bind(&addr).await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("taiwan-gis-ai: cannot bind {addr}: {e} (already in use? set PORT or BIND_ADDR to a free address)");
                std::process::exit(1);
            }
        }
    };
    #[cfg(not(unix))]
    let listener = {
        let port = match parse_port(std::env::var("PORT").ok().as_deref()) {
            Ok(p) => p,
            Err(e) => { eprintln!("taiwan-gis-ai: {e}"); std::process::exit(2); }
        };
        let addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| format!("127.0.0.1:{port}"));
        match tokio::net::TcpListener::bind(&addr).await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("taiwan-gis-ai: cannot bind {addr}: {e} (already in use? set PORT or BIND_ADDR to a free address)");
                std::process::exit(1);
            }
        }
    };
    if let Ok(addr) = listener.local_addr() {
        eprintln!("taiwan-gis-ai listening on http://{addr}/");
    }
    if let Err(e) = axum::serve(listener, app).await {
        eprintln!("taiwan-gis-ai: server error: {e}");
        std::process::exit(1);
    }
}

/// Desktop shell: start the same axum server in-process on an ephemeral
/// 127.0.0.1 port (never collides with the 8931 service; no idle exit
/// while the window is open) and return the bound port.
pub fn spawn_embedded_server() -> std::io::Result<u16> {
    spawn_embedded_server_on(0)
}

pub fn spawn_embedded_server_on(port: u16) -> std::io::Result<u16> {
    let std_listener = std::net::TcpListener::bind(("127.0.0.1", port))?;
    let bound = std_listener.local_addr()?.port();
    std_listener.set_nonblocking(true)?;
    std::thread::Builder::new()
        .name("taiwan-gis-ai-embedded-server".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
                Ok(rt) => rt,
                Err(e) => { eprintln!("taiwan-gis-ai desktop: runtime error: {e}"); return; }
            };
            rt.block_on(async move {
                let app = build_router(new_state());
                match tokio::net::TcpListener::from_std(std_listener) {
                    Ok(listener) => {
                        if let Err(e) = axum::serve(listener, app).await {
                            eprintln!("taiwan-gis-ai desktop: embedded server error: {e}");
                        }
                    }
                    Err(e) => eprintln!("taiwan-gis-ai desktop: embedded listener error: {e}"),
                }
            });
        })?;
    Ok(bound)
}


// ===== 第2批：自動摘要/報告 =====
fn fmt_time(unix: u64) -> String { // Asia/Taipei UTC+8，無 chrono
    let t = unix + 8 * 3600; let (days, secs) = (t / 86400, t % 86400);
    let (mut y, mut d) = (1970i64, days as i64);
    loop { let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0; let dy = if leap { 366 } else { 365 };
        if d < dy { break; } d -= dy; y += 1; }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let mdays = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut m = 0; while d >= mdays[m] { d -= mdays[m]; m += 1; }
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02} +08:00", y, m + 1, d + 1, secs / 3600, secs % 3600 / 60, secs % 60)
}
fn esc_html(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
fn esc_csv(s: &str) -> String { format!("\"{}\"", s.replace('"', "\"\"")) }
fn data_dir() -> std::path::PathBuf {
    std::env::var("GIS_AI_DATA_DIR").map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
            .join(".local/share/taiwan-gis-ai"))
}
fn load_snapshots() -> Vec<Value> {
    std::fs::read_to_string(data_dir().join("snapshots.json")).ok()
        .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
fn save_snapshot(snap: &Value) {
    let dir = data_dir(); let _ = std::fs::create_dir_all(&dir);
    let mut all = load_snapshots(); all.push(snap.clone());
    if all.len() > 500 { all.drain(..all.len() - 500); }
    let tmp = dir.join("snapshots.json.tmp");
    if std::fs::write(&tmp, serde_json::to_string(&all).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(&tmp, dir.join("snapshots.json"));
    }
}
/// 快照差異：同圖層 feature_count 變化；無前次標 null 不編造趨勢
fn snapshot_diff(prev: Option<&Value>, cur: &Value) -> Vec<Value> {
    let cur_layers = cur.get("layers").and_then(|v| v.as_object()).cloned().unwrap_or_default();
    cur_layers.iter().map(|(id, c)| {
        let now = c.get("feature_count").and_then(|v| v.as_i64());
        let before = prev.and_then(|p| p.pointer(&format!("/layers/{}/feature_count", id.replace('/', "~1")))).and_then(|v| v.as_i64());
        json!({"layer_id": id, "title": c.get("title"), "now": now, "before": before,
               "delta": match (now, before) { (Some(n), Some(b)) => json!(n - b), _ => Value::Null }})
    }).collect()
}
fn alert_layer_ids(layers: &Value) -> Vec<String> {
    layers.get("layers").and_then(|v| v.as_array()).map(|a| a.iter().filter(|l| l.get("kind").and_then(|v| v.as_str()) == Some("realtime")).filter(|l| {
        let hay = format!("{} {} {}", l.get("id").and_then(|v| v.as_str()).unwrap_or(""),
            l.get("title").and_then(|v| v.as_str()).unwrap_or(""),
            l.get("category").and_then(|v| v.as_str()).unwrap_or("")).to_lowercase();
        ["warn", "alert", "警", "特報"].iter().any(|k| hay.contains(k))
    }).filter_map(|l| l.get("id").and_then(|v| v.as_str()).map(String::from)).take(8).collect()).unwrap_or_default()
}
fn report_markdown(r: &Value) -> String {
    let mut s = format!("# {} / GIS AI Report\n\n- 產生時間 Generated: {}\n- 類型 Kind: {}\n- 模型 Model: {}\n\n## AI 摘要 Summary\n\n{}\n\n## 圖層統計 Layer statistics\n\n| 圖層 Layer | 來源 Source | 筆數 Count | 變化 Delta | 判讀 Judgeable |\n|---|---|---|---|---|\n",
        r["title_zh"].as_str().unwrap_or(""), r["generated_at"].as_str().unwrap_or(""),
        r["kind"].as_str().unwrap_or(""), r["model"].as_str().unwrap_or(""), r["summary"].as_str().unwrap_or("無法判讀"));
    if let Some(rows) = r["rows"].as_array() { for row in rows {
        s += &format!("| {} | {} | {} | {} | {} |\n",
            row["title"].as_str().unwrap_or(row["layer_id"].as_str().unwrap_or("")),
            row["source"].as_str().unwrap_or(""),
            row["feature_count"].as_i64().map(|v| v.to_string()).unwrap_or_else(|| "無法判讀".into()),
            row["delta"].as_i64().map(|v| format!("{v:+}")).unwrap_or_else(|| "—".into()),
            if row["judgeable"].as_bool().unwrap_or(false) { "可判讀" } else { "無法判讀" });
    } }
    s += &format!("\n> {}\n> {}\n", r["disclaimer_zh"].as_str().unwrap_or(""), r["disclaimer_en"].as_str().unwrap_or(""));
    s
}
fn report_csv(r: &Value) -> String {
    let mut s = "layer_id,title,source,feature_count,delta,judgeable,generated_at\n".to_string();
    if let Some(rows) = r["rows"].as_array() { for row in rows {
        s += &format!("{},{},{},{},{},{},{}\n",
            esc_csv(row["layer_id"].as_str().unwrap_or("")), esc_csv(row["title"].as_str().unwrap_or("")),
            esc_csv(row["source"].as_str().unwrap_or("")),
            row["feature_count"].as_i64().map(|v| v.to_string()).unwrap_or_default(),
            row["delta"].as_i64().map(|v| v.to_string()).unwrap_or_default(),
            row["judgeable"].as_bool().unwrap_or(false), esc_csv(r["generated_at"].as_str().unwrap_or("")));
    } }
    s
}
fn report_html(r: &Value) -> String {
    let md = report_markdown(r);
    format!("<!DOCTYPE html><html lang=\"zh-Hant\"><head><meta charset=\"utf-8\"><title>{}</title></head><body><pre>{}</pre></body></html>",
        esc_html(r["title_zh"].as_str().unwrap_or("GIS AI Report")), esc_html(&md))
}
#[derive(Deserialize)]
struct ReportReq { layer_ids: Option<Vec<String>>, kind: Option<String>, model: Option<String> }
async fn make_report(state: &AppState, req: &ReportReq) -> Value {
    let kind = if req.kind.as_deref() == Some("daily") { "daily" } else { "realtime" };
    let model = req.model.clone().filter(|m| valid_model(m))
        .unwrap_or_else(|| if kind == "daily" { MODELS[1].into() } else { MODELS[0].into() });
    let ids: Vec<String> = match &req.layer_ids {
        Some(v) if !v.is_empty() => v.iter().take(8).cloned().collect(),
        _ => match get_layers(state, false).await { Ok(l) => alert_layer_ids(&l), Err(_) => vec![] },
    };
    let mut rows = Vec::new(); let mut snap_layers = serde_json::Map::new();
    for id in &ids {
        match layer_stats(state, id).await {
            Ok(v) => {
                let count = v.pointer("/stats/feature_count").cloned().unwrap_or(Value::Null);
                snap_layers.insert(id.clone(), json!({"title": v.pointer("/layer/title"), "feature_count": count}));
                rows.push(json!({"layer_id": id, "title": v.pointer("/layer/title"), "source": v.pointer("/layer/source"),
                    "source_url": v.pointer("/layer/source_url"), "feature_count": count,
                    "geometry_types": v.pointer("/stats/geometry_types"), "samples": v.pointer("/stats/samples"),
                    "judgeable": true}));
            }
            Err(e) => rows.push(json!({"layer_id": id, "title": id, "source": Value::Null,
                "feature_count": Value::Null, "judgeable": false, "error": e})),
        }
    }
    let snap = json!({"ts_unix": now_unix(), "layers": snap_layers});
    let prev = load_snapshots().into_iter().rev()
        .find(|p| p.get("layers").and_then(|v| v.as_object()).map(|o| ids.iter().any(|i| o.contains_key(i))).unwrap_or(false));
    let diffs = snapshot_diff(prev.as_ref(), &snap);
    for row in rows.iter_mut() {
        if let Some(d) = diffs.iter().find(|d| d["layer_id"] == row["layer_id"]) { row["delta"] = d["delta"].clone(); row["before"] = d["before"].clone(); }
    }
    save_snapshot(&snap);
    // AI 摘要：只依 rows 實際統計；失敗誠實無法判讀，結構化報告仍產出
    let judgeable = rows.iter().any(|r| r["judgeable"].as_bool().unwrap_or(false));
    let summary = if !judgeable {
        "無法判讀：所有圖層資料取得失敗，不編造摘要。".to_string()
    } else {
        let ctx = json!({"rows": rows.iter().map(|r| json!({"title": r["title"], "source": r["source"],
            "feature_count": r["feature_count"], "delta": r["delta"], "judgeable": r["judgeable"],
            "samples": r["samples"].as_array().map(|a| a.iter().take(2).cloned().collect::<Vec<_>>())})).collect::<Vec<_>>()});
        let prompt = format!("你是台灣 GIS 資料助理。只能根據以下實際圖層統計做{}，禁止編造數字或狀態，不得加重程度用詞（如嚴重/緊急）除非原文如此；delta 為 0 或 null 時不得稱為新增/減少；無法判讀的圖層明說無法判讀。附來源。用繁體中文，{}。\n\n【實際資料】\n{}\n\n【摘要】",
            if kind == "daily" { "每日報告文字整理" } else { "即時警報摘要" },
            if kind == "daily" { "分段條列，含趨勢變化" } else { "3 句以內短摘要" },
            serde_json::to_string_pretty(&ctx).unwrap_or_default());
        let payload = json!({"model": model, "stream": false, "think": false,
            "messages": [{"role": "user", "content": prompt}],
            "options": {"temperature": 0.2, "num_predict": if kind == "daily" { 800 } else { 300 }}});
        match curl_fetch(&format!("{OLLAMA}/api/chat"), Some(&payload.to_string()), 180).await {
            Ok((200, body)) => {
                let v: Value = serde_json::from_str(&body).unwrap_or(json!({}));
                let t = v.pointer("/message/content").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
                if t.is_empty() { "無法判讀：Ollama 回傳空內容；以下為結構化統計。".into() } else { t }
            }
            Ok((code, _)) => format!("無法判讀：Ollama HTTP {code}；以下為結構化統計。"),
            Err(e) => format!("無法判讀：Ollama 連線失敗（{e}）；以下為結構化統計。"),
        }
    };
    let mut report = json!({
        "title_zh": if kind == "daily" { "台灣 GIS 每日報告" } else { "台灣 GIS 即時警報摘要" },
        "title_en": if kind == "daily" { "Taiwan GIS Daily Report" } else { "Taiwan GIS Realtime Alert Summary" },
        "kind": kind, "model": model, "generated_at": fmt_time(now_unix()), "generated_at_unix": now_unix(),
        "summary": summary, "rows": rows, "judgeable": judgeable,
        "disclaimer_zh": "AI 依圖層資料自動整理，需專業判斷；非官方警報。無資料明示無法判讀。",
        "disclaimer_en": "AI-organised from layer data; professional judgement required; not an official alert. Unjudgeable when no data."});
    report["markdown"] = json!(report_markdown(&report));
    report["csv"] = json!(report_csv(&report));
    report["html"] = json!(report_html(&report));
    report
}
async fn report(State(state): State<AppState>, Json(req): Json<ReportReq>) -> impl IntoResponse {
    state.touch();
    if let Some(m) = &req.model { if !valid_model(m) {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": format!("model not in whitelist: {m}"), "models": MODELS})));
    } }
    (StatusCode::OK, Json(make_report(&state, &req).await))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn stats_counts_and_bbox() {
        let gj = json!({"features":[
            {"geometry":{"type":"Point","coordinates":[121.3,25.0]},"properties":{"name":"a","v":1}},
            {"geometry":{"type":"Point","coordinates":[121.5,24.9]},"properties":{"name":"b"}}]});
        let s = geojson_stats(&gj);
        assert_eq!(s["feature_count"], 2);
        assert_eq!(s["bbox"], json!([121.3,24.9,121.5,25.0]));
        assert!(s["property_keys"].as_array().unwrap().contains(&json!("name")));
    }
    #[test] fn stats_empty_no_bbox() {
        let s = geojson_stats(&json!({"features":[]}));
        assert_eq!(s["feature_count"], 0); assert!(s["bbox"].is_null());
    }
    #[test] fn normalize_merges() {
        let v = normalize_layers(&json!({"collections":[{"id":"a","title":"A"}]}),
                                 &json!({"datasets":[{"pid":"p1","title":"T","group":"水務局","org":"水務局"}]}));
        assert_eq!(v["count"], 2);
        assert_eq!(v["layers"][1]["id"], "tycg:p1");
    }
    #[test] fn whitelist_and_dangerous() {
        assert!(action_allowed("load_layer", false).is_ok());
        assert!(action_allowed("refresh_cache", false).is_err());
        assert!(action_allowed("refresh_cache", true).is_ok());
        assert!(action_allowed("delete_all", true).is_err());
        assert!(valid_model("qwen3.5:0.8b")); assert!(!valid_model("gpt-4"));
    }
    #[test] fn prompt_forbids_fabrication() {
        let p = build_prompt("雨量?", &json!({"x":1}));
        assert!(p.contains("無法判讀")); assert!(p.contains("禁止編造"));
    }
    #[test] fn relevant_keyword() {
        let layers = json!({"layers":[{"id":"r","title":"雨量站","category":"weather","description":""},
                                      {"id":"b","title":"YouBike","category":"traffic","description":""}]});
        let hits = relevant_layers(&layers, "現在雨量如何");
        assert_eq!(hits.len(), 1); assert_eq!(hits[0]["id"], "r");
    }

    #[test] fn time_fmt_taipei() { assert_eq!(fmt_time(0), "1970-01-01 08:00:00 +08:00"); }
    #[test] fn diff_no_prev_null() {
        let cur = json!({"layers":{"a":{"title":"A","feature_count":5}}});
        let d = snapshot_diff(None, &cur); assert!(d[0]["delta"].is_null());
        let prev = json!({"layers":{"a":{"feature_count":3}}});
        assert_eq!(snapshot_diff(Some(&prev), &cur)[0]["delta"], 2);
    }
    #[test] fn alert_ids_filter() {
        let l = json!({"layers":[{"id":"cwa-warnings","title":"警特報","category":"weather","kind":"realtime"},
                                 {"id":"bike","title":"YouBike","category":"traffic","kind":"realtime"}]});
        assert_eq!(alert_layer_ids(&l), vec!["cwa-warnings".to_string()]);
    }
    #[test] fn report_exports_escape() {
        let r = json!({"title_zh":"<b>報告</b>","generated_at":"2026-12-26 21:00:00 +08:00","kind":"realtime",
            "model":"qwen3.5:0.8b","summary":"無法判讀","disclaimer_zh":"需專業判斷","disclaimer_en":"judgement",
            "rows":[{"layer_id":"a","title":"A,\"x\"","source":"S","feature_count":1,"delta":1,"judgeable":true}]});
        assert!(report_markdown(&r).contains("無法判讀"));
        assert!(report_csv(&r).contains("\"A,\"\"x\"\"\""));
        assert!(report_html(&r).contains("&lt;b&gt;"));
    }
    #[test] fn port_parsing() {
        assert_eq!(parse_port(None).unwrap(), 8931);
        assert_eq!(parse_port(Some("")).unwrap(), 8931);
        assert_eq!(parse_port(Some("0")).unwrap(), 0);
        assert_eq!(parse_port(Some("18931")).unwrap(), 18931);
        assert!(parse_port(Some("abc")).is_err());
        assert!(parse_port(Some("70000")).is_err());
        assert!(parse_port(Some("-1")).is_err());
    }
}
