//! taiwan-gis-ai server binary (127.0.0.1:$PORT, default 8931).
//! The desktop shell in src-tauri/ embeds the same library server.
#[tokio::main]
async fn main() {
    taiwan_gis_ai::run().await;
}
