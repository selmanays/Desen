import runpy
from pathlib import Path
import unittest


APP = Path(__file__).resolve().parents[1]


class LiveBindingsTests(unittest.TestCase):
    def setUp(self):
        self.binding = runpy.run_path(str(APP / "scripts/bindings.py"))["app"]("http://127.0.0.1:8000")

    def test_applied_checkpoint_reaches_the_real_job_endpoint(self):
        action = self.binding["actions"].get("ai-applied")
        self.assertIsNotNone(action, "verified live pieces need the applied receipt action")
        self.assertEqual(action["post"], "/app/v1/ai/designs/{job}/applied")
        self.assertEqual(action["errors"], self.binding["actions"]["ai-start"]["errors"])
        self.assertTrue(self.binding["cookies"])
        self.assertEqual(self.binding["headers"]["X-Desen-Client"], "native")

    def test_only_generation_advertises_the_checkpoint_protocol(self):
        actions = self.binding["actions"]
        self.assertEqual(actions["ai-start"].get("params"), {"preference": "header:Prefer"})
        self.assertNotIn("Prefer", self.binding["headers"])
        for name, action in actions.items():
            if name != "ai-start":
                self.assertNotIn("header:Prefer", action.get("params", {}).values(), name)


if __name__ == "__main__":
    unittest.main()
