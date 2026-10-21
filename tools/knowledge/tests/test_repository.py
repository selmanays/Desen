"""Repository regressions for the approved knowledge/source boundaries."""

import importlib.util
import os
from pathlib import Path
import unittest

TOOLS = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("knowledge_check", TOOLS / "check.py")
knowledge = importlib.util.module_from_spec(spec)
spec.loader.exec_module(knowledge)
ROOT = Path(os.environ.get("DESEN_KNOWLEDGE_ROOT", TOOLS.parents[1])).resolve()


class RepositoryKnowledge(unittest.TestCase):
    def test_vaults_have_authority_metadata_and_plain_introductions(self):
        self.assertEqual(knowledge.metadata_errors(ROOT), [])

    def test_document_links_resolve_to_current_sources_and_headings(self):
        errors, _evidence = knowledge.link_errors(ROOT)
        self.assertEqual(errors, [])

    def test_source_map_points_to_real_rules_sources_and_checks(self):
        self.assertEqual(knowledge.map_errors(ROOT), [])


if __name__ == "__main__":
    unittest.main()
