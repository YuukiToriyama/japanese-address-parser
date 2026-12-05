# japanese-address-parser-py

A Python toolkit for processing Japanese addresses

[![PyPI - Version](https://img.shields.io/pypi/v/japanese-address-parser-py)](https://pypi.org/project/japanese-address-parser-py/)
[![PyPI - Downloads](https://img.shields.io/pypi/dm/japanese-address-parser-py)](https://pypi.org/project/japanese-address-parser-py/#history)
[![Unit test & Integration test](https://github.com/YuukiToriyama/japanese-address-parser/actions/workflows/run-test.yaml/badge.svg?branch=main)](https://github.com/YuukiToriyama/japanese-address-parser/actions/workflows/run-test.yaml)

## What is it?

**japanese-address-parser-py** is a Python package for parsing Japanese addresses.
Any address can be parsed into structured data.

## Installation from PyPI

```bash
pip install japanese-address-parser-py
```

## Usage

### Sequential execution

```python
from japanese_address_parser_py import Parser

addresses = [
    "埼玉県さいたま市浦和区高砂3-15-1",
    "千葉県千葉市中央区市場町1-1",
    "東京都新宿区西新宿2-8-1",
    "神奈川県横浜市中区日本大通1",
]
parser = Parser()
for address in addresses:
    parse_result = parser.parse(address)
    print(parse_result.address)
```

```text
{'prefecture': '埼玉県', 'town': '高砂三丁目', 'rest': '15-1', 'city': 'さいたま市浦和区'}
{'rest': '1-1', 'town': '市場町', 'prefecture': '千葉県', 'city': '千葉市中央区'}
{'prefecture': '東京都', 'rest': '8-1', 'town': '西新宿二丁目', 'city': '新宿区'}
{'town': '日本大通', 'city': '横浜市中区', 'prefecture': '神奈川県', 'rest': '1'}
```

### Offline v2 batches

Open a local snapshot once and stream addresses through the parser. Pass the `api` directory containing `ja.json`. Use `level=3` for a town-only snapshot. The default of 8 also looks up residential and parcel numbers in the local detail files. [Snapshot preparation](../README.md#local-geolonia-v2-native-rust)

```python
from japanese_address_parser_py import Parser

parser = Parser.from_v2_directory("/data/geolonia-v2/api")
result = parser.parse("東京都新宿区中井一丁目1番1号")
print(result.address)  # town = 中井一丁目, rest = 1番1号
print(result.level, result.point)  # point contains lat, lng and its own level

with open("addresses.txt", encoding="utf-8") as rows:
    for row in rows:
        normalized = parser.normalize(row.rstrip("\r\n"), level=3)
        print(normalized["level"], normalized.get("point"), normalized["other"])
```

`result.normalized` exposes the same flat dictionary as `normalize()`. `await parser.parse_async(address)` uses the same local snapshot. Town lists are shared across calls, and recently read house-number and parcel sections share a bounded in-memory cache. Keep the snapshot in place while parsing.

On Linux, run the release binding in an isolated network namespace to reproduce a batch measurement:

```sh
unshare -Urn uv run --no-sync python benchmarks/local_v2.py /data/geolonia-v2/api addresses.txt --level 8
```

To check the original CSV corpus with the v2 canonical spellings, set `JAPANESE_ADDRESS_V2_DIR` and run `uv run pytest tests/test_v2_fixtures.py`.

### HTTPS v2 batches

```python
from concurrent.futures import ThreadPoolExecutor
from japanese_address_parser_py import Parser

parser = Parser.from_v2_url()  # Geolonia's public HTTPS endpoint
addresses = ["東京都新宿区中井一丁目1番1号", "東京都新宿区北町1-1"]
with ThreadPoolExecutor(max_workers=4) as workers:
    for result in workers.map(parser.parse, addresses):
        print(result.level, result.point, result.address["rest"])
```

The HTTPS and directory constructors expose the same `parse`, `normalize` and `parse_async` methods. Pass a v2 API base URL to `from_v2_url(url)` to use a mirror. Each parser fetches the national index once and shares its municipality and detail caches across calls and threads. Level 3 fetches each municipality’s town list on demand. A successful fetch is cached across calls and threads. If a fetch fails, the next request for that municipality retries it. Level 8 also reads the detail ranges needed for the batch. Up to 1,024 recently used sections share a 32 MiB cache. Create a new parser to pick up a refreshed index.

To compare all original fixtures with the public HTTPS endpoint, set `JAPANESE_ADDRESS_V2_DIR` to a matching local snapshot with detail files and run `JAPANESE_ADDRESS_V2_LIVE=1 uv run pytest tests/test_v2_fixtures.py`.

### Parallel execution

```python
from concurrent.futures import ThreadPoolExecutor

from japanese_address_parser_py import Parser

addresses = [
    "徳島県徳島市万代町1-1",
    "香川県高松市番町4-1-10",
    "愛媛県松山市一番町4-4-2",
    "高知県高知市丸ノ内1-2-20",
]

parser = Parser()
with ThreadPoolExecutor(max_workers=4) as executor:
    results = executor.map(parser.parse, addresses)

for result in results:
    print(result.address)
```

```text
{'prefecture': '徳島県', 'rest': '1', 'city': '徳島市', 'town': '万代町一丁目'}
{'prefecture': '香川県', 'city': '高松市', 'town': '番町四丁目', 'rest': '1-10'}
{'city': '松山市', 'rest': '4-2', 'town': '一番町四丁目', 'prefecture': '愛媛県'}
{'city': '高知市', 'town': '丸ノ内一丁目', 'rest': '2-20', 'prefecture': '高知県'}
```

### Async usage

```python
import asyncio
from japanese_address_parser_py import parse_async

ADDRESSES = [
    "神奈川県相模原市緑区西橋本五丁目3番21",
    "神奈川県相模原市中央区中央二丁目11番15号",
    "神奈川県相模原市南区相模大野五丁目31番1号",
]


async def main():
    tasks = [parse_async(addr) for addr in ADDRESSES]
    results = await asyncio.gather(*tasks)

    for result in results:
        print(result.address)
        print(result.error)


asyncio.run(main())
```

## Development

This library is written in Rust. You need to set up a Rust development environment to build this library.
We recommend `uv` for Python dependency management and development.

```bash
# Install uv (if not already installed)
curl -LsSf https://astral.sh/uv/install.sh | sh
# Clone repository
git clone https://github.com/YuukiToriyama/japanese-address-parser.git
cd japanese-address-parser/python
# Setup environment and install dependencies
uv sync
# Run tests
uv run pytest tests/test_parser.py
```

If you want to build the wheel manually:
```bash
uv tool run maturin build --release --out dist
```

## Support

This software is maintained by [YuukiToriyama](https://github.com/yuukitoriyama).
If you have any questions, please create a new issue.

## Where to get source code

The source code is hosted on GitHub at:
https://github.com/YuukiToriyama/japanese-address-parser

## Acknowledgements

This software was inspired
by [@geolonia/normalize-japanese-addresses](https://github.com/geolonia/normalize-japanese-addresses).  
In addition, the parsing process uses [Geolonia 住所データ](https://github.com/geolonia/japanese-addresses) which is
provided by [株式会社Geolonia](https://www.geolonia.com/company/).

## License

This library is distributed under the terms of the MIT license.
