#!/usr/bin/env python3
"""Run bounded loopback services behind one development origin."""

import argparse
import http.client
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import re
import select
import signal
import socket
import subprocess
import threading
import time
from urllib.parse import urlsplit

LIMIT = 64 * 1024 * 1024
HOP = {"connection", "keep-alive", "proxy-authenticate", "proxy-authorization",
       "te", "trailer", "transfer-encoding", "upgrade", "content-length"}


class Server(ThreadingHTTPServer):
    daemon_threads = True
    request_queue_size = 32

    def __init__(self, *args):
        self.slots = threading.BoundedSemaphore(32)
        super().__init__(*args)

    def process_request(self, request, client_address):
        if not self.slots.acquire(blocking=False):
            self.shutdown_request(request)
            return
        try:
            super().process_request(request, client_address)
        except BaseException:
            self.slots.release()
            raise

    def process_request_thread(self, request, client_address):
        try:
            super().process_request_thread(request, client_address)
        finally:
            self.slots.release()


HOLD_PREFIX = "/__test/"
NONCE = re.compile(r"[0-9a-f]{32}")
SLOT = re.compile(r"[a-z]{1,16}")


class Holds:
    """Held requests for development checks, off unless the launcher asks
    for them (`--test-holds`). A check arms a random nonce with named
    slots (`POST /__test/arm/<nonce>?slots=a,b`). A request to
    `/__test/hold/<nonce>/<slot>/...` is counted as arrived and gets no
    answer until the check releases the nonce (`POST /__test/release/<nonce>`)
    or `bound` seconds pass (then 504). `GET /__test/state/<nonce>` says, per
    slot, how many arrived, are held, saw their client go away (an end of
    stream, when the socket shows one) and ended, with each end's result;
    a write that succeeded only says the bytes left this server.
    `POST /__test/cleanup/<nonce>` releases and forgets the nonce. Only these
    counts and results are kept: no header, credential or body. An unknown
    or forgotten nonce is 404. Stopping the server releases every hold.

    Admission is bounded, so the server's request slots always leave room
    for the control requests: at most `nonces` armed nonces (503), two
    slots each (400), one outstanding request per slot (409, counted as
    refused) and `held` requests held in all (503, counted as refused)."""

    def __init__(self, bound=60.0, nonces=4, held=8):
        self.bound = bound
        self.max_nonces = nonces
        self.max_held = held
        self.held = 0
        self.lock = threading.Lock()
        self.nonces = {}

    def release_all(self):
        with self.lock:
            entries = list(self.nonces.values())
        for entry in entries:
            self.release(entry)

    def release(self, entry):
        """Releases a nonce's holds: when is kept, so a hold whose bound had
        already passed stays a timeout whenever its handler gets to run."""
        with self.lock:
            if entry["released_at"] is None:
                entry["released_at"] = time.monotonic()
        entry["released"].set()

    @staticmethod
    def outcome(released_at, deadline):
        """204 for a hold released before its deadline, else 504."""
        return 204 if released_at is not None and released_at < deadline else 504

    def handle(self, request):
        path, _, query = request.path.partition("?")
        segments = path[len(HOLD_PREFIX):].split("/")
        action, nonce = segments[0], segments[1] if len(segments) > 1 else ""
        if not NONCE.fullmatch(nonce):
            request.send_error(404)
            return
        with self.lock:
            entry = self.nonces.get(nonce)
        if action == "arm" and request.command == "POST" and len(segments) == 2:
            names = query[len("slots="):].split(",") if query.startswith("slots=") else []
            if (not names or len(names) > 2 or not all(SLOT.fullmatch(name) for name in names)
                    or len(set(names)) != len(names)):
                request.send_error(400)
                return
            with self.lock:
                if nonce in self.nonces:
                    status = 409
                elif len(self.nonces) >= self.max_nonces:
                    status = 503
                else:
                    status = 204
                    self.nonces[nonce] = {
                        "released": threading.Event(),
                        "released_at": None,
                        "slots": {name: {"arrived": 0, "held": 0, "gone": 0, "done": 0, "refused": 0, "results": []}
                                  for name in names},
                    }
            if status == 204:
                answer(request, 204)
            else:
                request.send_error(status)
        elif entry is None:
            request.send_error(404)
        elif action == "hold" and len(segments) >= 3 and segments[2] in entry["slots"]:
            self.hold(request, entry, entry["slots"][segments[2]])
        elif action == "state" and request.command == "GET" and len(segments) == 2:
            with self.lock:
                body = json.dumps(entry["slots"], sort_keys=True).encode()
            answer(request, 200, body)
        elif action in ("release", "cleanup") and request.command == "POST" and len(segments) == 2:
            self.release(entry)
            if action == "cleanup":
                with self.lock:
                    self.nonces.pop(nonce, None)
            answer(request, 204)
        else:
            request.send_error(404)

    def hold(self, request, entry, slot):
        with self.lock:
            if slot["held"] >= 1:
                refused = 409
            elif self.held >= self.max_held:
                refused = 503
            else:
                refused = None
                slot["arrived"] += 1
                slot["held"] += 1
                self.held += 1
            if refused:
                slot["refused"] += 1
        if refused:
            request.send_error(refused)
            return
        result = "ended without an answer"
        try:
            released = entry["released"]
            deadline = time.monotonic() + self.bound
            watching = True
            while not released.is_set():
                left = deadline - time.monotonic()
                if left <= 0:
                    break
                if not watching:
                    released.wait(left)
                    continue
                readable, _, _ = select.select([request.connection], [], [], min(left, 0.05))
                if readable:
                    watching = False
                    try:
                        gone = request.connection.recv(1, socket.MSG_PEEK) == b""
                    except OSError:
                        gone = True
                    if gone:
                        with self.lock:
                            slot["gone"] += 1
            with self.lock:
                released_at = entry["released_at"]
            status = self.outcome(released_at, deadline)
            try:
                answer(request, status)
                result = f"{status} written"
            except OSError as error:
                result = f"{status} not written: {type(error).__name__}"
        finally:
            with self.lock:
                slot["held"] -= 1
                slot["done"] += 1
                slot["results"].append(result)
                self.held -= 1


def answer(request, status, body=b""):
    request.send_response(status)
    if body:
        request.send_header("Content-Type", "application/json")
    request.send_header("Content-Length", str(len(body)))
    request.end_headers()
    if body:
        request.wfile.write(body)
    request.wfile.flush()


def load(path):
    config = json.loads(Path(path).read_text())
    for route in config["routes"]:
        target = urlsplit(route["upstream"])
        if target.scheme != "http" or target.hostname != "127.0.0.1" or target.path not in {"", "/"}:
            raise ValueError("upstreams must be loopback HTTP origins")
        if not route["prefix"].startswith("/") or target.username or target.query or target.fragment:
            raise ValueError("invalid route")
        route["port"] = target.port or 80
    config["routes"].sort(key=lambda route: -len(route["prefix"]))
    return config


def handler(config, holds=None):
    class Proxy(BaseHTTPRequestHandler):
        timeout = 30

        def exchange(self):
            if self.headers.get("Host") != f"127.0.0.1:{config['port']}":
                self.send_error(403)
                return
            if self.headers.get("Transfer-Encoding"):
                self.send_error(400)
                return
            lengths = self.headers.get_all("Content-Length", [])
            if len(lengths) > 1 or lengths and not lengths[0].isdigit():
                self.send_error(400)
                return
            length = int(lengths[0]) if lengths else 0
            if length > LIMIT:
                self.send_error(413)
                return
            if holds is not None and self.path.startswith(HOLD_PREFIX):
                if length and len(self.rfile.read(length)) != length:
                    self.send_error(400)
                    return
                holds.handle(self)
                return
            route = next((route for route in config["routes"] if self.path.startswith(route["prefix"])), None)
            if route is None:
                self.send_error(404)
                return
            connection = http.client.HTTPConnection("127.0.0.1", route["port"], timeout=30)
            try:
                body = self.rfile.read(length) if length else None
                if body is not None and len(body) != length:
                    self.send_error(400)
                    return
                headers = {name: value for name, value in self.headers.items()
                           if name.lower() not in HOP | {"host", "forwarded", "x-forwarded-for"}}
                headers["Host"] = self.headers["Host"] if route.get("preserve_host") else f"127.0.0.1:{route['port']}"
                connection.request(self.command, self.path, body=body, headers=headers)
                response = connection.getresponse()
                data = response.read(LIMIT + 1)
                if len(data) > LIMIT:
                    self.send_error(502)
                    return
                self.send_response(response.status)
                for name, value in response.getheaders():
                    if name.lower() not in HOP:
                        self.send_header(name, value)
                size = response.getheader("Content-Length") if self.command == "HEAD" else None
                self.send_header("Content-Length", size or str(len(data)))
                self.end_headers()
                if self.command != "HEAD":
                    self.wfile.write(data)
            except (OSError, http.client.HTTPException):
                self.send_error(502)
            finally:
                connection.close()

        do_GET = do_HEAD = do_POST = do_PUT = do_PATCH = do_DELETE = exchange

        def log_message(self, *_):
            pass

    return Proxy


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("config", type=Path)
    parser.add_argument("--test-holds", action="store_true",
                        help="answer the held requests of development checks under /__test/ (off by default)")
    args = parser.parse_args()
    config = load(args.config)
    holds = Holds() if args.test_holds else None
    processes = []
    with Server(("127.0.0.1", config["port"]), handler(config, holds)) as server:
        def stop(*_):
            raise KeyboardInterrupt
        signal.signal(signal.SIGTERM, stop)
        try:
            processes = [subprocess.Popen(command) for command in config["processes"]]
            print(f"Development services: http://127.0.0.1:{config['port']}/", flush=True)
            server.serve_forever()
        except KeyboardInterrupt:
            pass
        finally:
            if holds is not None:
                holds.release_all()
            for process in processes:
                process.terminate()
            for process in processes:
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()


if __name__ == "__main__":
    main()
