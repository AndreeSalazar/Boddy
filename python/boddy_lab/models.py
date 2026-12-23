"""Inspect public model provenance before deciding whether to download weights.
No remote Python code, no implicit model loading, no uploads or private tokens.
"""
from __future__ import annotations
import argparse
import json
import re

REPO=re.compile(r"^[A-Za-z0-9][A-Za-z0-9_.-]{0,95}/[A-Za-z0-9][A-Za-z0-9_.-]{0,95}$")
REVISION=re.compile(r"^(?:main|[0-9a-f]{40})$")
def inspect_public(repo:str,revision:str="main")->dict:
    if not REPO.fullmatch(repo) or not REVISION.fullmatch(revision):
        raise ValueError("Expected organization/model and main or pinned SHA")
    from huggingface_hub import HfApi
    api=HfApi(endpoint="https://huggingface.co",token=False)
    info=api.model_info(repo,revision=revision,files_metadata=True,token=False,timeout=30)
    card=info.card_data
    license_id=getattr(card,"license",None) if card else None
    files=[]
    for entry in info.siblings or []:
        name=entry.rfilename
        if not name.endswith((".gguf",".safetensors")):continue
        lfs=entry.lfs
        digest=getattr(lfs,"sha256",None) if lfs else None
        files.append({"file":name,"bytes":entry.size,"sha256":digest,"format":name.rsplit(".",1)[-1]})
    return {"repository":info.id,"revision":info.sha,"license":license_id,"private":info.private,"gated":info.gated,
            "library":info.library_name,"weight_files":files,"count":len(files),
            "scope":"Public metadata only; each architecture, license, exact revision, hash and hardware budget must be checked before loading. No weights downloaded."}
def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repo")
    parser.add_argument("--revision",default="main")
    args=parser.parse_args()
    print(json.dumps(inspect_public(args.repo,args.revision),ensure_ascii=False,indent=2))
if __name__=="__main__":main()
