"""Small on-policy GRPO-style pilot with exact, independently verified rewards.
Generated completions are strings only, never code to execute."""
import json,random,time
import torch
from torch.nn import functional as F
from peft import PeftModel
from transformers import AutoModelForCausalLM,AutoTokenizer
from .grpo_school import ROOT,OUT as SCHOOL
from .heavy_student import BASE,SHA,OUT as PREVIOUS
from .pretrained_student import sha
from .transfer_student import evaluate,messages
from .transfer_teacher import grade
from .crux_external import load as crux_load,grade as crux_grade
OUT=ROOT/"data/lab/grpo-student-v1"
SEED=67015
GROUP=4
EPS=.2
BETA=.015

def advantages(reward):
    r=torch.tensor(reward,dtype=torch.float32)
    sd=r.std(unbiased=False)
    return (r-r.mean())/(sd+1e-6)

def completion_logp(model,seq,n):
    # seq = full prompt and one sampled suffix; include EOS, never padding.
    logits=model(input_ids=seq[None,:],use_cache=False).logits[0,n-1:-1,:].float()
    target=seq[n:]
    return -F.cross_entropy(logits,target,reduction="none")

def sample(model,tok,r):
    prefix=tok.apply_chat_template(messages(r),tokenize=False,add_generation_prompt=True)
    inp=tok(prefix,return_tensors="pt",add_special_tokens=False).input_ids.to("cuda")
    n=inp.shape[1]
    eos=model.generation_config.eos_token_id
    eos=set(eos if isinstance(eos,list) else [eos])
    with torch.no_grad():
        batch=model.generate(input_ids=inp,attention_mask=torch.ones_like(inp),max_new_tokens=48,do_sample=True,
            temperature=.9,top_p=.95,num_return_sequences=GROUP,pad_token_id=tok.pad_token_id,use_cache=True)
    seqs=[];texts=[]
    for row in batch:
        suffix=row[n:].tolist()
        stop=next((i+1 for i,t in enumerate(suffix) if t in eos),len(suffix))
        if stop<1:raise ValueError("empty completion")
        seqs.append(row[:n+stop].detach().clone())
        texts.append(tok.decode(suffix[:stop],skip_special_tokens=True))
    return n,seqs,texts

def external(model,tok,data):
    model.eval();tok.padding_side="left";out=[]
    for i in range(0,len(data),4):
        batch=data[i:i+4]
        msgs=[[{"role":"system","content":"Return the exact Python literal only."},{"role":"user","content":r["q"]}] for r in batch]
        texts=[tok.apply_chat_template(m,tokenize=False,add_generation_prompt=True) for m in msgs]
        x=tok(texts,padding=True,return_tensors="pt",add_special_tokens=False).to("cuda")
        with torch.no_grad():
            y=model.generate(**x,max_new_tokens=96,do_sample=False,pad_token_id=tok.pad_token_id,use_cache=True)
        for r,s in zip(batch,tok.batch_decode(y[:,x["input_ids"].shape[1]:],skip_special_tokens=True)):
            out.append({"id":r["group"],"expected":r["a"],"output":s,"correct":crux_grade(s,r["a"])})
    return {"rows":len(out),"correct":sum(x["correct"] for x in out),"scope":"CRUXEval-O 32 pinned samples, literal comparison, not official full metric","items":out}

def main():
    if OUT.exists():raise FileExistsError(OUT)
    prior=PREVIOUS/"adapter"
    if sha(BASE/"model.safetensors")!=SHA or sha(prior/"adapter_model.safetensors")!="8e1503a8c1bc444be26c4d695edaf3f02a8fdb1b29959d9aba1b68ed0c26c931":raise ValueError("source checksum")
    train=json.loads((SCHOOL/"train.json").read_text(encoding="utf8"))
    held=json.loads((SCHOOL/"held.json").read_text(encoding="utf8"))
    external_rows=crux_load()
    assert not ({r["source_code"] for r in train}&{r["source_code"] for r in held})
    rng=random.Random(SEED);rng.shuffle(train);torch.manual_seed(SEED);torch.set_float32_matmul_precision("high")
    deadline=time.monotonic()+240
    while torch.cuda.mem_get_info()[0]<7*2**30:
        if time.monotonic()>deadline:raise RuntimeError("GPU occupied")
        time.sleep(5)
    torch.cuda.set_per_process_memory_fraction(.60)
    tok=AutoTokenizer.from_pretrained(BASE,local_files_only=True,trust_remote_code=False)
    base=AutoModelForCausalLM.from_pretrained(BASE,local_files_only=True,trust_remote_code=False,use_safetensors=True,use_kernels=False,attn_implementation="sdpa",dtype=torch.bfloat16).to("cuda")
    model=PeftModel.from_pretrained(base,prior,is_trainable=True)
    params=[p for p in model.parameters() if p.requires_grad]
    assert all("lora_" in n for n,p in model.named_parameters() if p.requires_grad)
    opt=torch.optim.AdamW(params,lr=1e-5,fused=True)
    OUT.mkdir(parents=True)
    before=evaluate(model,tok,held);ext_before=external(model,tok,external_rows)
    print("BEFORE",before["correct"],"CRUX",ext_before["correct"],flush=True)
    start=time.monotonic();torch.cuda.reset_peak_memory_stats();records=[];updates=0;informative=0;reward_total=0
    # One rollout group per prompt, two optimization passes for informative groups.
    for k,r in enumerate(train,1):
        model.eval()
        n,seqs,texts=sample(model,tok,r)
        rewards=[float(grade(s,r["a"])) for s in texts]
        adv=advantages(rewards);reward_total+=sum(rewards)
        record={"group":r["group"],"rewards":rewards,"outputs":texts,"expected":r["a"],"updated":False}
        if min(rewards)!=max(rewards):
            informative+=1
            with torch.no_grad():
                old=[completion_logp(model,seq,n).detach() for seq in seqs]
                # Frozen Qwen base is the KL reference, prior adapter is policy initializer.
                with model.disable_adapter():
                    ref=[completion_logp(model,seq,n).detach() for seq in seqs]
            for _ in range(2):
                opt.zero_grad(set_to_none=True)
                losses=[]
                for i,seq in enumerate(seqs):
                    p=completion_logp(model,seq,n)
                    ratio=(p-old[i]).clamp(-12,12).exp()
                    a=adv[i].to("cuda")
                    objective=torch.minimum(ratio*a,ratio.clamp(1-EPS,1+EPS)*a)
                    delta=(ref[i]-p).clamp(-10,10)
                    kl=delta.exp()-delta-1
                    loss=(-objective+BETA*kl).mean()/GROUP
                    if not torch.isfinite(loss):raise RuntimeError("nonfinite GRPO loss")
                    loss.backward();losses.append(float(loss.detach()))
                norm=torch.nn.utils.clip_grad_norm_(params,1.)
                if not torch.isfinite(norm):raise RuntimeError("nonfinite GRPO gradient")
                opt.step();updates+=1
            record["updated"]=True;record["loss"]=sum(losses)
        records.append(record)
        if k%8==0:print("GROUP",k,"informative",informative,"updates",updates,"reward",reward_total/(k*GROUP),flush=True)
    torch.cuda.synchronize();elapsed=time.monotonic()-start;peak=torch.cuda.max_memory_allocated()/2**20
    model.save_pretrained(OUT/"adapter",safe_serialization=True)
    after=evaluate(model,tok,held);ext_after=external(model,tok,external_rows)
    result={"scope":"on-policy grouped sampled completions, group-normalized exact reward, clipped policy ratio and sampled KL to frozen base; experimental not promoted",
      "groups":len(records),"group_size":GROUP,"rollouts":len(records)*GROUP,"informative_groups":informative,"optimizer_updates":updates,
      "reward_mean":reward_total/(len(records)*GROUP),"clip":EPS,"kl_weight":BETA,"parameters":sum(p.numel() for p in params),
      "seconds":elapsed,"peak_allocated_mib":peak,"before":before,"after":after,"crux_before":ext_before,"crux_after":ext_after,
      "base_unchanged":sha(BASE/"model.safetensors")==SHA,"adapter_sha256":sha(OUT/"adapter/adapter_model.safetensors")}
    (OUT/"rollouts.json").write_text(json.dumps(records,ensure_ascii=False,indent=2),encoding="utf8")
    (OUT/"report.json").write_text(json.dumps(result,ensure_ascii=False,indent=2),encoding="utf8")
    print(json.dumps({"held_before":before["correct"],"held_after":after["correct"],"crux_before":ext_before["correct"],"crux_after":ext_after["correct"],"informative_groups":informative,"updates":updates,"seconds":elapsed,"peak":peak}),flush=True)
if __name__=="__main__":main()
