"""Pinned heavier student. Uses the same training/evaluation protocol as 0.5B."""
from .pretrained_student import ROOT, main
from huggingface_hub import HfApi, snapshot_download
import argparse
from hashlib import file_digest
REPO="Qwen/Qwen2.5-1.5B-Instruct"
REV="989aa7980e4cf806f80c7fef2b1adb7bc71aa306"
SIZE=3087467144
SHA="dd924a11b4c220f385b51ffa522daea7c9f3d850e31b162bb5661df483c6d3ee"
BASE=ROOT/"models/python/qwen25-15b-instruct"
OUT=ROOT/"data/lab/qwen25-15b-lora-v1"
def verify():
    p=BASE/"model.safetensors"
    with p.open("rb") as f:
        actual=file_digest(f,"sha256").hexdigest()
    if actual!=SHA or p.stat().st_size!=SIZE: raise ValueError("base hash/size mismatch")
    print("Verified",REPO,REV,flush=True)
def run():
    p=argparse.ArgumentParser(); p.add_argument("--download",action="store_true"); p.add_argument("--verify",action="store_true")
    opt=p.parse_args()
    if opt.download:
        m=HfApi().model_info(REPO,revision=REV,token=False,files_metadata=True)
        f=next(s for s in m.siblings if s.rfilename=="model.safetensors")
        if m.sha!=REV or m.gated or m.private or m.card_data.license!="apache-2.0" or f.size!=SIZE or f.lfs.sha256!=SHA:raise ValueError("source mismatch")
        snapshot_download(REPO,revision=REV,local_dir=BASE,token=False,max_workers=2,allow_patterns=["*.json","model.safetensors","merges.txt","LICENSE","README.md"])
    if opt.download or opt.verify: verify();return
    main(base=BASE,out=OUT,revision=REV,expected_size=SIZE,expected_sha=SHA,model_id=REPO,steps=800,rank=16,batch_size=1,min_free_gib=7.0,memory_fraction=0.60)
if __name__=="__main__":run()