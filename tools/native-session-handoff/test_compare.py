import unittest

from compare import check, sql, usage_delta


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
