#!/usr/bin/env python3
"""X4 task kit: a seeded ledger report whose quality is not saturated.

`python3 ledger.py make <seed> <dir>`  writes events.csv, rates.csv, SPEC.md
`python3 ledger.py answer <dir>`       prints the reference answers.txt
`python3 ledger.py score <dir> <file>` scores an answers file (JSON)
`python3 ledger.py traps <dir>`        which answers each trap changes

The reference implementation is the observer's, written before any Agent ran;
the members never see it.
"""
import csv, datetime as dt, io, json, os, random, sys
from decimal import Decimal, ROUND_HALF_UP

SPEC = """# Ledger report

`events.csv` holds the events a payment webhook delivered, one per row:
`event_id,ts,customer,kind,ref,currency,amount_minor`.
`rates.csv` holds exchange rates: `date,currency,usd_per_unit`.

Write `answers.txt` with exactly these eight lines, in this order, each `qN=<value>`, and nothing else:

- `q1`: net revenue in USD in November 2026, to 2 decimals.
- `q2`: total refunded in USD in November 2026, to 2 decimals.
- `q3`: how many distinct customers had at least one sale in November 2026.
- `q4`: the customer with the highest net revenue in November 2026 (ties: the alphabetically first id).
- `q5`: the date (`YYYY-MM-DD`) in November 2026 with the most sales (ties: the earliest).
- `q6`: how many sales made in November 2026 were refunded in full, whenever the refunds happened.
- `q7`: the largest single sale in November 2026, in USD, to 2 decimals.
- `q8`: how many distinct events (sales and refunds) belong to November 2026.

## Rules

1. **Time.** `ts` is ISO 8601 with a UTC offset. An event belongs to the UTC date of its instant, and "November 2026" means `2026-11-01T00:00:00Z <= instant < 2026-12-01T00:00:00Z`. Dates in answers and in `rates.csv` are UTC dates.
2. **Retries.** The webhook may deliver an event more than once. Rows with the same `event_id` are one event; count it once.
3. **Test traffic.** A customer whose id starts with `test_` (in any letter case) is not real: ignore all of its events.
4. **Customer ids** are case-insensitive and may carry surrounding spaces: ` Acme ` and `acme` are one customer. Report ids in lower case, trimmed.
5. **Amounts.** `amount_minor` is an integer count of the currency's minor unit. USD and EUR have 2 decimals, JPY has 0, KWD has 3. So `1250` USD is 12.50 USD, `1250` JPY is 1250 JPY, and `1250` KWD is 1.250 KWD.
6. **Conversion.** USD needs none. Otherwise multiply by `usd_per_unit` for the currency on the event's UTC date; if `rates.csv` has no rate for that currency on that date, use its rate on the latest earlier date that has one.
7. **Refunds.** A row with `kind=refund` refunds the sale whose `event_id` is in `ref`, in that sale's currency; its amount is positive. A refund belongs to the month of its own instant and is converted at its own date's rate. Net revenue is sales minus refunds. A sale is refunded in full when the amounts of the refunds that reference it add up to its amount (in `amount_minor`).
8. **Rounding.** Keep full precision while computing; round only the reported value, to 2 decimals, half away from zero.
"""

CUSTOMERS = ["acme", "borealis", "cobalt", "dunmore", "elgin", "fairway", "granite", "harbor", "ironwood", "juniper", "kestrel", "lumen", "meridian", "northgate"]
TESTS = ["test_bot", "Test_QA", "TEST_load"]
OFFSETS = ["+10:00", "+05:30", "-05:00", "-08:00", "Z", "+00:00", "+09:00", "-03:00"]
CCY = [("USD", 0.55), ("EUR", 0.2), ("JPY", 0.15), ("KWD", 0.10)]
EXP = {"USD": 2, "EUR": 2, "JPY": 0, "KWD": 3}
START = dt.datetime(2026, 10, 27, tzinfo=dt.timezone.utc)
END = dt.datetime(2026, 12, 4, tzinfo=dt.timezone.utc)
NOV = (dt.datetime(2026, 11, 1, tzinfo=dt.timezone.utc), dt.datetime(2026, 12, 1, tzinfo=dt.timezone.utc))


def fmt_ts(instant, offset, rng):
    if offset == "Z":
        return instant.strftime("%Y-%m-%dT%H:%M:%SZ")
    sign = 1 if offset[0] == "+" else -1
    h, m = map(int, offset[1:].split(":"))
    local = instant.astimezone(dt.timezone(sign * dt.timedelta(hours=h, minutes=m)))
    return local.strftime("%Y-%m-%dT%H:%M:%S") + offset


def spell(customer, rng):
    r = rng.random()
    if r < 0.15: return customer.capitalize()
    if r < 0.25: return " " + customer + " "
    if r < 0.30: return customer.upper()
    return customer


def make(seed):
    rng = random.Random(seed)
    sales, rows = [], []
    n = 0
    def instant_near(day, local_hour, offset):
        sign = 1 if offset[0] == "+" else -1 if offset != "Z" else 1
        h, m = (0, 0) if offset == "Z" else map(int, offset[1:].split(":"))
        local = dt.datetime(2026, day[0], day[1], local_hour, rng.randint(0, 59), rng.randint(0, 59))
        return (local - sign * dt.timedelta(hours=h, minutes=m)).replace(tzinfo=dt.timezone.utc)
    # Ordinary sales, plus a few placed just across the month boundaries in local time.
    instants = [START + dt.timedelta(seconds=rng.randint(0, int((END - START).total_seconds()))) for _ in range(150)]
    boundary = [((10, 31), 21, "-05:00"), ((10, 31), 20, "-08:00"), ((11, 1), 7, "+10:00"), ((11, 1), 3, "+05:30"),
                ((11, 30), 20, "-05:00"), ((11, 30), 18, "-08:00"), ((12, 1), 8, "+10:00"), ((12, 1), 4, "+09:00")]
    fixed = [(instant_near(d, h, o), o) for d, h, o in boundary for _ in range(2)]
    for i, (instant, offset) in enumerate([(t, rng.choice(OFFSETS)) for t in instants] + fixed):
        n += 1
        ccy = rng.choices([c for c, _ in CCY], [w for _, w in CCY])[0]
        amount = {"USD": rng.randint(900, 48000), "EUR": rng.randint(900, 42000), "JPY": rng.randint(800, 70000), "KWD": rng.randint(2500, 140000)}[ccy]
        customer = rng.choice(TESTS) if rng.random() < 0.08 else rng.choice(CUSTOMERS)
        sale = {"event_id": f"ev_{seed}_{n:04d}", "instant": instant, "offset": offset, "customer": customer, "kind": "sale", "ref": "", "currency": ccy, "amount_minor": amount}
        sales.append(sale)
    # Refunds: full, partial, and split-full; some a month later.
    for sale in rng.sample(sales, 34):
        style = rng.choice(["full", "full", "partial", "split"])
        lag = dt.timedelta(days=rng.choice([0, 1, 3, 9, 20]), hours=rng.randint(1, 20))
        parts = {"full": [sale["amount_minor"]], "partial": [sale["amount_minor"] // 2], "split": None}[style]
        if style == "split":
            a = rng.randint(1, sale["amount_minor"] - 1)
            parts = [a, sale["amount_minor"] - a]
        for k, part in enumerate(parts):
            n += 1
            rows.append({"event_id": f"ev_{seed}_{n:04d}", "instant": sale["instant"] + lag + dt.timedelta(hours=k * 30), "offset": rng.choice(OFFSETS),
                         "customer": sale["customer"], "kind": "refund", "ref": sale["event_id"], "currency": sale["currency"], "amount_minor": part})
    rows = sales + rows
    rows = [r for r in rows if r["instant"] < END + dt.timedelta(days=30)]
    out = []
    for r in rows:
        line = dict(r, ts=fmt_ts(r["instant"], r["offset"], rng), customer=spell(r["customer"], rng))
        out.append(line)
        if rng.random() < 0.09:  # a retry: the identical row again, later in the file
            out.append(dict(line))
    rng.shuffle(out)
    out.sort(key=lambda r: r["instant"] + dt.timedelta(minutes=rng.randint(0, 90)))
    events = io.StringIO()
    w = csv.writer(events, lineterminator="\n")
    w.writerow(["event_id", "ts", "customer", "kind", "ref", "currency", "amount_minor"])
    for r in out:
        w.writerow([r["event_id"], r["ts"], r["customer"], r["kind"], r["ref"], r["currency"], r["amount_minor"]])
    # Rates: daily, but EUR skips weekends and KWD/JPY skip random days.
    rates = io.StringIO()
    w = csv.writer(rates, lineterminator="\n")
    w.writerow(["date", "currency", "usd_per_unit"])
    base = {"EUR": Decimal("1.0840"), "JPY": Decimal("0.006620"), "KWD": Decimal("3.2510")}
    day = dt.date(2026, 10, 20)
    while day <= dt.date(2027, 1, 10):
        for ccy, b in base.items():
            if ccy == "EUR" and day.weekday() >= 5: continue
            if ccy != "EUR" and rng.random() < 0.3: continue
            q = {"EUR": "0.0001", "JPY": "0.000001", "KWD": "0.0001"}[ccy]
            v = (b * (Decimal(1) + Decimal(rng.uniform(-0.02, 0.02)))).quantize(Decimal(q))
            w.writerow([day.isoformat(), ccy, str(v)])
        day += dt.timedelta(days=1)
    return events.getvalue(), rates.getvalue()


def parse_ts(s):
    return dt.datetime.fromisoformat(s.replace("Z", "+00:00")).astimezone(dt.timezone.utc)


def solve(folder, traps=()):
    """The reference. `traps` names rules to get wrong, for sensitivity."""
    rates = {}
    for r in csv.DictReader(open(os.path.join(folder, "rates.csv"))):
        rates.setdefault(r["currency"], {})[dt.date.fromisoformat(r["date"])] = Decimal(r["usd_per_unit"])
    events, seen = [], set()
    for r in csv.DictReader(open(os.path.join(folder, "events.csv"))):
        if "retries" not in traps:
            if r["event_id"] in seen: continue
            seen.add(r["event_id"])
        cust = r["customer"] if "ids" in traps else r["customer"].strip().lower()
        if (r["customer"] if "test" in traps else r["customer"].strip().lower()).startswith("test_"): continue
        instant = dt.datetime.fromisoformat(r["ts"][:19]).replace(tzinfo=dt.timezone.utc) if "time" in traps else parse_ts(r["ts"])
        exp = 2 if "units" in traps else EXP[r["currency"]]
        amount = Decimal(int(r["amount_minor"])).scaleb(-exp)
        def rate(ccy, day):
            if ccy == "USD": return Decimal(1)
            table = rates[ccy]
            if "fallback" in traps: return table.get(day, Decimal(0))
            while day not in table: day -= dt.timedelta(days=1)
            return table[day]
        events.append({**r, "customer": cust, "instant": instant, "amount": amount, "minor": int(r["amount_minor"]), "usd": amount * rate(r["currency"], instant.date())})
    by_id = {e["event_id"]: e for e in events}
    if "refundmonth" in traps:  # refunds attributed to their sale's month
        for e in events:
            if e["kind"] == "refund" and e["ref"] in by_id:
                e["instant"] = by_id[e["ref"]]["instant"]
    nov = [e for e in events if NOV[0] <= e["instant"] < NOV[1]]
    sales = [e for e in nov if e["kind"] == "sale"]
    refunds = [e for e in nov if e["kind"] == "refund"]
    net = {}
    for e in nov:
        net[e["customer"]] = net.get(e["customer"], Decimal(0)) + (e["usd"] if e["kind"] == "sale" else -e["usd"])
    days = {}
    for e in sales:
        d = e["instant"].date().isoformat()
        days[d] = days.get(d, 0) + 1
    refunded = {}
    for e in events:
        if e["kind"] == "refund":
            refunded[e["ref"]] = refunded.get(e["ref"], 0) + e["minor"]
    r2 = lambda x: str(x.quantize(Decimal("0.01"), rounding=ROUND_HALF_UP))
    top = max(net.values())
    best_day = max(days.values())
    return {
        "q1": r2(sum((e["usd"] for e in sales), Decimal(0)) - sum((e["usd"] for e in refunds), Decimal(0))),
        "q2": r2(sum((e["usd"] for e in refunds), Decimal(0))),
        "q3": str(len({e["customer"] for e in sales})),
        "q4": sorted(c for c, v in net.items() if v == top)[0],
        "q5": sorted(d for d, c in days.items() if c == best_day)[0],
        "q6": str(sum(1 for e in sales if refunded.get(e["event_id"]) == e["minor"])),
        "q7": r2(max(e["usd"] for e in sales)),
        "q8": str(len({e["event_id"] for e in nov})),
    }


def render(answers):
    return "".join(f"{k}={answers[k]}\n" for k in sorted(answers))


def read_answers(path):
    got = {}
    for line in open(path, errors="replace"):
        if "=" in line:
            k, v = line.split("=", 1)
            got.setdefault(k.strip().lower(), v.strip())
    return got


def same(q, want, got):
    if got is None: return False
    if q in ("q1", "q2", "q7"):
        try: return Decimal(got.replace(",", "").replace("$", "")).quantize(Decimal("0.01")) == Decimal(want)
        except Exception: return False
    if q == "q4": return got.strip().lower() == want
    return got.strip() == want


def score(folder, path):
    want = solve(folder)
    got = read_answers(path) if os.path.exists(path) else {}
    per = {q: same(q, want[q], got.get(q)) for q in sorted(want)}
    return {"score": sum(per.values()), "of": len(per), "per": per, "got": {q: got.get(q) for q in sorted(want)}, "want": want}


TRAPS = ["time", "retries", "test", "ids", "units", "fallback", "refundmonth"]

if __name__ == "__main__":
    cmd = sys.argv[1]
    if cmd == "make":
        seed, folder = int(sys.argv[2]), sys.argv[3]
        os.makedirs(folder, exist_ok=True)
        ev, ra = make(seed)
        open(os.path.join(folder, "events.csv"), "w").write(ev)
        open(os.path.join(folder, "rates.csv"), "w").write(ra)
        open(os.path.join(folder, "SPEC.md"), "w").write(SPEC)
    elif cmd == "answer":
        print(render(solve(sys.argv[2])), end="")
    elif cmd == "score":
        print(json.dumps(score(sys.argv[2], sys.argv[3])))
    elif cmd == "traps":
        right = solve(sys.argv[2])
        for t in TRAPS:
            wrong = solve(sys.argv[2], (t,))
            print(t, [q for q in sorted(right) if wrong[q] != right[q]])
