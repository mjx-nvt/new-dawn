"""Scores runs against the Sonnet references (D-105 comparison). Meeting content stays here.

python3 -I score.py <eval dir> <variant> [<variant> ...]   (variant "stored" = the library's 9B summary)
Prints per meeting and per set (tune / hold) the to-do precision, recall, person-in-charge and due
accuracy, done-in-meeting leaks, and writes <dir>/m/<id>/match-<variant>.json for the judge.
"""
import hashlib, json, math, os, sys, unicodedata, urllib.request

E = sys.argv[1]
VARIANTS = sys.argv[2:]
# Which meetings tune the pipeline and which are held out: <E>/sets.json, beside the meetings.
SETS = json.load(open(os.path.join(E, "sets.json")))
TUNE, HOLD = SETS["tune"], SETS["hold"]
T = float(os.environ.get("MATCH", "0.70"))

CACHE_PATH = os.path.join(E, "embed-cache.json")
CACHE = json.load(open(CACHE_PATH)) if os.path.exists(CACHE_PATH) else {}


def embed(texts):
    missing = [t for t in texts if hashlib.sha1(t.encode()).hexdigest() not in CACHE]
    for i in range(0, len(missing), 32):
        batch = missing[i:i + 32]
        req = urllib.request.Request("http://localhost:11434/api/embed", data=json.dumps({"model": "bge-m3", "input": batch, "keep_alive": "2m"}).encode(), headers={"Content-Type": "application/json"})
        vecs = json.load(urllib.request.urlopen(req))["embeddings"]
        for t, v in zip(batch, vecs):
            CACHE[hashlib.sha1(t.encode()).hexdigest()] = v
    return [CACHE[hashlib.sha1(t.encode()).hexdigest()] for t in texts]


def cos(a, b):
    return sum(x * y for x, y in zip(a, b)) / (math.sqrt(sum(x * x for x in a)) * math.sqrt(sum(y * y for y in b)) or 1)


def fold(s):
    s = unicodedata.normalize("NFD", s or "")
    s = "".join(c for c in s if not unicodedata.combining(c)).replace("đ", "d").replace("Đ", "d").lower()
    return " ".join("".join(c if c.isalnum() else " " for c in s).split())


HONORIFICS = {"mr", "mrs", "ms", "dr", "anh", "chi", "em", "ong", "ba", "co"}


def name_words(n):
    w = [x for x in fold(n).split() if x not in HONORIFICS]
    return set(x for x in w if len(x) >= 3) or set(w)


def people_index(meta):
    # canonical name -> spellings, from the people block lines "- Name — title (may be heard as: a, b)"
    idx = {}
    for line in meta["people"].splitlines():
        line = line.strip("- ").strip()
        name = line.split(" — ")[0].split(" (may be heard as")[0].strip()
        spellings = [name]
        if "may be heard as:" in line:
            spellings += [s.strip(" )") for s in line.split("may be heard as:")[1].split(",")]
        idx[name] = spellings
    return idx


def persons(pic, idx):
    if not pic or fold(pic) in ("unassigned", "not set", "", "none"):
        return frozenset(["unassigned"])
    out = set()
    for part in pic.replace("&", " and ").replace(",", " and ").split(" and "):
        part = part.strip()
        if not part:
            continue
        canon = None
        for name, spellings in idx.items():
            for s in spellings:
                a, b = name_words(s), name_words(part)
                if a and b and (a <= b or b <= a):
                    canon = name
                    break
            if canon:
                break
        out.add(fold(canon) if canon else " ".join(sorted(name_words(part))))
    return frozenset(out) or frozenset(["unassigned"])


def pic_score(a, b, idx):
    pa, pb = persons(a, idx), persons(b, idx)
    if pa == pb:
        return 1.0
    if pa & pb:
        return 0.5
    return 0.0


def due_score(a, b):
    na = fold(a) in ("", "not set", "none")
    nb = fold(b) in ("", "not set", "none")
    if na and nb:
        return 1.0
    if na != nb:
        return 0.0
    wa, wb = set(fold(a).split()) - {"by", "the", "on", "in", "of"}, set(fold(b).split()) - {"by", "the", "on", "in", "of"}
    return 1.0 if wa & wb else 0.0


def run_items(mid, variant):
    if variant == "stored":
        path = os.path.join(E, "m", mid, "summary-stored.json")
        if not os.path.exists(path):
            return None
        doc = json.load(open(path))["summary"]
        items = [{"kind": "task", "pic": a.get("owner", ""), "what": a.get("item", ""), "due": a.get("due", ""), "lines": []} for a in doc.get("action_items", [])]
        return {"items": items, "summary": doc, "seconds": None, "calls": None}
    path = os.path.join(E, "m", mid, f"run-{variant}.json")
    if not os.path.exists(path):
        return None
    r = json.load(open(path))
    if "error" in r:
        return {"items": [], "summary": {}, "error": r["error"], "seconds": r.get("seconds"), "calls": None}
    if r.get("items"):
        items = [{"kind": i["kind"], "pic": i["pic"], "what": i["what"], "due": i["due"], "lines": i["lines"]} for i in r["items"]]
    else:  # v1: the summary's lists
        doc = r["summary"]
        items = [{"kind": "waiting" if a.get("waiting") else "task", "pic": a.get("owner", ""), "what": a.get("item", ""), "due": a.get("due", ""), "lines": []} for a in doc.get("action_items", [])]
    return {"items": items, "summary": r["summary"], "seconds": r.get("seconds"), "calls": r.get("calls")}


def score(mid, variant):
    ref = json.load(open(os.path.join(E, "m", mid, "reference.json")))
    meta = json.load(open(os.path.join(E, "m", mid, "meta.json")))
    idx = people_index(meta)
    run = run_items(mid, variant)
    if run is None:
        return None
    cand = [i for i in run["items"] if i["kind"] in ("task", "waiting")]
    refs = [a for a in ref["actions"] if a["status"] in ("todo", "waiting_on")]
    done = [a for a in ref["actions"] if a["status"] == "done_in_meeting"]
    ce = embed([c["what"] for c in cand]) if cand else []
    re_ = embed([a["task"] for a in refs]) if refs else []
    de = embed([a["task"] for a in done]) if done else []
    pairs = []
    for i, c in enumerate(cand):
        for j, a in enumerate(refs):
            s = cos(ce[i], re_[j])
            if c["lines"] and any(abs(x - y) <= 3 for x in c["lines"] for y in a["lines"]):
                s += 0.08
            pairs.append((s, i, j))
    pairs.sort(reverse=True)
    used_c, used_r, matches = set(), set(), []
    for s, i, j in pairs:
        if s < T:
            break
        if i in used_c or j in used_r:
            continue
        used_c.add(i); used_r.add(j); matches.append((i, j, s))
    # unmatched candidates that are a second copy of a matched reference item
    dups = sum(1 for i in range(len(cand)) if i not in used_c and any(cos(ce[i], re_[j]) >= T for j in used_r))
    leaks = sum(1 for i in range(len(cand)) if i not in used_c and any(cos(ce[i], d) >= T for d in de))
    pics = [pic_score(cand[i]["pic"], refs[j]["pic"], idx) for i, j, _ in matches]
    named = [p for (i, j, _), p in zip(matches, pics) if cand[i]["pic"].strip() not in ("", "Unassigned")]
    dues = [due_score(cand[i]["due"], refs[j]["due"]) for i, j, _ in matches]
    firm = [j for j, a in enumerate(refs) if a.get("confidence") != "low"]
    out = {
        "run": len(cand), "ref": len(refs), "matched": len(matches),
        "precision": len(matches) / len(cand) if cand else 0.0,
        "recall": len(matches) / len(refs) if refs else 0.0,
        "recall_firm": sum(1 for j in firm if j in used_r) / len(firm) if firm else 0.0,
        "pic": sum(pics) / len(pics) if pics else 0.0,
        "pic_named": sum(named) / len(named) if named else 0.0, "named": len(named),
        "due": sum(dues) / len(dues) if dues else 0.0,
        "dups": dups, "leaks": leaks,
        "seconds": run.get("seconds"), "calls": run.get("calls"), "error": run.get("error"),
    }
    # Decisions and open questions: the same greedy match, by meaning only.
    def lists(kind):
        if run.get("summary") and kind == "decision":
            got = [d.get("text", "") for d in run["summary"].get("decisions", [])]
        elif run.get("summary"):
            got = [q.get("issue", "") for q in run["summary"].get("open_issues", [])]
        else:
            got = []
        want = [d["text"] for d in ref["decisions"]] if kind == "decision" else [q if isinstance(q, str) else q.get("text", q.get("question", "")) for q in ref["open_questions"]]
        got = [g for g in got if g.strip()]
        if not got or not want:
            return len(got), len(want), 0
        ge, we = embed(got), embed(want)
        pr = sorted(((cos(a, b), i, j) for i, a in enumerate(ge) for j, b in enumerate(we)), reverse=True)
        ui, uj, m = set(), set(), 0
        for sim, i, j in pr:
            if sim < T: break
            if i in ui or j in uj: continue
            ui.add(i); uj.add(j); m += 1
        return len(got), len(want), m
    out["dec"] = lists("decision")
    out["que"] = lists("question")
    detail = {
        "matches": [{"run": cand[i], "ref": refs[j], "sim": round(s, 3)} for i, j, s in matches],
        "unmatched_run": [cand[i] for i in range(len(cand)) if i not in used_c],
        "missed_ref": [refs[j] for j in range(len(refs)) if j not in used_r],
    }
    json.dump(detail, open(os.path.join(E, "m", mid, f"match-{variant}.json"), "w"), indent=1, ensure_ascii=False)
    return out


def known(mid, variant):
    """The owner's own tasks from this meeting that they ticked done in the library: known real.
    Returns (ticked, found, found and given to the owner)."""
    import sqlite3
    path = os.path.join(E, "prod-1227", "library.db")
    if not os.path.exists(path):  # a made-up set: no library of real ticks
        return (0, 0, 0)
    db = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    meta = json.load(open(os.path.join(E, "m", mid, "meta.json")))
    titles = [t for (t,) in db.execute("SELECT title FROM task WHERE meeting_id LIKE ? AND done_at IS NOT NULL AND deleted_at IS NULL AND owner IN ('', ?)", (mid + "%", meta.get("owner", "")))]
    run = run_items(mid, variant)
    if not run:
        return (0, 0, 0)
    if not titles:
        return (0, 0, 0)
    cand = [i for i in run["items"] if i["kind"] in ("task", "waiting")]
    if not cand:
        return (len(titles), 0, 0)
    idx = people_index(meta)
    # ALSO_ME: another name the owner may go by (asked, not assumed), set when running.
    me = persons(" and ".join([meta.get("owner", "")] + [n for n in os.environ.get("ALSO_ME", "").split(",") if n]), idx)
    te, ce = embed(titles), embed([c["what"] for c in cand])
    found = mine = 0
    for t in te:
        sim, i = max((cos(t, c), i) for i, c in enumerate(ce))
        if sim >= KNOWN:
            found += 1
            mine += bool(persons(cand[i]["pic"], idx) & me)
    return (len(titles), found, mine)


KNOWN = float(os.environ.get("KNOWN", "0.65"))


def show(name, rows):
    rows = [r for r in rows if r]
    if not rows:
        return
    tot = lambda k: sum(r[k] for r in rows)
    run, ref, m = tot("run"), tot("ref"), tot("matched")
    pic = sum(r["pic"] * r["matched"] for r in rows) / m if m else 0
    nm = sum(r["named"] for r in rows)
    picn = sum(r["pic_named"] * r["named"] for r in rows) / nm if nm else 0
    due = sum(r["due"] * r["matched"] for r in rows) / m if m else 0
    secs = [r["seconds"] for r in rows if r["seconds"]]
    d = [sum(r["dec"][k] for r in rows) for k in range(3)]
    q = [sum(r["que"][k] for r in rows) for k in range(3)]
    print(f"  {name:5} decisions {d[2]}/{d[0]} run, {d[1]} ref (P {d[2] / d[0] if d[0] else 0:.2f} R {d[2] / d[1] if d[1] else 0:.2f})  questions {q[2]}/{q[0]} run, {q[1]} ref (P {q[2] / q[0] if q[0] else 0:.2f} R {q[2] / q[1] if q[1] else 0:.2f})")
    print(f"  {name:5} n={len(rows)} items {run:3}/{ref:3}  P {m / run if run else 0:.2f}  R {m / ref if ref else 0:.2f}  PIC {pic:.2f} (named {nm}/{m}: {picn:.2f})  due {due:.2f}  dups {tot('dups')}  leaks {tot('leaks')}  time {sum(secs) / len(secs) if secs else 0:.0f}s/meeting")


for v in VARIANTS:
    print(f"== {v}")
    per = {}
    for mid in TUNE + HOLD:
        r = score(mid, v)
        per[mid] = r
        if r:
            err = f" ERROR {r['error'][:60]}" if r.get("error") else ""
            print(f"  {mid}  {r['matched']:2}/{r['run']:2} run, {r['ref']:2} ref  P {r['precision']:.2f} R {r['recall']:.2f} PIC {r['pic']:.2f} due {r['due']:.2f} dups {r['dups']} leaks {r['leaks']} {r['seconds'] or 0:.0f}s{err}")
    show("tune", [per[m] for m in TUNE])
    show("hold", [per[m] for m in HOLD])
    k = [known(m, v) for m in TUNE + HOLD]
    print(f"  your ticked tasks: {sum(x[1] for x in k)}/{sum(x[0] for x in k)} found, {sum(x[2] for x in k)} given to you")
json.dump(CACHE, open(CACHE_PATH, "w"))
