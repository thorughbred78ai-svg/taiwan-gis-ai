//! taiwan-gis-ai 整合層：RustGIS Hub 圖層 + 本機 Ollama 問答。
//! 原則：只依實際圖層資料回答、附來源、無資料明示無法判讀不編造；
//! 操作白名單，危險操作需 confirm=true。公開 MIT。
#[cfg(feature = "mimalloc")]
service_core::define_global_allocator!();

use axum::{extract::{Path, Query, State}, http::{header, HeaderMap, StatusCode}, response::{Html, IntoResponse, Response}, routing::{get, post}, Json, Router};
mod ai_feature;
mod ai_status;
mod geo_formats;
mod pmtiles;
mod i18n_layers;
pub mod telemetry;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::{BTreeMap, HashMap}, sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

const HUB: &str = "http://127.0.0.1:18790";
const OLLAMA: &str = "http://127.0.0.1:11435";
const MODELS: [&str; 2] = ["qwen3.5:0.8b", "qwen3.5:2b"];
const ACTIONS: [&str; 4] = ["load_layer", "query_stats", "refresh_cache", "hub_refresh_basemaps"];
const DANGEROUS: [&str; 2] = ["refresh_cache", "hub_refresh_basemaps"];

#[derive(Clone)]
struct AppState { ai_enabled: Arc<AtomicBool>, cache: Arc<Mutex<Option<(Instant, Value)>>>, last: Arc<Mutex<Instant>>,
    geo_cache: Arc<Mutex<HashMap<String, (Instant, Value, Value)>>> }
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
/// GeoJSON statistics: feature count, geometry types, bbox,
/// property keys, samples. Public for benchmarks/property tests.
/// Summarises a GeoJSON value: feature count, geometry types, bbox
/// and property keys. Missing data is reported, never fabricated.
pub fn geojson_stats(gj: &Value) -> Value {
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

async fn ai_status_h(State(s): State<AppState>) -> Json<Value> { s.touch(); Json(ai_feature::status(s.ai_enabled.load(Ordering::Relaxed), "127.0.0.1:11435")) }
async fn ai_start_h(State(s): State<AppState>) -> Json<Value> { s.touch(); s.ai_enabled.store(true, Ordering::Relaxed); Json(ai_feature::status(true, "127.0.0.1:11435")) }
async fn ai_stop_h(State(s): State<AppState>) -> Json<Value> { s.touch(); s.ai_enabled.store(false, Ordering::Relaxed); Json(ai_feature::status(false, "127.0.0.1:11435")) }
async fn ai_task_h(State(s): State<AppState>, Json(req): Json<Value>) -> Json<Value> {
    s.touch();
    let enabled = s.ai_enabled.load(Ordering::Relaxed);
    Json(tokio::task::spawn_blocking(move || ai_feature::run_task(enabled, &req, "Taiwan GIS layers and realtime geospatial data", "127.0.0.1:11435")).await
        .unwrap_or_else(|_| json!({"status":"cannot_judge","cannot_judge":true,"reason":"task_panicked"})))
}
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
        .route("/api/ai/status", get(ai_status_h))
        .route("/api/ai/start", post(ai_start_h))
        .route("/api/ai/stop", post(ai_stop_h))
        .route("/api/ai/task", post(ai_task_h))
        .route("/ogc", get(ogc_landing))
        .route("/ogc/conformance", get(ogc_conformance))
        .route("/ogc/collections", get(ogc_collections))
        .route("/ogc/collections/{id}", get(ogc_collection))
        .route("/ogc/collections/{id}/items", get(ogc_items))
        .route("/ogc/collections/{id}/items/{fid}", get(ogc_item))
        .route("/stac", get(stac_catalog_h))
        .route("/stac/collections", get(stac_collections_h))
        .route("/stac/collections/{id}", get(stac_collection_h))
        .route("/stac/collections/{id}/items", get(stac_items_h))
        .route("/stac/search", get(stac_search_h))
        .route("/tilejson/{id}", get(tilejson_h))
        .route("/tiles/{id}/{z}/{x}/{y}", get(tile_mvt_h))
        .route("/ogc/collections/{id}/items.parquet", get(geoparquet_h))
        .route("/3dtiles/{id}/tileset.json", get(tileset_h))
        .route("/3dtiles/{id}/points.glb", get(glb_h))
        .route("/pmtiles/{id}", get(pmtiles_h))
        .route("/api/pmtiles", get(pmtiles_info_h))
        .route("/wfs", get(wfs))
        .route("/wms", get(wms))
        .route("/api/snapshots", get(|State(s): State<AppState>| async move { s.touch(); Json(json!({"count": load_snapshots().len(), "snapshots": load_snapshots()})) }))
        .with_state(state)
}

fn new_state() -> AppState {
    AppState { ai_enabled: Arc::new(AtomicBool::new(std::env::var("AI_ENABLED").map(|v| v.trim()!="0").unwrap_or(true))), cache: Arc::new(Mutex::new(None)), last: Arc::new(Mutex::new(Instant::now())),
        geo_cache: Arc::new(Mutex::new(HashMap::new())) }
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
    telemetry::init("taiwan-gis-ai");
    let state = new_state();
    let idle_secs: u64 = std::env::var("IDLE_TIMEOUT_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(600);
    spawn_idle_watchdog(&state, idle_secs);
    let app = build_router(state);
    let addr = service_core::bind_from_env(8931);
    let listener = match service_core::runtime::make_listener(&addr).await {
        Ok(v) => v,
        Err(e) => { eprintln!("error: cannot bind {addr}: {e} (address already in use or invalid; set PORT or BIND_ADDR to a free address)"); std::process::exit(1); }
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


// ===== v1.3.0 OGC API - Features / WFS 2.0 / WMS 1.3 =====
// Collections are the live RustGIS Hub catalog layers (realtime + Taoyuan,
// 114 when tested). Nothing is preloaded or fabricated: items are fetched
// from the whitelisted local Hub GeoJSON at request time (60s cache);
// upstream failure is an explicit cannot-judge error, never an empty
// "safe" result. Feature ids are f{index} in the current upstream
// snapshot (upstream features mostly carry no id) and may change when
// the upstream layer refreshes.
fn xml_escape(s: &str) -> String {
    tw_data_utils::xml_escape(s)
}
/// Parse `min_lon,min_lat,max_lon,max_lat`. Public for
/// benchmarks/property tests.
/// Parses a `min_lon,min_lat,max_lon,max_lat` bounding box.
///
/// Returns `None` for malformed input or inverted ranges — callers
/// must treat `None` as cannot-judge, never as an empty/safe area.
///
/// ```
/// let bb = taiwan_gis_ai::parse_bbox("121.0,24.5,122.0,25.5");
/// assert!(bb.is_some());
/// assert!(taiwan_gis_ai::parse_bbox("bad").is_none());
/// ```
pub fn parse_bbox(s: &str) -> Option<(f64, f64, f64, f64)> {
    ogc_features::parse_bbox_tuple(s)
}
fn parse_bbox_raw(s: &str) -> Option<(f64, f64, f64, f64)> {
    ogc_features::parse_bbox_tuple(s)
}
fn geom_bbox(geom: &Value) -> Option<[f64; 4]> {
    fn walk(v: &Value, bb: &mut [f64; 4], found: &mut bool) {
        if let Some(a) = v.as_array() {
            if a.len() >= 2 && a[0].is_number() && a[1].is_number() {
                let (x, y) = (a[0].as_f64().unwrap(), a[1].as_f64().unwrap());
                if x.is_finite() && y.is_finite() && x.abs() <= 180.0 && y.abs() <= 90.0 {
                    bb[0] = bb[0].min(x); bb[1] = bb[1].min(y);
                    bb[2] = bb[2].max(x); bb[3] = bb[3].max(y); *found = true;
                }
            } else { for c in a { walk(c, bb, found); } }
        }
    }
    let mut bb = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut found = false;
    if let Some(c) = geom.get("coordinates") { walk(c, &mut bb, &mut found); }
    if let Some(gs) = geom.get("geometries").and_then(|v| v.as_array()) {
        for g in gs { if let Some(b) = geom_bbox(g) {
            bb[0] = bb[0].min(b[0]); bb[1] = bb[1].min(b[1]);
            bb[2] = bb[2].max(b[2]); bb[3] = bb[3].max(b[3]); found = true;
        } }
    }
    if found { Some(bb) } else { None }
}
fn bbox_intersects(f: &Value, bb: (f64, f64, f64, f64)) -> bool {
    match f.get("geometry").and_then(geom_bbox) {
        Some(b) => b[0] <= bb.2 && b[2] >= bb.0 && b[1] <= bb.3 && b[3] >= bb.1,
        None => false, // no geometry: cannot judge position, excluded by bbox
    }
}
/// Keep the original upstream index as the feature id (f{index}) so ids
/// stay stable under bbox/q filtering within one snapshot.
fn assign_feature(f: &Value, idx: usize, collection: Option<&str>) -> Value {
    let mut out = f.clone();
    if let Some(o) = out.as_object_mut() {
        o.insert("type".into(), json!("Feature"));
        o.insert("id".into(), json!(format!("f{idx}")));
        if !o.get("geometry").map(|g| g.is_object()).unwrap_or(false) {
            o.insert("geometry".into(), Value::Null);
        }
        if !o.get("properties").map(|p| p.is_object()).unwrap_or(false) {
            o.insert("properties".into(), json!({}));
        }
        if let Some(c) = collection {
            if let Some(p) = o.get_mut("properties").and_then(|p| p.as_object_mut()) {
                p.entry("_collection".to_string()).or_insert_with(|| json!(c));
            }
        }
    }
    out
}
fn filter_features(gj: &Value, bbox: Option<(f64, f64, f64, f64)>, q: Option<&str>) -> Vec<(usize, Value)> {
    let ql = q.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    gj.get("features").and_then(|v| v.as_array()).cloned().unwrap_or_default()
        .into_iter().enumerate()
        .filter(|(_, f)| bbox.map(|bb| bbox_intersects(f, bb)).unwrap_or(true))
        .filter(|(_, f)| match &ql {
            None => true,
            Some(needle) => f.get("properties").map(|p| p.to_string().to_lowercase().contains(needle)).unwrap_or(false),
        }).collect()
}
fn collection_json(layer: &Value, stats: Option<(usize, Option<[f64; 4]>)>) -> Value {
    let id = layer.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let title = layer.get("title").and_then(|v| v.as_str()).unwrap_or(id);
    let title_en = layer.get("title_en").and_then(|v| v.as_str()).unwrap_or(title);
    let mut col = json!({"id": id, "title": format!("{title_en} / {title}"), "itemType": "feature",
        "description": format!("{} Source: {} ({}). Upstream failure means cannot judge, never safe.",
            layer.get("description").and_then(|v| v.as_str()).unwrap_or(""),
            layer.get("source").and_then(|v| v.as_str()).unwrap_or("RustGIS Hub"),
            layer.get("kind").and_then(|v| v.as_str()).unwrap_or("")),
        "crs": ["http://www.opengis.net/def/crs/OGC/1.3/CRS84"],
        "links": [{"href": format!("/ogc/collections/{id}/items"), "rel": "items",
                   "type": "application/geo+json", "title": "Features"},
                  {"href": format!("/ogc/collections/{id}"), "rel": "self", "type": "application/json"}]});
    if let Some((count, bbox)) = stats {
        col["numberMatched"] = json!(count);
        if let Some(b) = bbox {
            col["extent"] = json!({"spatial": {"bbox": [b],
                "crs": "http://www.opengis.net/def/crs/OGC/1.3/CRS84"}});
        }
    }
    col
}
fn ogc_error(status: StatusCode, code: &str, description: &str) -> Response {
    (status, Json(json!({"code": code, "description": description, "judgeable": false}))).into_response()
}
const CANNOT_JUDGE: &str = "無法判讀 cannot judge: RustGIS Hub upstream unavailable; no data is fabricated and absence never means safe";
/// Fetch one layer's GeoJSON from the whitelisted Hub (60s cache).
/// Err distinguishes unknown collection (404) from upstream failure (502).
async fn fetch_layer_geojson(state: &AppState, id: &str) -> Result<(Value, Value), Response> {
    if let Some((t, layer, gj)) = state.geo_cache.lock().unwrap().get(id).cloned() {
        if t.elapsed() < Duration::from_secs(60) { return Ok((layer, gj)); }
    }
    let layers = get_layers(state, false).await
        .map_err(|e| ogc_error(StatusCode::BAD_GATEWAY, "UpstreamUnavailable", &format!("{CANNOT_JUDGE} ({e})")))?;
    let layer = find_layer(&layers, id).cloned()
        .ok_or_else(|| ogc_error(StatusCode::NOT_FOUND, "NotFound", "unknown collection"))?;
    let url = layer.get("geojson_url").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if !url.starts_with(&format!("{HUB}/")) {
        return Err(ogc_error(StatusCode::BAD_GATEWAY, "UpstreamUnavailable",
            &format!("{CANNOT_JUDGE} (geojson_url not in hub whitelist)")));
    }
    let gj = fetch_json(&url, 30).await
        .map_err(|e| ogc_error(StatusCode::BAD_GATEWAY, "UpstreamUnavailable", &format!("{CANNOT_JUDGE} ({e})")))?;
    if gj.get("features").and_then(|v| v.as_array()).is_none() {
        return Err(ogc_error(StatusCode::BAD_GATEWAY, "UpstreamUnavailable",
            &format!("{CANNOT_JUDGE} (upstream is not a GeoJSON FeatureCollection)")));
    }
    state.geo_cache.lock().unwrap().insert(id.to_string(), (Instant::now(), layer.clone(), gj.clone()));
    Ok((layer, gj))
}
async fn catalog_layers(state: &AppState) -> Result<Vec<Value>, Response> {
    let layers = get_layers(state, false).await
        .map_err(|e| ogc_error(StatusCode::BAD_GATEWAY, "UpstreamUnavailable", &format!("{CANNOT_JUDGE} ({e})")))?;
    Ok(layers.get("layers").and_then(|v| v.as_array()).cloned().unwrap_or_default())
}
#[derive(Deserialize, Default)]
struct OgcQ { limit: Option<usize>, offset: Option<usize>, bbox: Option<String>, q: Option<String> }
async fn ogc_landing(State(state): State<AppState>) -> Json<Value> {
    state.touch();
    Json(json!({"title": "Taiwan GIS AI OGC API - Features",
        "description": "RustGIS Hub layers (realtime + Taoyuan open data, 114 when tested) as OGC collections, fetched live from the local Hub. Upstream failure means cannot judge (無法判讀), never safe. Feature ids are f{index} in the current upstream snapshot. Self-tested locally only, not certified; no OGC conformance is claimed.",
        "certification": "not_certified", "conformance_claimed": false,
        "links": [
            {"href": "/ogc", "rel": "self", "type": "application/json"},
            {"href": "/ogc/conformance", "rel": "conformance", "type": "application/json"},
            {"href": "/ogc/collections", "rel": "data", "type": "application/json"},
            {"href": "/wfs?service=WFS&version=2.0.0&request=GetCapabilities", "rel": "wfs", "type": "application/xml"},
            {"href": "/wms?service=WMS&version=1.3.0&request=GetCapabilities", "rel": "wms", "type": "application/xml"}]}))
}
async fn ogc_conformance(State(state): State<AppState>) -> Json<Value> {
    state.touch();
    // Only classes actually implemented (no OpenAPI document is served).
    Json(json!({"conformsTo": ogc_features::CONFORMANCE_CORE_GEOJSON, "certification": "not_certified", "conformance_claimed": false, "note_en": "conformsTo lists classes implemented and self-tested locally only; the official OGC conformance test suite has not been run and no certification is claimed.", "note_zh": "conformsTo 僅列本機實作並自測之類別；未執行官方 OGC 符合性測試，不宣稱認證。"}))
}
async fn ogc_collections(State(state): State<AppState>) -> Response {
    state.touch();
    match catalog_layers(&state).await {
        // Catalog only: counts/extents need per-layer fetches and are
        // reported on the single-collection resource, not guessed here.
        Ok(layers) => Json(json!({"collections": layers.iter().map(|l| collection_json(l, None)).collect::<Vec<_>>(),
            "links": [{"href": "/ogc/collections", "rel": "self", "type": "application/json"}]})).into_response(),
        Err(r) => r,
    }
}
async fn ogc_collection(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    state.touch();
    match fetch_layer_geojson(&state, &id).await {
        Ok((layer, gj)) => {
            let stats = geojson_stats(&gj);
            let bbox = stats.get("bbox").and_then(|b| b.as_array()).and_then(|a| {
                if a.len() == 4 { Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?, a[3].as_f64()?]) } else { None }
            });
            let mut col = collection_json(&layer, Some((stats["feature_count"].as_u64().unwrap_or(0) as usize, bbox)));
            col["geometry_types"] = stats["geometry_types"].clone();
            Json(col).into_response()
        }
        Err(r) => r,
    }
}
async fn ogc_items(State(state): State<AppState>, Path(id): Path<String>, Query(q): Query<OgcQ>) -> Response {
    state.touch();
    let bbox = match &q.bbox {
        None => None,
        Some(s) => match parse_bbox(s) {
            Some(bb) => Some(bb),
            None => return ogc_error(StatusCode::BAD_REQUEST, "InvalidParameterValue",
                "bbox must be minLon,minLat,maxLon,maxLat with min<max"),
        },
    };
    match fetch_layer_geojson(&state, &id).await {
        Ok((_, gj)) => {
            let rows = filter_features(&gj, bbox, q.q.as_deref());
            let matched = rows.len();
            let limit = q.limit.unwrap_or(100).clamp(1, 1000);
            let offset = q.offset.unwrap_or(0);
            let page: Vec<Value> = rows.into_iter().skip(offset).take(limit)
                .map(|(i, f)| assign_feature(&f, i, None)).collect();
            let returned = page.len();
            let mut links = vec![json!({"href": format!("/ogc/collections/{id}/items?limit={limit}&offset={offset}"),
                "rel": "self", "type": "application/geo+json"})];
            if offset + returned < matched {
                links.push(json!({"href": format!("/ogc/collections/{id}/items?limit={limit}&offset={}", offset + returned),
                    "rel": "next", "type": "application/geo+json"}));
            }
            if offset > 0 {
                links.push(json!({"href": format!("/ogc/collections/{id}/items?limit={limit}&offset={}", offset.saturating_sub(limit)),
                    "rel": "prev", "type": "application/geo+json"}));
            }
            ([(header::CONTENT_TYPE, "application/geo+json")],
             Json(json!({"type": "FeatureCollection", "features": page,
                "numberMatched": matched, "numberReturned": returned, "links": links}))).into_response()
        }
        Err(r) => r,
    }
}
async fn ogc_item(State(state): State<AppState>, Path((id, fid)): Path<(String, String)>) -> Response {
    state.touch();
    match fetch_layer_geojson(&state, &id).await {
        Ok((_, gj)) => {
            let feats = gj.get("features").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            match feats.iter().enumerate().find(|(i, _)| format!("f{i}") == fid) {
                Some((i, f)) => ([(header::CONTENT_TYPE, "application/geo+json")],
                    Json(assign_feature(f, i, None))).into_response(),
                None => ogc_error(StatusCode::NOT_FOUND, "NotFound", "unknown feature id in current upstream snapshot"),
            }
        }
        Err(r) => r,
    }
}

// ---- Geo formats batch 1: STAC / MVT / GeoParquet / 3D Tiles -------
// src/geo_formats.rs vendored from taiwan-shared-crates geo-formats.
// Self-tested only, not certified. Catalog-only metadata (extent,
// license, count) is cannot_judge until the layer itself is fetched;
// upstream failure is an explicit cannot-judge error, never empty.
fn geo_meta(layer: &Value, stats: Option<(usize, Option<[f64; 4]>)>) -> geo_formats::CollectionMeta {
    let id = layer.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let title = layer.get("title").and_then(|v| v.as_str()).unwrap_or(id);
    let title_en = layer.get("title_en").and_then(|v| v.as_str()).unwrap_or(title);
    let mut m = geo_formats::CollectionMeta::new(
        id,
        format!("{title_en} / {title}"),
        format!(
            "{} Source: {} ({}). Upstream failure means cannot judge, never safe. / 上游失敗即無法判讀，不代表安全。",
            layer.get("description").and_then(|v| v.as_str()).unwrap_or(""),
            layer.get("source").and_then(|v| v.as_str()).unwrap_or("RustGIS Hub"),
            layer.get("kind").and_then(|v| v.as_str()).unwrap_or(""),
        ),
    );
    if let Some((count, bbox)) = stats {
        m.item_count = Some(count);
        m.bbox = bbox;
    }
    m
}
fn geo_assigned(gj: &Value) -> Vec<Value> {
    gj.get("features").and_then(|v| v.as_array()).cloned().unwrap_or_default()
        .iter().enumerate().map(|(i, f)| assign_feature(f, i, None)).collect()
}
fn geo_bbox_filter(features: Vec<Value>, bbox: &Option<String>) -> Result<Vec<Value>, Response> {
    let Some(raw) = bbox else { return Ok(features) };
    let bb = parse_bbox(raw).ok_or_else(|| {
        ogc_error(StatusCode::BAD_REQUEST, "InvalidParameterValue",
                  "invalid bbox, expected minLon,minLat,maxLon,maxLat")
    })?;
    Ok(features.into_iter().filter(|f| {
        f.get("geometry").and_then(geo_formats::geometry_bbox)
            .map(|b| geo_formats::bbox_intersects(b, [bb.0, bb.1, bb.2, bb.3]))
            .unwrap_or(false)
    }).collect())
}
fn geo_binary(content_type: &'static str, bytes: Vec<u8>, extra: Vec<(&'static str, String)>) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, content_type.parse().unwrap());
    for (k, v) in extra {
        if let Ok(v) = v.parse() {
            headers.insert(header::HeaderName::from_static(k), v);
        }
    }
    (headers, bytes).into_response()
}
#[derive(Deserialize, Default)]
struct StacSearchQ {
    collections: Option<String>,
    bbox: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
}
async fn stac_catalog_h(State(state): State<AppState>) -> Response {
    state.touch();
    match catalog_layers(&state).await {
        Ok(layers) => {
            let metas: Vec<_> = layers.iter().map(|l| geo_meta(l, None)).collect();
            Json(geo_formats::stac_catalog(
                "taiwan-gis-ai",
                "Taiwan GIS AI STAC / 台灣 GIS AI STAC 目錄",
                "RustGIS Hub layers as STAC collections, fetched live. Self-tested only, not certified; catalog-only extent/license/count are cannot_judge. / RustGIS Hub 圖層 STAC 目錄；僅自測未認證，目錄層級範圍/授權/筆數 cannot_judge。",
                &metas,
            )).into_response()
        }
        Err(r) => r,
    }
}
async fn stac_collections_h(State(state): State<AppState>) -> Response {
    state.touch();
    match catalog_layers(&state).await {
        Ok(layers) => {
            let metas: Vec<_> = layers.iter().map(|l| geo_meta(l, None)).collect();
            Json(geo_formats::stac_collections(&metas)).into_response()
        }
        Err(r) => r,
    }
}
async fn stac_collection_h(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    state.touch();
    match fetch_layer_geojson(&state, &id).await {
        Ok((layer, gj)) => {
            let feats = geo_assigned(&gj);
            let stats = Some((feats.len(), geo_formats::features_bbox(&feats)));
            Json(geo_formats::stac_collection(&geo_meta(&layer, stats))).into_response()
        }
        Err(r) => r,
    }
}
async fn stac_items_h(State(state): State<AppState>, Path(id): Path<String>, Query(q): Query<OgcQ>) -> Response {
    state.touch();
    match fetch_layer_geojson(&state, &id).await {
        Ok((_, gj)) => {
            let rows = match geo_bbox_filter(geo_assigned(&gj), &q.bbox) {
                Ok(r) => r,
                Err(e) => return e,
            };
            let matched = rows.len();
            let limit = q.limit.unwrap_or(100).clamp(1, 1000);
            let offset = q.offset.unwrap_or(0);
            let items: Vec<Value> = rows.into_iter().skip(offset).take(limit)
                .map(|f| geo_formats::stac_item(&f, &id)).collect();
            let next = (offset + items.len() < matched)
                .then(|| format!("/stac/collections/{id}/items?limit={limit}&offset={}", offset + items.len()));
            Json(geo_formats::stac_item_collection(
                items, matched, &format!("/stac/collections/{id}/items?limit={limit}&offset={offset}"), next,
            )).into_response()
        }
        Err(r) => r,
    }
}
async fn stac_search_h(State(state): State<AppState>, Query(q): Query<StacSearchQ>) -> Response {
    state.touch();
    // Searching every Hub layer would fetch 100+ upstream GeoJSON
    // documents; require explicit collections instead of guessing.
    let Some(cols) = q.collections.as_ref()
        .map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect::<Vec<_>>())
        .filter(|v| !v.is_empty())
    else {
        return ogc_error(StatusCode::BAD_REQUEST, "InvalidParameterValue",
            "collections parameter required (comma-separated layer ids); searching all Hub layers is cannot_judge without fetching each upstream layer / 必須指定 collections，無法判讀全圖層搜尋");
    };
    let mut rows: Vec<Value> = Vec::new();
    for id in &cols {
        match fetch_layer_geojson(&state, id).await {
            Ok((_, gj)) => {
                for f in geo_assigned(&gj) {
                    rows.push(geo_formats::stac_item(&f, id));
                }
            }
            Err(r) => return r,
        }
    }
    let rows = match geo_bbox_filter(rows, &q.bbox) {
        Ok(r) => r,
        Err(e) => return e,
    };
    let matched = rows.len();
    let limit = q.limit.unwrap_or(100).clamp(1, 1000);
    let offset = q.offset.unwrap_or(0);
    let items: Vec<Value> = rows.into_iter().skip(offset).take(limit).collect();
    let next = (offset + items.len() < matched)
        .then(|| format!("/stac/search?collections={}&limit={limit}&offset={}", cols.join(","), offset + items.len()));
    Json(geo_formats::stac_item_collection(
        items, matched, &format!("/stac/search?limit={limit}&offset={offset}"), next,
    )).into_response()
}
async fn tilejson_h(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    state.touch();
    match catalog_layers(&state).await {
        Ok(layers) => match layers.iter().find(|l| l.get("id").and_then(|v| v.as_str()) == Some(id.as_str())) {
            Some(layer) => {
                let meta = geo_meta(layer, None);
                Json(geo_formats::tilejson(&id, &meta.title, None)).into_response()
            }
            None => ogc_error(StatusCode::NOT_FOUND, "NotFound", "unknown collection"),
        },
        Err(r) => r,
    }
}

// ---- PMTiles v3 (batch1 2026-12-31) ----
// GET /pmtiles/{id}.pmtiles?max_zoom=10  single-file MVT archive,
// generated on demand; Range supported for pmtiles.js/MapLibre.
// GET /api/pmtiles  endpoint documentation + collection list.
// No geometry / too many tiles / bad zoom => cannot_judge JSON,
// never an empty or guessed archive.
#[derive(Deserialize, Default)]
struct PmtilesQ { max_zoom: Option<u32> }

fn pmtiles_cannot_judge(msg: &str) -> Response {
    (StatusCode::UNPROCESSABLE_ENTITY,
     Json(json!({"code": "cannot_judge", "judgeable": false, "status": "cannot_judge",
                 "description": msg})))
        .into_response()
}

fn pmtiles_archive(id: &str, features: &[Value], q: &PmtilesQ, headers: &HeaderMap) -> Response {
    let max_zoom = q.max_zoom.unwrap_or(pmtiles::PMTILES_DEFAULT_MAX_ZOOM);
    if max_zoom > pmtiles::PMTILES_MAX_ZOOM {
        return pmtiles_cannot_judge("max_zoom out of range (0-14); cannot_judge");
    }
    let Some(bbox) = geo_formats::features_bbox(features) else {
        return pmtiles_cannot_judge(
            "collection has no geometry to tile; cannot_judge (not empty/safe)");
    };
    let feat_bboxes: Vec<[f64; 4]> = features.iter()
        .filter_map(|f| f.get("geometry").and_then(geo_formats::geometry_bbox))
        .collect();
    let mut candidates = 0usize;
    for z in 0..=max_zoom {
        let (x0, y0, x1, y1) = pmtiles::tile_range(bbox, z);
        candidates += ((x1 - x0 + 1) * (y1 - y0 + 1)) as usize;
    }
    if candidates > pmtiles::PMTILES_MAX_TILES {
        return pmtiles_cannot_judge(
            "tile count would exceed cap; retry with a lower max_zoom; cannot_judge");
    }
    let mut tiles = Vec::new();
    for z in 0..=max_zoom {
        let (x0, y0, x1, y1) = pmtiles::tile_range(bbox, z);
        for x in x0..=x1 {
            for y in y0..=y1 {
                let Some(tb) = geo_formats::mercator_tile_bbox(z, x, y) else { continue };
                if !feat_bboxes.iter().any(|fb| geo_formats::bbox_intersects(*fb, tb)) {
                    continue;
                }
                if let Some(bytes) = geo_formats::encode_mvt(id, features, z, x, y) {
                    tiles.push((z, x, y, bytes));
                }
            }
        }
    }
    if tiles.is_empty() {
        return pmtiles_cannot_judge("no tiles generated; cannot_judge (not empty/safe)");
    }
    let metadata = json!({
        "name": id, "format": "pbf", "type": "overlay",
        "description": "Generated on demand from live collection features. \
            Features without geometry are excluded and never guessed; \
            missing data is cannot_judge, never safe. Not certified.",
        "vector_layers": [{"id": id, "fields": {}}],
        "languages": ["zh-TW", "en", "ja", "ko", "fr", "de"],
        "i18n_note": "Homepage main copy translated into six languages; \
            untranslated content remains zh-TW/en (partial, labelled in UI).",
    }).to_string();
    let archive = pmtiles::build_pmtiles(tiles, &metadata, bbox, 0, max_zoom);
    pmtiles::pmtiles_response(archive, &format!("{id}.pmtiles"), headers)
}

fn pmtiles_info_json(service: &str, collections: Vec<String>) -> Value {
    json!({
        "service": service,
        "format": "PMTiles v3 (MVT, uncompressed, generated on demand)",
        "endpoint": "/pmtiles/{collection}.pmtiles?max_zoom=10",
        "max_zoom_range": [0, pmtiles::PMTILES_MAX_ZOOM],
        "range_requests": "supported (single range, 206)",
        "collections": collections,
        "languages": ["zh-TW", "en", "ja", "ko", "fr", "de"],
        "limitations": "Features without geometry are excluded and never guessed; \
            no-geometry / over-cap requests return cannot_judge, never an empty \
            archive. Geometry is not clipped/simplified beyond the MVT encoder. \
            Self-tested locally only, not certified.",
        "judgeable": true,
    })
}

async fn pmtiles_h(State(state): State<AppState>, Path(id): Path<String>,
                   Query(q): Query<PmtilesQ>, headers: HeaderMap) -> Response {
    state.touch();
    let id = id.strip_suffix(".pmtiles").unwrap_or(&id).to_string();
    match fetch_layer_geojson(&state, &id).await {
        Ok((_, gj)) => pmtiles_archive(&id, &geo_assigned(&gj), &q, &headers),
        Err(r) => r,
    }
}
async fn pmtiles_info_h(State(state): State<AppState>) -> Response {
    state.touch();
    match catalog_layers(&state).await {
        Ok(layers) => Json(pmtiles_info_json("taiwan-gis-ai",
            layers.iter().filter_map(|l| l.get("id").and_then(|v| v.as_str())
                .map(|s| s.to_string())).collect())).into_response(),
        Err(r) => r,
    }
}

async fn tile_mvt_h(State(state): State<AppState>, Path((id, z, x, y)): Path<(String, u32, u32, String)>) -> Response {
    state.touch();
    let Some(y) = y.strip_suffix(".mvt").and_then(|s| s.parse::<u32>().ok()) else {
        return ogc_error(StatusCode::BAD_REQUEST, "InvalidParameterValue",
                         "tile path must end .mvt with numeric y");
    };
    match fetch_layer_geojson(&state, &id).await {
        Ok((_, gj)) => match geo_formats::encode_mvt(&id, &geo_assigned(&gj), z, x, y) {
            Some(bytes) => geo_binary("application/vnd.mapbox-vector-tile", bytes, vec![]),
            None => ogc_error(StatusCode::BAD_REQUEST, "InvalidParameterValue",
                              "z/x/y out of range (z 0-18)"),
        },
        Err(r) => r,
    }
}
async fn geoparquet_h(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    state.touch();
    match fetch_layer_geojson(&state, &id).await {
        Ok((_, gj)) => {
            let mut feats = geo_assigned(&gj);
            let truncated = feats.len() > 50_000;
            feats.truncate(50_000);
            let (bytes, written, excluded) = geo_formats::write_geoparquet(&feats);
            geo_binary("application/vnd.apache.parquet", bytes, vec![
                ("x-geoparquet-written", written.to_string()),
                ("x-geoparquet-excluded-no-geometry", excluded.to_string()),
                ("x-truncated", truncated.to_string()),
            ])
        }
        Err(r) => r,
    }
}
async fn tileset_h(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    state.touch();
    match fetch_layer_geojson(&state, &id).await {
        Ok((_, gj)) => {
            let feats = geo_assigned(&gj);
            let count = feats.iter()
                .filter(|f| f.pointer("/geometry/type").and_then(Value::as_str) == Some("Point"))
                .count();
            Json(geo_formats::tileset_json(geo_formats::features_bbox(&feats), "points.glb", count))
                .into_response()
        }
        Err(r) => r,
    }
}
async fn glb_h(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    state.touch();
    match fetch_layer_geojson(&state, &id).await {
        Ok((_, gj)) => {
            let mut feats = geo_assigned(&gj);
            feats.truncate(50_000);
            match geo_formats::glb_points(&feats) {
                Some(bytes) => geo_binary("model/gltf-binary", bytes, vec![]),
                None => ogc_error(StatusCode::NOT_FOUND, "CannotJudge",
                                  "no point features; no 3D content fabricated"),
            }
        }
        Err(r) => r,
    }
}

fn kv_lower(q: &HashMap<String, String>) -> HashMap<String, String> {
    q.iter().map(|(k, v)| (k.to_lowercase(), v.clone())).collect()
}
fn xml_response(body: String) -> Response {
    ([(header::CONTENT_TYPE, "application/xml; charset=utf-8")], body).into_response()
}
fn ows_exception(status: StatusCode, msg: &str) -> Response {
    (status, [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
     format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><ows:ExceptionReport xmlns:ows=\"http://www.opengis.net/ows/1.1\" version=\"1.1.0\"><ows:Exception exceptionCode=\"InvalidParameterValue\"><ows:ExceptionText>{}</ows:ExceptionText></ows:Exception></ows:ExceptionReport>",
        xml_escape(msg))).into_response()
}
/// WFS/WMS layer names: optional gisai: prefix, then the catalog id
/// verbatim (Taoyuan ids themselves contain a colon, e.g. tycg:{pid}).
fn parse_layer_names(raw: &str) -> Vec<String> {
    raw.split(',').map(|t| t.trim().strip_prefix("gisai:").unwrap_or(t.trim()).to_string())
        .filter(|s| !s.is_empty()).collect()
}
fn gml_geometry(geom: &Value) -> String {
    let pos = |c: &Value| -> Option<String> {
        let a = c.as_array()?;
        Some(format!("{} {}", a.first()?.as_f64()?, a.get(1)?.as_f64()?))
    };
    let pos_list = |c: &Value| -> String {
        c.as_array().map(|a| a.iter().filter_map(pos).collect::<Vec<_>>().join(" ")).unwrap_or_default()
    };
    match geom.get("type").and_then(|v| v.as_str()).unwrap_or("") {
        "Point" => geom.get("coordinates").and_then(pos)
            .map(|p| format!("<gisai:geometry><gml:Point srsName=\"urn:ogc:def:crs:OGC:1.3:CRS84\"><gml:pos>{p}</gml:pos></gml:Point></gisai:geometry>"))
            .unwrap_or_default(),
        "LineString" => geom.get("coordinates")
            .map(|c| format!("<gisai:geometry><gml:LineString srsName=\"urn:ogc:def:crs:OGC:1.3:CRS84\"><gml:posList>{}</gml:posList></gml:LineString></gisai:geometry>", pos_list(c)))
            .unwrap_or_default(),
        "Polygon" => geom.pointer("/coordinates/0")
            .map(|c| format!("<gisai:geometry><gml:Polygon srsName=\"urn:ogc:def:crs:OGC:1.3:CRS84\"><gml:exterior><gml:LinearRing><gml:posList>{}</gml:posList></gml:LinearRing></gml:exterior></gml:Polygon></gisai:geometry>", pos_list(c)))
            .unwrap_or_default(),
        // Multi*/GeometryCollection: carry the exact GeoJSON geometry
        // instead of a lossy or fabricated GML simplification.
        _ if geom.is_object() => format!("<gisai:geometry_json>{}</gisai:geometry_json>", xml_escape(&geom.to_string())),
        _ => String::new(),
    }
}
fn gml_member(collection: &str, idx: usize, f: &Value) -> String {
    let geom = f.get("geometry").map(gml_geometry).unwrap_or_default();
    let mut props = String::new();
    if let Some(p) = f.get("properties").and_then(|v| v.as_object()) {
        for (k, v) in p.iter().take(50) {
            let scalar = match v { Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()), Value::Bool(b) => Some(b.to_string()), _ => None };
            if let Some(s) = scalar {
                let name: String = k.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
                let name = if name.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(true) { format!("p_{name}") } else { name };
                props += &format!("<gisai:{name}>{}</gisai:{name}>", xml_escape(&s));
            }
        }
    }
    format!("<wfs:member><gisai:feature gml:id=\"f{idx}\">{geom}<gisai:collection>{}</gisai:collection>{props}</gisai:feature></wfs:member>",
        xml_escape(collection))
}
async fn wfs(State(state): State<AppState>, Query(raw): Query<HashMap<String, String>>) -> Response {
    state.touch();
    let q = kv_lower(&raw);
    match q.get("request").map(|s| s.to_lowercase()).unwrap_or_default().as_str() {
        "getcapabilities" => match catalog_layers(&state).await {
            Ok(layers) => {
                let types: String = layers.iter().map(|l| {
                    let id = l.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    format!("<FeatureType><Name>gisai:{}</Name><Title>{} / {}</Title><DefaultCRS>urn:ogc:def:crs:OGC:1.3:CRS84</DefaultCRS><WGS84BoundingBox><LowerCorner>118.0 21.0</LowerCorner><UpperCorner>122.1 26.5</UpperCorner></WGS84BoundingBox></FeatureType>",
                        xml_escape(id),
                        xml_escape(l.get("title_en").and_then(|v| v.as_str()).unwrap_or(id)),
                        xml_escape(l.get("title").and_then(|v| v.as_str()).unwrap_or(id)))
                }).collect();
                xml_response(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><WFS_Capabilities xmlns=\"http://www.opengis.net/wfs/2.0\" xmlns:ows=\"http://www.opengis.net/ows/1.1\" xmlns:gisai=\"https://github.com/thorughbred78ai-svg/taiwan-gis-ai\" version=\"2.0.0\"><ows:ServiceIdentification><ows:Title>Taiwan GIS AI WFS</ows:Title><ows:Abstract>RustGIS Hub layers fetched live. Upstream failure means cannot judge; absence never means safe. GetFeature requires typeNames (max 8 layers).</ows:Abstract></ows:ServiceIdentification><ows:OperationsMetadata><ows:Operation name=\"GetCapabilities\"/><ows:Operation name=\"DescribeFeatureType\"/><ows:Operation name=\"GetFeature\"/></ows:OperationsMetadata><FeatureTypeList>{types}</FeatureTypeList></WFS_Capabilities>"))
            }
            Err(_) => ows_exception(StatusCode::BAD_GATEWAY, CANNOT_JUDGE),
        },
        "describefeaturetype" => xml_response(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><xsd:schema xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" xmlns:gml=\"http://www.opengis.net/gml/3.2\" xmlns:gisai=\"https://github.com/thorughbred78ai-svg/taiwan-gis-ai\" targetNamespace=\"https://github.com/thorughbred78ai-svg/taiwan-gis-ai\" elementFormDefault=\"qualified\"><xsd:element name=\"feature\" type=\"gisai:FeatureType\"/><xsd:complexType name=\"FeatureType\"><xsd:sequence><xsd:element name=\"geometry\" type=\"gml:GeometryPropertyType\" minOccurs=\"0\"/><xsd:element name=\"geometry_json\" type=\"xsd:string\" minOccurs=\"0\"/><xsd:element name=\"collection\" type=\"xsd:string\"/><xsd:any minOccurs=\"0\" maxOccurs=\"unbounded\" processContents=\"lax\"/></xsd:sequence></xsd:complexType></xsd:schema>".into()),
        "getfeature" => {
            let Some(raw_names) = q.get("typenames").or_else(|| q.get("typename")) else {
                return ows_exception(StatusCode::BAD_REQUEST,
                    "typeNames is required (e.g. gisai:cwa-warnings); refusing to fetch all catalog layers at once");
            };
            let names = parse_layer_names(raw_names);
            if names.is_empty() || names.len() > 8 {
                return ows_exception(StatusCode::BAD_REQUEST, "typeNames must name 1-8 layers");
            }
            let bbox = match q.get("bbox") {
                None => None,
                Some(s) => match parse_bbox(s) { Some(bb) => Some(bb),
                    None => return ows_exception(StatusCode::BAD_REQUEST, "invalid bbox") },
            };
            let mut rows: Vec<(String, usize, Value)> = Vec::new();
            for name in &names {
                match fetch_layer_geojson(&state, name).await {
                    Ok((_, gj)) => rows.extend(filter_features(&gj, bbox, q.get("q").map(|s| s.as_str()))
                        .into_iter().map(|(i, f)| (name.clone(), i, f))),
                    Err(r) if r.status() == StatusCode::NOT_FOUND =>
                        return ows_exception(StatusCode::BAD_REQUEST, &format!("unknown typeNames: {name}")),
                    Err(_) => return ows_exception(StatusCode::BAD_GATEWAY, CANNOT_JUDGE),
                }
            }
            let matched = rows.len();
            let count = q.get("count").or_else(|| q.get("maxfeatures"))
                .and_then(|s| s.parse::<usize>().ok()).unwrap_or(1000).clamp(1, 10000);
            let start = q.get("startindex").and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
            let page: Vec<(String, usize, Value)> = rows.into_iter().skip(start).take(count).collect();
            let fmt = q.get("outputformat").map(|s| s.to_lowercase()).unwrap_or_default();
            if fmt.contains("json") {
                let feats: Vec<Value> = page.iter().map(|(c, i, f)| assign_feature(f, *i, Some(c))).collect();
                ([(header::CONTENT_TYPE, "application/geo+json")],
                 Json(json!({"type": "FeatureCollection", "features": feats,
                    "numberMatched": matched, "numberReturned": feats.len()}))).into_response()
            } else {
                let members: String = page.iter().map(|(c, i, f)| gml_member(c, *i, f)).collect();
                xml_response(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><wfs:FeatureCollection xmlns:wfs=\"http://www.opengis.net/wfs/2.0\" xmlns:gml=\"http://www.opengis.net/gml/3.2\" xmlns:gisai=\"https://github.com/thorughbred78ai-svg/taiwan-gis-ai\" numberMatched=\"{matched}\" numberReturned=\"{}\">{members}</wfs:FeatureCollection>", page.len()))
            }
        }
        _ => ows_exception(StatusCode::BAD_REQUEST, "unsupported WFS request"),
    }
}
fn wms_bbox(q: &HashMap<String, String>) -> Option<(f64, f64, f64, f64)> {
    let raw = q.get("bbox")?;
    let crs = q.get("crs").or_else(|| q.get("srs")).map(|s| s.to_uppercase()).unwrap_or_default();
    // WMS 1.3.0 EPSG:4326 axis order is lat,lon; CRS:84 is lon,lat.
    if crs.contains("4326") {
        let bb = parse_bbox_raw(raw)?;
        let swapped = (bb.1, bb.0, bb.3, bb.2);
        if swapped.0 >= -180.0 && swapped.2 <= 180.0 && swapped.1 >= -90.0 && swapped.3 <= 90.0 {
            Some(swapped)
        } else { None }
    } else { parse_bbox(raw) }
}
fn project(lon: f64, lat: f64, bb: (f64, f64, f64, f64), w: usize, h: usize) -> (f64, f64) {
    ((lon - bb.0) / (bb.2 - bb.0) * w as f64, (bb.3 - lat) / (bb.3 - bb.1) * h as f64)
}
fn point_in_ring(lon: f64, lat: f64, ring: &Value) -> bool {
    let pts: Vec<(f64, f64)> = ring.as_array().map(|a| a.iter().filter_map(|c| {
        let c = c.as_array()?; Some((c.first()?.as_f64()?, c.get(1)?.as_f64()?))
    }).collect()).unwrap_or_default();
    let mut inside = false;
    for i in 0..pts.len() {
        let (x1, y1) = pts[i]; let (x2, y2) = pts[(i + 1) % pts.len()];
        if (y1 > lat) != (y2 > lat) && lon < (x2 - x1) * (lat - y1) / (y2 - y1) + x1 { inside = !inside; }
    }
    inside
}
fn feature_contains(f: &Value, lon: f64, lat: f64) -> bool {
    let Some(g) = f.get("geometry") else { return false };
    match g.get("type").and_then(|v| v.as_str()).unwrap_or("") {
        "Polygon" => g.pointer("/coordinates/0").map(|r| point_in_ring(lon, lat, r)).unwrap_or(false),
        "MultiPolygon" => g.get("coordinates").and_then(|v| v.as_array())
            .map(|ps| ps.iter().any(|p| p.get(0).map(|r| point_in_ring(lon, lat, r)).unwrap_or(false))).unwrap_or(false),
        _ => false,
    }
}
const WMS_COLORS: [&str; 8] = ["#0284c7", "#dc2626", "#16a34a", "#9333ea", "#ea580c", "#0891b2", "#ca8a04", "#db2777"];
fn svg_feature(f: &Value, bb: (f64, f64, f64, f64), w: usize, h: usize, color: &str) -> String {
    let Some(g) = f.get("geometry") else { return String::new() };
    let name = f.pointer("/properties/name").or_else(|| f.pointer("/properties/title"))
        .or_else(|| f.pointer("/properties/station_name")).or_else(|| f.pointer("/properties/station"))
        .and_then(|v| v.as_str()).unwrap_or("");
    let title = if name.is_empty() { String::new() } else { format!("<title>{}</title>", xml_escape(name)) };
    let ring_path = |ring: &Value| -> String {
        ring.as_array().map(|a| a.iter().filter_map(|c| {
            let c = c.as_array()?; let (x, y) = project(c.first()?.as_f64()?, c.get(1)?.as_f64()?, bb, w, h);
            Some(format!("{x:.1},{y:.1}"))
        }).collect::<Vec<_>>().join(" ")).unwrap_or_default()
    };
    match g.get("type").and_then(|v| v.as_str()).unwrap_or("") {
        "Point" => match g.get("coordinates").and_then(|c| c.as_array())
            .and_then(|c| Some((c.first()?.as_f64()?, c.get(1)?.as_f64()?))) {
            Some((lon, lat)) => { let (x, y) = project(lon, lat, bb, w, h);
                format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"4\" fill=\"{color}\">{title}</circle>") }
            None => String::new(),
        },
        "MultiPoint" => g.get("coordinates").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|c| {
            let c = c.as_array()?; let (x, y) = project(c.first()?.as_f64()?, c.get(1)?.as_f64()?, bb, w, h);
            Some(format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"4\" fill=\"{color}\">{title}</circle>"))
        }).collect::<String>()).unwrap_or_default(),
        "LineString" => g.get("coordinates").map(|c|
            format!("<polyline points=\"{}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"2\">{title}</polyline>", ring_path(c))).unwrap_or_default(),
        "MultiLineString" => g.get("coordinates").and_then(|v| v.as_array()).map(|a| a.iter()
            .map(|c| format!("<polyline points=\"{}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"2\">{title}</polyline>", ring_path(c)))
            .collect::<String>()).unwrap_or_default(),
        "Polygon" => g.pointer("/coordinates/0").map(|c|
            format!("<polygon points=\"{}\" fill=\"{color}\" fill-opacity=\"0.35\" stroke=\"{color}\">{title}</polygon>", ring_path(c))).unwrap_or_default(),
        "MultiPolygon" => g.get("coordinates").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|p| p.get(0))
            .map(|c| format!("<polygon points=\"{}\" fill=\"{color}\" fill-opacity=\"0.35\" stroke=\"{color}\">{title}</polygon>", ring_path(c)))
            .collect::<String>()).unwrap_or_default(),
        _ => String::new(), // GeometryCollection etc.: not rendered, counted in the SVG comment
    }
}
async fn wms(State(state): State<AppState>, Query(raw): Query<HashMap<String, String>>) -> Response {
    state.touch();
    let q = kv_lower(&raw);
    match q.get("request").map(|s| s.to_lowercase()).unwrap_or_default().as_str() {
        "getcapabilities" => match catalog_layers(&state).await {
            Ok(layers) => {
                let ls: String = layers.iter().map(|l| {
                    let id = l.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    format!("<Layer queryable=\"1\"><Name>{}</Name><Title>{} / {}</Title><CRS>EPSG:4326</CRS><CRS>CRS:84</CRS><EX_GeographicBoundingBox><westBoundLongitude>118.0</westBoundLongitude><eastBoundLongitude>122.1</eastBoundLongitude><southBoundLatitude>21.0</southBoundLatitude><northBoundLatitude>26.5</northBoundLatitude></EX_GeographicBoundingBox></Layer>",
                        xml_escape(id),
                        xml_escape(l.get("title_en").and_then(|v| v.as_str()).unwrap_or(id)),
                        xml_escape(l.get("title").and_then(|v| v.as_str()).unwrap_or(id)))
                }).collect();
                xml_response(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><WMS_Capabilities xmlns=\"http://www.opengis.net/wms\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" version=\"1.3.0\"><Service><Name>WMS</Name><Title>Taiwan GIS AI WMS</Title><Abstract>RustGIS Hub layers fetched live; GetMap SVG renders points/lines/polygons, BMP renders points only. Upstream failure means cannot judge; an empty map never means safe. layers is required (max 8).</Abstract></Service><Capability><Request><GetCapabilities><Format>text/xml</Format></GetCapabilities><GetMap><Format>image/svg+xml</Format><Format>image/bmp</Format></GetMap><GetFeatureInfo><Format>application/json</Format></GetFeatureInfo></Request><Exception><Format>XML</Format></Exception><Layer><Title>Taiwan GIS AI</Title><CRS>EPSG:4326</CRS><CRS>CRS:84</CRS>{ls}</Layer></Capability></WMS_Capabilities>"))
            }
            Err(_) => ows_exception(StatusCode::BAD_GATEWAY, CANNOT_JUDGE),
        },
        "getmap" | "getfeatureinfo" => {
            let is_info = q.get("request").map(|s| s.to_lowercase()).as_deref() == Some("getfeatureinfo");
            let Some(raw_layers) = q.get("layers").or_else(|| q.get("query_layers")) else {
                return ows_exception(StatusCode::BAD_REQUEST,
                    "layers is required (e.g. cwa-warnings); refusing to fetch all catalog layers at once");
            };
            let names = parse_layer_names(raw_layers);
            if names.is_empty() || names.len() > 8 {
                return ows_exception(StatusCode::BAD_REQUEST, "layers must name 1-8 layers");
            }
            let Some(bb) = wms_bbox(&q) else { return ows_exception(StatusCode::BAD_REQUEST, "invalid bbox/crs") };
            let width = q.get("width").and_then(|s| s.parse::<usize>().ok()).unwrap_or(800).clamp(64, 2048);
            let height = q.get("height").and_then(|s| s.parse::<usize>().ok()).unwrap_or(600).clamp(64, 2048);
            let mut rows: Vec<(usize, String, usize, Value)> = Vec::new();
            for (li, name) in names.iter().enumerate() {
                match fetch_layer_geojson(&state, name).await {
                    Ok((_, gj)) => rows.extend(filter_features(&gj, Some(bb), None)
                        .into_iter().map(|(i, f)| (li, name.clone(), i, f))),
                    Err(r) if r.status() == StatusCode::NOT_FOUND =>
                        return ows_exception(StatusCode::BAD_REQUEST, &format!("unknown layers: {name}")),
                    Err(_) => return ows_exception(StatusCode::BAD_GATEWAY, CANNOT_JUDGE),
                }
            }
            if is_info {
                let px = q.get("i").or_else(|| q.get("x")).and_then(|s| s.parse::<f64>().ok()).unwrap_or(-1.0);
                let py = q.get("j").or_else(|| q.get("y")).and_then(|s| s.parse::<f64>().ok()).unwrap_or(-1.0);
                let lon = bb.0 + px / width as f64 * (bb.2 - bb.0);
                let lat = bb.3 - py / height as f64 * (bb.3 - bb.1);
                let mut best: Option<(f64, Value)> = None;
                for (_, name, i, f) in &rows {
                    if feature_contains(f, lon, lat) {
                        best = Some((0.0, assign_feature(f, *i, Some(name)))); break;
                    }
                    if let Some(c) = f.pointer("/geometry/coordinates").and_then(|c| c.as_array()) {
                        if f.pointer("/geometry/type").and_then(|v| v.as_str()) == Some("Point") {
                            if let (Some(flon), Some(flat)) = (c.first().and_then(|v| v.as_f64()), c.get(1).and_then(|v| v.as_f64())) {
                                let (x, y) = project(flon, flat, bb, width, height);
                                let d = ((x - px).powi(2) + (y - py).powi(2)).sqrt();
                                if d <= 12.0 && best.as_ref().map(|(bd, _)| d < *bd).unwrap_or(true) {
                                    best = Some((d, assign_feature(f, *i, Some(name))));
                                }
                            }
                        }
                    }
                }
                let feats: Vec<Value> = best.into_iter().map(|(_, f)| f).collect();
                return ([(header::CONTENT_TYPE, "application/geo+json")],
                    Json(json!({"type": "FeatureCollection", "features": feats}))).into_response();
            }
            let fmt = q.get("format").map(|s| s.to_lowercase()).unwrap_or_else(|| "image/svg+xml".into());
            if fmt.contains("bmp") {
                // 24-bit BMP, points only (no image dependency); polygons
                // and lines are rendered by the SVG format instead.
                let row_bytes = ((width * 3 + 3) / 4) * 4;
                let img_size = row_bytes * height;
                let mut bmp = Vec::with_capacity(54 + img_size);
                bmp.extend_from_slice(b"BM");
                bmp.extend_from_slice(&((54 + img_size) as u32).to_le_bytes());
                bmp.extend_from_slice(&[0; 4]);
                bmp.extend_from_slice(&54u32.to_le_bytes());
                bmp.extend_from_slice(&40u32.to_le_bytes());
                bmp.extend_from_slice(&(width as i32).to_le_bytes());
                bmp.extend_from_slice(&(height as i32).to_le_bytes());
                bmp.extend_from_slice(&1u16.to_le_bytes());
                bmp.extend_from_slice(&24u16.to_le_bytes());
                bmp.extend_from_slice(&[0; 24]);
                bmp.extend_from_slice(&(img_size as u32).to_le_bytes());
                bmp.extend_from_slice(&[0; 16]);
                let mut pixels = vec![255u8; img_size];
                for (li, _, _, f) in rows.iter().take(10000) {
                    if f.pointer("/geometry/type").and_then(|v| v.as_str()) != Some("Point") { continue; }
                    let Some(c) = f.pointer("/geometry/coordinates").and_then(|c| c.as_array()) else { continue };
                    let (Some(lon), Some(lat)) = (c.first().and_then(|v| v.as_f64()), c.get(1).and_then(|v| v.as_f64())) else { continue };
                    let (fx, fy) = project(lon, lat, bb, width, height);
                    let (cx, cy) = (fx as i32, fy as i32);
                    let hex = WMS_COLORS[li % WMS_COLORS.len()];
                    let (r, g, b) = (u8::from_str_radix(&hex[1..3], 16).unwrap_or(2),
                                     u8::from_str_radix(&hex[3..5], 16).unwrap_or(132),
                                     u8::from_str_radix(&hex[5..7], 16).unwrap_or(199));
                    for dy in -3..=3 { for dx in -3..=3 {
                        let (x, y) = (cx + dx, cy + dy);
                        if x >= 0 && y >= 0 && (x as usize) < width && (y as usize) < height && dx * dx + dy * dy <= 9 {
                            let i = (height - 1 - y as usize) * row_bytes + x as usize * 3;
                            pixels[i] = b; pixels[i + 1] = g; pixels[i + 2] = r;
                        }
                    } }
                }
                bmp.extend_from_slice(&pixels);
                ([(header::CONTENT_TYPE, "image/bmp")], bmp).into_response()
            } else if fmt.contains("svg") {
                let total = rows.len();
                let shapes: String = rows.iter().take(10000)
                    .map(|(li, _, _, f)| svg_feature(f, bb, width, height, WMS_COLORS[li % WMS_COLORS.len()])).collect();
                ([(header::CONTENT_TYPE, "image/svg+xml; charset=utf-8")],
                 format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><!-- Taiwan GIS AI WMS: {total} features in bbox, rendered up to 10000; GeometryCollection/not-rendered types are counted here, not faked. Empty never means safe / cannot judge. --><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\"><rect width=\"100%\" height=\"100%\" fill=\"#f0f9ff\"/>{shapes}</svg>")).into_response()
            } else {
                ows_exception(StatusCode::BAD_REQUEST, "unsupported format; use image/svg+xml or image/bmp")
            }
        }
        _ => ows_exception(StatusCode::BAD_REQUEST, "unsupported WMS request"),
    }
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
    #[test] fn ogc_bbox_filter_keeps_original_id() {
        let gj = json!({"type":"FeatureCollection","features":[
            {"type":"Feature","geometry":{"type":"Point","coordinates":[121.0,25.0]},"properties":{"name":"a"}},
            {"type":"Feature","geometry":{"type":"Point","coordinates":[120.0,23.0]},"properties":{"name":"b"}},
            {"type":"Feature","geometry":null,"properties":{"name":"c"}}]});
        let rows = filter_features(&gj, parse_bbox("120.5,24.5,121.5,25.5"), None);
        assert_eq!(rows.len(), 1); assert_eq!(rows[0].0, 0);
        assert_eq!(assign_feature(&rows[0].1, rows[0].0, None)["id"], "f0");
        // no-geometry feature is kept without bbox, excluded with bbox
        assert_eq!(filter_features(&gj, None, Some("c")).len(), 1);
        assert!(parse_bbox("121,25,120,24").is_none());
        assert!(parse_bbox("a,b,c,d").is_none());
    }
    #[test] fn ogc_polygon_bbox_and_contains() {
        let f = json!({"type":"Feature","geometry":{"type":"Polygon",
            "coordinates":[[[121.0,25.0],[122.0,25.0],[122.0,26.0],[121.0,26.0],[121.0,25.0]]]},
            "properties":{"name":"<poly>"}});
        assert!(bbox_intersects(&f, (121.5, 25.5, 123.0, 27.0)));
        assert!(!bbox_intersects(&f, (118.0, 21.0, 119.0, 22.0)));
        assert!(feature_contains(&f, 121.5, 25.5));
        assert!(!feature_contains(&f, 120.0, 25.5));
        let svg = svg_feature(&f, (118.0, 21.0, 122.1, 26.5), 800, 600, "#0284c7");
        assert!(svg.contains("<polygon")); assert!(svg.contains("&lt;poly&gt;"));
    }
    #[test] fn wfs_gml_and_layer_names() {
        assert_eq!(parse_layer_names("gisai:cwa-warnings,gisai:tycg:abc-123"),
                   vec!["cwa-warnings".to_string(), "tycg:abc-123".to_string()]);
        let f = json!({"type":"Feature","geometry":{"type":"Point","coordinates":[121.3,25.0]},
                       "properties":{"station_name":"A&B","value":1.5}});
        let m = gml_member("cwa-rainfall", 7, &f);
        assert!(m.contains("gml:id=\"f7\"")); assert!(m.contains("<gml:pos>121.3 25</gml:pos>"));
        assert!(m.contains("A&amp;B"));
        let multi = json!({"type":"Feature","geometry":{"type":"MultiPolygon","coordinates":[]},
                           "properties":{}});
        assert!(gml_member("x", 0, &multi).contains("geometry_json"));
    }
    #[test] fn wms_axis_order() {
        let mut q = HashMap::new();
        q.insert("bbox".into(), "21.0,118.0,26.5,122.1".into());
        q.insert("crs".into(), "EPSG:4326".into());
        assert_eq!(wms_bbox(&q), Some((118.0, 21.0, 122.1, 26.5)));
        q.insert("bbox".into(), "118.0,21.0,122.1,26.5".into());
        q.insert("crs".into(), "CRS:84".into());
        assert_eq!(wms_bbox(&q), Some((118.0, 21.0, 122.1, 26.5)));
    }
    #[test] fn ogc_collection_json_links() {
        let layer = json!({"id":"tycg:abc","title":"桃園水位","title_en":"Taoyuan level",
            "kind":"taoyuan","source":"水務局","description":"d"});
        let c = collection_json(&layer, None);
        assert_eq!(c["id"], "tycg:abc");
        assert!(c.get("numberMatched").is_none()); // not guessed from catalog
        let c2 = collection_json(&layer, Some((3, Some([121.0, 24.9, 121.4, 25.1]))));
        assert_eq!(c2["numberMatched"], 3);
        assert_eq!(c2["extent"]["spatial"]["bbox"][0][2], 121.4);
    }
}
