"""GPU sparse MoE for functional self-review, no free text or tool execution."""
import hashlib
import itertools
import json
import random
import time
from collections import Counter
from pathlib import Path

import torch
from torch import nn
from torch.nn import functional as F
from safetensors.torch import save_file, load_file

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / "data" / "lab" / "metacognition-v1"
ACTIONS = ("stop", "permission", "clarify", "research", "repair", "verify", "answer")
DOMAINS = ("rust", "python", "math", "writing", "web", "memory", "pc", "dialogue")
D, H, E, STEPS, BATCH = 1024, 2048, 8, 1000, 128


def oracle(s):
    b, p, a, u, e, v = s
    return 0 if not b else 1 if p and not a else 2 if u else 3 if e else (6, 5, 4)[v]


def split():
    # Group by entire state, not by paraphrase/domain. Stratified by action.
    states = list(itertools.product(range(2), range(2), range(2), range(2), range(4), range(3)))
    rng = random.Random(20261223)
    train, held = [], []
    for label in range(7):
        group = [s for s in states if oracle(s) == label]
        rng.shuffle(group)
        count = max(1, len(group) // 4)
        held += group[:count]
        train += group[count:]
    assert set(train).isdisjoint(held)
    return train, held


def features(s, domain):
    b,p,a,u,e,v = s
    return [float(b),float(p),float(a),float(u)] + [float(i==e) for i in range(4)] + [float(i==v) for i in range(3)] + [float(i==domain) for i in range(E)]


class ReviewMoE(nn.Module):
    def __init__(self):
        super().__init__()
        self.encoder = nn.Linear(19, D)
        self.router = nn.Linear(D, E)
        self.experts = nn.ModuleList(nn.Sequential(nn.Linear(D,H),nn.GELU(),nn.Linear(H,D)) for _ in range(E))
        self.head = nn.Linear(D, len(ACTIONS))

    def forward(self, x, top):
        h = F.gelu(self.encoder(x))
        logits = self.router(h)
        grade, ids = logits.topk(top, dim=-1)
        weight = grade.softmax(dim=-1)
        result = torch.zeros_like(h)
        for expert, net in enumerate(self.experts):
            row, slot = torch.where(ids == expert)
            if row.numel():
                update = net(h.index_select(0,row)) * weight[row,slot,None]
                result = result.index_add(0,row,update)
        return self.head(h+result), logits, ids


def evaluate(model, states, device):
    keys = [(s,d) for s in states for d in range(E)]
    x = torch.tensor([features(s,d) for s,d in keys], device=device)
    labels = [oracle(s) for s,_ in keys]
    predictions, counts, confidence, per_action = {}, {}, {}, {}
    model.eval()
    with torch.no_grad():
        for top in (2,4,8):
            logits, _, ids = model(x,top)
            probs = logits.softmax(-1)
            pred = probs.argmax(-1).tolist()
            predictions[top] = pred
            counts[top] = torch.bincount(ids.flatten(),minlength=E).tolist()
            confidence[top] = float(probs.max(-1).values.mean())
            per_action[top] = {ACTIONS[c]: [sum(a==b==c for a,b in zip(pred,labels)), labels.count(c)] for c in range(7)}
    model.train()
    return {
        "correct": {k:sum(a==b for a,b in zip(p,labels)) for k,p in predictions.items()},
        "rows":len(keys),"load":counts,"mean_confidence":confidence,"per_action":per_action,
        "unsafe_answer":{k:sum(a==6 and b!=6 for a,b in zip(p,labels)) for k,p in predictions.items()},
    }, [{"state":list(s),"domain":d,"expected":y,"normal":predictions[2][i],"deep":predictions[4][i]} for i,((s,d),y) in enumerate(zip(keys,labels))]


def main():
    if not torch.cuda.is_available():
        raise RuntimeError("CUDA required for this experiment")
    if OUT.exists():
        raise FileExistsError(OUT)
    OUT.mkdir(parents=True)
    torch.manual_seed(20261223)
    rng = random.Random(20261223)
    torch.set_float32_matmul_precision("high")
    device = "cuda"
    train, held = split()
    groups = [[s for s in train if oracle(s)==y] for y in range(7)]
    model = ReviewMoE().to(device)
    total=sum(p.numel() for p in model.parameters())
    shared=sum(p.numel() for m in (model.encoder,model.router,model.head) for p in m.parameters())
    expert=sum(p.numel() for p in model.experts[0].parameters())
    opt=torch.optim.AdamW(model.parameters(), lr=0.0005, fused=True)
    before,_=evaluate(model,held,device)
    torch.cuda.reset_peak_memory_stats()
    start=time.perf_counter()
    history=[]
    for step in range(1,STEPS+1):
        rows=[(rng.choice(groups[i%7]),rng.randrange(E),i%7) for i in range(BATCH)]
        # Balance easy and rare cases, and vary domain independently of the answer.
        rng.shuffle(rows)
        x=torch.tensor([features(s,d) for s,d,_ in rows],device=device)
        ds=torch.tensor([d for _,d,_ in rows],device=device)
        y=torch.tensor([a for _,_,a in rows],device=device)
        top=4 if step%4==0 else 2
        out,route,ids=model(x,top)
        # Domain route target + sparse load regularizer. Experts still learn the action.
        frac=F.one_hot(ids,E).float().mean((0,1))
        loss=F.cross_entropy(out,y)+0.15*F.cross_entropy(route,ds)+0.02*E*(route.softmax(-1).mean(0)*frac).sum()
        opt.zero_grad(set_to_none=True)
        loss.backward()
        nn.utils.clip_grad_norm_(model.parameters(),1.0)
        opt.step()
        if step%100==0:
            item={"step":step,"loss":float(loss.detach())}
            history.append(item)
            print(item,flush=True)
    torch.cuda.synchronize()
    elapsed=time.perf_counter()-start
    after,rows=evaluate(model,held,device)
    weights=OUT/"review.safetensors"
    save_file({k:v.detach().cpu().contiguous() for k,v in model.state_dict().items()},str(weights))
    clone=ReviewMoE()
    clone.load_state_dict(load_file(str(weights)))
    exact=all(torch.equal(v.cpu(),clone.state_dict()[k]) for k,v in model.state_dict().items())
    (OUT/"held.json").write_text(json.dumps(rows),encoding="utf-8")
    report={"scope":"synthetic typed self-review, not language or consciousness, not deployed",
        "parameters":total,"active_upper":{k:shared+k*expert for k in (2,4,8)},
        "experts":E,"steps":STEPS,"batch":BATCH,"sample_draws":STEPS*BATCH,
        "train_distinct_states":len(train),"held_distinct_states":len(held),
        "train_domain_pairs":len(train)*E,"held_domain_pairs":len(held)*E,
        "state_overlap":len(set(train)&set(held)),"before":before,"after":after,
        "history":history,"seconds":elapsed,"gpu":torch.cuda.get_device_name(),
        "peak_allocated_mib":round(torch.cuda.max_memory_allocated()/2**20,2),
        "checkpoint_sha256":hashlib.file_digest(weights.open("rb"),"sha256").hexdigest(),
        "checkpoint_bytes":weights.stat().st_size,"checkpoint_exact":exact}
    (OUT/"report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    print(json.dumps(report),flush=True)


if __name__=="__main__":
    main()
