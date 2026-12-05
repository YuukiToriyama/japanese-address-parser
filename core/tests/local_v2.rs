#![cfg(not(target_arch = "wasm32"))]

use japanese_address_parser::parser::Parser;
use std::path::Path;

#[test]
fn levels_boundaries_and_detail_points() {
    let parser = Parser::from_v2_directory(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/local-v2"),
    )
    .unwrap();
    for (address, level) in [("不明", 0), ("東京都架空市", 1), ("東京都見本市不明", 2)]
    {
        let result = parser.parse(address).unwrap();
        assert!(result.error.is_some());
        assert_eq!(result.normalized.level, level);
        assert_eq!(
            result.normalized.point.map(|p| p.level),
            (level > 0).then_some(level)
        );
    }
    let input = "東京都見本市見本町一丁目3番5号 ビル";
    for max in [1, 2, 3, 8] {
        assert_eq!(parser.normalize(input, max).unwrap().level, max);
    }
    let result = parser.parse(input).unwrap();
    #[cfg(not(feature = "format-house-number"))]
    assert_eq!(result.address.rest, "3番5号 ビル");
    let n = result.normalized;
    assert_eq!(n.addr.as_deref(), Some("3-5"));
    assert_eq!(n.other, " ビル");
    let point = n.point.unwrap();
    assert_eq!((point.lng, point.lat, point.level), (139.71, 35.71, 8));
    assert!(n.metadata.rsdt.is_some());
    let parcel = parser.parse("東京都見本市見本町字山下7-1").unwrap();
    #[cfg(not(feature = "format-house-number"))]
    assert_eq!(
        (parcel.address.town.as_str(), parcel.address.rest.as_str()),
        ("見本町", "字山下7-1")
    );
    assert_eq!(parcel.normalized.town.as_deref(), Some("見本町字山下"));
    assert!(parcel.normalized.metadata.chiban.is_some());
    for input in ["東京都見本市見本町一丁目3-5-1", "東京都見本市北町7-2"] {
        let n = parser.normalize(input, 8).unwrap();
        assert_eq!((n.level, n.point.unwrap().level), (8, 3));
    }
    let unknown = parser.normalize("東京都見本市北町7-299", 8).unwrap();
    assert_eq!((unknown.level, unknown.addr), (3, None));
    assert_eq!(unknown.other, "7-299");
    assert!(parser.normalize(input, 4).is_err());
}
