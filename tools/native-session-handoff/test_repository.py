import json
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from compare import invoke
from repository import grade, prompts


class RepositoryTrial(unittest.TestCase):
    def test_corrections_are_outside_prefix(self):
        third, fourth = list(prompts())[2:]
        for prompt, middle, end in ((third, "amber", "shadow"), (fourth, "cap cached", "vacant")):
            self.assertGreater(len(prompt), 30000)
            self.assertNotIn(middle, prompt[:768])
            self.assertIn(middle, prompt[len(prompt)//2-128:len(prompt)//2+128])
            self.assertIn(end, prompt[-128:])

    def test_oracle_rejects_omitted_rules(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "compare.py").write_text("from metrics import summarize as report")
            program = """def summarize(rows):
    rows = [r for r in rows if r.get('state') != 'shadow']
    total = sum(r['total'] for r in rows)
    cached = sum(min(r['cached'], r['total']) for r in rows)
    fresh = total - cached
    band = 'vacant' if not rows else 'amber' if fresh >= 73 else 'slate'
    return dict(total=total, cached=cached, output=sum(r['output'] for r in rows),
                fresh=fresh, band=band)
"""
            path = root / "metrics.py"
            path.write_text(program)
            self.assertEqual(grade(root, 1), [])
            self.assertEqual(len(grade(root, 2)), 16)
            for old, new, case in [("73", "100", "edge"), ("vacant", "cold", "empty"),
                                   ("shadow", "void", "shadow"), ("min(", "max(", "cap")]:
                path.write_text(program.replace(old, new))
                self.assertIn(case + "/report", grade(root, 1))

    @patch("compare.subprocess.run")
    def test_test_evidence_requires_a_successful_result(self, run):
        for status, count in [(0, 1), (1, 0)]:
            events = [
                dict(type="thread.started", thread_id="fixture"),
                dict(type="item.completed", item=dict(type="command_execution",
                     command="python3 -B -m unittest", aggregated_output="Ran 7 tests\nOK", exit_code=status)),
                dict(type="item.completed", item=dict(type="agent_message", text="Done")),
                dict(type="turn.completed", usage=dict(input_tokens=100, output_tokens=10)),
            ]
            run.return_value = SimpleNamespace(returncode=0, stdout="\n".join(map(json.dumps, events)))
            _, _, stats = invoke("codex", ".", "fixture", edit=True)
            self.assertEqual(stats["test_runs"], count)
