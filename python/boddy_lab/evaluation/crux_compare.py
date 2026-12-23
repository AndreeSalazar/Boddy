"""Same pinned CRUXEval subset: Qwen9B text vs restricted trace, independently scored."""
import json,time
from .crux_external import DIR,load,grade
from .local_llm import request,ROOT
from .crux_trace import compare
from boddy_lab.verification.python_trace import trace
def main():
    key=(ROOT/"runtime/access.key").read_text(encoding="utf8").strip()
    alias="boddy-qwen3.5-9b"
    if [m["id"] for m in request("/v1/models",key)["data"]]!=[alias]:raise RuntimeError("wrong active local model")
    raw=json.loads((DIR/"subset.json").read_text(encoding="utf8"));rows=load();items=[]
    for r,src in zip(rows,raw):
        t=time.monotonic()
        v=request("/v1/chat/completions",key,{"model":alias,"messages":[{"role":"system","content":"Return the exact Python literal only."},{"role":"user","content":r["q"]}],"temperature":0,"max_tokens":96,"stream":False})
        text=v["choices"][0]["message"].get("content") or ""
        tr=trace(src["code"]+"\nprint(f("+src["input"]+"))")
        items.append({"id":r["group"],"expected":r["a"],"teacher":text,"teacher_correct":grade(text,r["a"]),"trace_status":tr["status"],"trace_correct":compare(src,tr),"seconds":time.monotonic()-t})
    result={"rows":len(items),"teacher_correct":sum(x["teacher_correct"] for x in items),"trace_correct":sum(x["trace_correct"] for x in items),"trace_covered":sum(x["trace_status"]=="verified_subset" for x in items),
        "scope":"same 32 CRUXEval-O samples; normal Qwen9B text vs restricted interpreter, not comparable neural architectures","items":items}
    (DIR/"teacher-trace-v2.json").write_text(json.dumps(result,ensure_ascii=False,indent=2),encoding="utf8")
    print(json.dumps({k:v for k,v in result.items() if k!="items"}))
if __name__=="__main__":main()
