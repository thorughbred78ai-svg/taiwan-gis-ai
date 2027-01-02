//! English quickstart: library helpers without starting the server.
//! Run: `cargo run --example quickstart`
use serde_json::json;

fn main() {
    // Bounding-box parsing (None = cannot judge, never "empty = safe").
    let bb = taiwan_gis_ai::parse_bbox("121.0,24.5,122.0,25.5");
    println!("bbox parsed: {}", bb.is_some());
    println!("bad bbox rejected: {}", taiwan_gis_ai::parse_bbox("bad").is_none());

    // GeoJSON summary over a synthetic sample (not live data).
    let sample = json!({
        "type": "FeatureCollection",
        "features": [{
            "type": "Feature",
            "geometry": {"type": "Point", "coordinates": [121.30, 24.99]},
            "properties": {"name": "synthetic-station"}
        }]
    });
    let stats = taiwan_gis_ai::geojson_stats(&sample);
    println!("synthetic GeoJSON stats: {stats}");
    println!("Full app: cargo run --release -> http://127.0.0.1:8931 (local Ollama, data stays on device)");
}
