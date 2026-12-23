import subprocess
import sys
import tempfile
from pathlib import Path

def verify_code(rows):
    # Unique exact programs only; never read code from input files or a model.
    unique={}
    for r in rows:
        if r["kind"].startswith("code_"):
            key=(r["kind"],r["a"])
            if key in unique and unique[key]!=r["stdout"]: raise ValueError("contradictory output")
            unique[key]=r["stdout"]
    with tempfile.TemporaryDirectory(prefix="boddy-python-lab-") as tmp:
        tmp=Path(tmp)
        rust=[(a,out) for (kind,a),out in unique.items() if kind=="code_rust"]
        python=[(a,out) for (kind,a),out in unique.items() if kind=="code_python"]
        # Compile every Rust program body in an independent module, then run a
        # single executable with explicit output delimiters. This avoids 480 linker invocations.
        modules="\n".join(f"mod case{i} {{\n{a.replace('fn main()', 'pub fn main()',1)}\n}}" for i,(a,_) in enumerate(rust))
        calls="\n".join(f'println!("CASE {i}"); case{i}::main();' for i in range(len(rust)))
        src=tmp/"proof.rs";exe=tmp/("proof.exe" if sys.platform=="win32" else "proof")
        src.write_text(modules+"\nfn main() {\n"+calls+"\n}\n",encoding="utf-8")
        subprocess.run(["rustc","--edition=2021","-C","debuginfo=0",str(src),"-o",str(exe)],check=True,timeout=120,capture_output=True)
        expected="".join(f"CASE {i}\n{out}" for i,(_,out) in enumerate(rust))
        got=subprocess.run([str(exe)],check=True,timeout=15,capture_output=True,text=True,encoding="utf-8").stdout
        if got!=expected: raise ValueError("Rust output mismatch")
        # Generated Python snippets only, isolated interpreter, no imported files.
        prog=tmp/"proof.py"
        prog.write_text("\n".join(f"print('CASE {i}')\n{a}" for i,(a,_) in enumerate(python)),encoding="utf-8")
        expected="".join(f"CASE {i}\n{out}" for i,(_,out) in enumerate(python))
        got=subprocess.run([sys.executable,"-I",str(prog)],check=True,timeout=15,capture_output=True,text=True,encoding="utf-8").stdout
        if got!=expected: raise ValueError("Python output mismatch")
    return {"rust_programs":len(rust),"python_programs":len(python),"passed":True}

