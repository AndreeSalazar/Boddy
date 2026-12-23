"""Evidence reader: extract an answer span or abstain. Own decoder backbone only.
SQuAD v2 / SQAC, official article-held split. Does not generate claims.
"""
from __future__ import annotations
import argparse,hashlib,json,random,time,re,unicodedata,subprocess
from pathlib import Path
from collections import Counter
import torch
from torch import nn
from torch.nn import functional as F
from tokenizers import Tokenizer
from safetensors.torch import load_file,save_file
import pyarrow.parquet as pq
if not __package__:
    import sys
    sys.path.insert(0,str(Path(__file__).resolve().parents[2]))
from boddy_lab.evaluation.own_language import Decoder,WIDTH,HEADS,CONTEXT,ROOT,SEED
from boddy_lab.data.own_reader_corpus import OUT as SOURCES,digest
BASE=ROOT/"data/lab/boddy-own-language-v4"
OUT=ROOT/"data/lab/boddy-own-reader-v1"
MAX_ANSWER=24
SEED=80593

def rows_es(split):
    p=SOURCES/"es"/("train.json" if split=="train" else "test.json")
    for article in json.loads(p.read_text(encoding="utf-8"))["data"]:
        for paragraph in article["paragraphs"]:
            for q in paragraph["qas"]:
                yield {"title":article["title"],"context":paragraph["context"],"question":q["question"],"answers":q["answers"],"lang":"es"}
def rows_en(split):
    p=SOURCES/"en"/"squad_v2"/("train-00000-of-00001.parquet" if split=="train" else "validation-00000-of-00001.parquet")
    for batch in pq.ParquetFile(p).iter_batches(batch_size=1024):
        for r in batch.to_pylist():
            a=r["answers"]
            yield {"title":r["title"],"context":r["context"],"question":r["question"],"answers":[{"text":t,"answer_start":i} for t,i in zip(a["text"],a["answer_start"])],"lang":"en"}
def normalize(s):
    s=unicodedata.normalize("NFKC",s).casefold()
    return " ".join(re.findall(r"\w+",s))
def acceptable(s):
    return isinstance(s,str) and not any(t in s for t in ("<pad>","<bos>","<eos>","<user>","<assistant>","\x00"))
def encode(t,row):
    q,c=row["question"],row["context"]
    if not acceptable(q) or not acceptable(c) or len(q)>500 or len(c)>3000:return []
    qids=t.encode(q,add_special_tokens=False).ids
    p=[1,3,*qids,4]
    ce=t.encode(c,add_special_tokens=False)
    cap=CONTEXT-len(p)-1
    if not qids or cap<40 or not ce.ids:return []
    answer_spans=[]
    for a in row["answers"]:
        text=a["text"];s=a["answer_start"];e=s+len(text)
        if not isinstance(s,int) or s<0 or c[s:e]!=text or not text.strip():continue
        starts=[i for i,(x,y) in enumerate(ce.offsets) if x<=s<y]
        ends=[i for i,(x,y) in enumerate(ce.offsets) if x<e<=y]
        if not starts or not ends:continue
        lo=min(starts);hi=max(ends)
        if hi<lo or hi-lo>=MAX_ANSWER:continue
        left=ce.offsets[lo][0];right=ce.offsets[hi][1]
        if normalize(c[left:right])!=normalize(text):continue
        answer_spans.append((lo,hi))
    if row["answers"] and not answer_spans:return []
    # Fixed overlap; windows chosen exclusively by length, never label.
    stride=cap-32
    starts=list(range(0,max(1,len(ce.ids)-cap+1),stride))
    tail=max(0,len(ce.ids)-cap)
    if starts[-1]!=tail:starts.append(tail)
    if len(starts)>16:return []
    uid=hashlib.sha256((row["lang"]+"\0"+row["title"]+"\0"+q+"\0"+c).encode()).hexdigest()
    out=[]
    for off in starts:
        part=ce.ids[off:off+cap];ids=p+part+[2]
        mask=[True]+[False]*(len(p)-1)+[True]*len(part)+[False]
        offsets=[None]*len(p)+list(ce.offsets[off:off+cap])+[None]
        present=[(len(p)+lo-off,len(p)+hi-off) for lo,hi in answer_spans if off<=lo<=hi<off+len(part)]
        start,end=present[0] if present else (0,0)
        n=CONTEXT-len(ids)
        out.append({"uid":uid,"ids":ids+[0]*n,"mask":mask+[False]*n,"offsets":offsets+[None]*n,"start":start,"end":end,"answers":[a["text"] for a in row["answers"]],"question":q,"context":c,"title":row["title"],"lang":row["lang"]})
    if row["answers"] and not any(w["start"] for w in out):return []
    return out
def build(t):
    rng=random.Random(SEED)
    train=[];held=[];fresh=[];counts={}
    for lang,reader in [("es",rows_es),("en",rows_en)]:
        test_raw=list(reader("held"))
        titles=set(normalize(r["title"]) for r in test_raw)
        all_train=[r for r in reader("train") if normalize(r["title"]) not in titles]
        rng.shuffle(all_train);rng.shuffle(test_raw)
        def select(raw,cap):
            out=[];seen=set()
            for r in raw:
                windows=encode(t,r)
                if not windows or windows[0]["uid"] in seen:continue
                seen.add(windows[0]["uid"]);out.extend(windows)
                if len(seen)>=cap:break
            return out,len(seen)
        a,qa=select(all_train,3500)
        exam,qb=select(test_raw,500)
        ids=list(dict.fromkeys(r["uid"] for r in exam))
        diag=set(ids[:250]);new=set(ids[250:])
        b=[r for r in exam if r["uid"] in diag];f=[r for r in exam if r["uid"] in new]
        assert not diag&new and len(new)>=100
        assert qa>500 and qb>100,(lang,qa,qb)
        counts[lang]={"train_questions":qa,"held_questions":len(diag),"fresh_questions":len(new),"train_windows":len(a),"held_windows":len(b),"fresh_windows":len(f),"train_no_answer_windows":sum(x["start"]==0 for x in a),"held_titles":len(titles)}
        assert not ({normalize(r["title"]) for r in a}&titles)
        train+=a;held+=b;fresh+=f
    # Keep training order randomized, exam fixed and disjoint by article title.
    rng.shuffle(train)
    return train,held,fresh,counts
class Reader(nn.Module):
    def __init__(self,t):
        super().__init__()
        self.backbone=Decoder(t.get_vocab_size())
        self.span=nn.Linear(WIDTH,2)
    def forward(self,ids,valid):
        y=self.backbone.tokens(ids)+self.backbone.pos(torch.arange(ids.shape[1],device=ids.device))
        pad=ids.ne(0)[:,None,None,:]
        for block in self.backbone.blocks:
            b,n,c=y.shape
            q,k,v=block.qkv(block.ln1(y)).view(b,n,3,HEADS,c//HEADS).permute(2,0,3,1,4).unbind(0)
            y=y+block.proj(F.scaled_dot_product_attention(q,k,v,attn_mask=pad,is_causal=False).transpose(1,2).contiguous().view(b,n,c))
            y=y+block.ff(block.ln2(y))
        return self.span(self.backbone.norm(y)).masked_fill(~valid[:,:,None],-1e4)
def tensors(rows):
    return tuple(torch.tensor([r[k] for r in rows],dtype=d) for k,d in [("ids",torch.long),("mask",torch.bool),("start",torch.long),("end",torch.long)])
def batch(data,ix,device):
    return tuple(x[ix].to(device) for x in data)
def spans(logits,device,threshold=0):
    n=logits.shape[1];i=torch.arange(n,device=device)
    # Joint start/end within source, no crossing separator or padding.
    valid=(i[None,:]>=i[:,None])&(i[None,:]-i[:,None]<MAX_ANSWER)&(i[:,None]>0)&(i[None,:]>0)
    s=(logits[:,:,0,None]+logits[:,None,:,1]).masked_fill(~valid,-1e9)
    values,flat=s.flatten(1).max(1)
    abstain=logits[:,0,:].sum(1)+threshold>=values
    return torch.where(abstain,0,flat//n),torch.where(abstain,0,flat%n),values-logits[:,0,:].sum(1)
def text_span(row,start,end):
    if start==0:return ""
    a=row["offsets"][start];b=row["offsets"][end]
    if a is None or b is None:return ""
    return row["context"][a[0]:b[1]].strip()
def f1(a,b):
    x=normalize(a).split();y=normalize(b).split()
    if not x or not y:return float(x==y)
    n=sum((Counter(x)&Counter(y)).values())
    return 2*n/(len(x)+len(y))
@torch.no_grad()
def evaluate(model,rows,data,device):
    model.eval();best={}
    for i in range(0,len(rows),24):
        x,m,_,_=batch(data,slice(i,i+24),device);lo,hi,margin=spans(model(x,m),device)
        for row,a,b,score in zip(rows[i:i+24],lo.tolist(),hi.tolist(),margin.tolist()):
            ans=text_span(row,a,b)
            current=best.get(row["uid"])
            if current is None or score>current[0]:best[row["uid"]]=(score,ans,row)
    results=[]
    for _,ans,row in best.values():
        gold=row["answers"] or [""]
        results.append({"lang":row["lang"],"no_answer":not row["answers"],"prediction":ans,"exact":any(normalize(ans)==normalize(z) for z in gold),"f1":max(f1(ans,z) for z in gold),"literal":not ans or ans in row["context"]})
    model.train()
    output={}
    for lang in ("es","en"):
        x=[r for r in results if r["lang"]==lang]
        output[lang]={"total":len(x),"exact":sum(r["exact"] for r in x),"f1":sum(r["f1"] for r in x)/len(x),"literal":sum(r["literal"] for r in x),"abstained":sum(not r["prediction"] for r in x),"answerable":sum(not r["no_answer"] for r in x),"exact_answerable":sum(r["exact"] and not r["no_answer"] for r in x),"unanswerable":sum(r["no_answer"] for r in x),"correct_abstentions":sum(r["no_answer"] and not r["prediction"] for r in x)}
    return output

def run(steps,device,tag="v2"):
    out=OUT.with_name("boddy-own-reader-"+tag)
    if out.exists():raise FileExistsError("preserve own reader checkpoint")
    torch.manual_seed(SEED);torch.set_num_threads(4)
    if device=="cuda":
        free,_=torch.cuda.mem_get_info()
        if free<7*1024**3:raise RuntimeError("GPU occupied")
        torch.cuda.set_per_process_memory_fraction(.35);torch.backends.cuda.matmul.allow_tf32=True
    manifest=json.loads((SOURCES/"manifest.json").read_text(encoding="utf-8"))
    for f in manifest["files"]:
        if digest(SOURCES/f["lang"]/f["file"])!=f["sha256"]:raise ValueError("source digest mismatch")
    report=json.loads((BASE/"report.json").read_text(encoding="utf-8"))
    for file,key in [("model.safetensors","model_sha256"),("tokenizer.json","tokenizer_sha256")]:
        if digest(BASE/file)!=report[key]:raise ValueError("own base digest")
    t=Tokenizer.from_file(str(BASE/"tokenizer.json"))
    train,held,fresh,counts=build(t)
    tr,he,fr=tensors(train),tensors(held),tensors(fresh)
    model=Reader(t).to(device)
    if tag=="v2":
        prior=json.loads((OUT/"report.json").read_text(encoding="utf-8"))
        if digest(OUT/"model.safetensors")!=prior["checkpoint_sha256"]:raise ValueError("prior digest")
        model.load_state_dict(load_file(str(OUT/"model.safetensors"),device=device))
    else:
        model.backbone.load_state_dict(load_file(str(BASE/"model.safetensors"),device=device))
    g=torch.Generator().manual_seed(SEED)
    opt=torch.optim.AdamW(model.parameters(),lr=.00035,weight_decay=.01)
    initial=evaluate(model,held,he,device)
    initial_fresh=evaluate(model,fresh,fr,device)
    print(json.dumps({"counts":counts,"initial":initial,"parameters":sum(p.numel() for p in model.parameters())}),flush=True)
    start=time.monotonic();done=0
    bs=24 if device=="cuda" else 4
    positive=torch.nonzero(tr[2]!=0).flatten();negative=torch.nonzero(tr[2]==0).flatten()
    for i in range(1,steps+1):
        if device=="cuda" and i%25==0:
            free,total=torch.cuda.mem_get_info()
            if free<1536*1024**2 or total-free-torch.cuda.memory_reserved()>4*1024**3:break
        if device=="cuda" and i%100==0:
            try:
                temp=int(subprocess.check_output(["nvidia-smi","--query-gpu=temperature.gpu","--format=csv,noheader,nounits"],text=True,timeout=3).splitlines()[0])
                if temp>=82:break
            except (OSError,ValueError,subprocess.SubprocessError):pass
        if tag=="v2":
            np=bs*3//4;nn=bs-np
            ix=torch.cat([positive[torch.randint(0,len(positive),(np,),generator=g)],negative[torch.randint(0,len(negative),(nn,),generator=g)]])
        else:ix=torch.randint(0,len(train),(bs,),generator=g)
        x,m,a,b=batch(tr,ix,device)
        opt.zero_grad(set_to_none=True);z=model(x,m)
        loss=(F.cross_entropy(z[:,:,0],a)+F.cross_entropy(z[:,:,1],b))*.5
        if tag=="v2":
            _,_,margin=spans(z,device)
            loss+=.25*F.binary_cross_entropy_with_logits(margin,(a!=0).float())
        loss.backward();torch.nn.utils.clip_grad_norm_(model.parameters(),1);opt.step();done=i
        if i%100==0:print(json.dumps({"step":i,"loss":float(loss.detach()),"seconds":time.monotonic()-start}),flush=True)
    final=evaluate(model,held,he,device)
    final_fresh=evaluate(model,fresh,fr,device)
    out.mkdir(parents=True,exist_ok=False)
    save_file({k:v.detach().cpu().contiguous() for k,v in model.state_dict().items()},str(out/"model.safetensors"))
    output={"schema":1,"base":"boddy-own-language-v4","base_digest":report["model_sha256"],"tokenizer_sha256":report["tokenizer_sha256"],"checkpoint_sha256":digest(out/"model.safetensors"),"manifest_sha256":digest(SOURCES/"manifest.json"),"parameters":sum(p.numel() for p in model.parameters()),"counts":counts,"prior":"v1" if tag=="v2" else None,"positive_fraction":0.75 if tag=="v2" else None,"initial":initial,"final":final,"initial_fresh":initial_fresh,"final_fresh":final_fresh,"updates":done,"samples_seen":done*bs,"device":device,"seconds":time.monotonic()-start,"external_base":None,"promoted":False,"scope":"Reading supplied passages, deterministic overlapping context windows of 192 tokens, all windows aggregated without answer oracle; held article groups; negatives from answer-absent windows and human SQuAD v2; extractive, not general factual accuracy."}
    (out/"report.json").write_text(json.dumps(output,indent=2),encoding="utf-8")
    print(json.dumps(output),flush=True)
@torch.no_grad()
def infer(tag):
    out=OUT.with_name("boddy-own-reader-"+tag)
    import sys
    raw=sys.stdin.buffer.read(8193)
    if len(raw)>8192:raise ValueError("input budget")
    req=json.loads(raw);q,c=req["question"],req["context"]
    if not isinstance(q,str) or not isinstance(c,str) or not 1<=len(q)<=500 or not 1<=len(c)<=3000:raise ValueError("invalid question/context")
    report=json.loads((out/"report.json").read_text(encoding="utf-8"))
    if report["external_base"] is not None or digest(out/"model.safetensors")!=report["checkpoint_sha256"] or digest(BASE/"tokenizer.json")!=report["tokenizer_sha256"]:raise ValueError("checkpoint identity")
    torch.set_num_threads(4)
    tok=Tokenizer.from_file(str(BASE/"tokenizer.json"))
    model=Reader(tok)
    model.load_state_dict(load_file(str(out/"model.safetensors"),device="cpu"))
    model.eval()
    windows=encode(tok,{"question":q,"context":c,"answers":[],"title":"supplied","lang":"input"})
    if not windows:
        print(json.dumps({"answer":"","checkpoint":tag,"status":"outside_budget","external_base":None,"parameters":report["parameters"]}));return
    x,m,_,_=tensors(windows)
    a,b,margin=spans(model(x,m),"cpu")
    k=int(margin.argmax())
    answer=text_span(windows[k],int(a[k]),int(b[k]))
    print(json.dumps({"answer":answer,"checkpoint":tag,"status":"span" if answer else "abstained","external_base":None,"parameters":report["parameters"],"windows":len(windows),"reader_input_tokens":int((x!=0).sum()),"margin":float(margin[k]),"literal":not answer or answer in c},ensure_ascii=True))

if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("--steps",type=int,default=1800);p.add_argument("--device",choices=["cpu","cuda"]);p.add_argument("--infer",action="store_true");p.add_argument("--tag",choices=["v1","v2"],default="v2")
    a=p.parse_args()
    if not 1<=a.steps<=1800:raise ValueError("step budget")
    if a.infer:infer(a.tag)
    elif a.device:run(a.steps,a.device,a.tag)
    else:p.error("--device required")
