"""Fresh original Rust/Python tasks for on-policy reward training."""
import random,json,tempfile,threading,time
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
from .transfer_school import ROOT,case,execute_fixture
from boddy_lab.verification.python_trace import trace
OUT=ROOT/"data/lab/grpo-school-v1"
def main():
    if OUT.exists():raise FileExistsError(OUT)
    OUT.mkdir(parents=True)
    rng=random.Random(67014);rows=[]
    for i in range(40):
        a,b,c,d=rng.sample(range(2,33),4)
        k=i%4
        rust=[
            f'let a=[{a},{b},{c}]; println!("{{}}",a.iter().map(|x|x+{d}).sum::<i32>());',
            f'let mut x={a}; for i in 0..3 {{x+=i+{b};}} println!("{{x}}");',
            f'let v=vec![{a},{b},{c}]; println!("{{}}",v.iter().rev().take(2).sum::<i32>());',
            f'let a=Some({a}); println!("{{}}",a.map(|n|n+{b}).unwrap_or(0));'
        ][k]
        py=[
            f'a=[{a},{b},{c}]; print(sum(x+{d} for x in a))',
            f'x={a}\nfor i in range(3): x+=i+{b}\nprint(x)',
            f'a=[{a},{b},{c}]; b=a; b.append({d}); print(len(a),a[-1])',
            f'd={{"x":{a},"y":{b}}}; d["x"]+=d.pop("y"); print(d["x"])'
        ][k]
        split="train" if i<32 else "held"
        rows.extend([case("rust",rust,f"grpo-rust-{i}",split),case("python",py,f"grpo-python-{i}",split)])
    lock=threading.Lock(); active=0;peak=0;ids=set();begin=time.monotonic()
    with tempfile.TemporaryDirectory(dir=OUT) as d:
        tmp=Path(d)
        def work(x):
            nonlocal active,peak
            i,r=x
            with lock:
                active+=1;peak=max(peak,active);ids.add(threading.get_ident())
            try:
                answer=execute_fixture(r,tmp,i)
                if answer=="ERROR":raise ValueError("invalid original fixture")
                if r["lang"]=="python":
                    t=trace(r["source_code"])
                    if t["status"]!="verified_subset" or t["output"]!=answer:raise ValueError("independent trace mismatch")
                return dict(r,a=answer)
            finally:
                with lock:active-=1
        with ThreadPoolExecutor(max_workers=12) as pool:data=list(pool.map(work,enumerate(rows)))
    train=[r for r in data if r["split"]=="train"];held=[r for r in data if r["split"]=="held"]
    assert not ({r["source_code"] for r in train}&{r["source_code"] for r in held})
    for name,part in [("train",train),("held",held)]:
        (OUT/(name+".json")).write_text(json.dumps(part,ensure_ascii=False,indent=2),encoding="utf8")
    proof={"verified":len(data),"train":len(train),"held":len(held),"workers":len(ids),"peak_concurrent":peak,"seconds":time.monotonic()-begin}
    (OUT/"proof.json").write_text(json.dumps(proof,indent=2),encoding="utf8")
    print(proof,flush=True)
if __name__=="__main__":main()
