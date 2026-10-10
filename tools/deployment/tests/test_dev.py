import importlib.util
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


if __name__ == "__main__":
    unittest.main()
