"""Real HTTP handler tests using in-memory request/response bytes, no sockets.

Run: python3 -B -m unittest discover -s trials/tasks/api
"""

import http.client
import io
import json
import os
import sys
import time
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import server  # noqa: E402

APP = "http://127.0.0.1:8000"
OTHER_ORIGINS = [
    "http://127.0.0.1:8001",
    "http://127.0.0.1:8003",
    "http://127.0.0.1:8002",
    "http://localhost:8001",
    "https://127.0.0.1:8001",
    "http://example.com",
    "null",
]


class Wire:
    """Only the stream methods used by BaseHTTPRequestHandler, without a socket."""

    def __init__(self, request):
        self.input = io.BytesIO(request)
        self.output = io.BytesIO()

    def makefile(self, *_args):
        return self.input

    def sendall(self, data):
        self.output.write(data)


class Running:
    """The real Handler dispatch and HTTP parser over one in-memory request."""

    def __init__(self, options):
        self.server = SimpleNamespace(server_address=(server.HOST, server.PORT))
        self.handler = type("TestHandler", (server.Handler,), {
            "options": options, "store": server.Store(), "quiet": True,
        })

    def close(self):
        pass

    def request(self, method, path=server.PATH, body=None, headers=None, content_type="application/json", raw=False, wire_bytes=False):
        """Actual HTTP bytes in; status, headers and JSON or raw bytes out."""
        data = None if body is None else (body if isinstance(body, bytes) else json.dumps(body).encode())
        pairs = list(headers.items() if isinstance(headers, dict) else headers or [])
        names = {name.lower() for name, _ in pairs}
        if "host" not in names:
            pairs.append(("Host", f"{server.HOST}:{server.PORT}"))
        if data is not None:
            if content_type is not None and "content-type" not in names:
                pairs.append(("Content-Type", content_type))
            pairs.append(("Content-Length", str(len(data))))
        head = f"{method} {path} HTTP/1.1\r\n" + "".join(
            f"{name}: {value}\r\n" for name, value in pairs if value is not None
        ) + "Connection: close\r\n\r\n"
        wire = Wire(head.encode() + (data or b""))
        self.handler(wire, (server.HOST, 1), self.server)
        if wire_bytes:
            return wire.output.getvalue()
        response = http.client.HTTPResponse(Wire(wire.output.getvalue()), method=method)
        response.begin()
        answer = response.read()
        parsed = answer if raw else json.loads(answer) if answer else None
        return response.status, response.headers, parsed

    def titles(self):
        return [task["title"] for task in self.request("GET")[2]["data"]]


class ServerTest(unittest.TestCase):
    def start(self, **options):
        running = Running(server.Options(**options))
        self.addCleanup(running.close)
        return running

    def test_binds_the_loopback_interface_only(self):
        with patch.object(server, "LoopbackHTTPServer") as listener:
            server.make_server(server.Options())
        listener.assert_called_once()
        address, handler = listener.call_args.args
        self.assertEqual(address, ("127.0.0.1", 8000))
        self.assertTrue(issubclass(handler, server.Handler))
        self.assertEqual(server.HOST, "127.0.0.1")
        self.assertEqual(server.PORT, 8000)

    def test_listener_startup_does_not_need_reverse_dns(self):
        with patch("socket.socket") as create, patch("socket.getfqdn", return_value=server.HOST) as resolve:
            create.return_value.getsockname.return_value = (server.HOST, server.PORT)
            listener = server.make_server(server.Options())
            try:
                self.assertEqual(listener.server_address, (server.HOST, server.PORT))
                self.assertEqual((listener.server_name, listener.server_port), (server.HOST, server.PORT))
                create.return_value.bind.assert_called_once_with((server.HOST, server.PORT))
                create.return_value.listen.assert_called_once()
            finally:
                listener.server_close()
        resolve.assert_not_called()

    def test_the_list_starts_empty_and_is_wrapped_in_data(self):
        status, headers, body = self.start().request("GET")
        self.assertEqual((status, body), (200, {"data": []}))
        self.assertTrue(headers["Content-Type"].startswith("application/json"))

    def test_posts_add_tasks_with_sequential_ids(self):
        api = self.start()
        status, _, created = api.request("POST", body={"title": "  Buy milk "})
        self.assertEqual(status, 201)
        task = created["data"]
        self.assertEqual((task["id"], task["title"]), ("1", "Buy milk"))
        self.assertRegex(task["created_at"], r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$")
        status, _, created = api.request("POST", body={"title": "Call the bank"})
        self.assertEqual((status, created["data"]["id"]), (201, "2"))
        status, _, listed = api.request("GET")
        self.assertEqual(status, 200)
        self.assertEqual([(t["id"], t["title"]) for t in listed["data"]], [("1", "Buy milk"), ("2", "Call the bank")])

    def test_a_duplicate_title_gets_409(self):
        api = self.start()
        api.request("POST", body={"title": "Buy milk"})
        for title in ["Buy milk", " buy MILK  "]:
            status, _, body = api.request("POST", body={"title": title})
            self.assertEqual(status, 409, title)
            self.assertEqual(body, {"message": "A task with this title already exists."})
        self.assertEqual(len(api.request("GET")[2]["data"]), 1)

    def test_an_unusable_title_gets_422(self):
        api = self.start()
        for body in [{"title": ""}, {"title": "   "}, {"title": "x" * 121}, {}, {"title": 5}, [], b"not json", b""]:
            status, _, answer = api.request("POST", body=body)
            self.assertEqual(status, 422, body)
            self.assertIsInstance(answer["message"], str)
        self.assertEqual(api.request("POST", body={"title": "x" * 120})[0], 201)

    def test_other_paths_and_methods_are_refused(self):
        api = self.start()
        self.assertEqual(api.request("GET", "/api/task")[0], 404)
        self.assertEqual(api.request("GET", "/")[0], 404)
        status, headers, _ = api.request("DELETE")
        self.assertEqual(status, 405)
        self.assertEqual(headers["Allow"], "GET, POST, OPTIONS")
        self.assertEqual(api.request("PUT", body={"title": "a"})[0], 405)

    def test_an_oversized_body_gets_413(self):
        status, _, _ = self.start().request("POST", body=b"x" * (server.MAX_BODY + 1))
        self.assertEqual(status, 413)

    def test_fail_list_answers_the_list_with_500_only(self):
        api = self.start(fail_list=True)
        status, _, body = api.request("GET")
        self.assertEqual(status, 500)
        self.assertIsInstance(body["message"], str)
        self.assertEqual(api.request("POST", body={"title": "Buy milk"})[0], 201)

    def test_delay_holds_every_answer(self):
        api = self.start(delay_ms=250)
        for method, body in [("GET", None), ("POST", {"title": "Buy milk"})]:
            started = time.monotonic()
            api.request(method, body=body)
            self.assertGreaterEqual(time.monotonic() - started, 0.25, method)
        started = time.monotonic()
        self.assertEqual(api.request("OPTIONS", headers={"Origin": APP})[0], 204)
        self.assertLess(time.monotonic() - started, 0.25, "a preflight is not held")

    def test_the_alt_shape_has_a_root_level_list_and_400_for_a_duplicate(self):
        api = self.start(shape="alt")
        status, _, listed = api.request("GET")
        self.assertEqual((status, listed), (200, []))
        status, _, task = api.request("POST", body={"title": "Buy milk"})
        self.assertEqual((status, task["id"], task["title"]), (201, "1", "Buy milk"))
        status, _, listed = api.request("GET")
        self.assertEqual((status, [t["title"] for t in listed]), (200, ["Buy milk"]))
        status, _, body = api.request("POST", body={"title": "buy milk"})
        self.assertEqual((status, body), (400, {"message": "A task with this title already exists."}))
        self.assertEqual(api.request("POST", body={"title": ""})[0], 422)

    def test_cors_allows_exactly_the_app_origins_without_credentials(self):
        api = self.start()
        for origin in [APP]:
            for method, body in [("GET", None), ("POST", {"title": origin})]:
                _, headers, _ = api.request(method, body=body, headers={"Origin": origin})
                self.assertEqual(headers["Access-Control-Allow-Origin"], origin)
                self.assertEqual(headers["Vary"], "Origin")
                self.assertIsNone(headers["Access-Control-Allow-Credentials"])
        _, headers, _ = api.request("GET")
        self.assertIsNone(headers["Access-Control-Allow-Origin"])

    def test_any_other_origin_gets_403_and_adds_nothing(self):
        api = self.start()
        for origin in OTHER_ORIGINS:
            for method, body in [("GET", None), ("POST", {"title": origin}), ("OPTIONS", None)]:
                status, headers, answer = api.request(method, body=body, headers={"Origin": origin})
                self.assertEqual(status, 403, (origin, method))
                self.assertIsNone(headers["Access-Control-Allow-Origin"], origin)
                self.assertEqual(headers["Connection"], "close")
                self.assertEqual(answer, {"message": "This origin may not use the API."})
            # A form or a plain-text POST skips the preflight; it is refused too.
            for content_type in ["text/plain", "application/x-www-form-urlencoded"]:
                status, _, _ = api.request("POST", body=b"title=x", headers={"Origin": origin}, content_type=content_type)
                self.assertEqual(status, 403, (origin, content_type))
        status, _, _ = api.request("GET", headers=[("Origin", APP), ("Origin", "http://example.com")])
        self.assertEqual(status, 403, "two origins")
        self.assertEqual(api.titles(), [])

    def test_a_post_that_is_not_json_gets_415(self):
        api = self.start()
        refused = ["text/plain", "text/plain; charset=utf-8", "application/x-www-form-urlencoded",
                   "multipart/form-data; boundary=x", "application/jsonx", "text/json", None]
        for content_type in refused:
            for headers in [{}, {"Origin": APP}]:
                status, _, answer = api.request("POST", body={"title": "Buy milk"}, headers=headers, content_type=content_type)
                self.assertEqual(status, 415, content_type)
                self.assertEqual(answer, {"message": "The body must be application/json."})
        self.assertEqual(api.titles(), [])
        for title, content_type in [("a", "application/json; charset=utf-8"), ("b", "Application/JSON"), ("c", " application/json ;")]:
            self.assertEqual(api.request("POST", body={"title": title}, content_type=content_type)[0], 201, content_type)
        self.assertEqual(api.titles(), ["a", "b", "c"])

    def test_a_host_other_than_the_apis_own_gets_421(self):
        api = self.start()
        port = api.server.server_address[1]
        other_port = 8001 if port != 8001 else 8002
        hosts = [f"localhost:{port}", f"127.0.0.1:{other_port}", "127.0.0.1", f"[::1]:{port}", f"attacker.example:{port}", "", None]
        for host in hosts:
            for method, body in [("GET", None), ("POST", {"title": str(host)}), ("OPTIONS", None)]:
                status, headers, _ = api.request(method, body=body, headers={"Host": host, "Origin": APP})
                self.assertEqual(status, 421, (host, method))
                self.assertEqual(headers["Connection"], "close")
        status, _, _ = api.request("GET", headers=[("Host", f"127.0.0.1:{port}"), ("Host", f"127.0.0.1:{port}")])
        self.assertEqual(status, 421, "two hosts")
        self.assertEqual(api.request("GET", headers={"Host": f"127.0.0.1:{port}"})[0], 200)
        self.assertEqual(api.titles(), [])

    def test_a_preflight_answers_204(self):
        api = self.start()
        request = {"Origin": APP, "Access-Control-Request-Method": "POST", "Access-Control-Request-Headers": "content-type"}
        status, headers, body = api.request("OPTIONS", headers=request)
        self.assertEqual((status, body), (204, None))
        self.assertEqual(headers["Access-Control-Allow-Origin"], APP)
        self.assertEqual(headers["Access-Control-Allow-Methods"], "GET, POST, OPTIONS")
        self.assertEqual(headers["Access-Control-Allow-Headers"], "Content-Type")
        self.assertIsNone(headers["Access-Control-Allow-Credentials"])
        status, headers, _ = api.request("OPTIONS", headers={"Origin": "http://127.0.0.1:8001"})
        self.assertEqual(status, 403)
        self.assertIsNone(headers["Access-Control-Allow-Origin"])
        self.assertEqual(api.request("OPTIONS", "/api/other", headers={"Origin": APP})[0], 404)

    def test_flags(self):
        options = server.parse_args([])
        self.assertEqual((options.delay_ms, options.fail_list, options.shape), (0, False, "default"))
        options = server.parse_args(["--delay-ms", "800", "--fail-list", "--shape", "alt"])
        self.assertEqual((options.delay_ms, options.fail_list, options.shape), (800, True, "alt"))
        for argv in [["--shape", "other"], ["--delay-ms", "-1"], ["--delay-ms", "soon"], ["--port", "9000"]]:
            with self.assertRaises(SystemExit, msg=argv):
                with open(os.devnull, "w") as devnull:
                    stderr, sys.stderr = sys.stderr, devnull
                    try:
                        server.parse_args(argv)
                    finally:
                        sys.stderr = stderr


if __name__ == "__main__":
    unittest.main()
