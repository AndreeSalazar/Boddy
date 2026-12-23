"""Pinned bilingual reading-comprehension corpora, downloaded as data only."""
from pathlib import Path
import hashlib,json,os
from huggingface_hub import HfApi,hf_hub_download
ROOT=Path(__file__).resolve().parents[3]
OUT=ROOT/"data/cache/own-reader-v1"
SOURCES=[
 {"repo":"PlanTL-GOB-ES/SQAC","rev":"f9928e8819596a601b8887cc5f8598b15d589a82","lang":"es","license":"cc-by-sa-4.0","files":{"train.json":11042089,"dev.json":1402428,"test.json":1345694}},
 {"repo":"rajpurkar/squad_v2","rev":"3ffb306f725f7d2ce8394bc1873b24868140c412","lang":"en","license":"cc-by-sa-4.0","files":{"squad_v2/train-00000-of-00001.parquet":16369982,"squad_v2/validation-00000-of-00001.parquet":1350511}}
]
def digest(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def main():
    if (OUT/"manifest.json").exists():raise FileExistsError("frozen source manifest")
    os.environ["HF_HUB_DISABLE_IMPLICIT_TOKEN"]="1"
    os.environ["HF_HUB_DISABLE_TELEMETRY"]="1"
    api=HfApi(token=False);manifest=[]
    for s in SOURCES:
        info=api.dataset_info(s["repo"],revision=s["rev"],token=False,files_metadata=True)
        if info.sha!=s["rev"] or info.private or info.gated or s["license"] not in info.card_data.license:raise ValueError("source identity/license")
        for f,size in s["files"].items():
            item=next(x for x in info.siblings if x.rfilename==f)
            if item.size!=size:raise ValueError("pinned size drift")
            path=Path(hf_hub_download(s["repo"],f,repo_type="dataset",revision=s["rev"],token=False,local_dir=OUT/s["lang"]))
            sha=digest(path)
            if path.stat().st_size!=size or (item.lfs and item.lfs.sha256!=sha):raise ValueError("file integrity")
            manifest.append({"repo":s["repo"],"revision":s["rev"],"license":s["license"],"lang":s["lang"],"file":f,"bytes":size,"sha256":sha})
            print(f,s["lang"],size,flush=True)
    (OUT/"manifest.json").write_text(json.dumps({"schema":1,"files":manifest,"note":"Local learning experiment. Original dataset licenses and attribution preserved; no corpus distributed."},indent=2),encoding="utf-8")
if __name__=="__main__":main()
