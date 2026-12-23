"""Offline integration test for the optional Python LLM environment.
Does not download model weights, execute model-generated code, or alter Rust checkpoints.
"""
from __future__ import annotations
import hashlib
import importlib.metadata
import json
import os
import tempfile
from pathlib import Path

ROOT=Path(__file__).resolve().parents[2]
PACKAGES=("torch","numpy","scipy","pyarrow","datasets","huggingface-hub","tokenizers",
          "safetensors","transformers","sentencepiece","accelerate","peft","trl","evaluate")
def read_rows(path):
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line]
def data_test(folder):
    import pyarrow as pa
    import pyarrow.parquet as pq
    from datasets import Dataset
    train=read_rows(ROOT/"training/corpora/boddy-python-lab-v1.jsonl")
    held=read_rows(ROOT/"training/corpora/boddy-python-lab-held-v1.jsonl")
    result={}
    for name,rows in [("train",train),("held",held)]:
        ds=Dataset.from_list(rows)
        path=folder/f"{name}.parquet"
        ds.to_parquet(str(path))
        tab=pq.read_table(path)
        recovered=[{k:v for k,v in r.items() if v is not None} for r in tab.to_pylist()]
        if recovered!=rows:raise RuntimeError("Parquet roundtrip mismatch")
        result[name]={"rows":len(rows),"bytes":path.stat().st_size,"sha256":hashlib.sha256(path.read_bytes()).hexdigest()}
    if {(r["kind"],r["q"]) for r in train}&{(r["kind"],r["q"]) for r in held}:raise RuntimeError("holdout overlap")
    return train,held,result
def tokenizer_test(train,held,folder):
    from tokenizers import Tokenizer, models, trainers, pre_tokenizers, decoders
    tokenizer=Tokenizer(models.BPE(unk_token="<unk>"))
    tokenizer.pre_tokenizer=pre_tokenizers.ByteLevel(add_prefix_space=False)
    tokenizer.decoder=decoders.ByteLevel()
    tokenizer.train_from_iterator((x for r in train for x in (r["q"],r["a"])),trainer=trainers.BpeTrainer(vocab_size=4096,min_frequency=2,initial_alphabet=pre_tokenizers.ByteLevel.alphabet(),special_tokens=["<pad>","<unk>"]))
    tokenizer.save(str(folder/"tokenizer.json"))
    restored=Tokenizer.from_file(str(folder/"tokenizer.json"))
    texts=[x for r in held for x in (r["q"],r["a"])]+["Hola, ¡qué tal! 😀\nRust y Python\t123"]
    correct=sum(restored.decode(restored.encode(t).ids)==t for t in texts)
    if correct!=len(texts):raise RuntimeError("Tokenizer roundtrip failed")
    return {"vocab":restored.get_vocab_size(),"roundtrip":correct,"total":len(texts),"training_rows":len(train),"held_only_for_test":True}
def math_and_lora(folder):
    import numpy as np
    import torch
    from safetensors.torch import save_file,load_file
    from transformers import LlamaConfig,AutoModelForCausalLM
    from peft import LoraConfig,get_peft_model,TaskType
    import accelerate,trl,evaluate,sentencepiece
    from huggingface_hub import HfApi
    # Import sanity: no requests sent to a Hub or model API.
    _=(accelerate,trl,evaluate,sentencepiece,HfApi)
    cuda=torch.cuda.is_available()
    available=torch.cuda.mem_get_info()[0] if cuda else 0
    device="cuda" if cuda and available>=1024**3 else "cpu"
    torch.manual_seed(7)
    if device=="cuda":torch.cuda.manual_seed_all(7)
    x=torch.tensor([[0.5,1.0],[2.0,-0.5]],device=device,requires_grad=True)
    w=torch.tensor([[1.,-2.],[3.,0.25]],device=device)
    y=x@w;loss=y.square().sum();loss.backward()
    a=x.detach().cpu().numpy();b=w.cpu().numpy();oracle=2*(a@b)@b.T
    delta=float(np.max(np.abs(x.grad.cpu().numpy()-oracle)))
    if delta>1e-5:raise RuntimeError("Tensor gradient mismatch")
    cfg=LlamaConfig(vocab_size=64,hidden_size=32,intermediate_size=64,num_hidden_layers=2,num_attention_heads=4,num_key_value_heads=2,max_position_embeddings=64,pad_token_id=0,bos_token_id=1,eos_token_id=2)
    model=AutoModelForCausalLM.from_config(cfg).to(device)
    peft_model=get_peft_model(model,LoraConfig(r=4,lora_alpha=8,target_modules=["q_proj","v_proj"],task_type=TaskType.CAUSAL_LM))
    total=sum(p.numel() for p in peft_model.parameters())
    active=sum(p.numel() for p in peft_model.parameters() if p.requires_grad)
    if not 0<active<total:raise RuntimeError("LoRA parameter gate")
    frozen={n:p.detach().clone() for n,p in peft_model.named_parameters() if not p.requires_grad}
    ids=torch.tensor([[1,5,6,7,8,5,6,7,8,2]]*4,device=device)
    opt=torch.optim.AdamW((p for p in peft_model.parameters() if p.requires_grad),lr=0.015)
    peft_model.train()
    before=float(peft_model(input_ids=ids,labels=ids).loss.detach())
    for _ in range(40):
        opt.zero_grad(set_to_none=True)
        loss=peft_model(input_ids=ids,labels=ids).loss
        loss.backward()
        opt.step()
    peft_model.eval()
    with torch.no_grad():after=float(peft_model(input_ids=ids,labels=ids).loss)
    intact=all(torch.equal(p.detach(),frozen[n]) for n,p in peft_model.named_parameters() if not p.requires_grad)
    adapter={n:p.detach().cpu().contiguous() for n,p in peft_model.named_parameters() if p.requires_grad}
    target=folder/"adapter.safetensors";save_file(adapter,str(target));loaded=load_file(str(target))
    equal=set(adapter)==set(loaded) and all(torch.equal(adapter[k],loaded[k]) for k in adapter)
    if not (after<before and intact and equal):raise RuntimeError("LoRA proof failed")
    return {"device":device,"cuda_available":cuda,"cuda_version":torch.version.cuda,"gpu":torch.cuda.get_device_name(0) if cuda else None,"gradient_abs_error":delta,"tiny_llama_parameters":total,"lora_trainable":active,"updates":40,"loss_before":before,"loss_after":after,"base_weights_unchanged":intact,"safetensors_roundtrip_exact":equal,"random_initialization":True}
def verify():
    # Test data only; caches scoped to project, no existing LLM is loaded.
    cache=ROOT/"data/cache/python-stack"
    cache.mkdir(parents=True,exist_ok=True)
    os.environ["HF_HOME"]=str(cache/"hf")
    os.environ["HF_HUB_OFFLINE"]="1"
    os.environ["HF_DATASETS_OFFLINE"]="1"
    os.environ["HF_HUB_DISABLE_TELEMETRY"]="1"
    with tempfile.TemporaryDirectory(prefix="proof-",dir=cache) as td:
        folder=Path(td)
        train,held,data=data_test(folder)
        tokenizer=tokenizer_test(train,held,folder)
        math=math_and_lora(folder)
    return {"passed":True,"versions":{p:importlib.metadata.version(p) for p in PACKAGES},"parquet":data,"tokenizer":tokenizer,"torch_lora":math,"scope":"Offline proof with existing synthetic corpus and randomly initialized tiny Llama, not a trained general LLM."}
if __name__=="__main__":
    print(json.dumps(verify(),ensure_ascii=False))
