"""Markdown stays source text when packaged as contract JSON responses."""

import importlib.util
import json
from pathlib import Path
import tempfile
import unittest


spec = importlib.util.spec_from_file_location("content", Path(__file__).parents[1] / "scripts/content.py")
content = importlib.util.module_from_spec(spec)
spec.loader.exec_module(content)


class ContentTests(unittest.TestCase):
    def test_json_response_preserves_the_markdown_text(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "source"
            source.mkdir()
            markdown = '# Title\r\n\r\n**é** and `a"b`\n'
            (source / "install.md").write_text(markdown, encoding="utf-8")
            written = content.build_content(source, root / "output")
            self.assertEqual(written, [Path("install.json")])
            self.assertEqual(json.loads((root / "output/install.json").read_text()), markdown)

    def test_nested_documents_keep_their_relative_paths(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "source"
            (source / "guide").mkdir(parents=True)
            (source / "guide/start.md").write_text("# Start\n")
            (source / "ignore.txt").write_text("not Markdown")
            self.assertEqual(content.build_content(source, root / "output"), [Path("guide/start.json")])
            self.assertEqual(json.loads((root / "output/guide/start.json").read_text()), "# Start\n")

    def test_generated_responses_are_readable_by_the_web_server(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "source"
            source.mkdir()
            (source / "guide.md").write_text("# Guide\n")
            content.build_content(source, root / "output")
            self.assertEqual((root / "output/guide.json").stat().st_mode & 0o777, 0o644)

    def test_invalid_source_leaves_existing_output_untouched(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "source"
            source.mkdir()
            (source / "a.md").write_text("new")
            (source / "z.md").write_bytes(b"\xff")
            output = root / "output"
            output.mkdir()
            (output / "a.json").write_text('"saved"\n')
            with self.assertRaises(UnicodeError):
                content.build_content(source, output)
            self.assertEqual((output / "a.json").read_text(), '"saved"\n')


if __name__ == "__main__":
    unittest.main()
