"""Parallel proof workers prepare preference pairs; no generated source executed."""
import json,random,threading,tempfile,time
from concurrent.futures import ThreadPoolExecutor
from .transfer_school import ROOT,OUT as SOURCE,case,execute_fixture
OUT=ROOT/"data/lab/preference-school-v1"
WORKERS=12
def negative(answer,i):
    if answer=="ERROR":return str(i%7+1)
    if i%5==0:return "ERROR"
    try:return str(int(answer)+(1 if i%2 else -1))
    except ValueError:pass
    # Deterministic plausible perturbation of a numeric list/line.
    import re
    hit=re.search(r"-?\d+",answer)
    if hit:
        out=answer[:hit.start()]+str(int(hit.group())+1)+answer[hit.end():]
        if out!=answer:return out
    return answer+"?"
def prepare():
    if OUT.exists():raise FileExistsError(OUT)
    OUT.mkdir(parents=True)
    old=json.loads((SOURCE/"train.json").read_text(encoding="utf-8"))
    extra=[]
    for i in range(16):
        extra.append(case("rust",f'let s=String::from("n{i}"); let t=s; println!("{{}}",s);',f"error-rust-{i}","train"))
        extra.append(case("python",f'a=[{i}]; print(a[2])',f"error-python-{i}","train"))
    fresh=[
        ("rust",'let v=vec![3,6,9]; let s:i32=v.iter().skip(1).map(|x|x*2).sum(); println!("{s}");'),
        ("rust",'let mut x=21; let p=&mut x; *p*=2; println!("{x}");'),
        ("rust",'let a=[5,4,8,3]; println!("{}",a.iter().copied().filter(|x|*x>4).sum::<i32>());'),
        ("rust",'let a:Option<i32>=Some(7); println!("{}",a.and_then(|n|Some(n+5)).unwrap_or(0));'),
        ("rust",'let s=String::from("ñandú"); println!("{} {}",s.len(),s.chars().count());'),
        ("rust",'let v=[4,9,12]; println!("{:?}",v.get(4));'),
        ("rust",'let r=Result::<i32,&str>::Err("x"); println!("{}",r.unwrap_or(22));'),
        ("rust",'let a=[1,2]; println!("{}",a[3]);'),
        ("python",'a=[3,6,9]; b=a; b[0]=5; print(a[0],sum(a))'),
        ("python",'d={"x":5,"y":2}; print(d.pop("x")+d.get("y",0),len(d))'),
        ("python",'a=[1,3,5,7,9]; print(a[::-2])'),
        ("python",'print(sum(i*x for i,x in enumerate([4,8,12]) if i>0))'),
        ("python",'a=[2,4]; b=a[:]; b+= [6]; print(a,b)'),
        ("python",'print(len("ñandú".encode("utf-8")),len("ñandú"))'),
        ("python",'x=3\nfor i in range(2,5): x+=i*x\nprint(x)'),
        ("python",'print([1][3])')]
    held=[case(l,s,f"fresh-{l}-{i}","fresh") for i,(l,s) in enumerate(fresh)]
    work=old+extra+held
    lock=threading.Lock();active=0;peak=0;workers=set()
    started=time.monotonic()
    with tempfile.TemporaryDirectory(dir=OUT) as d:
        from pathlib import Path
        tmp=Path(d)
        def verify(pair):
            nonlocal active,peak
            i,r=pair
            with lock:
                active+=1;peak=max(peak,active);workers.add(threading.get_ident())
            try:
                value=execute_fixture(r,tmp,i)
                if "a" in r and value!=r["a"]:raise ValueError("oracle disagreement "+r["group"])
                if r["group"].startswith("error-") and value!="ERROR":raise ValueError("expected failure")
                return dict(r,a=value)
            finally:
                with lock:active-=1
        with ThreadPoolExecutor(max_workers=WORKERS) as pool:
            verified=list(pool.map(verify,enumerate(work)))
    pool=[r for r in verified if r["split"]=="train"];fresh=[r for r in verified if r["split"]=="fresh"]
    rng=random.Random(918433);rng.shuffle(pool)
    pairs=[dict(r,rejected=negative(r["a"],i)) for i,r in enumerate(pool)]
    assert all(r["a"]!=r["rejected"] for r in pairs)
    train=pairs[:288];prefheld=pairs[288:336]
    assert not ({r["group"] for r in train}&{r["group"] for r in prefheld})
    assert not ({r["source_code"] for r in train}&{r["source_code"] for r in fresh})
    for name,data in [("train",train),("held",prefheld),("fresh",fresh)]:
        (OUT/(name+".json")).write_text(json.dumps(data,ensure_ascii=False,indent=2),encoding="utf-8")
    proof={"verified_programs":len(verified),"parallel_workers":len(workers),"max_concurrent":peak,"seconds":time.monotonic()-started,
        "train_pairs":len(train),"held_pairs":len(prefheld),"fresh_programs":len(fresh),"scope":"only authored fixtures; no model code executed"}
    (OUT/"proof.json").write_text(json.dumps(proof,indent=2),encoding="utf-8")
    print(json.dumps(proof),flush=True)
if __name__=="__main__":prepare()
