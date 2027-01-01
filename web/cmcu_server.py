"""CMCU UNIX domain socket + SSE bridge served by mumulib.

Serves the built tiny-languages web app (``dist/``) alongside a CMCU-compatible
UNIX domain socket (``CMCU_SOCKET``, default ``/tmp/tiny-cmcu.sock``) bridged to
the single active browser tab via a ``mumulib.server.EventSource`` SSE stream
and a ``POST /cmcu/reply.json`` leaf function.

Run with mumulib's Hypercorn runner:

    PYTHONPATH=web ~/src/mumulib/py/.venv/bin/python -m mumulib.serve \
        cmcu_server:app --workers 0 --bind 127.0.0.1:4179

Send CMCU commands over the UNIX socket:

    printf 'load MacTerminal.68k.tape\nsleep 2\nsnap macterm.png\n' \
        | nc -U /tmp/tiny-cmcu.sock
"""

from __future__ import annotations

import asyncio
import base64
import datetime
import logging
import os
import shlex
from pathlib import Path
from types import MappingProxyType
from typing import Any

from mumulib import mumutypes, server, streams

logger = logging.getLogger("cmcu_server")

# Register `.tape` so mumulib serves `dist/local/*.68k.tape` cleanly.
mumutypes.CONTENT_TYPES.setdefault("tape", "application/octet-stream")

WEB_DIR = Path(__file__).resolve().parent
DIST_DIR = WEB_DIR / "dist"
DEFAULT_SOCKET = "/tmp/tiny-cmcu.sock"
SNAP_DIR = Path(
    os.environ.get("CMCU_SNAP_DIR", str(WEB_DIR / "snaps"))
).resolve()

MAX_SLEEP_S = 300.0
DEFAULT_CMD_TIMEOUT_S = 30.0


def socket_path() -> Path:
    return Path(os.environ.get("CMCU_SOCKET", DEFAULT_SOCKET))


def parse_duration_s(raw: str) -> float:
    """Parse a CMCU duration: bare number or `s` = seconds, `ms` = milliseconds."""
    s = raw.strip()
    if s.endswith("ms"):
        val = float(s[:-2]) / 1000.0
    elif s.endswith("s"):
        val = float(s[:-1])
    else:
        val = float(s)
    if val < 0 or val > MAX_SLEEP_S or val != val:
        raise ValueError(f"bad duration {raw!r} (must be 0..{MAX_SLEEP_S}s)")
    return val


def resolve_snap_path(arg: str | None) -> Path:
    """Resolve a `snap` filename strictly inside SNAP_DIR (no path traversal)."""
    SNAP_DIR.mkdir(parents=True, exist_ok=True)
    if not arg:
        ts = datetime.datetime.now().strftime("%Y%m%d-%H%M%S-%f")[:-3]
        return SNAP_DIR / f"snap-{ts}.png"
    candidate = Path(arg)
    if candidate.is_absolute():
        raise ValueError("snap: absolute paths are not allowed; pass a filename inside snaps/")
    name = candidate.name
    if not name or name in (".", "..") or "/" in arg or "\\" in arg:
        raise ValueError("snap: filename must not contain directory separators or '..'")
    if not name.lower().endswith(".png"):
        name = f"{name}.png"
    target = (SNAP_DIR / name).resolve()
    if not target.is_relative_to(SNAP_DIR):
        raise ValueError("snap: path escapes snap directory")
    return target


def make_single_tab_events() -> server.EventSource:
    """Return a mumulib EventSource that keeps at most one active browser tab.

    When a newer tab opens `/cmcu/events.sse`, any older tab's stream is closed
    immediately so only one browser tab receives and replies to CMCU commands.
    """
    es = server.EventSource()
    orig_stream = es.stream

    async def single_tab_stream(
        send: mumutypes.Send, receive: mumutypes.Receive
    ) -> None:
        for old in list(es._streams):
            es._streams.discard(old)
            streams.open_streams.discard(old)
            streams.close(old)
        await orig_stream(send, receive)

    es.stream = single_tab_stream  # type: ignore[method-assign]
    return es


class CMCUState:
    """Coordinates single-client UNIX socket access and single in-flight RPC."""

    def __init__(self, events: server.EventSource) -> None:
        self.events = events
        self.client_busy = False
        self.cmd_lock = asyncio.Lock()
        self.next_id = 1
        self.active_id: int | None = None
        self.active_future: asyncio.Future[dict[str, Any]] | None = None
        self.unix_server: asyncio.AbstractServer | None = None

    async def execute(self, line: str) -> str:
        """Execute one CMCU command line, returning `ok` or `error <reason>`."""
        async with self.cmd_lock:
            parts = line.split(None, 1)
            verb = parts[0].lower()
            rest = parts[1].strip() if len(parts) > 1 else ""

            if verb == "sleep":
                if not rest:
                    return "error sleep: missing duration"
                try:
                    dur = parse_duration_s(rest.split()[0])
                except ValueError as e:
                    return f"error sleep: {e}"
                await asyncio.sleep(dur)
                return "ok"

            if verb == "snap":
                snap_arg: str | None = None
                if rest:
                    try:
                        tokens = shlex.split(rest)
                    except ValueError as e:
                        return f"error snap: {e}"
                    if tokens:
                        snap_arg = tokens[0]
                try:
                    out_path = resolve_snap_path(snap_arg)
                except ValueError as e:
                    return f"error {e}"
                reply = await self._roundtrip("snap")
                if not reply.get("ok"):
                    return f"error {reply.get('error', 'snap failed')}"
                b64 = reply.get("png_b64")
                if not isinstance(b64, str) or not b64:
                    return "error snap: browser returned no image data"
                try:
                    png_bytes = base64.b64decode(b64)
                    out_path.write_bytes(png_bytes)
                except Exception as e:  # noqa: BLE001
                    return f"error snap: {e}"
                return f"ok {out_path}"

            reply = await self._roundtrip(line)
            if reply.get("ok"):
                extra = reply.get("result")
                return f"ok {extra}" if extra else "ok"
            return f"error {reply.get('error', 'command failed')}"

    async def capture_png(self) -> bytes:
        """Request a PNG screenshot from the browser for `GET /cmcu/screen.png`."""
        async with self.cmd_lock:
            reply = await self._roundtrip("snap")
            if not reply.get("ok"):
                raise RuntimeError(str(reply.get("error", "snap failed")))
            b64 = reply.get("png_b64")
            if not isinstance(b64, str) or not b64:
                raise RuntimeError("browser returned no image data")
            return base64.b64decode(b64)

    async def _roundtrip(
        self, line: str, timeout_s: float = DEFAULT_CMD_TIMEOUT_S
    ) -> dict[str, Any]:
        if self.events.listeners == 0:
            return {"ok": False, "error": "no browser tab connected"}
        loop = asyncio.get_running_loop()
        cmd_id = self.next_id
        self.next_id += 1
        fut: asyncio.Future[dict[str, Any]] = loop.create_future()
        self.active_id = cmd_id
        self.active_future = fut
        try:
            self.events.put({"id": cmd_id, "cmd": line})
            return await asyncio.wait_for(fut, timeout=timeout_s)
        except TimeoutError:
            return {"ok": False, "error": f"timed out waiting for browser ({timeout_s:.0f}s)"}
        finally:
            if self.active_id == cmd_id:
                self.active_id = None
                self.active_future = None

    def deliver_reply(self, payload: dict[str, Any]) -> bool:
        """Resolve the currently blocking command iff `payload['id'] == active_id`."""
        cmd_id = payload.get("id")
        if (
            cmd_id is None
            or cmd_id != self.active_id
            or self.active_future is None
            or self.active_future.done()
        ):
            return False
        self.active_future.set_result(payload)
        return True

    def cancel_inflight(self, reason: str) -> None:
        if self.active_future is not None and not self.active_future.done():
            self.active_future.set_result({"ok": False, "error": reason})


events = make_single_tab_events()
bridge = CMCUState(events)


async def handle_unix_client(
    reader: asyncio.StreamReader, writer: asyncio.StreamWriter
) -> None:
    """Serve one UNIX socket client, rejecting concurrent connections."""
    if bridge.client_busy:
        writer.write(b"error socket busy: another client is already connected\n")
        await writer.drain()
        writer.close()
        await writer.wait_closed()
        return

    bridge.client_busy = True
    try:
        while True:
            raw = await reader.readline()
            if not raw:
                break
            line = raw.decode("utf-8", errors="replace").strip()
            if not line or line.startswith("#"):
                continue
            reply = await bridge.execute(line)
            writer.write(f"{reply}\n".encode("utf-8"))
            await writer.drain()
    except (ConnectionResetError, BrokenPipeError):
        pass
    finally:
        bridge.client_busy = False
        writer.close()
        try:
            await writer.wait_closed()
        except Exception:  # noqa: BLE001
            pass


async def cmcu_reply(state: mumutypes.State) -> dict[str, Any]:
    """POST /cmcu/reply.json — browser posts completion of the active command."""
    if state.get("method") != "POST":
        return {"ok": False, "error": "use POST"}
    body = state.get("parsed_body")
    if not isinstance(body, dict):
        return {"accepted": False, "error": "expected JSON object"}
    accepted = bridge.deliver_reply(body)
    return {"accepted": accepted}


async def cmcu_screen(state: mumutypes.State) -> bytes:
    """GET /cmcu/screen.png — return current framebuffer as raw PNG bytes."""
    return await bridge.capture_png()


async def cmcu_status(state: mumutypes.State) -> dict[str, Any]:
    """GET /cmcu/status.json — inspect bridge state."""
    return {
        "listeners": events.listeners,
        "socket": str(socket_path()),
        "socket_busy": bridge.client_busy,
        "active_id": bridge.active_id,
        "snap_dir": str(SNAP_DIR),
    }


root = MappingProxyType(
    {
        "index": open(DIST_DIR / "index.html", "rb"),
        "assets": DIST_DIR / "assets",
        "local": DIST_DIR / "local",
        "cmcu": MappingProxyType(
            {
                "events": events,
                "reply": cmcu_reply,
                "screen": cmcu_screen,
                "status": cmcu_status,
            }
        ),
    }
)

_mumu_app = server.consumers_app(root)


async def app(
    scope: mumutypes.Scope,
    receive: mumutypes.Receive,
    send: mumutypes.Send,
) -> None:
    """ASGI wrapper that manages the UNIX domain socket in ASGI lifespan."""
    if scope["type"] == "lifespan":
        sock = socket_path()

        async def wrapped_receive() -> mumutypes.Message:
            msg = await receive()
            if msg["type"] == "lifespan.startup":
                if sock.exists():
                    sock.unlink()
                sock.parent.mkdir(parents=True, exist_ok=True)
                bridge.unix_server = await asyncio.start_unix_server(
                    handle_unix_client, path=str(sock)
                )
                logger.info("CMCU UNIX socket listening at %s", sock)
            elif msg["type"] == "lifespan.shutdown":
                bridge.cancel_inflight("server shutting down")
                if bridge.unix_server is not None:
                    bridge.unix_server.close()
                    await bridge.unix_server.wait_closed()
                    bridge.unix_server = None
                if sock.exists():
                    sock.unlink()
            return msg

        await _mumu_app(scope, wrapped_receive, send)
        return

    await _mumu_app(scope, receive, send)
