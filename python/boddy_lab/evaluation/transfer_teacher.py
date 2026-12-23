"""Teacher/student output prediction benchmark, same prompts and exact grader."""
import json,re,time
from .transfer_school import ROOT,OUT,SYSTEM
from .local_llm import request,BASE as ENDPOINT
def normalized(s):
    s=s.strip()
    if s.startswith("```") and s.endswith("```"):
        s=s.split("\n",1)[-1].rsplit("```",1)[0]
    # Accept formatting spaces only; no semantic grading or execution.
    return re.sub(r"\s+","",s).casefold() if s.strip().casefold()=="error" else re.sub(r"\s+","",s)
def grade(text,expected):
    return normalized(text)==normalized(expected)
def report(items):
    return {"rows":len(items),"strict":sum(i["strict"] for i in items),"correct":sum(i["correct"] for i in items),
        "by_lang":{lang:{"correct":sum(i["correct"] for i in items if i["lang"]==lang),"total":sum(i["lang"]==lang for i in items)} for lang in ("rust","python")},"items":items}
def item(r,text,seconds,usage=None):
    return {"group":r["group"],"lang":r["lang"],"expected":r["a"],"output":text,"strict":text.strip()==r["a"],"correct":grade(text,r["a"]),"seconds":seconds,"usage":usage}
def teacher():
    key=(ROOT/"runtime/access.key").read_text(encoding="utf-8").strip()
    model="boddy-qwen3.5-9b"
    if [i["id"] for i in request("/v1/models",key)["data"]]!=[model]:raise RuntimeError("Expected local Qwen 9B")
    held=json.loads((OUT/"held.json").read_text(encoding="utf-8"))
    found=[]
    for r in held:
        start=time.monotonic()
        payload={"model":model,"messages":[{"role":"system","content":SYSTEM},{"role":"user","content":r["q"]}],"temperature":0,"max_tokens":128,"stream":False}
        v=request("/v1/chat/completions",key,payload)
        a=v["choices"][0]["message"].get("content") or ""
        t=item(r,a,round(time.monotonic()-start,3),v.get("usage"))
        found.append(t); print(r["group"],t["correct"],flush=True)
    result=report(found)
    (OUT/"teacher.json").write_text(json.dumps(result,ensure_ascii=False,indent=2),encoding="utf-8")
    print(json.dumps({k:v for k,v in result.items() if k!="items"}),flush=True)
if __name__=="__main__":teacher()
