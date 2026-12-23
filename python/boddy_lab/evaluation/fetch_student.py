"""Fetch/verify the pinned public student; no remote code or credentials."""
import argparse
import hashlib
from huggingface_hub import HfApi, snapshot_download
from .pretrained_student import BASE, REV
REPO="Qwen/Qwen2.5-0.5B-Instruct"
SIZE=988097824
SHA="fdf756fa7fcbe7404d5c60e26bff1a0c8b8aa1f72ced49e7dd0210fe288fb7fe"

def verify():
    path=BASE/"model.safetensors"
    if path.stat().st_size!=SIZE:
        raise ValueError("size mismatch")
    with path.open("rb") as f:
        if hashlib.file_digest(f,"sha256").hexdigest()!=SHA:
            raise ValueError("SHA-256 mismatch")
    print({"repo":REPO,"revision":REV,"sha256":SHA,"bytes":SIZE,"verified":True})

def main():
    p=argparse.ArgumentParser()
    p.add_argument("--download",action="store_true")
    args=p.parse_args()
    if args.download:
        info=HfApi().model_info(REPO,revision=REV,token=False,files_metadata=True)
        if info.sha!=REV or info.gated or info.private or info.card_data.license!="apache-2.0":
            raise ValueError("repository metadata mismatch")
        artifact=next(s for s in info.siblings if s.rfilename=="model.safetensors")
        if artifact.size!=SIZE or artifact.lfs.sha256!=SHA:
            raise ValueError("artifact metadata mismatch")
        snapshot_download(REPO,revision=REV,local_dir=BASE,token=False,max_workers=2,
            allow_patterns=["*.json","model.safetensors","merges.txt","LICENSE","README.md"])
    verify()

if __name__=="__main__":main()
