import asyncio
import hashlib
import json
import os
import re
from collections.abc import AsyncIterator

from fastapi import FastAPI
from fastapi.responses import JSONResponse, StreamingResponse

app = FastAPI(title="RustShift digest demo")


def digest(value: str) -> str:
    return hashlib.sha256(value.encode()).hexdigest()


@app.get("/digest")
def get_digest(text: str = "", rounds: str = "1") -> JSONResponse:
    if (
        len(text.encode()) > 256
        or not re.fullmatch(r"[0-9]{1,3}", rounds)
        or not 1 <= int(rounds) <= 100
    ):
        return JSONResponse({"error": "invalid digest input"}, status_code=400)
    result = text
    for _ in range(int(rounds)):
        result = digest(result)
    return JSONResponse({"sha256": result})


@app.get("/events")
async def get_events(text: str = "") -> StreamingResponse:
    async def events() -> AsyncIterator[str]:
        for name, value in [("input", text), ("digest", digest(text))]:
            await asyncio.sleep(0)
            yield f"event: {name}\ndata: {json.dumps(value, ensure_ascii=False)}\n\n"

    return StreamingResponse(events(), media_type="text/event-stream")


if __name__ == "__main__":
    import uvicorn

    uvicorn.run(app, host=os.getenv("HOST", "127.0.0.1"),
                port=int(os.getenv("PORT", "8000")), access_log=False)
