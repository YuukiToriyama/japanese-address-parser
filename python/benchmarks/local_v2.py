"""Benchmark the release Python binding on one UTF-8 address per line."""
import argparse
import json
import resource
import time
from collections import Counter
from pathlib import Path

from japanese_address_parser_py import Parser


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("api", type=Path)
    cli.add_argument("addresses", type=Path)
    cli.add_argument("--level", type=int, choices=(1, 2, 3, 8), default=8)
    args = cli.parse_args()

    start = time.perf_counter()
    parser = Parser.from_v2_directory(args.api)
    load_seconds = time.perf_counter() - start
    levels = Counter()
    start = time.perf_counter()
    with args.addresses.open(encoding="utf-8") as rows:
        for row in rows:
            # Materialize the public normalized dictionary, including metadata.
            result = parser.normalize(row.rstrip("\r\n"), level=args.level)
            levels[result["level"]] += 1
    elapsed = time.perf_counter() - start
    count = levels.total()
    print(json.dumps(dict(rows=count, levels=levels, seconds=elapsed,
                          rows_per_second=count / elapsed, load_seconds=load_seconds,
                          peak_rss_linux_kib=resource.getrusage(resource.RUSAGE_SELF).ru_maxrss)))


if __name__ == "__main__":
    main()
