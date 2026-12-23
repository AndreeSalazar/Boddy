"""Original output prediction curriculum. Never execute model outputs."""
import json,random,subprocess,sys,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[3]
SYSTEM="Predict the result of this code. Output only the exact printed text, or ERROR if the program fails. No Markdown or explanation."
OUT=ROOT/"data/lab/transfer-school-v1"
def case(lang,body,group,split):
    src="fn main() {\n"+body+"\n}" if lang=="rust" else body
    return {"lang":lang,"source_code":src,"group":group,"split":split,"q":f"What does this {lang} program print? Return only its output, or ERROR if it fails.\n"+src}
def curriculum():
    rng=random.Random(913702);rows=[]
    for k in range(24):
        a,b,c,d=rng.sample(range(4,48),4)
        rust=[
          f'let a=[{a},{b},{c},{d}]; let s:i32=a.iter().filter(|&&x|x%2==0).map(|x|x+3).sum(); println!("{{s}}");',
          f'let a=Some({a}); let b=a.map(|x| x*2).unwrap_or({b}); println!("{{b}}");',
          f'let mut v=vec![{a},{b}]; v.push({c}); let x=v.pop().unwrap(); println!("{{}} {{}}",v.len(),x);',
          f'let a=[{a},{b},{c}]; let b=&a[1..]; println!("{{}} {{}}",b.len(),b[0]);',
          f'let mut n={a}; {{let p=&mut n; *p+={b};}} println!("{{n}}");',
          f'let s=String::from("r{k}"); let t=s.clone(); println!("{{}} {{}}",s.len(),t.len());',
          f'let n:i32={a}; let r=n.checked_add({b}).unwrap_or(0); println!("{{r}}");',
          f'let a=[{a},{b},{c}]; let n=a.iter().enumerate().map(|(i,v)|i as i32+v).sum::<i32>(); println!("{{n}}");']
        py=[
          f'a=[{a},{b},{c},{d}]; print(sum(x+3 for x in a if x%2==0))',
          f'a=[{a},{b}]; b=a[:]; b.append({c}); print(len(a),len(b))',
          f'a=[{a},{b}]; a.append({c}); print(len(a),a.pop())',
          f'a=[{a},{b},{c},{d}]; print(a[1:3])',
          f'd={{"a":{a},"b":{b}}}; d["a"]+={c}; print(d.get("a"),d.get("z",0))',
          f'a=[{a},{b},{c}]; print(sum(i+x for i,x in enumerate(a)))',
          f'print("{a}:{b}:{c}".split(":")[1])',
          f'a=[{a},{b},{c}]; print(sorted(a)[1])']
        for i,body in enumerate(rust):rows.append(case("rust",body,f"rust-{i}-{k}","train"))
        for i,body in enumerate(py):rows.append(case("python",body,f"python-{i}-{k}","train"))
    rust=[
        'let a=[3,9,12,5]; let s:i32=a.iter().enumerate().filter(|(i,_)|i%2==0).map(|(_,v)|v*2).sum(); println!("{s}");',
        'let mut v=vec![1,4,7]; let x=v.remove(1); v.insert(0,x+2); println!("{:?}",v);',
        'let r:Result<i32,&str>=Ok(9); println!("{}",r.map(|x|x+7).unwrap_or(0));',
        'let a:Option<i32>=None; println!("{}",a.or(Some(19)).map(|x|x/2).unwrap_or(0));',
        'let a=[8,2,4,6]; let b=&a[1..3]; println!("{}",b.iter().product::<i32>());',
        'let s=String::from("café"); println!("{} {}",s.len(),s.chars().count());',
        'let mut x=18; let inc=|n:&mut i32|*n+=4; inc(&mut x); inc(&mut x); println!("{x}");',
        'let a=[2,3,5]; println!("{}",a.iter().fold(1,|acc,x|acc*(*x+1)));',
        'let v=vec![6,8,10]; let s:i32=v.iter().rev().take(2).sum(); println!("{s}");',
        'let s=String::from("test"); let t=s; println!("{}",s);',
        'let a=[1,4,9,16]; println!("{}",a.get(5).copied().unwrap_or(31));',
        'let n:i8=120; println!("{:?}",n.checked_add(15));']
    py=[
        'a=[1,4,9]; b=a; b.append(16); c=a[1:]; c.pop(); print(len(a),c)',
        'd={"x":2,"y":7}; d["x"]=d.get("x",0)+d.pop("y"); print(d["x"],len(d))',
        'v=[2,5,7,10]; print(sum(i*x for i,x in enumerate(v) if x%2==0))',
        'a=[10,20,30,40,50]; print(a[-2::-2])',
        'x=8\nfor n in range(1,4): x=x*2-n\nprint(x)',
        'a=[(2,"b"),(1,"z"),(2,"a")]; print(sorted(a)[-1][1])',
        'a={1,3,5}; b={3,5,9}; print(sorted(a^b))',
        's="café"; print(len(s),len(s.encode("utf-8")))',
        'def f(a):\n    a=a+[7]\n    return len(a)\nv=[1,2]; print(f(v),len(v))',
        'print(3//0)',
        'print([x for x in range(2,9) if x%3==1])',
        'def f(*args):\n    return sum(args[1:])\nprint(f(4,6,8))']
    for i,b in enumerate(rust):rows.append(case("rust",b,f"challenge-rust-{i}","held"))
    for i,b in enumerate(py):rows.append(case("python",b,f"challenge-python-{i}","held"))
    return rows
def execute_fixture(r,tmp,i):
    if r["lang"]=="python":
        p=subprocess.run([sys.executable,"-I","-c",r["source_code"]],capture_output=True,encoding="utf-8",timeout=10)
    else:
        src=tmp/f"case{i}.rs";exe=tmp/f"case{i}.exe";src.write_text(r["source_code"],encoding="utf-8")
        p=subprocess.run(["rustc","--edition","2021",str(src),"-o",str(exe)],capture_output=True,encoding="utf-8",timeout=30)
        if p.returncode:return "ERROR"
        p=subprocess.run([str(exe)],capture_output=True,encoding="utf-8",timeout=10)
    return p.stdout.strip() if p.returncode==0 else "ERROR"
def freeze():
    if OUT.exists():raise FileExistsError(OUT)
    OUT.mkdir(parents=True);rows=curriculum()
    with tempfile.TemporaryDirectory(dir=OUT) as d:
        tmp=Path(d)
        tr=[r for r in rows if r["split"]=="train" and r["lang"]=="rust"]
        src=tmp/"train.rs";exe=tmp/"train.exe"
        source="\n".join("mod m"+str(i)+" {pub "+r["source_code"]+"}" for i,r in enumerate(tr))
        source+="\nfn main(){\n"+"\n".join(f"println!(\"@CASE{i}@\");m{i}::main();" for i in range(len(tr)))+"\n}"
        src.write_text(source,encoding="utf-8")
        p=subprocess.run(["rustc","--edition","2021",str(src),"-o",str(exe)],capture_output=True,encoding="utf-8",timeout=90)
        if p.returncode:raise ValueError(p.stderr[:2000])
        p=subprocess.run([str(exe)],capture_output=True,encoding="utf-8",timeout=10,check=True)
        lines=p.stdout.splitlines()
        if len(lines)!=2*len(tr):raise ValueError("fixture shape")
        for i,r in enumerate(tr):
            if lines[i*2]!=f"@CASE{i}@":raise ValueError("fixture boundary")
            r["a"]=lines[i*2+1]
        for i,r in enumerate(rows):
            if "a" not in r:r["a"]=execute_fixture(r,tmp,i)
    train=[r for r in rows if r["split"]=="train"];held=[r for r in rows if r["split"]=="held"]
    assert not ({r["q"] for r in train}&{r["q"] for r in held})
    assert all(r["a"]!="ERROR" for r in train)
    assert sum(r["a"]=="ERROR" for r in held)==2
    for name,data in [("train",train),("held",held)]:
        (OUT/(name+".json")).write_text(json.dumps(data,ensure_ascii=False,indent=2),encoding="utf-8")
    print(len(train),len(held),flush=True)
if __name__=="__main__":freeze()
