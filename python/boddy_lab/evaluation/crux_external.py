"""Pinned CRUXEval-O external evaluation. Never execute external source or answers."""
import ast,json,random,hashlib
from pathlib import Path
from huggingface_hub import HfApi,hf_hub_download
ROOT=Path(__file__).resolve().parents[3]
DIR=ROOT/"data/lab/cruxeval-external-v1"
REPO="cruxeval-org/cruxeval"
REV="b96af0450242eb4da433032b90998f25588a5d0f"
def fetch():
    if DIR.exists():raise FileExistsError(DIR)
    info=HfApi().dataset_info(REPO,revision=REV,token=False,files_metadata=True)
    if info.sha!=REV or info.card_data.license!="mit" or info.gated or info.private:raise ValueError("metadata mismatch")
    p=Path(hf_hub_download(REPO,"test.jsonl",repo_type="dataset",revision=REV,token=False))
    raw=p.read_bytes()
    if len(raw)!=186873:raise ValueError("artifact size mismatch")
    rs=[json.loads(x) for x in raw.splitlines()]
    if len(rs)!=800 or len({r["id"] for r in rs})!=800:raise ValueError("bad dataset")
    # Frozen uniformly sampled subset, never used in training.
    subset=random.Random(729310).sample(rs,32)
    DIR.mkdir(parents=True)
    (DIR/"test.jsonl").write_bytes(raw)
    (DIR/"subset.json").write_text(json.dumps(subset,ensure_ascii=False,indent=2),encoding="utf8")
    (DIR/"manifest.json").write_text(json.dumps({"repo":REPO,"revision":REV,"license":"MIT","sha256":hashlib.sha256(raw).hexdigest(),"rows":800,"subset_ids":[r["id"] for r in subset],"scope":"evaluation only; no execution, no training"},indent=2),encoding="utf8")
    print("CRUXEval",len(rs),"subset",len(subset),flush=True)
def grade(text,gold):
    # literal-only parser; no comparison by execution. Same precise value and type.
    s=text.strip()
    if s.startswith("```") and s.endswith("```"):s=s.split("\n",1)[-1].rsplit("```",1)[0].strip()
    if len(s)>512 or len(gold)>512:return False
    try:
        a=ast.literal_eval(s);b=ast.literal_eval(gold)
        return type(a) is type(b) and a==b
    except (ValueError,SyntaxError,TypeError,RecursionError,MemoryError):return s==gold.strip()
def load():
    rs=json.loads((DIR/"subset.json").read_text(encoding="utf8"))
    return [{"lang":"python","group":r["id"],"q":"Given this Python function, predict the exact returned Python literal. Return only the literal, no code or explanation.\n"+r["code"]+"\nCall: f("+r["input"]+")","a":r["output"]} for r in rs]
if __name__=="__main__":fetch()
