"""Blind judge kit (D-105). Judgments are kept by content in m/<id>/judged.json, so a new version only
sends its unseen items and sentences to the judge.
  pool:  MEETINGS=a,b python3 -I pool.py <E> pool <variants,...>   -> m/<id>/judge-input.json (unjudged only)
  tally: python3 -I pool.py <E> tally <variants,...>                (absorbs any judge-output.json first)"""
import json, os, random, sys, re

E, mode, variants = sys.argv[1], sys.argv[2], sys.argv[3].split(",")
# Which meetings tune the pipeline and which are held out: <E>/sets.json, beside the meetings.
SETS = json.load(open(os.path.join(E, "sets.json")))
TUNE, HOLD = SETS["tune"], SETS["hold"]
ONLY = [m for m in os.environ.get("MEETINGS", "").split(",") if m]


def doc_of(mid, v):
    if v == "stored":
        p = os.path.join(E, "m", mid, "summary-stored.json")
        return json.load(open(p))["summary"] if os.path.exists(p) else None
    p = os.path.join(E, "m", mid, f"run-{v}.json")
    if not os.path.exists(p):
        return None
    r = json.load(open(p))
    return r.get("summary") if "error" not in r else None


def sentences(doc):
    out = []
    for s in doc.get("sections", []):
        if s.get("kind") in ("overview", "key_points"):
            for part in re.split(r"(?<=[.!?])\s+|\n+", s.get("markdown", "")):
                part = part.strip().lstrip("-* ").strip()
                if len(part.split()) >= 4 and part.lower().rstrip(".") != "not discussed":
                    out.append(part)
    return out


def norm(t):
    return re.sub(r"\W+", " ", t.lower()).strip()


def item_key(task, pic, due, waiting):
    return norm(f"{pic} {task} {due} {bool(waiting)}")


def items_of(doc):
    return [(item_key(a.get("item", ""), a.get("owner", ""), a.get("due", ""), a.get("waiting")),
             {"task": a.get("item", ""), "pic": a.get("owner", ""), "due": a.get("due", ""),
              "waiting_on": bool(a.get("waiting")), "said_at": a.get("at", "")}) for a in doc.get("action_items", [])]


def absorb(mid):
    """Moves a finished judge-output.json into judged.json, by content."""
    d = os.path.join(E, "m", mid)
    po, pi = os.path.join(d, "judge-output.json"), os.path.join(d, "judge-input.json")
    pj = os.path.join(d, "judged.json")
    judged = json.load(open(pj)) if os.path.exists(pj) else {"items": {}, "sentences": {}}
    if os.path.exists(po) and os.path.exists(pi):
        inp = json.load(open(pi))
        byid = {i["id"]: item_key(i["task"], i["pic"], i["due"], i["waiting_on"]) for i in inp["items"]}
        sid = {s["id"]: norm(s["text"]) for s in inp["sentences"]}
        out = json.load(open(po))
        for j in out.get("items", []):
            if j.get("id") in byid:
                judged["items"][byid[j["id"]]] = j
        for j in out.get("sentences", []):
            if j.get("id") in sid:
                judged["sentences"][sid[j["id"]]] = j
        json.dump(judged, open(pj, "w"), indent=1, ensure_ascii=False)
        os.replace(po, po + ".absorbed")
    return judged


if mode == "pool":
    for mid in [m for m in TUNE + HOLD if not ONLY or m in ONLY]:
        judged = absorb(mid)
        items, sents = {}, {}
        for v in variants:
            doc = doc_of(mid, v)
            if not doc:
                continue
            for k, it in items_of(doc):
                if k not in judged["items"]:
                    items.setdefault(k, it)
            for t in sentences(doc):
                if norm(t) not in judged["sentences"]:
                    sents.setdefault(norm(t), t)
        rnd = random.Random(mid + ",".join(variants))
        ik = sorted(items); rnd.shuffle(ik)
        sk = sorted(sents); rnd.shuffle(sk)
        inp = {"items": [dict(id=f"T{i + 1}", **items[k]) for i, k in enumerate(ik)],
               "sentences": [{"id": f"S{i + 1}", "text": sents[k]} for i, k in enumerate(sk)]}
        json.dump(inp, open(os.path.join(E, "m", mid, "judge-input.json"), "w"), indent=1, ensure_ascii=False)
        print(mid, len(inp["items"]), "items and", len(inp["sentences"]), "sentences to judge")
else:
    for group, mids in (("tune", TUNE), ("hold", HOLD), ("all", TUNE + HOLD)):
        for v in variants:
            t = {"n": 0, "real": 0, "pic_right": 0, "pic_wrong": 0, "pic_un_ok": 0, "pic_un_missed": 0,
                 "due_invented": 0, "s": 0, "s_bad": 0, "s_part": 0, "meetings": 0, "missing": 0}
            for mid in mids:
                doc = doc_of(mid, v)
                if not doc:
                    continue
                judged = absorb(mid)
                if not judged["items"]:
                    continue
                t["meetings"] += 1
                for k, _ in items_of(doc):
                    j = judged["items"].get(k)
                    if not j:
                        t["missing"] += 1
                        continue
                    t["n"] += 1
                    real = j.get("real") == "yes"
                    t["real"] += real
                    if real:
                        p = j.get("pic", "")
                        t["pic_right"] += p == "right"; t["pic_wrong"] += p == "wrong"
                        t["pic_un_ok"] += p == "unassigned_ok"; t["pic_un_missed"] += p == "unassigned_missed"
                    t["due_invented"] += j.get("due") == "invented"
                for s in sentences(doc):
                    j = judged["sentences"].get(norm(s))
                    if not j:
                        t["missing"] += 1
                        continue
                    t["s"] += 1; t["s_bad"] += j.get("supported") == "no"; t["s_part"] += j.get("supported") == "partly"
            if not t["n"]:
                continue
            real = t["real"] or 1
            miss = f"  (NOT JUDGED: {t['missing']})" if t["missing"] else ""
            print(f"{group} {v:10} meetings {t['meetings']}  items {t['n']:3}  real {t['real']} ({t['real'] / t['n']:.2f})  "
                  f"PIC right {t['pic_right'] / real:.2f} wrong {t['pic_wrong'] / real:.2f} unassigned-ok {t['pic_un_ok'] / real:.2f} unassigned-missed {t['pic_un_missed'] / real:.2f}  "
                  f"invented due {t['due_invented']}  sentences no {t['s_bad']} partly {t['s_part']} of {t['s']} ({t['s_bad'] / t['meetings']:.1f} unsupported/meeting){miss}")
