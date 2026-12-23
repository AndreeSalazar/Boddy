"""Measure sentence-level retrieval, not QA exact answer. No model execution."""
import json,re,unicodedata,math,random
from collections import Counter
from .own_reader import rows_es,rows_en,normalize,SEED
STOP=set("que quien quienes cual cuales cuanto cuantos cuanta cuantas cuando donde como por para con sin del las los una uno unos unas el la de en es son se al fue eran what which where who when how why the a an of in on to is are was were did does do for and or from by with as".split())
def terms(text):
    text="".join(c for c in unicodedata.normalize("NFD",text.casefold()) if not unicodedata.combining(c))
    return set(w for w in re.findall(r"\w+",text) if len(w)>=3 and w not in STOP)
def sentences(c):
    return [s.strip() for s in re.split(r"(?<=[.!?])\s+|\n+",c) if s.strip()]
def select(q,c):
    ss=sentences(c)
    qwords=terms(q)
    if not qwords:return ""
    docs=[terms(s) for s in ss]
    df=Counter(w for doc in docs for w in doc)
    best=None
    for i,(s,doc) in enumerate(zip(ss,docs)):
        overlap=qwords&doc
        if not overlap:continue
        score=sum(1+math.log((1+len(docs))/(1+df[w])) for w in overlap)/(1+.015*len(doc))
        candidate=(score,len(overlap),-i,s)
        if best is None or candidate>best:best=candidate
    return best[-1] if best else ""
def evaluate():
    rng=random.Random(81091)
    results={}
    for lang,reader in [("es",rows_es),("en",rows_en)]:
        raw=list(reader("held"));rng.shuffle(raw)
        cases=raw[:500];answerable=[r for r in cases if r["answers"]]
        hits=0;used=0;unknown=0
        for r in cases:
            pred=select(r["question"],r["context"])
            used+=bool(pred)
            if r["answers"]:hits+=bool(pred and any(normalize(a["text"]) in normalize(pred) for a in r["answers"] if normalize(a["text"])))
            else:unknown+=not pred
        results[lang]={"total":len(cases),"answerable":len(answerable),"sentence_contains_gold":hits,"nonempty":used,"unanswerable":len(cases)-len(answerable),"unanswerable_abstained":unknown}
    print(json.dumps({"schema":1,"metric":"gold answer contained in one retrieved sentence, not semantic accuracy or exact QA", "results":results}))
def evaluate_rust():
    import subprocess,time
    from concurrent.futures import ThreadPoolExecutor
    from .own_language import ROOT
    start=time.monotonic()
    rng=random.Random(910251)
    def run(r):
        q,c=r["question"],r["context"]
        request=json.dumps({"question":"/propio-lee "+q+" | "+c},ensure_ascii=False).encode()
        result=subprocess.run([str(ROOT/"target/debug/boddy-cli.exe"),"dialogo"],input=request,capture_output=True,cwd=ROOT,timeout=10,check=True)
        x=json.loads(result.stdout)
        p=x.get("answer","")
        gold=r["answers"]
        return {"answerable":bool(gold),"literal":not p or p in c,"hit":bool(p and any(normalize(a["text"]) in normalize(p) for a in gold if normalize(a["text"]))),"abstained":not p,"parity":p==select(q,c)}
    results={}
    for lang,reader in [("es",rows_es),("en",rows_en)]:
        raw=list(reader("held"));rng.shuffle(raw)
        cases=[r for r in raw if " | " not in r["question"] and len(r["question"])<=500 and len(r["context"])<=3000 and len((r["question"]+r["context"]).encode())<=3800 and len(json.dumps({"question":"/propio-lee "+r["question"]+" | "+r["context"]},ensure_ascii=False).encode())<=4096][:150]
        with ThreadPoolExecutor(max_workers=4) as pool:
            rows=list(pool.map(run,cases))
        results[lang]={"total":len(rows),"answerable":sum(r["answerable"] for r in rows),"sentence_contains_gold":sum(r["hit"] for r in rows),"literal":sum(r["literal"] for r in rows),"python_parity":sum(r["parity"] for r in rows),"unanswerable":sum(not r["answerable"] for r in rows),"unanswerable_abstained":sum(not r["answerable"] and r["abstained"] for r in rows)}
    report={"schema":1,"results":results,"metric":"actual Rust CLI passage retrieval; answer contained, not exact QA; 4 CPU workers","seconds":time.monotonic()-start}
    (ROOT/"evals/evidence-sentence-rust-v1.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    print(json.dumps(report))
if __name__=="__main__":
    import sys
    if "--rust" in sys.argv:evaluate_rust()
    else:evaluate()