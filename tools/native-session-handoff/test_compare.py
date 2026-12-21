import json
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from compare import check, invoke, sql, usage_delta


class Comparison(unittest.TestCase):
    def test_grading(self):
        query = """WITH fees AS (
          SELECT branch, patron, id, min(140,20*(min(40,ifnull(returned,40))-due-2)) fee
          FROM loans WHERE void=0
        ), balances AS (
          SELECT branch, patron, count(*) late_loans,
                 sum(max(0,fee-ifnull((SELECT sum(cents) FROM payments
                     WHERE loan=id AND state='posted'),0))) balance
          FROM fees WHERE fee>0 GROUP BY branch, patron
        )
        SELECT * FROM balances WHERE balance>0 ORDER BY balance DESC, branch, patron"""
        self.assertEqual(check(query, False), [])
        self.assertTrue(check(query, True))
        revised = query.replace("SELECT *", "SELECT *, balance>=140 AS priority")
        self.assertEqual(check(revised, True), [])
        self.assertIn("cutoff", check(query.replace("40,", "32,"), False))
        self.assertIn("signed", check(query.replace("posted", "pending"), False))
        self.assertTrue(check("DELETE FROM loans", False))
        self.assertEqual(sql("```sql\nSELECT 1\n```"), "SELECT 1")

    def test_only_codex_resume_usage_is_cumulative(self):
        current = dict(total=100, cached=70, output=7, ms=30)
        previous = dict(total=65, cached=40, output=4, ms=50)
        self.assertEqual(usage_delta("codex", current, previous),
                         dict(total=35, cached=30, output=3, ms=30))
        self.assertEqual(usage_delta("claude_code", current, previous), current)
        with self.assertRaises(ValueError):
            usage_delta("codex", previous, current)

    @patch("compare.subprocess.run")
    def test_resume_and_parallel_claude_reads(self, run):
        events = [
            dict(type="assistant", message=dict(content=[
                dict(type="tool_use", name="read", id="a"),
                dict(type="tool_use", name="outline", id="b"),
                dict(type="tool_use", name="search", id="c"),
            ])),
            dict(type="user", message=dict(content=[
                dict(type="tool_result", tool_use_id="b", content="two"),
                dict(type="tool_result", tool_use_id="c", content="denied", is_error=True),
                dict(type="tool_result", tool_use_id="a", content="four"),
            ])),
            dict(type="result", result="OK", session_id="resumed",
                 usage=dict(input_tokens=2, cache_creation_input_tokens=10,
                            cache_read_input_tokens=20, output_tokens=1)),
        ]
        run.return_value = SimpleNamespace(returncode=0, stdout="\n".join(map(json.dumps, events)))
        _, _, stats = invoke("claude_code", ".", "test", "resumed", ["--allowedTools", "read", "--"])
        args = run.call_args.args[0]
        self.assertLess(args.index("--resume"), args.index("--"))
        self.assertEqual(stats["tools"], [["outline", 3], ["read", 4]])
        self.assertEqual(stats["total"], 32)
        with self.assertRaises(ValueError):
            invoke("claude_code", ".", "test", "wrong")

    @patch("compare.subprocess.run")
    def test_unrelated_or_failed_codex_calls_are_not_retrieval(self, run):
        events = [
            dict(type="thread.started", thread_id="trial"),
            dict(type="item.completed", item=dict(type="mcp_tool_call", tool="read", server="other")),
            dict(type="item.completed", item=dict(type="mcp_tool_call", tool="read",
                                                  server="maris", status="failed")),
            dict(type="item.completed", item=dict(type="agent_message", text="OK")),
            dict(type="turn.completed", usage=dict(input_tokens=25, cached_input_tokens=10, output_tokens=2)),
        ]
        run.return_value = SimpleNamespace(returncode=0, stdout="\n".join(map(json.dumps, events)))
        _, _, stats = invoke("codex", ".", "test")
        self.assertEqual(stats["tools"], [])
        self.assertEqual(stats["total"], 25)
