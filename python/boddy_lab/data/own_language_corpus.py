"""Bounded public corpus intake. Imported examples are unverified dialogue data,
never system instructions, commands, or facts. No arbitrary external code.
"""
from __future__ import annotations
import argparse
import collections
import hashlib
import json
import os
import re
from pathlib import Path

ROOT=Path(__file__).resolve().parents[3]
DIR=ROOT/"data/cache/python-corpora/own-language-v1"
PINS=ROOT/"python/sources.lock.json"
LIMIT=8000
SCAN=40000
EMAIL=re.compile(r"\b[\w.+-]+@[\w.-]+\.[A-Za-z]{2,}\b")
PHONE=re.compile(r"\b(?:\+?\d[ -]?){8,}\d\b")
# Simple screening, not a privacy or safety guarantee.
REJECT=re.compile(r"(?i)\b(?:password|contraseña|api[_ -]?key|private key|dni|social security|credit card|tarjeta de crédito|malware|explosiv[eo]|suicid\w*|porn\w*|weapon|arma de fuego|bomb\w*|rape|violaci[oó]n)\b")
def digest(data):return hashlib.sha256(data).hexdigest()
def pack(rows):return "".join(json.dumps(r,ensure_ascii=False,separators=(",",":"))+"\n" for r in rows).encode("utf-8")
def extract(row,spec):
    if spec["lang"]=="es" and row.get("lang")!="es":return None
    messages=row.get(spec["column"])
    if not isinstance(messages,list):return None
    if messages and messages[0].get("role")=="system":messages=messages[1:]
    if len(messages)<2 or [m.get("role") for m in messages[:2]]!=["user","assistant"]:return None
    q,a=(m.get("content") for m in messages[:2])
    if not isinstance(q,str) or not isinstance(a,str):return None
    q,a=q.strip(),a.strip()
    if not 8<=len(q.encode())<=512 or not 16<=len(a.encode())<=1024:return None
    both=q+"\n"+a
    if "\x00" in both or EMAIL.search(both) or PHONE.search(both) or REJECT.search(both):return None
    return q,a
def main():
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument("--limit",type=int,default=LIMIT);args=ap.parse_args()
    if not 16<=args.limit<=LIMIT:raise ValueError("limit must be 16..8000 per source")
    if DIR.exists():raise FileExistsError("Frozen own-language corpus already exists; use a new version, never overwrite")
    cache=ROOT/"data/cache/python-corpora/hf"
    os.environ["HF_HOME"]=str(cache)
    os.environ["HF_HUB_DISABLE_TELEMETRY"]="1"
    os.environ["HF_HUB_DISABLE_IMPLICIT_TOKEN"]="1"
    from datasets import load_dataset
    from huggingface_hub import HfApi
    pins=json.loads(PINS.read_text(encoding="utf-8-sig"))
    if pins["schema"]!=1:raise ValueError("source schema")
    api=HfApi(token=False)
    rows={"train":[],"held":[]}
    seen=set();counts={}
    for spec in pins["sources"]:
        info=api.dataset_info(spec["repo"],revision=spec["revision"],token=False)
        if info.private or info.gated or info.sha!=spec["revision"] or not info.card_data or info.card_data.license!=spec["license"]:
            raise ValueError("Dataset metadata, revision, or license mismatch")
        stream=load_dataset(spec["repo"],split="train",revision=spec["revision"],streaming=True,token=False)
        accepted=scanned=0
        for i,raw in enumerate(stream.take(SCAN)):
            scanned+=1
            pair=extract(raw,spec)
            if pair is None:continue
            q,a=pair;key=" ".join(q.lower().split())
            if key in seen:continue
            seen.add(key)
            fp=digest((q+"\x00"+a).encode("utf-8"))
            split="held" if int(digest(key.encode("utf-8"))[:8],16)%10==0 else "train"
            rows[split].append({"kind":"dialogue_"+spec["lang"],"q":q,"a":a,"source_id":spec["id"],"revision":spec["revision"],"license":spec["license"],"row_index":i,"sha256":fp,"status":"unverified"})
            accepted+=1
            if accepted>=args.limit:break
        counts[spec["id"]]={"scanned":scanned,"accepted":accepted}
        if accepted<1000:raise RuntimeError("Insufficient accepted rows for "+spec["id"])
        print(spec["id"],counts[spec["id"]],flush=True)
    if not rows["train"] or not rows["held"]:raise RuntimeError("missing split")
    files={k:pack(v) for k,v in rows.items()}
    manifest={"schema":1,"status":"unverified","sources":counts,"splits":{k:{"rows":len(rows[k]),"bytes":len(b),"sha256":digest(b)} for k,b in files.items()},"train_held_prompt_overlap":0,"source_pins_sha256":digest(PINS.read_bytes()),"limits":{"rows_per_source":args.limit,"scan_per_source":SCAN},"note":"Public dialogue sample; basic screening only, knowledge not fact-verified, never execute or automatically promote."}
    DIR.mkdir(parents=True,exist_ok=False)
    for k,b in files.items(): (DIR/f"{k}.jsonl").write_bytes(b)
    (DIR/"manifest.json").write_bytes((json.dumps(manifest,ensure_ascii=False,indent=2)+"\n").encode("utf-8"))
    print(json.dumps(manifest,ensure_ascii=False))
if __name__=="__main__":main()
