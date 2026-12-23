"""Compare the fresh preference-school test to the local 9B teacher."""
import json,time
from .preference_school import OUT as SCHOOL,ROOT
from .transfer_school import SYSTEM
from .transfer_teacher import item,report
from .local_llm import request
def main():
    key=(ROOT/"runtime/access.key").read_text(encoding="utf-8").strip()
    alias="boddy-qwen3.5-9b"
    if [m["id"] for m in request("/v1/models",key)["data"]]!=[alias]:raise RuntimeError("wrong active model")
    data=json.loads((SCHOOL/"fresh.json").read_text(encoding="utf-8"))
    items=[]
    for r in data:
        t=time.monotonic()
        res=request("/v1/chat/completions",key,{"model":alias,"messages":[{"role":"system","content":SYSTEM},{"role":"user","content":r["q"]}],"temperature":0,"max_tokens":128,"stream":False})
        text=res["choices"][0]["message"].get("content") or ""
        items.append(item(r,text,time.monotonic()-t,res.get("usage")))
    result=report(items)
    (SCHOOL/"teacher-fresh.json").write_text(json.dumps(result,ensure_ascii=False,indent=2),encoding="utf-8")
    print(json.dumps({k:v for k,v in result.items() if k!="items"}))
if __name__=="__main__":main()
