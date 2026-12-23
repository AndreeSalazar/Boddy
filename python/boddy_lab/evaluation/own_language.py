"""Boddy's independently initialized bilingual decoder; no pretrained weights.
This is an experimental language foundation, not a verified factual assistant.
"""
from __future__ import annotations
import argparse
import hashlib
import json
import math
import os
import random
import time
import subprocess
from pathlib import Path

import torch
from torch import nn
from torch.nn import functional as F
from tokenizers import Tokenizer, models, trainers, pre_tokenizers, decoders
from safetensors.torch import save_file, load_file

ROOT=Path(__file__).resolve().parents[3]
CORPUS=ROOT/"data/cache/python-corpora/own-language-v1"
OUT=ROOT/"data/lab/boddy-own-language-v1"
SEED=19473
VOCAB=4096
WIDTH=320
HEADS=5
LAYERS=6
CONTEXT=192
SPECIAL=["<pad>","<bos>","<eos>","<user>","<assistant>"]
MAX_STEPS=1800
def sha(p:Path)->str:
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def load_rows():
    m=json.loads((CORPUS/"manifest.json").read_text(encoding="utf-8"))
    if m["schema"]!=1 or m["status"]!="unverified" or m["train_held_prompt_overlap"]!=0:raise ValueError("corpus manifest")
    result={}
    for split in ("train","held"):
        p=CORPUS/(split+".jsonl")
        if sha(p)!=m["splits"][split]["sha256"]:raise ValueError("corpus digest changed")
        rows=[json.loads(x) for x in p.read_text(encoding="utf-8").splitlines()]
        if len(rows)!=m["splits"][split]["rows"]:raise ValueError("row count")
        result[split]=[r for r in rows if not any(s in r["q"] or s in r["a"] for s in SPECIAL)]
    if set(" ".join(r["q"].lower().split()) for r in result["train"]) & set(" ".join(r["q"].lower().split()) for r in result["held"]):raise ValueError("split overlap")
    return result
def train_tokenizer(rows):
    t=Tokenizer(models.BPE(unk_token=None))
    t.pre_tokenizer=pre_tokenizers.ByteLevel(add_prefix_space=False,use_regex=True)
    t.decoder=decoders.ByteLevel()
    t.train_from_iterator((s for r in rows for s in (r["q"],r["a"])),trainers.BpeTrainer(vocab_size=VOCAB,min_frequency=2,initial_alphabet=pre_tokenizers.ByteLevel.alphabet(),special_tokens=SPECIAL),length=2*len(rows))
    for i,s in enumerate(SPECIAL):
        if t.token_to_id(s)!=i:raise ValueError("special token id")
    return t
def stream(rows,t):
    parts=[]
    for r in rows:
        q=t.encode(r["q"],add_special_tokens=False).ids
        a=t.encode(r["a"],add_special_tokens=False).ids
        parts.extend([1,3,*q,4,*a,2])
    return torch.tensor(parts,dtype=torch.long)

class Block(nn.Module):
    def __init__(self):
        super().__init__()
        self.ln1=nn.LayerNorm(WIDTH);self.qkv=nn.Linear(WIDTH,3*WIDTH,bias=False)
        self.proj=nn.Linear(WIDTH,WIDTH,bias=False);self.ln2=nn.LayerNorm(WIDTH)
        self.ff=nn.Sequential(nn.Linear(WIDTH,4*WIDTH,bias=False),nn.GELU(approximate="tanh"),nn.Linear(4*WIDTH,WIDTH,bias=False))
    def forward(self,x):
        b,t,c=x.shape
        q,k,v=self.qkv(self.ln1(x)).view(b,t,3,HEADS,c//HEADS).permute(2,0,3,1,4).unbind(0)
        x=x+self.proj(F.scaled_dot_product_attention(q,k,v,is_causal=True).transpose(1,2).contiguous().view(b,t,c))
        return x+self.ff(self.ln2(x))
class Decoder(nn.Module):
    def __init__(self,vocab):
        super().__init__()
        self.tokens=nn.Embedding(vocab,WIDTH);self.pos=nn.Embedding(CONTEXT,WIDTH)
        self.blocks=nn.ModuleList(Block() for _ in range(LAYERS));self.norm=nn.LayerNorm(WIDTH)
        self.apply(self.init)
    @staticmethod
    def init(m):
        if isinstance(m,(nn.Linear,nn.Embedding)):nn.init.normal_(m.weight,std=.02)
    def forward(self,x):
        y=self.tokens(x)+self.pos(torch.arange(x.shape[1],device=x.device))
        for block in self.blocks:y=block(y)
        return F.linear(self.norm(y),self.tokens.weight)

def batch(data,b,ctx,generator,device):
    ix=torch.randint(0,len(data)-ctx-1,(b,),generator=generator)
    z=data[ix[:,None]+torch.arange(ctx+1)[None,:]].to(device)
    return z[:,:-1],z[:,1:]
@torch.no_grad()
def val(model,data,device):
    model.eval()
    g=torch.Generator().manual_seed(SEED+1)
    losses=[]
    for _ in range(12):
        x,y=batch(data,8,128,g,device)
        losses.append(float(F.cross_entropy(model(x).flatten(0,1),y.flatten())))
    model.train()
    return sum(losses)/len(losses)
@torch.no_grad()
def generate(model,t,q,device,max_new=48):
    model.eval()
    tokens=[1,3,*t.encode(q,add_special_tokens=False).ids,4][-CONTEXT:]
    result=[]
    for _ in range(max_new):
        x=torch.tensor([tokens[-CONTEXT:]],dtype=torch.long,device=device)
        logits=model(x)[0,-1].float()
        logits[0:2]=-torch.inf;logits[3:5]=-torch.inf
        token=int(logits.argmax())
        if token==2:break
        tokens.append(token);result.append(token)
    model.train()
    return t.decode(result,skip_special_tokens=True)
def answer_examples(rows,t):
    x=[];y=[]
    for r in rows:
        prompt=[1,3,*t.encode(r["q"],add_special_tokens=False).ids,4]
        if len(prompt)>96:continue
        answer=[*t.encode(r["a"],add_special_tokens=False).ids,2]
        complete=(prompt+answer)[:CONTEXT+1]
        if len(complete)-len(prompt)<8:continue
        padded=complete+[0]*(CONTEXT+1-len(complete))
        target=padded[1:]
        target=[v if i>=len(prompt)-1 and i<len(complete)-1 else -100 for i,v in enumerate(target)]
        x.append(padded[:-1]);y.append(target)
    if len(x)<100:raise ValueError("insufficient answer examples")
    return torch.tensor(x),torch.tensor(y)

def answer_batch(data,b,g,device):
    x,y=data
    ids=torch.randint(0,len(x),(b,),generator=g)
    return x[ids].to(device),y[ids].to(device)

@torch.no_grad()
def answer_val(model,data,device):
    model.eval();g=torch.Generator().manual_seed(SEED+2)
    numerator=0.0;denominator=0
    for _ in range(16):
        x,y=answer_batch(data,8,g,device)
        numerator+=float(F.cross_entropy(model(x).flatten(0,1),y.flatten(),ignore_index=-100,reduction="sum"))
        denominator+=int((y!=-100).sum())
    model.train()
    return numerator/denominator

def selected_gpu_memory():
    return torch.cuda.mem_get_info()

def run(steps,device,resume=None,tag="v1",sft=False):
    if tag not in ("v1","v2","v3","v4"):raise ValueError("checkpoint tag")
    out=OUT.with_name("boddy-own-language-"+tag)
    if not 1<=steps<=MAX_STEPS:raise ValueError("step budget")
    if out.exists():raise FileExistsError("Use a new version; checkpoint preserved")
    torch.manual_seed(SEED);torch.set_num_threads(4)
    if device=="cuda":
        if not torch.cuda.is_available():raise RuntimeError("CUDA unavailable")
        free,total=torch.cuda.mem_get_info()
        if free<7*1024**3:raise RuntimeError("CUDA busy; defer without stopping another app")
        torch.cuda.set_per_process_memory_fraction(.35)
        torch.backends.cuda.matmul.allow_tf32=True
    rows=load_rows()
    ordered=list(rows["train"]);random.Random(SEED).shuffle(ordered)
    prior=None
    if resume is not None:
        if resume not in ("v1","v2","v3"):raise ValueError("resume tag")
        prior=OUT.with_name("boddy-own-language-"+resume)
        manifest=json.loads((prior/"report.json").read_text(encoding="utf-8"))
        for name,key in (("model.safetensors","model_sha256"),("tokenizer.json","tokenizer_sha256"),("optimizer.safetensors","optimizer_sha256")):
            if sha(prior/name)!=manifest[key]:raise ValueError("checkpoint digest mismatch")
        if sha(CORPUS/"manifest.json")!=manifest["corpus_manifest_sha256"]:raise ValueError("corpus changed")
        t=Tokenizer.from_file(str(prior/"tokenizer.json"))
    else:t=train_tokenizer(ordered)
    checks=["¡Hola, Eddi! ¿Cómo estás?","Hello, Unicode: café ☕","fn main() { println!(\"hola\"); }","\n\tPython: áéíóú"]
    assert all(t.decode(t.encode(s,add_special_tokens=False).ids)==s for s in checks)
    train=stream(ordered,t);held=stream(rows["held"],t)
    model=Decoder(t.get_vocab_size()).to(device)
    opt=torch.optim.AdamW(model.parameters(),lr=.0007,weight_decay=.01)
    g=torch.Generator().manual_seed(SEED)
    if prior is not None:
        model.load_state_dict(load_file(str(prior/"model.safetensors"),device=device))
        saved=load_file(str(prior/"optimizer.safetensors"))
        for name,p in model.named_parameters():
            opt.state[p]={"step":saved[name+".step"].cpu(),"exp_avg":saved[name+".exp_avg"].to(device),"exp_avg_sq":saved[name+".exp_avg_sq"].to(device)}
        g.set_state(saved["rng"])
    before=val(model,held,device)
    teach=answer_examples(ordered,t) if sft else None
    exam=answer_examples(rows["held"],t) if sft else None
    before_answer=answer_val(model,exam,device) if sft else None
    if sft:
        for group in opt.param_groups:group["lr"]=.0003
    print(json.dumps({"phase":"start","parameters":sum(p.numel() for p in model.parameters()),"train_rows":len(ordered),"held_rows":len(rows["held"]),"train_tokens":len(train),"held_tokens":len(held),"initial_loss":before,"device":device}),flush=True)
    start=time.monotonic();ctx=128;bs=16 if device=="cuda" else 4
    progress=[];completed=0;targets=0
    for i in range(1,steps+1):
        if device=="cuda" and i%25==0:
            free,total=selected_gpu_memory()
            external=max(0,total-free-torch.cuda.memory_reserved())
            if free<1536*1024**2 or external>4*1024**3:
                print("GPU memory pressure; checkpoint early",flush=True);break
        if device=="cuda" and i%100==0:
            try:
                temp=int(subprocess.check_output(["nvidia-smi","--query-gpu=temperature.gpu","--format=csv,noheader,nounits"],text=True,timeout=3).splitlines()[0])
                if temp>=82:
                    print("GPU temperature guard; checkpoint early",flush=True);break
            except (OSError,ValueError,subprocess.SubprocessError):pass
        x,y=answer_batch(teach,bs,g,device) if sft else batch(train,bs,ctx,g,device)
        targets+=int((y!=-100).sum()) if sft else bs*ctx
        opt.zero_grad(set_to_none=True)
        with torch.autocast(device_type="cuda",dtype=torch.float16,enabled=False):
            logits=model(x)
            loss=F.cross_entropy(logits.flatten(0,1),y.flatten())
        loss.backward()
        torch.nn.utils.clip_grad_norm_(model.parameters(),1.0)
        opt.step()
        completed=i
        if i%100==0 or i==steps:
            record={"step":i,"train_loss":float(loss.detach()),"seconds":round(time.monotonic()-start,2)}
            progress.append(record);print(json.dumps(record),flush=True)
    after=val(model,held,device)
    after_answer=answer_val(model,exam,device) if sft else None
    prompts=["Hola, ¿cómo estás?","What is a university?","¿Qué es una biblioteca?","Explain why the sky is blue.","¿Para qué sirve Rust?","Tell me a short story about a cat."]
    outputs=[{"question":q,"answer":generate(model,t,q,device)} for q in prompts]
    out.mkdir(parents=True,exist_ok=False)
    save_file({k:v.detach().cpu().contiguous() for k,v in model.state_dict().items()},str(out/"model.safetensors"))
    t.save(str(out/"tokenizer.json"))
    state={"rng":g.get_state()}
    for name,p in model.named_parameters():
        for key in ("step","exp_avg","exp_avg_sq"):
            state[name+"."+key]=opt.state[p][key].detach().cpu().contiguous()
    save_file(state,str(out/"optimizer.safetensors"))
    report={"schema":1,"checkpoint":"Boddy-owned scratch weights","initialization_seed":SEED,"external_base":None,"parameter_count":sum(p.numel() for p in model.parameters()),"vocab":t.get_vocab_size(),"width":WIDTH,"heads":HEADS,"layers":LAYERS,"context":CONTEXT,"device":device,"parent":resume,"optimizer_sha256":sha(out/"optimizer.safetensors"),"updates":completed,"target_tokens":targets,"objective":"answer_only" if sft else "causal_language","sft_train_examples":len(teach[0]) if sft else None,"sft_held_examples":len(exam[0]) if sft else None,"initial_answer_loss":before_answer,"final_answer_loss":after_answer,"train_rows":len(ordered),"held_rows":len(rows["held"]),"train_tokens":len(train),"held_tokens":len(held),"initial_loss":before,"final_held_loss":after,"elapsed_seconds":time.monotonic()-start,"model_sha256":sha(out/"model.safetensors"),"tokenizer_sha256":sha(out/"tokenizer.json"),"corpus_manifest_sha256":sha(CORPUS/"manifest.json"),"roundtrip":len(checks),"progress":progress,"open_questions":outputs,"promoted":False,"scope":"Language data only, not verified knowledge; open questions ungraded; no Qwen invocation"}
    (out/"report.json").write_text(json.dumps(report,ensure_ascii=False,indent=2),encoding="utf-8")
    print(json.dumps(report,ensure_ascii=False),flush=True)
@torch.no_grad()
def infer(tag):
    import sys
    raw=sys.stdin.buffer.read(4097)
    if len(raw)>4096:raise ValueError("request budget")
    q=json.loads(raw)["question"]
    if not isinstance(q,str) or not 1<=len(q.encode("utf-8"))<=1200 or any(v in q for v in SPECIAL):raise ValueError("invalid question")
    root=OUT.with_name("boddy-own-language-"+tag)
    report=json.loads((root/"report.json").read_text(encoding="utf-8"))
    if report["external_base"] is not None:raise ValueError("not independent")
    for name,key in (("model.safetensors","model_sha256"),("tokenizer.json","tokenizer_sha256")):
        if sha(root/name)!=report[key]:raise ValueError("checkpoint digest mismatch")
    torch.set_num_threads(4)
    t=Tokenizer.from_file(str(root/"tokenizer.json"))
    model=Decoder(t.get_vocab_size())
    model.load_state_dict(load_file(str(root/"model.safetensors"),device="cpu"))
    model.eval()
    prefix=[1,3,*t.encode(q,add_special_tokens=False).ids,4][-CONTEXT:]
    tokens=list(prefix);result=[]
    stop="limit"
    for _ in range(64):
        logits=model(torch.tensor([tokens[-CONTEXT:]],dtype=torch.long))[0,-1].float()
        logits[0:2]=-torch.inf;logits[3:5]=-torch.inf
        # Prevent exact repeated trigrams in this experimental interactive mode.
        if len(result)>=2:
            for i in range(len(result)-2):
                if result[i:i+2]==result[-2:]:logits[result[i+2]]=-torch.inf
        token=int(logits.argmax())
        if token==2:stop="eos";break
        tokens.append(token);result.append(token)
    answer=t.decode(result,skip_special_tokens=True).strip()
    print(json.dumps({"content":answer,"checkpoint":tag,"parameters":report["parameter_count"],"prompt_tokens":len(prefix),"completion_tokens":len(result)+int(stop=="eos"),"stop":stop,"experimental":True,"external_base":None},ensure_ascii=True))

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--steps",type=int,default=400)
    p.add_argument("--device",choices=["cpu","cuda"])
    p.add_argument("--infer",action="store_true")
    p.add_argument("--sft",action="store_true")
    p.add_argument("--resume",choices=["v1","v2","v3"])
    p.add_argument("--tag",choices=["v1","v2","v3","v4"],default="v1")
    a=p.parse_args()
    if a.infer:infer(a.tag)
    elif a.device:run(a.steps,a.device,a.resume,a.tag,a.sft)
    else:p.error("--device is required for training")
if __name__=="__main__":main()
