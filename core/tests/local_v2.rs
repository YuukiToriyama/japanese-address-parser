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
    assert_eq!(parcel.address.town, "見本町");
    #[cfg(feature = "format-house-number")]
    assert_eq!(parcel.address.rest, "字山下7番1号");
    #[cfg(not(feature = "format-house-number"))]
    assert_eq!(parcel.address.rest, "字山下7-1");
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

#[test]
fn abbreviated_chome_and_house_number_boundaries() {
    let parser = Parser::from_v2_directory(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/local-v2"),
    )
    .unwrap();
    for address in [
        "見本町1-3-5",
        "見本町１－３－５",
        "見本町一丁目－3－5",
        "見本町一丁目3番5号",
    ] {
        let n = parser
            .normalize(&format!("東京都見本市{address}"), 8)
            .unwrap();
        assert_eq!(n.town.as_deref(), Some("見本町一丁目"));
        assert_eq!(n.addr.as_deref(), Some("3-5"));
        assert!(n.metadata.rsdt.is_some());
        assert!(n.metadata.chiban.is_none());
    }
    for (rest, other) in [("2-3-5", "2-3-5"), ("1番地", "1"), ("1-1", "1-1")] {
        let r = parser.parse(&format!("東京都見本市見本町{rest}")).unwrap();
        assert_eq!(r.address.town, "見本町");
        assert_eq!(r.normalized.town.as_deref(), Some("見本町"));
        assert_eq!(r.normalized.other, other);
    }
    for (number, building) in [("7-2", "三井ビル"), ("七-二", "ビル")] {
        let n = parser
            .normalize(&format!("東京都見本市北町{number}{building}"), 8)
            .unwrap();
        assert_eq!(n.addr.as_deref(), Some("7-2"));
        assert_eq!(n.other, building);
    }
    let parcel = parser.normalize("東京都見本市見本町一丁目7-1", 8).unwrap();
    assert_eq!(parcel.addr.as_deref(), Some("7-1"));
    assert!(parcel.metadata.chiban.is_some());
    assert!(parcel.metadata.rsdt.is_none());
}

#[test]
fn house_number_formatting_preserves_room_and_building_names() {
    let parser = Parser::from_v2_directory(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/local-v2"),
    )
    .unwrap();
    for (town, rest, formatted) in [
        ("北町", "7-2-101号室", "7番2号-101号室"),
        ("北町", "7-2の一〇一号室", "7番2号の一〇一号室"),
        ("北町", "7-2三井ビル", "7番2号三井ビル"),
        ("北町", "7番2号室", "7番2号室"),
        ("見本町", "字山下7-1-101号室", "字山下7番1号-101号室"),
    ] {
        let r = parser.parse(&format!("東京都見本市{town}{rest}")).unwrap();
        let expected = if cfg!(feature = "format-house-number") {
            formatted
        } else {
            rest
        };
        assert_eq!(r.address.rest, expected, "{town}{rest}");
    }
}

#[test]
fn kyoto_street_order_selects_the_same_koaza() {
    let parser = Parser::from_v2_directory(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/local-v2"),
    )
    .unwrap();
    for town in ["寺町通見本町", "見本町寺町通"] {
        let r = parser
            .parse(&format!("京都府京都市中京区{town}7-1"))
            .unwrap();
        assert_eq!(r.address.town, "見本町");
        let n = r.normalized;
        assert_eq!(n.town.as_deref(), Some("見本町寺町通"));
        assert_eq!(&*n.metadata.machi_aza.unwrap().machiaza_id, "0010001");
        let point = n.point.unwrap();
        assert_eq!((point.lng, point.lat, point.level), (135.76, 35.01, 3));
        assert_eq!(n.addr.as_deref(), Some("7-1"));
        assert!(n.metadata.chiban.is_some());
    }
}
