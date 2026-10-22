"""A misspelled workflow property must not silently hide an authority from Bases."""

import importlib.util
import os
from pathlib import Path
import tempfile
import unittest


SCRIPT = Path(os.environ.get("DESEN_KNOWLEDGE_CHECKER", Path(__file__).resolve().parents[1] / "check.py"))
SPEC = importlib.util.spec_from_file_location("workflow_knowledge_check", SCRIPT)
knowledge = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(knowledge)


class WorkflowMetadata(unittest.TestCase):
    def test_invalid_work_and_acceptance_cannot_disappear_from_views_silently(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for relative, scope in knowledge.VAULTS.items():
                path = root / relative / "README.md"
                path.parent.mkdir(parents=True)
                path.write_text(f"---\ntype: guide\nstatus: current\nscope: {scope}\n---\n\n# Knowledge\n\nThis is the source owner's authority.\n")
            path = root / "docs/README.md"
            original = path.read_text()
            for field, value in [("work", "oppen"), ("acceptance", "panding"), ("acceptance", "true")]:
                with self.subTest(field=field, value=value):
                    path.write_text(original.replace("scope: core", f"scope: core\n{field}: {value}"))
                    self.assertTrue(any(f"invalid {field}" in error for error in knowledge.metadata_errors(root)))
            for extra in ["", "work: open", "work: closed", "acceptance: pending", "acceptance: accepted",
                          "acceptance: not-required", "work: open\nacceptance: pending"]:
                path.write_text(original.replace("scope: core", "scope: core\n" + extra))
                self.assertEqual(knowledge.metadata_errors(root), [])


if __name__ == "__main__":
    unittest.main()
