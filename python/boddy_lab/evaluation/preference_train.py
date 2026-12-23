"""Reference-relative preference penalty (DPO-style) on verified pairs.
Only positive/negative strings enter the model, never execute them."""
import json,random,time
import torch
from torch.nn import functional as F
from peft import PeftModel
from transformers import AutoTokenizer,AutoModelForCausalLM
from .preference_school import OUT as SCHOOL,ROOT
from .heavy_student import BASE,SHA,OUT as PREVIOUS
from .transfer_school import OUT as TRANSFER
from .transfer_student import evaluate,messages
from .pretrained_student import sha,exam,rows,HELD
OUT=ROOT/"data/lab/preference-train-v1"
BETA=.25
PREFERENCE_WEIGHT=2.
CE_WEIGHT=.5
SEED=918433

def encode(tok,r,answer):
    msg=messages(r)
    prefix=tok(tok.apply_chat_template(msg,tokenize=False,add_generation_prompt=True),add_special_tokens=False)["input_ids"]
    ids=tok(tok.apply_chat_template(msg+[{"role":"assistant","content":answer}],tokenize=False,add_generation_prompt=False),add_special_tokens=False)["input_ids"]
    if ids[:len(prefix)]!=prefix or len(ids)>384:raise ValueError("invalid preference tokens")
    return ids,[-100]*len(prefix)+ids[len(prefix):]

def batch_pair(tok,r):
    enc=[encode(tok,r,r["a"]),encode(tok,r,r["rejected"])]
    width=max(len(ids) for ids,_ in enc)
    x=torch.tensor([ids+[tok.pad_token_id]*(width-len(ids)) for ids,_ in enc],device="cuda")
    mask=torch.tensor([[1]*len(ids)+[0]*(width-len(ids)) for ids,_ in enc],device="cuda")
    y=torch.tensor([labels+[-100]*(width-len(labels)) for _,labels in enc],device="cuda")
    return x,mask,y

def scores(model,batch):
    x,mask,y=batch
    logits=model(input_ids=x,attention_mask=mask,use_cache=False).logits[:,:-1,:].float()
    target=y[:,1:]
    losses=F.cross_entropy(logits.transpose(1,2),target,ignore_index=-100,reduction="none")
    n=(target!=-100).sum(1)
    return -losses.sum(1),n

def measure(model,tok,data):
    model.eval();margins=[]
    with torch.no_grad():
        for r in data:
            p,_=scores(model,batch_pair(tok,r))
            margins.append(float(p[0]-p[1]))
    return {"rows":len(margins),"preferred_correct":sum(m>0 for m in margins),"mean_logprob_margin":sum(margins)/len(margins)}

def main(*, out=OUT, beta=BETA, preference_weight=PREFERENCE_WEIGHT, ce_weight=CE_WEIGHT, strong_challenge=None):
    if out.exists():raise FileExistsError(out)
    prior=PREVIOUS/"adapter"
    if sha(BASE/"model.safetensors")!=SHA:raise ValueError("base hash")
    prior_hash=sha(prior/"adapter_model.safetensors")
    if prior_hash!="8e1503a8c1bc444be26c4d695edaf3f02a8fdb1b29959d9aba1b68ed0c26c931":raise ValueError("prior adapter hash")
    train=json.loads((SCHOOL/"train.json").read_text(encoding="utf8"))
    held=json.loads((SCHOOL/"held.json").read_text(encoding="utf8"))
    fresh=json.loads((SCHOOL/"fresh.json").read_text(encoding="utf8"))
    transfer=json.loads((TRANSFER/"held.json").read_text(encoding="utf8"))
    assert not ({r["source_code"] for r in train}&{r["source_code"] for r in held+fresh+transfer})
    assert all(r["a"]!=r["rejected"] for r in train+held)
    rng=random.Random(SEED);torch.manual_seed(SEED);torch.set_float32_matmul_precision("high")
    deadline=time.monotonic()+240
    while torch.cuda.mem_get_info()[0]<7*2**30:
        if time.monotonic()>deadline:raise RuntimeError("GPU occupied; try when idle")
        print("Waiting for idle GPU",flush=True);time.sleep(5)
    torch.cuda.set_per_process_memory_fraction(.60)
    tok=AutoTokenizer.from_pretrained(BASE,local_files_only=True,trust_remote_code=False)
    base=AutoModelForCausalLM.from_pretrained(BASE,local_files_only=True,trust_remote_code=False,use_safetensors=True,use_kernels=False,attn_implementation="sdpa",dtype=torch.bfloat16).to("cuda")
    model=PeftModel.from_pretrained(base,prior,is_trainable=True)
    trainable=sum(p.numel() for p in model.parameters() if p.requires_grad)
    assert all("lora_" in n for n,p in model.named_parameters() if p.requires_grad)
    out.mkdir(parents=True)
    before=measure(model,tok,held);print("PAIR BEFORE",before,flush=True)
    fresh_before=evaluate(model,tok,fresh);print("FRESH BEFORE",fresh_before["correct"],flush=True)
    additional=[]; retention_rows=[]; additional_before=None; retention_before=None
    if strong_challenge is not None:
        additional=json.loads(strong_challenge.read_text(encoding="utf8"))
        assert not ({r["source_code"] for r in train}&{r["source_code"] for r in additional})
        additional_before=evaluate(model,tok,additional)
        prior_samples=json.loads((PREVIOUS/"samples.json").read_text(encoding="utf8"))["after"]
        lookup={r["q"]:r for r in rows(HELD)}
        for kind in sorted({r["kind"] for r in prior_samples}):
            retention_rows.extend(lookup[r["q"]] for r in [x for x in prior_samples if x["kind"]==kind][:2])
        retention_before=exam(model,tok,retention_rows)
        print("ADDITIONAL BEFORE",additional_before["correct"],"RETENTION",sum(r["exact"] for r in retention_before),flush=True)
    # Frozen reference margins from the exact prior checkpoint.
    refs=[]
    model.eval()
    with torch.no_grad():
        for r in train:
            p,_=scores(model,batch_pair(tok,r));refs.append(float(p[0]-p[1]))
    print("REFERENCE",len(refs),flush=True)
    idx=list(range(len(train)));rng.shuffle(idx)
    opt=torch.optim.AdamW([p for p in model.parameters() if p.requires_grad],lr=3e-5,fused=True)
    model.train();model.config.use_cache=False
    torch.cuda.reset_peak_memory_stats();start=time.monotonic()
    logs=[];p_sum=0.;ce_sum=0.
    for step,i in enumerate(idx,1):
        p,n=scores(model,batch_pair(tok,train[i]))
        margin=(p[0]-p[1])-refs[i]
        pref=-F.logsigmoid(beta*margin);ce=-p[0]/n[0]
        loss=preference_weight*pref+ce_weight*ce
        opt.zero_grad(set_to_none=True);loss.backward()
        torch.nn.utils.clip_grad_norm_([p for p in model.parameters() if p.requires_grad],1.)
        opt.step();p_sum+=float(pref.detach());ce_sum+=float(ce.detach())
        if step%24==0:
            log={"step":step,"preference_loss":p_sum/24,"positive_ce":ce_sum/24};logs.append(log)
            print(log,flush=True);p_sum=ce_sum=0.
    torch.cuda.synchronize();seconds=time.monotonic()-start;peak=torch.cuda.max_memory_allocated()/2**20
    model.config.use_cache=True;model.save_pretrained(out/"adapter",safe_serialization=True)
    after=measure(model,tok,held);fresh_after=evaluate(model,tok,fresh);transfer_after=evaluate(model,tok,transfer)
    additional_after=evaluate(model,tok,additional) if additional else None
    retention_after=exam(model,tok,retention_rows) if retention_rows else None
    result={"scope":"reference-relative mathematical preference penalty; no source generated by models executed; experimental only",
        "beta":beta,"preference_weight":preference_weight,"ce_weight":ce_weight,"pairs":len(train),"parameters":trainable,
        "held_pair_before":before,"held_pair_after":after,"fresh_before":fresh_before,"fresh_after":fresh_after,
        "transfer_after":transfer_after,"seconds":seconds,"peak_allocated_mib":peak,"logs":logs,
        "train_sha256":sha(SCHOOL/"train.json"),"held_sha256":sha(SCHOOL/"held.json"),"fresh_sha256":sha(SCHOOL/"fresh.json"),
        "base_unchanged":sha(BASE/"model.safetensors")==SHA,"prior_unchanged":sha(prior/"adapter_model.safetensors")==prior_hash,
        "adapter_sha256":sha(out/"adapter/adapter_model.safetensors"),"additional_before":additional_before,"additional_after":additional_after,"retention":{"before":sum(r["exact"] for r in retention_before) if retention_before else None,"after":sum(r["exact"] for r in retention_after) if retention_after else None,"rows":len(retention_rows)}}
    (out/"report.json").write_text(json.dumps(result,ensure_ascii=False,indent=2),encoding="utf8")
    print(json.dumps({"before":before,"after":after,"fresh_before":fresh_before["correct"],"fresh_after":fresh_after["correct"],
        "transfer_after":transfer_after["correct"],"additional_after":additional_after["correct"] if additional_after else None,"retention":result["retention"],"seconds":seconds,"peak":peak}),flush=True)
if __name__=="__main__":main()
