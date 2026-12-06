#![cfg(not(target_arch = "wasm32"))]

use japanese_address_parser::{parser::Parser, v2::DEFAULT_V2_URL};
use mockito::{Mock, Server};
use reqwest::Url;
use serde_json::to_value;
use std::{path::Path, sync::Barrier, thread};

const INDEX: &str = include_str!("data/local-v2/ja.json");
const CITY: &str = include_str!("data/local-v2/ja/東京都/見本市.json");
const RESIDENTIAL: &[u8] = include_bytes!("data/local-v2/ja/東京都/見本市-住居表示.txt");
const PARCEL: &[u8] = include_bytes!("data/local-v2/ja/東京都/見本市-地番.txt");
const ADDRESSES: [&str; 4] = [
    "東京都見本市見本町一丁目3番5号 ビル",
    "東京都見本市見本町一丁目3-5-1",
    "東京都見本市北町7-2",
    "東京都見本市見本町字山下7-1",
];

// Requests after the national index carry its version in the query string.
fn resource(server: &mut Server, file: &str) -> Mock {
    let path = Url::parse(&format!("{}/api/ja/東京都/{file}", server.url())).unwrap();
    server.mock("GET", path.path()).match_query("v=1").expect(1)
}

fn detail(server: &mut Server, file: &str, data: &[u8], start: usize, end: usize) -> Mock {
    resource(server, file)
        .match_header("range", format!("bytes={start}-{end}").as_str())
        .match_header("accept-encoding", "identity")
        .with_status(206)
        .with_header(
            "content-range",
            &format!("bytes {start}-{end}/{}", data.len()),
        )
        .with_body(&data[start..=end])
        .create()
}

#[test]
fn concurrent_batch_caches_each_municipality_and_detail_section() {
    let mut server = Server::new();
    let index = server
        .mock("GET", "/api/ja.json")
        .with_body(INDEX)
        .expect(1)
        .create();
    let local = Parser::from_v2_directory(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/local-v2"),
    )
    .unwrap();
    let remote = Parser::from_v2_url(&format!("{}/api/ja/", server.url())).unwrap();
    // Town and detail resources are not published yet. Levels 1 and 2 need only ja.json.
    for level in [1, 2] {
        let expected = local.normalize(ADDRESSES[0], level).unwrap();
        assert_eq!(
            to_value(remote.normalize(ADDRESSES[0], level).unwrap()).unwrap(),
            to_value(expected).unwrap()
        );
    }
    let city = resource(&mut server, "見本市.json")
        .with_body(CITY)
        .create();
    let residential = detail(&mut server, "見本市-住居表示.txt", RESIDENTIAL, 6, 98);
    let north = detail(&mut server, "見本市-地番.txt", PARCEL, 85, 140);
    let hillside = detail(&mut server, "見本市-地番.txt", PARCEL, 6, 84);

    let expected = ADDRESSES.map(|a| to_value(local.parse(a).unwrap()).unwrap());
    let start = Barrier::new(8);
    thread::scope(|threads| {
        for _ in 0..8 {
            threads.spawn(|| {
                start.wait();
                for i in (0..ADDRESSES.len()).cycle().take(128) {
                    assert_eq!(
                        to_value(remote.parse(ADDRESSES[i]).unwrap()).unwrap(),
                        expected[i]
                    );
                }
            });
        }
    });
    for request in [index, city, residential, north, hillside] {
        request.assert();
    }
}

#[test]
fn failed_loads_can_be_retried_and_full_file_responses_work() {
    let mut server = Server::new();
    let index = server
        .mock("GET", "/api/ja.json")
        .with_body(INDEX)
        .expect(1)
        .create();
    let remote = Parser::from_v2_url(&format!("{}/api/ja.json", server.url())).unwrap();
    let unavailable = resource(&mut server, "見本市.json")
        .with_status(503)
        .create();
    assert!(remote.parse(ADDRESSES[0]).is_err());
    unavailable.assert();
    unavailable.remove();
    let city = resource(&mut server, "見本市.json")
        .with_body(CITY)
        .create();
    let wrong_range = resource(&mut server, "見本市-住居表示.txt")
        .with_status(206)
        .with_header("content-range", "bytes 0-92/99")
        .with_body(&RESIDENTIAL[6..99])
        .create();
    let error = remote.parse(ADDRESSES[0]).unwrap_err();
    assert!(error.to_string().contains("Content-Range"));
    wrong_range.assert();
    wrong_range.remove();
    // An origin may ignore Range and return the whole detail file with HTTP 200.
    let whole = resource(&mut server, "見本市-住居表示.txt")
        .match_header("range", "bytes=6-98")
        .with_body(RESIDENTIAL)
        .create();
    for _ in 0..2 {
        let n = remote.normalize(ADDRESSES[0], 8).unwrap();
        let p = n.point.unwrap();
        assert_eq!((n.level, p.level, p.lat, p.lng), (8, 8, 35.71, 139.71));
    }
    for request in [index, city, whole] {
        request.assert();
    }
}

#[test]
#[ignore = "requires public HTTPS access and JAPANESE_ADDRESS_V2_DIR from the same snapshot"]
fn public_https_matches_local_at_every_level() {
    let local =
        Parser::from_v2_directory(std::env::var_os("JAPANESE_ADDRESS_V2_DIR").unwrap()).unwrap();
    let remote = Parser::from_v2_url(DEFAULT_V2_URL).unwrap();
    for input in [
        "東京都新宿区中井一丁目1番1号",
        "東京都新宿区北町1-1",
        "東京都新宿区北町999999",
        "東京都新宿区",
        "東京都",
        "不明",
    ] {
        for level in [1, 2, 3, 8] {
            let expected = local.parse_with_level(input, level).unwrap();
            let actual = remote.parse_with_level(input, level).unwrap();
            assert_eq!(
                to_value(actual).unwrap(),
                to_value(expected).unwrap(),
                "{input} at level {level}"
            );
        }
    }
}
