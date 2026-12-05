"""Run the repository's original address CSVs against an installed v2 snapshot."""
import csv
import os
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from japanese_address_parser_py import Parser


# The original CSVs use these five v1 spellings. V2 supplies the corresponding
# canonical names below. Keep the original CSVs as the baseline for both modes.
CITY_SPELLINGS = {
    ("茨城県", "龍ヶ崎市"): "龍ケ崎市",
    ("青森県", "東津軽郡外ケ浜町"): "東津軽郡外ヶ浜町",
}
TOWN_SPELLINGS = {
    "福島県耶麻郡北塩原村大字檜原剣ケ峯1093-23": "大字檜原",
    "神奈川県川崎市中原区木月祇園町17-1": "木月祇園町",
    "群馬県太田市藪塚町1": "藪塚町",
}


def original_rows():
    for path in sorted((Path(__file__).resolve().parents[2] / "tests/test_data").glob("*.csv")):
        with path.open(encoding="utf-8", newline="") as stream:
            for row in csv.DictReader(line for line in stream if not line.startswith("#")):
                yield path.name, row.pop("address"), row


@pytest.fixture(scope="module")
def local_v2():
    api = os.environ.get("JAPANESE_ADDRESS_V2_DIR")
    if not api:
        pytest.skip("Set JAPANESE_ADDRESS_V2_DIR to a local v2 api directory")
    return Parser.from_v2_directory(api)


def test_original_csvs_against_local_v2(local_v2):
    failures = []
    for filename, address, row in original_rows():
        pref, city, town = row["prefecture"], row["city"], row["town"]
        row["city"] = CITY_SPELLINGS.get((pref, city), city)
        row["town"] = TOWN_SPELLINGS.get(address, town)
        actual = local_v2.parse(address, level=3).address
        if actual != row:
            failures.append((filename, address, row, actual))
    assert not failures, failures


@pytest.mark.skipif(os.environ.get("JAPANESE_ADDRESS_V2_LIVE") != "1",
                    reason="Set JAPANESE_ADDRESS_V2_LIVE=1 to query the public HTTPS upstream")
def test_original_csvs_match_live_https(local_v2):
    remote = Parser.from_v2_url()

    def compare(row):
        _, address, _ = row
        expected = local_v2.parse(address)
        actual = remote.parse(address)
        assert actual.level == expected.level, address
        assert actual.point == expected.point, address
        assert actual.normalized == expected.normalized, address
        assert actual.address == expected.address, address
        assert actual.error == expected.error, address

    with ThreadPoolExecutor(max_workers=6) as pool:
        list(pool.map(compare, original_rows()))
