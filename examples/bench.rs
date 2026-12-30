//! Lightweight benchmark harness (std only, no criterion).
//! Run: cargo run --release --example bench
use std::hint::black_box;
use std::time::Instant;

fn bench(name: &str, iters: u32, mut f: impl FnMut()) {
    f();
    let t = Instant::now();
    for _ in 0..iters {
        f();
    }
    let ns = t.elapsed().as_nanos() as f64 / iters as f64;
    println!("{name:<42} {ns:>12.1} ns/op  ({iters} iters)");
}

fn main() {
    let iters: u32 = std::env::var("BENCH_ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(200);
    let features: Vec<serde_json::Value> = (0..5000).map(|i| serde_json::json!({
        "type": "Feature",
        "geometry": {"type": "Point",
            "coordinates": [119.5 + (i % 100) as f64 * 0.03, 21.9 + (i / 100) as f64 * 0.06]},
        "properties": {"id": i, "name": "sample"}
    })).collect();
    let gj = serde_json::json!({"type": "FeatureCollection", "features": features});
    bench("geojson_stats 5000 features", iters, || {
        black_box(taiwan_gis_ai::geojson_stats(black_box(&gj))["feature_count"].clone());
    });
    bench("parse_bbox", iters * 100, || {
        black_box(taiwan_gis_ai::parse_bbox(black_box(
            "119.5,21.9,122.0,25.3",
        )));
    });
    bench("parse_port", iters * 100, || {
        black_box(taiwan_gis_ai::parse_port(black_box(Some("8931"))).unwrap_or(0));
    });
}
