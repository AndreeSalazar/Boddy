"""Adapter training on the curated Boddy curriculum; no uploads or generated code execution."""
import ast
import hashlib
import json
import random
import re
import time
from collections import Counter
from pathlib import Path

import torch
from peft import LoraConfig, get_peft_model, PeftModel
from transformers import AutoModelForCausalLM, AutoTokenizer

ROOT=Path(__file__).resolve().parents[3]
BASE=ROOT/"models/python/qwen25-05b-instruct"
OUT=ROOT/"data/lab/qwen25-05b-lora-v2"
REV="7ae557604adf67be50417f59c2c2f167def9a775"
TRAIN=ROOT/"training/corpora/boddy-python-lab-v1.jsonl"
HELD=ROOT/"training/corpora/boddy-python-lab-held-v1.jsonl"
STEPS=240
RANK=8
SEED=20261223

def rows(path):
    with path.open(encoding="utf-8") as f:
        data=[json.loads(line) for line in f if line.strip()]
    assert all(r["source"]=="original:python-lab-v1" or (r["kind"] in ("learning","learning_en") and r["source"].startswith(("https://doc.rust-lang.org/book/","https://docs.python.org/3/tutorial/"))) for r in data)
    return data

def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f,"sha256").hexdigest()

def prompt(r):
    q=r["q"]
    if r["kind"].startswith("code"):
        q+="\nReturn only the complete source code, without Markdown."
    return [{"role":"system","content":"You are Boddy's experimental student. Follow the request precisely. Use the supplied values. Respond in the language requested."},{"role":"user","content":q}]

def clean(s):
    s=s.strip()
    s=re.sub(r"^\x60\x60\x60[^\n]*\n","",s)
    s=re.sub(r"\n\x60\x60\x60$","",s)
    return s.strip()

def numbers(s):
    return set(re.findall(r"(?<![\w.])-?\d+(?:\.\d+)?(?![\w.])",s))

def exam(model,tok,held):
    model.eval()
    result=[]
    for start in range(0,len(held),4):
        batch=held[start:start+4]
        texts=[tok.apply_chat_template(prompt(r),tokenize=False,add_generation_prompt=True) for r in batch]
        tok.padding_side="left"
        x=tok(texts,return_tensors="pt",padding=True,add_special_tokens=False).to("cuda")
        with torch.no_grad():
            output=model.generate(**x,max_new_tokens=160,do_sample=False,pad_token_id=tok.pad_token_id)
        for r,s in zip(batch,tok.batch_decode(output[:,x["input_ids"].shape[1]:],skip_special_tokens=True)):
            t=clean(s)
            parse=None
            if r["kind"]=="code_python":
                try: ast.parse(t); parse=True
                except SyntaxError: parse=False
            result.append({"kind":r["kind"],"group":r["group"],"q":r["q"],"expected":r["a"],"output":t,
                "exact":t==clean(r["a"]),"numbers_preserved":numbers(r["q"])<=numbers(t),"python_parseable":parse})
    return result

def summary(items):
    return {k:{"total":len(rs),"exact":sum(r["exact"] for r in rs),"numbers_preserved":sum(r["numbers_preserved"] for r in rs),
        "python_parseable":sum(r["python_parseable"] is True for r in rs)} for k in sorted({r["kind"] for r in items})
        for rs in [[r for r in items if r["kind"]==k]]}

def main(*, base=BASE, out=OUT, revision=REV, expected_size=988097824,
         expected_sha="fdf756fa7fcbe7404d5c60e26bff1a0c8b8aa1f72ced49e7dd0210fe288fb7fe",
         model_id="Qwen/Qwen2.5-0.5B-Instruct", steps=STEPS, rank=RANK, batch_size=2,
         min_free_gib=2.5, memory_fraction=None):
    if out.exists(): raise FileExistsError(out)
    if not torch.cuda.is_available(): raise RuntimeError("CUDA required")
    if (base/"model.safetensors").stat().st_size!=expected_size: raise RuntimeError("unexpected base size")
    # Pin artifact and corpus fingerprints; only local files are consumed during training.
    base_hash=sha(base/"model.safetensors")
    if base_hash!=expected_sha: raise RuntimeError("base checksum mismatch")
    train,held=rows(TRAIN),rows(HELD)
    assert not ({r["group"] for r in train}&{r["group"] for r in held})
    rng=random.Random(SEED)
    test=[]
    for kind in sorted({r["kind"] for r in held}):
        group=[r for r in held if r["kind"]==kind]
        test.extend(rng.sample(group,min(8,len(group))))
    rng.shuffle(train)
    torch.manual_seed(SEED)
    torch.set_float32_matmul_precision("high")
    tok=AutoTokenizer.from_pretrained(base,local_files_only=True,trust_remote_code=False)
    # No stop of another process; a heavy run waits for its own resource budget.
    deadline=time.monotonic()+180
    while torch.cuda.mem_get_info()[0]<min_free_gib*2**30:
        if time.monotonic()>deadline: raise RuntimeError("GPU occupied; retry when idle")
        print("Waiting for free GPU memory",flush=True)
        time.sleep(5)
    if memory_fraction is not None:
        torch.cuda.set_per_process_memory_fraction(memory_fraction)
    model=AutoModelForCausalLM.from_pretrained(base,local_files_only=True,trust_remote_code=False,use_safetensors=True,use_kernels=False,attn_implementation="sdpa",dtype=torch.bfloat16).to("cuda")
    total=sum(p.numel() for p in model.parameters())
    out.mkdir(parents=True)
    before=exam(model,tok,test)
    (out/"baseline.json").write_text(json.dumps(before,ensure_ascii=False,indent=2),encoding="utf-8")
    print("BASE",summary(before),flush=True)
    model=get_peft_model(model,LoraConfig(r=rank,lora_alpha=2*rank,lora_dropout=0.0,bias="none",task_type="CAUSAL_LM",target_modules=["q_proj","k_proj","v_proj","o_proj","gate_proj","up_proj","down_proj"]))
    trainable=sum(p.numel() for p in model.parameters() if p.requires_grad)
    assert all("lora_" in n for n,p in model.named_parameters() if p.requires_grad)
    opt=torch.optim.AdamW([p for p in model.parameters() if p.requires_grad],lr=1e-4,fused=True)
    tok.padding_side="right"
    tokenized=[]
    for r in train:
        msgs=prompt(r)
        prefix=tok.apply_chat_template(msgs,tokenize=False,add_generation_prompt=True)
        full=tok.apply_chat_template(msgs+[{"role":"assistant","content":r["a"]}],tokenize=False,add_generation_prompt=False)
        p=tok(prefix,add_special_tokens=False)["input_ids"]
        ids=tok(full,add_special_tokens=False)["input_ids"]
        if len(ids)>384 or ids[:len(p)]!=p: continue
        tokenized.append((ids,[-100]*len(p)+ids[len(p):]))
    assert len(tokenized)>1000
    model.train()
    model.config.use_cache=False
    torch.cuda.reset_peak_memory_stats()
    start=time.perf_counter(); losses=[]; target_tokens=0
    for step in range(1,steps+1):
        batch=[tokenized[(batch_size*(step-1)+i)%len(tokenized)] for i in range(batch_size)]
        width=max(len(ids) for ids,_ in batch)
        ids=torch.tensor([ids+[tok.pad_token_id]*(width-len(ids)) for ids,_ in batch],device="cuda")
        mask=torch.tensor([[1]*len(x)+[0]*(width-len(x)) for x,_ in batch],device="cuda")
        labels=torch.tensor([y+[-100]*(width-len(y)) for _,y in batch],device="cuda")
        target_tokens+=int((labels!=-100).sum())
        loss=model(input_ids=ids,attention_mask=mask,labels=labels,use_cache=False).loss
        opt.zero_grad(set_to_none=True);loss.backward()
        torch.nn.utils.clip_grad_norm_([p for p in model.parameters() if p.requires_grad],1.0);opt.step()
        if step%20==0:
            losses.append({"step":step,"loss":float(loss.detach())})
            print(losses[-1],flush=True)
    torch.cuda.synchronize();elapsed=time.perf_counter()-start
    peak=round(torch.cuda.max_memory_allocated()/2**20,2)
    model.config.use_cache=True
    model.save_pretrained(out/"adapter",safe_serialization=True)
    after=exam(model,tok,test)
    report={"scope":"experimental LoRA, Qwen external base; no activation, no generated code execution",
        "model":model_id,"revision":revision,"license":"Apache-2.0","base_sha256":base_hash,
        "train_sha256":sha(TRAIN),"held_sha256":sha(HELD),"base_parameters":total,"adapter_parameters":trainable,
        "rank":rank,"steps":steps,"training_examples_used":steps*batch_size,"eligible_train_rows":len(tokenized),"held_exam_rows":len(test),
        "target_tokens":target_tokens,"gpu":torch.cuda.get_device_name(),"training_seconds":elapsed,"peak_allocated_mib":peak,
        "losses":losses,"base":summary(before),"adapted":summary(after),"base_exact":sum(r["exact"] for r in before),
        "adapted_exact":sum(r["exact"] for r in after),"base_file_unchanged":sha(base/"model.safetensors")==base_hash,
        "adapter_sha256":sha(out/"adapter/adapter_model.safetensors")}
    (out/"samples.json").write_text(json.dumps({"before":before,"after":after},ensure_ascii=False,indent=2),encoding="utf-8")
    (out/"report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    print(json.dumps(report),flush=True)
if __name__=="__main__":main()
