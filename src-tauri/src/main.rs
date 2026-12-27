//! Taiwan GIS AI desktop shell (Tauri v2).
//! Starts the taiwan-gis-ai axum server in-process on an ephemeral
//! 127.0.0.1 port (never collides with the 8931 systemd service) and
//! loads its bilingual UI in the WebView. Hub (18790) and Ollama
//! (11435) prerequisites are unchanged; missing upstreams still
//! report "cannot judge" instead of fabricating data.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::{WebviewUrl, WebviewWindowBuilder};

fn main() {
    // Optional fixed port for testing/debugging; default ephemeral (0).
    let requested: u16 = std::env::var("GIS_AI_DESKTOP_PORT")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);
    let port = taiwan_gis_ai::spawn_embedded_server_on(requested)
        .expect("failed to bind embedded taiwan-gis-ai server on 127.0.0.1");
    let url: tauri::Url = format!("http://127.0.0.1:{port}/")
        .parse()
        .expect("embedded server URL");

    tauri::Builder::default()
        .setup(move |app| {
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title("Taiwan GIS AI / 台灣 GIS AI")
                .inner_size(1280.0, 860.0)
                .min_inner_size(900.0, 600.0)
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Taiwan GIS AI desktop");
}
