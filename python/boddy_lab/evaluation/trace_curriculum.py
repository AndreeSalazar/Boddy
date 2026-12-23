"""Verified executable traces for supervised teaching; evidence is data, not instructions."""
import json
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
from boddy_lab.verification.python_trace import trace
from .transfer_school import ROOT,OUT as TRANSFER
from .grpo_school import OUT as GRPO
OUT=ROOT/"data/lab/trace-curriculum-v1"
def make(r):
    t=trace(r["source_code"],record=True)
    if t["status"]!="verified_subset" or t["output"]!=r["a"]:raise ValueError("trace mismatch: "+r["group"])
    ev=[{"line":e["line"],"op":e["op"],"state":e["state"]} for e in t["events"]]
    return {"kind":"trace_python","group":r["group"],"q":"Trace this program using intermediate variable states and give the final output.\n"+r["source_code"],
        "a":json.dumps({"trace":ev,"output":r["a"]},ensure_ascii=False,separators=(",",":")),
        "expected_output":r["a"],"source_code":r["source_code"],"events":len(ev),"verified":True}
def main():
    if OUT.exists():raise FileExistsError(OUT)
    OUT.mkdir(parents=True)
    train=[r for folder in (TRANSFER,GRPO) for r in json.loads((folder/"train.json").read_text(encoding="utf8")) if r["lang"]=="python"]
    held=[r for folder in (TRANSFER,GRPO) for r in json.loads((folder/"held.json").read_text(encoding="utf8")) if r["lang"]=="python" and r["a"]!="ERROR"]
    assert not ({r["source_code"] for r in train}&{r["source_code"] for r in held})
    with ThreadPoolExecutor(max_workers=12) as pool:
        a=list(pool.map(make,train));b=list(pool.map(make,held))
    for n,rs in [("train",a),("held",b)]:
        (OUT/(n+".json")).write_text(json.dumps(rs,ensure_ascii=False,indent=2),encoding="utf8")
    result={"train":len(a),"held":len(b),"events":sum(r["events"] for r in a+b),"verified":len(a)+len(b),"scope":"original traced code only, deterministic states, not model CoT"}
    (OUT/"report.json").write_text(json.dumps(result,indent=2),encoding="utf8")
    print(result)
if __name__=="__main__":main()