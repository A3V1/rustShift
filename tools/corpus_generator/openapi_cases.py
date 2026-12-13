"""Turn one Schemathesis operation into RustShift JSONL cases."""

import base64
from urllib.parse import urlsplit

import requests
import schemathesis
from hypothesis import Phase, given, seed, settings


def generate(spec, method, path, count, seed_value, negative):
    schema = schemathesis.openapi.from_path(spec)
    operation = schema[path][method.upper()]
    mode = schemathesis.GenerationMode.NEGATIVE if negative else schemathesis.GenerationMode.POSITIVE
    rows = []

    @seed(seed_value)
    @settings(max_examples=count, deadline=None, database=None, phases=[Phase.generate])
    @given(case=operation.as_strategy(generation_mode=mode))
    def add(case):
        kwargs = case.as_transport_kwargs(base_url="http://localhost")
        if kwargs.get("files"):
            raise ValueError("multipart requests are unsupported by the JSONL generator")
        prepared = requests.Request(**kwargs).prepare()
        url = urlsplit(prepared.url)
        target = url.path + ("?" + url.query if url.query else "")
        specified = {key.lower() for key in (case.headers or {})}
        headers = {key: value for key, value in prepared.headers.items()
                   if key.lower() not in {"host", "content-length", "x-schemathesis-testcaseid"}
                   and (key.lower() not in {"accept-encoding", "connection", "user-agent", "accept"}
                        or key.lower() in specified)}
        row = {"id": f"openapi-{seed_value}-{len(rows) + 1:06}",
               "method": prepared.method, "path": target, "headers": headers}
        if isinstance(prepared.body, bytes):
            try:
                row["body"] = prepared.body.decode("utf-8")
            except UnicodeDecodeError:
                row["body_base64"] = base64.b64encode(prepared.body).decode("ascii")
        elif prepared.body is not None:
            row["body"] = prepared.body
        rows.append(row)

    add()
    return rows
