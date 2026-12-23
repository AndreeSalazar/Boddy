"""Reproduce the corpus, verify code, freeze train and held splits."""
import argparse
import collections
import hashlib
import json
from pathlib import Path
from .data import pack
from .programming import code_rows
from .writing import story_rows
from .knowledge import fact_rows
from .verification import verify_code
from .evaluation import audit

ROOT = Path(__file__).resolve().parents[2]
CORPUS = ROOT / "training" / "corpora"
TRAIN = CORPUS / "boddy-python-lab-v1.jsonl"
HELD = CORPUS / "boddy-python-lab-held-v1.jsonl"
PROOF = ROOT / "evals" / "python-lab-v1-proof.json"

def build(check=False):
    splits={"train":[],"held":[]}
    for split,r in [*code_rows(),*story_rows(),*fact_rows()]:
        if not r["q"] or not r["a"] or len(r["q"].encode())>512 or len(r["a"].encode())>1024:
            raise ValueError("invalid row size")
        splits[split].append(r)
    tr,he=splits["train"],splits["held"]
    keys=lambda rows:{(r["kind"],r["q"].casefold()) for r in rows}
    groups=lambda rows:{r["group"] for r in rows}
    answers=lambda rows:{(r["kind"],r["a"]) for r in rows if r["kind"].startswith(("code_","paragraph_"))}
    if len(keys(tr))!=len(tr) or len(keys(he))!=len(he) or keys(tr)&keys(he) or groups(tr)&groups(he) or answers(tr)&answers(he):
        raise ValueError("duplicates or train/held contamination")
    verified=verify_code(tr+he)
    files={TRAIN:pack(tr),HELD:pack(he)}
    report={"schema":1,"generator":"original:python-lab-v1","passed":True,"train_rows":len(tr),"held_rows":len(he),
      "train_groups":len(groups(tr)),"held_groups":len(groups(he)),"train_by_kind":dict(collections.Counter(r["kind"] for r in tr)),
      "held_by_kind":dict(collections.Counter(r["kind"] for r in he)),"verification":verified,
      "train_held_prompt_overlap":0,"train_held_code_story_answer_overlap":0,
      "sha256":{p.name:hashlib.sha256(b).hexdigest() for p,b in files.items()},
      "limitations":"Controlled synthetic exercises and original templated stories; facts paraphrased from official docs. Fact holdout tests retained knowledge, not new concepts."}
    files[PROOF]=(json.dumps(report,indent=2,ensure_ascii=False)+"\n").encode("utf-8")
    for p,b in files.items():
        if check:
            if p.read_bytes()!=b: raise ValueError(f"not reproducible: {p.name}")
        else: p.write_bytes(b)
    print(json.dumps(report,ensure_ascii=False))

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check",action="store_true",help="verify deterministic existing corpus without rewriting it")
    parser.add_argument("--audit",type=Path,help="read-only diagnostics of a generation report")
    args=parser.parse_args()
    if args.audit:
        p=args.audit.resolve()
        if p.parent!=(ROOT/"evals").resolve() or p.suffix!=".json":
            parser.error("audit requires a JSON report in evals/")
        print(json.dumps(audit(p),ensure_ascii=False))
    else:
        build(args.check)

if __name__ == "__main__":
    main()