"""Fresh challenge for a controlled stronger-preference ablation."""
import json,tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from .transfer_school import ROOT,case,execute_fixture
OUT=ROOT/"data/lab/preference-strong-v1-challenge.json"
def main():
    if OUT.exists():raise FileExistsError(OUT)
    rust=[
      'let a=[3,6,8,11]; let n:i32=a.iter().filter(|&&x|x>5).map(|x|x-2).sum(); println!("{n}");',
      'let mut v=vec![2,4]; v.insert(1,9); println!("{:?}",v);',
      'let n:Option<i32>=Some(12); println!("{}",n.filter(|v|*v>20).unwrap_or(4));',
      'let s=String::from("é😀"); println!("{} {}",s.len(),s.chars().count());',
      'let a=[4,8,12,16]; println!("{}",a[1..].iter().rev().take(2).sum::<i32>());',
      'let r:Result<i32,&str>=Err("oops"); println!("{}",r.unwrap_or_else(|_|5)*3);',
      'let mut x=7; for _ in 0..3 {x=x*2-1;} println!("{x}");',
      'let s=String::from("nuevo"); let t=s; println!("{}",s.len());']
    py=[
      'a=[2,4,6,8,10]; print(a[1:4:2])',
      'a=[2,5]; b=a; b[0]+=7; print(a,b)',
      'd={"x":3,"y":4}; print(d.pop("y")*d.get("x",0),len(d))',
      'print(sum(x-i for i,x in enumerate([5,8,2,9]) if x>4))',
      'x=5\nfor i in range(1,4): x=x*2+i\nprint(x)',
      's="aé😀"; print(len(s),len(s.encode("utf-8")))',
      'a={2,4,6};b={4,8};print(sorted((a|b)-(a&b)))',
      'print({"a":1}["z"])']
    rs=[case("rust",x,f"strong-rust-{i}","strong") for i,x in enumerate(rust)]+[case("python",x,f"strong-python-{i}","strong") for i,x in enumerate(py)]
    # New original source only, isolated worker directories, never model code.
    with tempfile.TemporaryDirectory(dir=OUT.parent) as d:
        tmp=Path(d)
        def run(pair):
            i,r=pair
            return dict(r,a=execute_fixture(r,tmp,i))
        with ThreadPoolExecutor(max_workers=12) as pool:
            result=list(pool.map(run,enumerate(rs)))
    OUT.write_text(json.dumps(result,ensure_ascii=False,indent=2),encoding="utf8")
    print("fresh challenge",len(result))
if __name__=="__main__":main()
