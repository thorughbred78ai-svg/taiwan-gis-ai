//! Property tests (proptest): port/bbox parsers and GeoJSON stats.
//! Run: cargo test --test property
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Arbitrary PORT strings never panic; Ok values are valid ports.
    #[test]
    fn parse_port_never_panics(s in ".{0,20}") {
        if let Ok(p) = taiwan_gis_ai::parse_port(Some(&s)) {
            prop_assert_eq!(taiwan_gis_ai::parse_port(Some(&p.to_string())), Ok(p));
        }
    }

    /// A generated well-formed bbox parses back to the same numbers.
    #[test]
    fn parse_bbox_round_trip(
        min_lon in -180.0f64..0.0, min_lat in -90.0f64..0.0,
        w in 0.1f64..90.0, h in 0.1f64..45.0,
    ) {
        let s = format!("{},{},{},{}", min_lon, min_lat, min_lon + w, min_lat + h);
        let (a, b, c, d) = taiwan_gis_ai::parse_bbox(&s).unwrap();
        prop_assert!((a - min_lon).abs() < 1e-9 && (b - min_lat).abs() < 1e-9);
        prop_assert!((c - (min_lon + w)).abs() < 1e-9 && (d - (min_lat + h)).abs() < 1e-9);
    }

    /// Arbitrary bbox strings never panic.
    #[test]
    fn parse_bbox_never_panics(s in ".{0,60}") {
        let _ = taiwan_gis_ai::parse_bbox(&s);
    }

    /// GeoJSON stats count every feature and bound all points.
    #[test]
    fn geojson_stats_counts_and_bounds(
        pts in proptest::collection::vec((-180.0f64..180.0, -90.0f64..90.0), 0..50)
    ) {
        let features: Vec<serde_json::Value> = pts.iter().map(|(x, y)| serde_json::json!({
            "type": "Feature",
            "geometry": {"type": "Point", "coordinates": [x, y]},
            "properties": {}
        })).collect();
        let gj = serde_json::json!({"type": "FeatureCollection", "features": features});
        let stats = taiwan_gis_ai::geojson_stats(&gj);
        prop_assert_eq!(stats["feature_count"].as_u64().unwrap(), pts.len() as u64);
        if pts.is_empty() {
            prop_assert!(stats["bbox"].is_null());
        } else {
            let bb = stats["bbox"].as_array().unwrap();
            for (x, y) in &pts {
                prop_assert!(bb[0].as_f64().unwrap() <= *x && *x <= bb[2].as_f64().unwrap());
                prop_assert!(bb[1].as_f64().unwrap() <= *y && *y <= bb[3].as_f64().unwrap());
            }
        }
    }
}
