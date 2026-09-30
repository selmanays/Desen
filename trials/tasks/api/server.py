#!/usr/bin/env python3
"""The Tasks demo backend and optional static web files on one origin.

This is a developer's ordinary backend fixture, outside the engine and
shell. The design reaches /api/tasks only through its bindings file.
127.0.0.1:8000 serves both the API and --web-root files. Tasks live in
memory; restarting starts an empty list.

GET /api/tasks gives {"data": [task, ...]}; POST {"title": text} gives
201 {"data": task}, 409 for duplicate titles and 422 for unusable titles.
--shape alt gives root-level results and 400 duplicates. --fail-list
returns 500 for GET; --delay-ms N delays API GET/POST only.

Only the listener's loopback Host and its one origin are accepted; missing
Origin is allowed for native HTTP. Other origins get 403, other Hosts 421,
non-JSON POSTs 415. Static GET/HEAD never list folders or leave --web-root.

Run: scripts/trial.sh app [--alt] [--delay-ms N] [--fail-list]
Test without sockets: python3 -B -m unittest discover -s trials/tasks/api
"""

import argparse
import datetime
import json
import mimetypes
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path as FilePath
from socketserver import TCPServer
from urllib.parse import unquote, urlsplit

HOST = "127.0.0.1"
PORT = 8000
PATH = "/api/tasks"
MAX_TITLE = 120
MAX_BODY = 64 * 1024


class Options:
    """What the flags ask for."""

    def __init__(self, delay_ms=0, fail_list=False, shape="default", web_root=None):
        self.delay_ms = delay_ms
        self.fail_list = fail_list
        self.shape = shape
        self.web_root = web_root


def parse_args(argv):
    parser = argparse.ArgumentParser(description="The Tasks trial at http://127.0.0.1:8000/.")
    parser.add_argument("--delay-ms", type=int, default=0, metavar="N", help="answer GET and POST after N ms")
    parser.add_argument("--fail-list", action="store_true", help="answer GET with 500")
    parser.add_argument("--shape", choices=("default", "alt"), default="default", help="alt: root-level list, 400 for a duplicate")
    parser.add_argument("--web-root", type=FilePath, help="also serve these prepared web files")
    args = parser.parse_args(argv)
    if args.delay_ms < 0:
        parser.error("--delay-ms must not be negative")
    if args.web_root is not None:
        args.web_root = args.web_root.resolve()
        if not args.web_root.is_dir():
            parser.error("--web-root must be a directory")
    return Options(delay_ms=args.delay_ms, fail_list=args.fail_list, shape=args.shape, web_root=args.web_root)


class Store:
    """The tasks, in the order they were added."""

    def __init__(self):
        self.lock = threading.Lock()
        self.tasks = []
        self.next_id = 1

    def list(self):
        with self.lock:
            return [dict(task) for task in self.tasks]

    def add(self, title):
        """The new task, or None when the title is already on the list."""
        key = title.casefold()
        with self.lock:
            if any(task["title"].casefold() == key for task in self.tasks):
                return None
            now = datetime.datetime.now(datetime.timezone.utc)
            task = {
                "id": str(self.next_id),
                "title": title,
                "created_at": now.isoformat(timespec="milliseconds").replace("+00:00", "Z"),
            }
            self.next_id += 1
            self.tasks.append(task)
            return dict(task)


def is_json(content_type):
    """Whether a Content-Type header names application/json, with any parameters."""
    if content_type is None:
        return False
    return content_type.split(";", 1)[0].strip().lower() == "application/json"


def title_of(body):
    """The trimmed title of a POST body, or an error message."""
    try:
        value = json.loads(body.decode("utf-8"))
    except (UnicodeDecodeError, ValueError):
        return None, "The body is not JSON."
    if not isinstance(value, dict) or not isinstance(value.get("title"), str):
        return None, "The body needs a text title."
    title = value["title"].strip()
    if not title:
        return None, "The title is empty."
    if len(title) > MAX_TITLE:
        return None, f"The title is longer than {MAX_TITLE} characters."
    return title, None


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version = "TasksTrialAPI/1"
    # Set on the class by make_server.
    options = Options()
    store = None
    quiet = False

    def log_message(self, format, *args):
        if not self.quiet:
            super().log_message(format, *args)

    def cors_headers(self):
        origin = self.headers.get("Origin")
        if origin == self.own_origin():
            self.send_header("Access-Control-Allow-Origin", origin)
        self.send_header("Vary", "Origin")

    def send_json(self, status, value):
        self.write_json(status, value, no_store=True, ensure_ascii=False)

    def send_error_json(self, status, message, extra_headers=()):
        self.write_json(status, {"message": message}, extra_headers)

    def write_json(self, status, value, extra_headers=(), no_store=False, ensure_ascii=True):
        body = json.dumps(value, ensure_ascii=ensure_ascii).encode("utf-8")
        self.send_response(status)
        self.cors_headers()
        for name, value in extra_headers:
            self.send_header(name, value)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        if no_store:
            self.send_header("Cache-Control", "no-store")
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def delay(self):
        if self.options.delay_ms > 0:
            time.sleep(self.options.delay_ms / 1000)

    def refuse(self, status, message, extra_headers=()):
        """Answers an error and closes the connection: an unread body would
        be taken for the next request."""
        self.close_connection = True
        self.send_error_json(status, message, [("Connection", "close"), *extra_headers])

    def own_origin(self):
        return f"http://{HOST}:{self.server.server_address[1]}"

    def authorized(self):
        """Check Host and Origin before serving API or static bytes."""
        host = f"{HOST}:{self.server.server_address[1]}"
        if self.headers.get_all("Host") != [host]:
            self.refuse(421, f"This API answers only as {host}.")
            return False
        origin = self.headers.get_all("Origin")
        if origin is not None and (len(origin) != 1 or origin[0] != self.own_origin()):
            self.refuse(403, "This origin may not use the API.")
            return False
        return True

    def routed(self):
        if not self.authorized():
            return False
        if urlsplit(self.path).path != PATH:
            self.refuse(404, "Not found.")
            return False
        return True

    def read_body(self):
        """The request body, or None after answering a bad length."""
        try:
            length = int(self.headers.get("Content-Length", "0"))
        except ValueError:
            length = -1
        if length < 0:
            self.refuse(400, "The Content-Length is not a number.")
            return None
        if length > MAX_BODY:
            self.refuse(413, "The body is too large.")
            return None
        return self.rfile.read(length)

    def do_OPTIONS(self):
        if not self.routed():
            return
        self.send_response(204)
        self.cors_headers()
        self.send_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
        self.send_header("Access-Control-Allow-Headers", "Content-Type")
        self.send_header("Access-Control-Max-Age", "600")
        self.send_header("Content-Length", "0")
        self.end_headers()

    def do_GET(self):
        if not self.authorized():
            return
        if urlsplit(self.path).path != PATH:
            self.serve_static()
            return
        self.delay()
        if self.options.fail_list:
            self.send_error_json(500, "The list is unavailable.")
            return
        tasks = self.store.list()
        self.send_json(200, tasks if self.options.shape == "alt" else {"data": tasks})

    def do_HEAD(self):
        if not self.authorized():
            return
        self.serve_static(head=True)

    def serve_static(self, head=False):
        root = self.options.web_root
        if root is None:
            self.refuse(404, "Not found.")
            return
        try:
            root = FilePath(root).resolve(strict=True)
            path = unquote(urlsplit(self.path).path, errors="strict")
            parts = path.lstrip("/").split("/") if path != "/" else ["index.html"]
            if any(not part or part.startswith(".") or "\\" in part or "\0" in part for part in parts):
                raise ValueError("invalid path")
            file = root.joinpath(*parts).resolve(strict=True)
            if not file.is_relative_to(root) or not file.is_file():
                raise ValueError("outside the web root or not a file")
            body = file.read_bytes()
        except (OSError, UnicodeError, ValueError):
            self.refuse(404, "Not found.")
            return
        mime = mimetypes.guess_type(file.name)[0] or "application/octet-stream"
        self.send_response(200)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        if not head:
            self.wfile.write(body)

    def do_POST(self):
        if not self.routed():
            return
        if not is_json(self.headers.get("Content-Type")):
            self.refuse(415, "The body must be application/json.")
            return
        body = self.read_body()
        if body is None:
            return
        self.delay()
        title, problem = title_of(body)
        if problem:
            self.send_error_json(422, problem)
            return
        task = self.store.add(title)
        if task is None:
            status = 400 if self.options.shape == "alt" else 409
            self.send_error_json(status, "A task with this title already exists.")
            return
        self.send_json(201, task if self.options.shape == "alt" else {"data": task})

    def refuse_method(self):
        if not self.routed():
            return
        self.refuse(405, "Only GET and POST.", [("Allow", "GET, POST, OPTIONS")])

    do_PUT = refuse_method
    do_PATCH = refuse_method
    do_DELETE = refuse_method


class LoopbackHTTPServer(ThreadingHTTPServer):
    """Use the bound address directly; this local fixture has no DNS name."""

    def server_bind(self):
        TCPServer.server_bind(self)
        self.server_name, self.server_port = self.server_address[:2]


def make_server(options, port=PORT, quiet=False):
    """A server on 127.0.0.1:port with an empty store; port 0 picks a free one."""
    handler = type("TasksHandler", (Handler,), {"options": options, "store": Store(), "quiet": quiet})
    server = LoopbackHTTPServer((HOST, port), handler)
    server.daemon_threads = True
    return server


def main(argv):
    options = parse_args(argv)
    try:
        server = make_server(options)
    except OSError as error:
        print(f"tasks trial cannot listen on {HOST}:{PORT}: {error}", file=sys.stderr)
        return 1
    host, port = server.server_address[:2]
    notes = [f"shape {options.shape}"]
    if options.delay_ms:
        notes.append(f"delay {options.delay_ms} ms")
    if options.fail_list:
        notes.append("GET fails with 500")
    print(f"tasks trial at http://{host}:{port}/; API {PATH} ({', '.join(notes)})", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
