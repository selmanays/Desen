import importlib.util
import json
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import http.client
import socket
from pathlib import Path
import threading
import unittest

spec = importlib.util.spec_from_file_location("dev", Path(__file__).parents[1] / "dev.py")
dev = importlib.util.module_from_spec(spec)
spec.loader.exec_module(dev)


class ProxyTests(unittest.TestCase):
    def setUp(self):
        self.seen = []
        seen = self.seen

        class Upstream(BaseHTTPRequestHandler):
            def do_POST(self):
                seen.append(dict(self.headers))
                body = self.rfile.read(int(self.headers["Content-Length"]))
                self.send_response(200)
                self.send_header("Set-Cookie", "test=session; HttpOnly")
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *_):
                pass

        self.upstream = ThreadingHTTPServer(("127.0.0.1", 0), Upstream)
        config = {"port": 0, "routes": [{"prefix": "/", "port": self.upstream.server_port, "preserve_host": True}]}
        self.proxy = dev.Server(("127.0.0.1", 0), dev.handler(config))
        config["port"] = self.proxy.server_port
        self.threads = [threading.Thread(target=s.serve_forever) for s in [self.upstream, self.proxy]]
        for thread in self.threads:
            thread.start()

    def tearDown(self):
        for server in [self.proxy, self.upstream]:
            server.shutdown()
            server.server_close()
        for thread in self.threads:
            thread.join()

    def request(self, headers):
        connection = http.client.HTTPConnection("127.0.0.1", self.proxy.server_port)
        connection.request("POST", "/", body=b"{\"test\":true}", headers=headers)
        response = connection.getresponse()
        result = response.status, response.getheaders(), response.read()
        connection.close()
        return result

    def test_auth_host_origin_and_cookie_are_preserved_without_forwarded_trust(self):
        host = f"127.0.0.1:{self.proxy.server_port}"
        status, headers, body = self.request({"Host": host, "Origin": f"http://{host}", "Cookie": "test=session",
                                             "Forwarded": "for=untrusted", "X-Forwarded-For": "untrusted"})
        self.assertEqual(status, 200)
        self.assertEqual(body, b"{\"test\":true}")
        self.assertIn(("Set-Cookie", "test=session; HttpOnly"), headers)
        self.assertEqual(self.seen[0]["Host"], host)
        self.assertEqual(self.seen[0]["Origin"], f"http://{host}")
        self.assertEqual(self.seen[0]["Cookie"], "test=session")
        self.assertNotIn("Forwarded", self.seen[0])
        self.assertNotIn("X-Forwarded-For", self.seen[0])

    def test_unexpected_host_is_rejected_before_forwarding(self):
        self.assertEqual(self.request({"Host": "attacker.test"})[0], 403)
        self.assertEqual(self.seen, [])

    def test_oversized_request_is_rejected_before_reading(self):
        self.assertEqual(self.request({"Content-Length": str(dev.LIMIT + 1)})[0], 413)
        self.assertEqual(self.seen, [])

    def test_timeout_is_applied_before_reading_request_headers(self):
        started = threading.Event()
        seen = []
        base = self.proxy.RequestHandlerClass

        class Probe(base):
            def handle(self):
                seen.append(self.connection.gettimeout())
                started.set()

        self.proxy.RequestHandlerClass = Probe
        with socket.create_connection(self.proxy.server_address):
            self.assertTrue(started.wait(2))
        self.assertEqual(seen, [30])



class HoldTests(unittest.TestCase):
    """The held requests of development checks: only with `--test-holds`."""

    NONCE = "0123456789abcdef0123456789abcdef"

    def setUp(self):
        self.seen = []
        seen = self.seen

        class Upstream(BaseHTTPRequestHandler):
            def do_GET(self):
                seen.append(self.path)
                self.send_response(200)
                self.send_header("Content-Length", "2")
                self.end_headers()
                self.wfile.write(b"ok")

            def log_message(self, *_):
                pass

        self.upstream = ThreadingHTTPServer(("127.0.0.1", 0), Upstream)
        self.holds = dev.Holds(bound=1.0)
        self.servers = [self.upstream]
        self.proxy = self.start_proxy(self.holds)
        self.plain = self.start_proxy(None)

    def start_proxy(self, holds):
        config = {"port": 0, "routes": [{"prefix": "/app/", "port": self.upstream.server_port}]}
        proxy = dev.Server(("127.0.0.1", 0), dev.handler(config, holds))
        config["port"] = proxy.server_port
        self.servers.append(proxy)
        return proxy

    def run_servers(self):
        self.threads = [threading.Thread(target=s.serve_forever) for s in self.servers]
        for thread in self.threads:
            thread.start()

    def tearDown(self):
        self.holds.release_all()
        for server in self.servers:
            server.shutdown()
            server.server_close()
        for thread in self.threads:
            thread.join()

    def call(self, method, path, proxy=None, host=None):
        proxy = proxy or self.proxy
        connection = http.client.HTTPConnection("127.0.0.1", proxy.server_port, timeout=10)
        connection.request(method, path, headers={"Host": host or f"127.0.0.1:{proxy.server_port}"})
        response = connection.getresponse()
        result = response.status, response.read()
        connection.close()
        return result

    def state(self):
        status, body = self.call("GET", f"/__test/state/{self.NONCE}")
        self.assertEqual(status, 200)
        return json.loads(body)

    def until(self, check):
        deadline = time.monotonic() + 5
        while not check():
            self.assertLess(time.monotonic(), deadline, "the state never came")
            threading.Event().wait(0.01)

    def held(self, slot="read"):
        """A held request in a thread; its status when it ends."""
        result = {}

        def run():
            result["status"] = self.call("GET", f"/__test/hold/{self.NONCE}/{slot}/app/v1/current-user")[0]

        thread = threading.Thread(target=run)
        thread.start()
        return thread, result

    def test_off_by_default_and_real_routes_unchanged(self):
        self.run_servers()
        self.assertEqual(self.call("POST", f"/__test/arm/{self.NONCE}?slots=read", self.plain)[0], 404)
        self.assertEqual(self.call("GET", "/app/v1/current-user")[0], 200)
        self.assertEqual(self.seen, ["/app/v1/current-user"])

    def test_a_held_request_waits_for_its_release(self):
        self.run_servers()
        self.assertEqual(self.call("POST", f"/__test/arm/{self.NONCE}?slots=read,lookup")[0], 204)
        thread, result = self.held()
        self.until(lambda: self.state()["read"]["held"] == 1)
        self.assertEqual(self.state()["read"],
                         {"arrived": 1, "held": 1, "gone": 0, "done": 0, "refused": 0, "results": []})
        self.assertEqual(self.state()["lookup"]["arrived"], 0)
        self.assertEqual(self.call("POST", f"/__test/release/{self.NONCE}")[0], 204)
        thread.join(5)
        self.assertEqual(result["status"], 204)
        self.assertEqual(self.state()["read"],
                         {"arrived": 1, "held": 0, "gone": 0, "done": 1, "refused": 0, "results": ["204 written"]})
        self.assertEqual(self.seen, [], "nothing is passed on")

    def test_unknown_stale_and_malformed_nonces_are_not_found(self):
        self.run_servers()
        other = "f" * 32
        self.assertEqual(self.call("GET", f"/__test/state/{other}")[0], 404)
        self.assertEqual(self.call("GET", f"/__test/hold/{other}/read/x")[0], 404)
        self.assertEqual(self.call("POST", "/__test/arm/not-a-nonce?slots=read")[0], 404)
        self.assertEqual(self.call("POST", f"/__test/arm/{self.NONCE}?slots=read")[0], 204)
        self.assertEqual(self.call("POST", f"/__test/arm/{self.NONCE}?slots=read")[0], 409)
        self.assertEqual(self.call("GET", f"/__test/hold/{self.NONCE}/other/x")[0], 404)
        self.assertEqual(self.call("POST", f"/__test/cleanup/{self.NONCE}")[0], 204)
        self.assertEqual(self.call("GET", f"/__test/state/{self.NONCE}")[0], 404)

    def test_admission_is_bounded_so_control_requests_find_room(self):
        self.run_servers()
        self.assertEqual(self.call("POST", f"/__test/arm/{self.NONCE}?slots=a,b,c")[0], 400, "two slots at most")
        self.assertEqual(self.call("POST", f"/__test/arm/{self.NONCE}?slots=read,lookup")[0], 204)
        thread, result = self.held()
        self.until(lambda: self.state()["read"]["held"] == 1)
        self.assertEqual(self.call("GET", f"/__test/hold/{self.NONCE}/read/again")[0], 409, "one per slot")
        self.assertEqual(self.state()["read"]["refused"], 1)
        others = [f"{i:032x}" for i in range(1, 4)]
        for other in others:
            self.assertEqual(self.call("POST", f"/__test/arm/{other}?slots=read")[0], 204)
        self.assertEqual(self.call("POST", f"/__test/arm/{'e' * 32}?slots=read")[0], 503, "four armed nonces at most")
        self.holds.max_held = 1
        self.assertEqual(self.call("GET", f"/__test/hold/{others[0]}/read/x")[0], 503, "the held total is bounded")
        self.call("POST", f"/__test/release/{self.NONCE}")
        thread.join(5)
        self.assertEqual(result["status"], 204)
        self.assertEqual(self.holds.held, 0, "every end gives its place back")
        for other in others:
            self.assertEqual(self.call("POST", f"/__test/cleanup/{other}")[0], 204)
        self.assertEqual(self.call("POST", f"/__test/arm/{'e' * 32}?slots=read")[0], 204, "a cleanup frees an armed place")

    def test_the_host_check_comes_first(self):
        self.run_servers()
        self.assertEqual(self.call("POST", f"/__test/arm/{self.NONCE}?slots=read", host="attacker.test")[0], 403)
        self.assertEqual(self.call("GET", f"/__test/state/{self.NONCE}")[0], 404)

    def test_a_hold_never_released_ends_at_its_bound(self):
        self.run_servers()
        self.call("POST", f"/__test/arm/{self.NONCE}?slots=read")
        thread, result = self.held()
        thread.join(5)
        self.assertEqual(result["status"], 504)
        self.assertEqual(self.state()["read"]["results"], ["504 written"])

    def test_a_release_after_the_bound_does_not_turn_a_timeout_into_a_release(self):
        self.assertEqual(dev.Holds.outcome(None, 10.0), 504)
        self.assertEqual(dev.Holds.outcome(10.5, 10.0), 504)
        self.assertEqual(dev.Holds.outcome(9.5, 10.0), 204)
        self.run_servers()
        self.call("POST", f"/__test/arm/{self.NONCE}?slots=read")
        thread, result = self.held()
        thread.join(5)
        self.assertEqual(self.call("POST", f"/__test/release/{self.NONCE}")[0], 204)
        self.assertEqual(result["status"], 504)
        self.assertEqual(self.state()["read"]["results"], ["504 written"])

    def test_a_client_that_goes_away_is_seen_and_its_hold_still_ends_at_the_release(self):
        self.run_servers()
        self.call("POST", f"/__test/arm/{self.NONCE}?slots=read")
        connection = socket.create_connection(("127.0.0.1", self.proxy.server_port))
        connection.sendall(f"GET /__test/hold/{self.NONCE}/read/x HTTP/1.1\r\nHost: 127.0.0.1:{self.proxy.server_port}\r\n\r\n".encode())
        self.until(lambda: self.state()["read"]["held"] == 1)
        connection.close()
        self.until(lambda: self.state()["read"]["gone"] == 1)
        self.call("POST", f"/__test/release/{self.NONCE}")
        self.until(lambda: self.state()["read"]["done"] == 1)

    def test_stopping_the_server_releases_every_hold(self):
        self.run_servers()
        self.call("POST", f"/__test/arm/{self.NONCE}?slots=read")
        thread, result = self.held()
        self.until(lambda: self.state()["read"]["held"] == 1)
        self.holds.release_all()
        thread.join(5)
        self.assertEqual(result["status"], 204)


if __name__ == "__main__":
    unittest.main()
