"""Self-test of the Tasks trial's local API: each route and flag against a
server on an ephemeral loopback port. It opens sockets, so scripts/check.sh
does not run it (the gate has no network).

Run: python3 -B -m unittest discover -s trials/tasks/api
"""

import http.client
import json
import os
import sys
import threading
import time
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import server  # noqa: E402

APP = "http://127.0.0.1:8001"
DESIGNED = "http://127.0.0.1:8003"


class Running:
    """A server on a free port, served from a thread until closed."""

    def __init__(self, options):
        self.server = server.make_server(options, port=0, quiet=True)
        self.thread = threading.Thread(target=self.server.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True)
        self.thread.start()

    def close(self):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join()

    def request(self, method, path=server.PATH, body=None, headers=None):
        """(status, headers, parsed JSON body or None)."""
        host, port = self.server.server_address[:2]
        connection = http.client.HTTPConnection(host, port, timeout=10)
        try:
            data = None if body is None else (body if isinstance(body, bytes) else json.dumps(body).encode())
            sent = dict(headers or {})
            if data is not None:
                sent.setdefault("Content-Type", "application/json")
            connection.request(method, path, body=data, headers=sent)
            response = connection.getresponse()
            raw = response.read()
            parsed = json.loads(raw) if raw else None
            return response.status, response.headers, parsed
        finally:
            connection.close()


class ServerTest(unittest.TestCase):
    def start(self, **options):
        running = Running(server.Options(**options))
        self.addCleanup(running.close)
        return running

    def test_binds_the_loopback_interface_only(self):
        running = self.start()
        self.assertEqual(running.server.server_address[0], "127.0.0.1")
        self.assertEqual(server.HOST, "127.0.0.1")
        self.assertEqual(server.PORT, 8787)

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
        for origin in [APP, DESIGNED]:
            for method, body in [("GET", None), ("POST", {"title": origin})]:
                _, headers, _ = api.request(method, body=body, headers={"Origin": origin})
                self.assertEqual(headers["Access-Control-Allow-Origin"], origin)
                self.assertEqual(headers["Vary"], "Origin")
                self.assertIsNone(headers["Access-Control-Allow-Credentials"])
        for origin in ["http://127.0.0.1:8000", "http://127.0.0.1:8002", "http://localhost:8001", "null"]:
            _, headers, _ = api.request("GET", headers={"Origin": origin})
            self.assertIsNone(headers["Access-Control-Allow-Origin"], origin)
        _, headers, _ = api.request("GET")
        self.assertIsNone(headers["Access-Control-Allow-Origin"])

    def test_a_preflight_answers_204(self):
        api = self.start()
        request = {"Origin": APP, "Access-Control-Request-Method": "POST", "Access-Control-Request-Headers": "content-type"}
        status, headers, body = api.request("OPTIONS", headers=request)
        self.assertEqual((status, body), (204, None))
        self.assertEqual(headers["Access-Control-Allow-Origin"], APP)
        self.assertEqual(headers["Access-Control-Allow-Methods"], "GET, POST, OPTIONS")
        self.assertEqual(headers["Access-Control-Allow-Headers"], "Content-Type")
        self.assertIsNone(headers["Access-Control-Allow-Credentials"])
        status, headers, _ = api.request("OPTIONS", headers={"Origin": "http://127.0.0.1:8000"})
        self.assertEqual(status, 204)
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
