//! taiwan-gis-ai 第1批整合層：RustGIS Hub 圖層 + 本機 Ollama 問答。
//! 原則：只依實際圖層資料回答、附來源、無資料明示無法判讀不編造；
//! 操作白名單，危險操作需 confirm=true。暫不公開（第3批套件化）。
#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use axum::{extract::{Path, State}, http::StatusCode, response::{Html, IntoResponse}, routing::{get, post}, Json, Router};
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
            layers.push(json!({
                "id": c.get("id"), "title": c.get("title"), "category": c.get("category"),
                "kind": "realtime", "source": c.get("source_name"), "source_url": c.get("source_url"),
                "description": c.get("description"), "auth": c.get("auth"),
                "geojson_url": c.get("geojson_url"), "geometry_type": c.get("geometry_type"),
            }));
        }
    }
    if let Some(ds) = tycg.get("datasets").and_then(|v| v.as_array()) {
        for d in ds {
            let pid = d.get("pid").and_then(|v| v.as_str()).unwrap_or("");
            layers.push(json!({
                "id": format!("tycg:{pid}"), "title": d.get("title"), "category": d.get("group"),
                "kind": "taoyuan", "source": d.get("org"), "source_url": Value::Null,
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

#[tokio::main]
async fn main() {
    let state = AppState { cache: Arc::new(Mutex::new(None)), last: Arc::new(Mutex::new(Instant::now())) };
    let idle_secs: u64 = std::env::var("IDLE_TIMEOUT_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(600);
    if idle_secs > 0 {
        let last = state.last.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(30)).await;
                if last.lock().unwrap().elapsed() > Duration::from_secs(idle_secs) { std::process::exit(0); }
            }
        });
    }
    let app = Router::new()
        .route("/", get(|| async { Html(INDEX) }))
        .route("/healthz", get(|State(s): State<AppState>| async move { s.touch();
            Json(json!({"status":"ok","service":"taiwan-gis-ai","version":"0.1.0","hub":HUB,"ollama":OLLAMA,"models":MODELS})) }))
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
        .route("/api/ask", post(ask))
        .route("/api/action", post(action))
        .with_state(state);
    let listener = if std::env::var("LISTEN_FDS").map(|v| v != "0").unwrap_or(false) {
        use std::os::unix::io::FromRawFd;
        let std_listener = unsafe { std::net::TcpListener::from_raw_fd(3) };
        std_listener.set_nonblocking(true).unwrap();
        tokio::net::TcpListener::from_std(std_listener).unwrap()
    } else {
        tokio::net::TcpListener::bind("127.0.0.1:8931").await.unwrap()
    };
    axum::serve(listener, app).await.unwrap();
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
}
