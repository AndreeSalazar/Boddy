"""Continue the 1.5B adapter on independently verified output-tracing examples.
Holdout is used only for evaluation; replay protects previous training."""
import json,random,time
from pathlib import Path
import torch
from peft import PeftModel
from transformers import AutoModelForCausalLM,AutoTokenizer
from .transfer_school import ROOT,OUT,SYSTEM
from .transfer_teacher import item,report
from .heavy_student import BASE,SHA as BASE_SHA,OUT as PREVIOUS
from .pretrained_student import rows,TRAIN,HELD,prompt,exam,sha
SEED=913703
RESULT=ROOT/"data/lab/transfer-student-v1"
def messages(r):
    return [{"role":"system","content":SYSTEM},{"role":"user","content":r["q"]}]
def evaluate(model,tok,held):
    model.eval();tok.padding_side="left";items=[]
    for start in range(0,len(held),4):
        batch=held[start:start+4]
        texts=[tok.apply_chat_template(messages(r),tokenize=False,add_generation_prompt=True) for r in batch]
        x=tok(texts,return_tensors="pt",padding=True,add_special_tokens=False).to("cuda")
        begin=time.monotonic()
        with torch.no_grad():
            sequences=model.generate(**x,max_new_tokens=128,do_sample=False,pad_token_id=tok.pad_token_id)
        elapsed=time.monotonic()-begin
        for r,s in zip(batch,tok.batch_decode(sequences[:,x["input_ids"].shape[1]:],skip_special_tokens=True)):
            items.append(item(r,s,round(elapsed/len(batch),3)))
    return report(items)
def main():
    if RESULT.exists():raise FileExistsError(RESULT)
    if sha(BASE/"model.safetensors")!=BASE_SHA:raise ValueError("base checksum")
    prev=PREVIOUS/"adapter"
    prev_hash=sha(prev/"adapter_model.safetensors")
    if prev_hash!="8e1503a8c1bc444be26c4d695edaf3f02a8fdb1b29959d9aba1b68ed0c26c931":raise ValueError("prior adapter checksum")
    trains=json.loads((OUT/"train.json").read_text(encoding="utf-8"))
    held=json.loads((OUT/"held.json").read_text(encoding="utf-8"))
    teacher=json.loads((OUT/"teacher.json").read_text(encoding="utf-8"))
    assert len(trains)==384 and len(held)==24 and not ({r["q"] for r in trains}&{r["q"] for r in held})
    rng=random.Random(SEED)
    # Balanced replay from older curriculum, not earlier held rows.
    old=rows(TRAIN); replay=[]
    for k in sorted({r["kind"] for r in old}):
        part=[r for r in old if r["kind"]==k]
        replay.extend(rng.sample(part,min(32,len(part))))
    pairs=[(messages(r),r["a"]) for r in trains]+[(prompt(r),r["a"]) for r in replay]
    rng.shuffle(pairs);torch.manual_seed(SEED);torch.set_float32_matmul_precision("high")
    deadline=time.monotonic()+240
    while torch.cuda.mem_get_info()[0]<7*2**30:
        if time.monotonic()>deadline:raise RuntimeError("GPU occupied; retry when idle")
        print("Waiting for idle GPU",flush=True);time.sleep(5)
    torch.cuda.set_per_process_memory_fraction(.60)
    tok=AutoTokenizer.from_pretrained(BASE,local_files_only=True,trust_remote_code=False)
    base=AutoModelForCausalLM.from_pretrained(BASE,local_files_only=True,trust_remote_code=False,use_safetensors=True,use_kernels=False,attn_implementation="sdpa",dtype=torch.bfloat16).to("cuda")
    model=PeftModel.from_pretrained(base,prev,is_trainable=True)
    trainable=sum(p.numel() for p in model.parameters() if p.requires_grad)
    assert all("lora_" in n for n,p in model.named_parameters() if p.requires_grad)
    RESULT.mkdir(parents=True)
    before=evaluate(model,tok,held)
    (RESULT/"before.json").write_text(json.dumps(before,indent=2,ensure_ascii=False),encoding="utf-8")
    print("STUDENT BEFORE",before["strict"],before["correct"],flush=True)
    tokenized=[]
    for msgs,answer in pairs:
        p=tok(tok.apply_chat_template(msgs,tokenize=False,add_generation_prompt=True),add_special_tokens=False)["input_ids"]
        ids=tok(tok.apply_chat_template(msgs+[{"role":"assistant","content":answer}],tokenize=False,add_generation_prompt=False),add_special_tokens=False)["input_ids"]
        if len(ids)<=384 and ids[:len(p)]==p:tokenized.append((ids,[-100]*len(p)+ids[len(p):]))
    assert len(tokenized)==len(pairs)
    model.train();model.config.use_cache=False
    opt=torch.optim.AdamW([p for p in model.parameters() if p.requires_grad],lr=5e-5,fused=True)
    torch.cuda.reset_peak_memory_stats();start=time.monotonic();losses=[];n_tokens=0
    for i,(ids,labels) in enumerate(tokenized,1):
        x=torch.tensor([ids],device="cuda");y=torch.tensor([labels],device="cuda")
        n_tokens+=sum(n!=-100 for n in labels)
        loss=model(input_ids=x,labels=y,use_cache=False).loss
        opt.zero_grad(set_to_none=True);loss.backward();torch.nn.utils.clip_grad_norm_([p for p in model.parameters() if p.requires_grad],1);opt.step()
        if i%24==0:losses.append({"step":i,"loss":float(loss.detach())});print(losses[-1],flush=True)
    torch.cuda.synchronize();elapsed=time.monotonic()-start;peak=torch.cuda.max_memory_allocated()/2**20
    model.config.use_cache=True;model.save_pretrained(RESULT/"adapter",safe_serialization=True)
    after=evaluate(model,tok,held)
    # Retention on 2 rows of each previous family, frozen previous exam rows.
    prior=json.loads((PREVIOUS/"samples.json").read_text(encoding="utf-8"))["after"]
    previous_rows=rows(HELD); keep=[]
    for kind in sorted({r["kind"] for r in prior}):
        keep.extend([r for r in prior if r["kind"]==kind][:2])
    byq={r["q"]:r for r in previous_rows}
    retention=exam(model,tok,[byq[r["q"]] for r in keep])
    result={"scope":"new output-tracing exam; curated fixtures executed, never model outputs; no promotion",
        "teacher":teacher,"before":before,"after":after,"training_examples":len(tokenized),"transfer_examples":len(trains),"replay_examples":len(replay),
        "target_tokens":n_tokens,"trainable":trainable,"elapsed_seconds":elapsed,"peak_allocated_mib":peak,"losses":losses,
        "retention":{"rows":len(keep),"before_exact":sum(r["exact"] for r in keep),"after_exact":sum(r["exact"] for r in retention)},
        "base_unchanged":sha(BASE/"model.safetensors")==BASE_SHA,"prior_adapter_unchanged":sha(prev/"adapter_model.safetensors")==prev_hash,
        "new_adapter_sha256":sha(RESULT/"adapter/adapter_model.safetensors")}
    (RESULT/"report.json").write_text(json.dumps(result,ensure_ascii=False,indent=2),encoding="utf-8")
    print(json.dumps({"teacher":teacher["correct"],"before":before["correct"],"after":after["correct"],"retention":result["retention"],"seconds":elapsed,"peak":peak,"parameters":trainable,"rows":len(tokenized)}),flush=True)
if __name__=="__main__":main()
