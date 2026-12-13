"""Generate reproducible requests for the digest demo or a selected OpenAPI operation."""

import argparse
import json
import os
from pathlib import Path
from tempfile import NamedTemporaryFile
from urllib.parse import urlencode

from hypothesis import HealthCheck, Phase, given, seed, settings
from hypothesis import strategies as st


def cases(count: int, seed_value: int) -> list[dict]:
    paths = [
        "/digest",
        "/digest?rounds=2",
        "/digest?rounds=0",
        "/digest?rounds=001",
        "/digest?rounds=101",
        "/digest?rounds=bad",
        "/digest?" + urlencode({"text": "é" * 129}),
        "/digest?" + urlencode({"text": "é" * 128, "rounds": "100"}),
        "/events?" + urlencode({"text": "日本語\r\n😀"}),
    ] if seed_value == 0 else []

    unique = set(paths)

    @seed(seed_value)
    @settings(
        max_examples=max(1, 2 * (count - len(paths))),
        database=None,
        deadline=None,
        phases=[Phase.generate],
        suppress_health_check=[HealthCheck.too_slow],
    )
    @given(
        text=st.text(max_size=48),
        rounds=st.one_of(st.integers(1, 100).map(str), st.sampled_from(["0", "101", "no"])),
        sse=st.booleans(),
        nonce=st.integers(0, 2**64 - 1),
    )
    def add(text: str, rounds: str, sse: bool, nonce: int) -> None:
        if len(paths) >= count:
            return
        query = {"text": f"{seed_value}:{nonce}:{text}"}
        if not sse:
            query["rounds"] = rounds
        path = ("/events" if sse else "/digest") + "?" + urlencode(query)
        if path not in unique:
            unique.add(path)
            paths.append(path)

    if len(paths) < count:
        add()
    if len(paths) < count:
        raise RuntimeError(f"generated {len(paths)} unique cases, requested {count}")
    return [{"id": f"{seed_value}-{index:06}", "method": "GET", "path": path}
            for index, path in enumerate(paths[:count], 1)]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--count", type=int, default=100)
    parser.add_argument("--seed", type=int, default=0)
    parser.add_argument("--openapi", type=Path)
    parser.add_argument("--method")
    parser.add_argument("--path")
    parser.add_argument("--negative", action="store_true")
    args = parser.parse_args()
    if args.count < 1 or args.seed < 0:
        parser.error("count must be positive and seed must be nonnegative")
    if args.openapi:
        if not args.method or not args.path:
            parser.error("--openapi requires --method and --path")
        from openapi_cases import generate

        rows = generate(args.openapi, args.method, args.path, args.count, args.seed, args.negative)
    else:
        rows = cases(args.count, args.seed)
    with NamedTemporaryFile(mode="w", encoding="utf-8", dir=args.output.parent,
                            delete=False, newline="\n") as temp:
        temporary_path = Path(temp.name)
        try:
            for row in rows:
                temp.write(json.dumps(row, ensure_ascii=False) + "\n")
            temp.close()
            os.replace(temporary_path, args.output)
        finally:
            temporary_path.unlink(missing_ok=True)


if __name__ == "__main__":
    main()
