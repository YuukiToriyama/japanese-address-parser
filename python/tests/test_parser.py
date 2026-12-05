import pytest
from japanese_address_parser_py import Parser, parse


def test_parse_function():
    result = parse("東京都目黒区上目黒2-19-15")
    assert result.address["prefecture"] == "東京都"
    assert result.address["city"] == "目黒区"
    assert result.address["town"] == "上目黒二丁目"
    assert result.address["rest"] == "19-15"
    assert result.error == {}


def test_parser_class():
    parser = Parser()
    result = parser.parse("京都府乙訓郡大山崎町字円明寺小字夏目3")
    assert result.address["prefecture"] == "京都府"
    assert result.address["city"] == "乙訓郡大山崎町"
    assert result.address["town"] == "字円明寺"
    assert result.address["rest"] == "小字夏目3"
    assert result.error == {}


def test_v2_url_shares_cache_with_async_calls():
    import asyncio
    from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
    from pathlib import Path
    from threading import Thread
    from urllib.parse import unquote
    from japanese_address_parser_py import V2Parser

    api = Path(__file__).resolve().parents[2] / "core/tests/data/local-v2"
    requests = []

    class Handler(SimpleHTTPRequestHandler):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, directory=api, **kwargs)

        def do_GET(self):
            requests.append((unquote(self.path), self.headers.get("Range")))
            super().do_GET()

    address = "東京都見本市見本町一丁目3-5-1"
    local = Parser.from_v2_directory(api).parse(address)
    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        worker = Thread(target=server.serve_forever)
        worker.start()
        try:
            parser = Parser.from_v2_url(f"http://127.0.0.1:{server.server_port}")
            assert isinstance(parser, V2Parser)
            assert parser.normalize(address) == local.normalized
            result = asyncio.run(parser.parse_async(address))
            assert (result.level, result.point) == (local.level, local.point)
        finally:
            server.shutdown()
            worker.join()
    assert requests == [
        ("/ja.json", None),
        ("/ja/東京都/見本市.json?v=1", None),
        ("/ja/東京都/見本市-住居表示.txt?v=1", "bytes=6-98"),
    ]


def test_local_v2(tmp_path):
    import asyncio
    import shutil
    from pathlib import Path

    source = Path(__file__).resolve().parents[2] / "core/tests/data/local-v2"
    snapshot = tmp_path / "api"
    shutil.copytree(source, snapshot)
    parser = Parser.from_v2_directory(snapshot)
    address = "東京都見本市見本町一丁目3番5号"
    result = parser.parse(address)
    assert result.address["rest"] == "3番5号"
    assert result.level == result.point["level"] == 8
    assert result.normalized == parser.normalize(address)
    assert result.normalized["metadata"]["machiAza"]["point"] == [139.7, 35.7]
    assert result.normalized["metadata"]["rsdt"]["rsdt_num2"] == ""
    assert result.normalized["addr"] == "3-5"
    assert result.normalized["other"] == ""
    assert "csv_ranges" not in result.normalized["metadata"]["machiAza"]
    assert "cities" not in result.normalized["metadata"]["prefecture"]
    assert parser.normalize("不明") == {"other": "不明", "level": 0, "metadata": {"input": "不明"}}

    async def run():
        return await asyncio.gather(parser.parse_async(address), parser.parse_async(address, level=3))

    full, town = asyncio.run(run())
    assert full.normalized == result.normalized
    assert town.level == town.point["level"] == 3
    assert town.normalized["other"] == "3-5"
    assert "addr" not in town.normalized

    detail = snapshot / "ja/東京都/見本市-住居表示.txt"
    detail.write_bytes(b"truncated")
    with pytest.raises(OSError, match="detail range"):
        Parser.from_v2_directory(snapshot).parse(address)
    detail.unlink()
    fresh = Parser.from_v2_directory(snapshot)
    assert fresh.parse(address, level=3).level == 3
    with pytest.raises(FileNotFoundError):
        fresh.parse(address)
    (snapshot / "ja/東京都/見本市.json").unlink()
    with pytest.raises(FileNotFoundError):
        Parser.from_v2_directory(snapshot)
