#!/usr/bin/env python3
"""Run bounded loopback services behind one development origin."""

import argparse
import http.client
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import signal
import subprocess
import threading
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


def handler(config):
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
    args = parser.parse_args()
    config = load(args.config)
    processes = []
    with Server(("127.0.0.1", config["port"]), handler(config)) as server:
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
