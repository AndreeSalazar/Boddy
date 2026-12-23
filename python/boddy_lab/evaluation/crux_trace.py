"""Evaluate restricted tracer on public CRUXEval data; never execute native source."""
import ast,json,sys
from .crux_external import DIR
from boddy_lab.verification.python_trace import trace
def compare(row,t):
    if t.get("status")!="verified_subset" or t.get("runtime_error"):return False
    raw=t.get("output","")
    try:
        gold=ast.literal_eval(row["output"])
        if type(gold) is str:return raw==gold
        v=ast.literal_eval(raw)
        return type(v) is type(gold) and v==gold
    except (ValueError,SyntaxError,TypeError,RecursionError,MemoryError):return raw==row["output"]
def main(label):
    rows=[json.loads(x) for x in (DIR/"test.jsonl").read_text(encoding="utf8").splitlines()]
    results=[]
    for r in rows:
        t=trace(r["code"]+"\nprint(f("+r["input"]+"))")
        results.append({"id":r["id"],"status":t.get("status"),"reason":t.get("reason"),"correct":compare(r,t)})
    done=sum(r["status"]=="verified_subset" for r in results)
    correct=sum(r["correct"] for r in results)
    from collections import Counter
    reasons=Counter(r["reason"] for r in results if r["status"]!="verified_subset")
    report={"label":label,"rows":len(rows),"covered":done,"correct":correct,"wrong":done-correct,"abstained":len(rows)-done,
        "unsupported_reasons":dict(reasons),"scope":"external CRUXEval-O; restricted interpreter coverage, literal/value comparison; no native execution or training","items":results}
    (DIR/(label+".json")).write_text(json.dumps(report,indent=2),encoding="utf8")
    print(json.dumps({k:v for k,v in report.items() if k!="items"}),flush=True)
if __name__=="__main__":main(sys.argv[1])
