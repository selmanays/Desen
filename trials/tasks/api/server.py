#!/usr/bin/env python3
"""The Tasks trial's local API (docs/mvp-2.md), standard library only.

It stands for the developer's backend: the design never sees it, and
trials/tasks/bindings.json maps the contract onto it. It listens on
127.0.0.1:8787 only and keeps its tasks in memory, so a restart starts
empty.

    GET  /api/tasks   200 {"data": [task, ...]}
    POST /api/tasks   {"title": text} -> 201 {"data": task}
                      409 for a title already on the list (trimmed,
                      case-insensitive), 422 for an empty or overlong
                      title or a body that is not {"title": text}

A task is {"id": text, "title": text, "created_at": RFC 3339 text}; ids
are sequential. Errors carry {"message": text}.

Flags:
    --delay-ms N   answer every GET and POST after N ms (loading, Adding...)
    --fail-list    answer GET with 500
    --shape alt    the swap test's backend (bindings-alt.json): a root-level
                   list and task, and 400 for a duplicate

CORS allows exactly http://127.0.0.1:8001 (the app) and
http://127.0.0.1:8003 (the designer's app), never with credentials;
OPTIONS answers 204. No other page may use the API, so a live run's list
holds only what the trial added:
    421  a Host other than the API's own 127.0.0.1:8787 (a DNS-rebound name)
    403  an Origin other than those two; a request without one (curl, the
         self-test) is answered
    415  a POST whose Content-Type is not application/json, as a form or a
         plain-text request would send it without a preflight
Refusals close the connection, since an unread body would be taken for
the next request.

Run: python3 trials/tasks/api/server.py [--delay-ms N] [--fail-list] [--shape alt]
Test: python3 -B -m unittest discover -s trials/tasks/api
"""

import argparse
import datetime
import json
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit

HOST = "127.0.0.1"
PORT = 8787
PATH = "/api/tasks"
ALLOWED_ORIGINS = ("http://127.0.0.1:8001", "http://127.0.0.1:8003")
MAX_TITLE = 120
MAX_BODY = 64 * 1024


class Options:
    """What the flags ask for."""

    def __init__(self, delay_ms=0, fail_list=False, shape="default"):
        self.delay_ms = delay_ms
        self.fail_list = fail_list
        self.shape = shape


def parse_args(argv):
    parser = argparse.ArgumentParser(description="The Tasks trial's local API on http://127.0.0.1:8787/api.")
    parser.add_argument("--delay-ms", type=int, default=0, metavar="N", help="answer GET and POST after N ms")
    parser.add_argument("--fail-list", action="store_true", help="answer GET with 500")
    parser.add_argument("--shape", choices=("default", "alt"), default="default", help="alt: root-level list, 400 for a duplicate")
    args = parser.parse_args(argv)
    if args.delay_ms < 0:
        parser.error("--delay-ms must not be negative")
    return Options(delay_ms=args.delay_ms, fail_list=args.fail_list, shape=args.shape)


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
        if origin in ALLOWED_ORIGINS:
            self.send_header("Access-Control-Allow-Origin", origin)
        self.send_header("Vary", "Origin")

    def send_json(self, status, value):
        body = json.dumps(value, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.cors_headers()
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def send_error_json(self, status, message, extra_headers=()):
        body = json.dumps({"message": message}).encode("utf-8")
        self.send_response(status)
        self.cors_headers()
        for name, value in extra_headers:
            self.send_header(name, value)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def delay(self):
        if self.options.delay_ms > 0:
            time.sleep(self.options.delay_ms / 1000)

    def refuse(self, status, message, extra_headers=()):
        """Answers an error and closes the connection: an unread body would
        be taken for the next request."""
        self.send_error_json(status, message, [("Connection", "close"), *extra_headers])

    def routed(self):
        """Whether the request may be answered and is for the tasks
        resource; refuses it if not."""
        host = f"{HOST}:{self.server.server_address[1]}"
        if self.headers.get_all("Host") != [host]:
            self.refuse(421, f"This API answers only as {host}.")
            return False
        origin = self.headers.get_all("Origin")
        if origin is not None and (len(origin) != 1 or origin[0] not in ALLOWED_ORIGINS):
            self.refuse(403, "This origin may not use the API.")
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
        if not self.routed():
            return
        self.delay()
        if self.options.fail_list:
            self.send_error_json(500, "The list is unavailable.")
            return
        tasks = self.store.list()
        self.send_json(200, tasks if self.options.shape == "alt" else {"data": tasks})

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


def make_server(options, port=PORT, quiet=False):
    """A server on 127.0.0.1:port with an empty store; port 0 picks a free one."""
    handler = type("TasksHandler", (Handler,), {"options": options, "store": Store(), "quiet": quiet})
    server = ThreadingHTTPServer((HOST, port), handler)
    server.daemon_threads = True
    return server


def main(argv):
    options = parse_args(argv)
    server = make_server(options)
    host, port = server.server_address[:2]
    notes = [f"shape {options.shape}"]
    if options.delay_ms:
        notes.append(f"delay {options.delay_ms} ms")
    if options.fail_list:
        notes.append("GET fails with 500")
    print(f"tasks API at http://{host}:{port}{PATH} ({', '.join(notes)})", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
