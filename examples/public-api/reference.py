from http.server import HTTPServer, SimpleHTTPRequestHandler
from pathlib import Path


class ExpectedJSON(SimpleHTTPRequestHandler):
    def guess_type(self, path):
        return "application/json; charset=utf-8"


if __name__ == "__main__":
    from functools import partial

    handler = partial(ExpectedJSON, directory=str(Path(__file__).parent / "expected"))
    HTTPServer(("127.0.0.1", 8766), handler).serve_forever()
