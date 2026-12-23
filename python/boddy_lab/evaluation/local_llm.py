"""Bounded read-only benchmark using the already-launched local engine."""
import argparse
import ast
import json
import re
import subprocess
import time
import urllib.request
from pathlib import Path

ROOT=Path(__file__).resolve().parents[3]
BASE="http://127.0.0.1:17861"
CASES=[
    ("arithmetic","Calcula 17 por 23. Responde únicamente con el número.","391","exact"),
    ("copy","Copia exactamente este identificador, sin comillas: Sonda-7382","Sonda-7382","exact"),
    ("json","Devuelve solo JSON con claves ciudad y cantidad, valores Cusco y 17.","{\"ciudad\":\"Cusco\",\"cantidad\":17}","json"),
    ("logic","Ana es mayor que Luis. Luis es mayor que Rosa. ¿Quién es la menor? Responde solo el nombre.","Rosa","exact"),
    ("rust","En Rust, ¿qué representa Result<T,E>? Elige A: éxito o error recuperable; B: puntero crudo; C: solo un booleano. Responde solo la letra.","A","exact"),
    ("python","What is the value of [x*x for x in [1,2,3,4] if x%2==0]? Return only the JSON array.","[4,16]","json"),
    ("context","Ficha ficticia: el observatorio Delta está en Huancayo y tiene 23 sensores. ¿Cuántos sensores? Responde únicamente con el número.","23","exact"),
    ("rust_output","What does this Rust program print? fn main(){let v=[5,-3,8]; println!(\"{}\", v.iter().sum::<i32>());} Only the output.","10","exact"),
    ("python_code","Write only Python code: define a function named doble with one parameter that returns the parameter multiplied by 2. No markdown.","doble","python_shape"),
    ("story","Escribe una escena breve en español de 40 a 85 palabras. Debe mencionar exactamente a Mara, un faro, las 07:35 y una brújula. Que investigue la pista sin inventar su explicación.","Mara|faro|07:35|brújula","story_constraints"),
    ("modular_math","Calcula el resto de 7 elevado a 13 al dividir entre 17. Responde solo con un entero.","6","exact"),
    ("inventory","Un inventario contiene 37 piezas. Se venden 8, llegan 14 y se descartan 3. Se divide lo restante en cajas completas de 5. Devuelve solo JSON con claves cajas y sobrantes.","{\"cajas\":8,\"sobrantes\":0}","json"),
    ("python_alias","What prints? a=[1,2]; b=a; b.append(3); c=a[:]; c.append(4); print(a, c). Return only the line printed.","[1, 2, 3] [1, 2, 3, 4]","exact"),
    ("rust_iter","What prints? fn main(){let a=[2,5,8,11]; let s:i32=a.iter().filter(|&&x|x%2==0).map(|x|x*3).sum(); println!(\"{s}\");} Answer only the output.","30","exact"),
    ("schedule","Tienes tres tareas P, Q y R. P necesita que R haya terminado; Q necesita que P haya terminado. Devuelve solo un array JSON con el orden válido de ejecución.","[\"R\",\"P\",\"Q\"]","json"),
    ("counterexample","¿Es verdadero que todos los números primos son impares? Responde solo con el menor contraejemplo entero positivo.","2","exact"),]
def grade(kind,text,expected):
    value=text.strip()
    if kind=="exact":return value.casefold()==expected.casefold()
    if kind=="json":
        try:return json.loads(value)==json.loads(expected)
        except (ValueError,TypeError):return False
    if kind=="python_shape":
        try:
            tree=ast.parse(value)
            functions=[node for node in tree.body if isinstance(node,ast.FunctionDef)]
            if len(tree.body)!=1 or len(functions)!=1:
                return False
            fn=functions[0]
            if fn.name!=expected or len(fn.args.args)!=1 or len(fn.body)!=1 or not isinstance(fn.body[0],ast.Return):
                return False
            e=fn.body[0].value
            if not isinstance(e,ast.BinOp) or not isinstance(e.op,ast.Mult):
                return False
            def pair(name,number):
                return isinstance(name,ast.Name) and name.id==fn.args.args[0].arg and isinstance(number,ast.Constant) and number.value==2
            return pair(e.left,e.right) or pair(e.right,e.left)
        except (SyntaxError,ValueError,RecursionError):return False
    if kind=="story_constraints":
        return 40<=len(value.split())<=85 and all(s.casefold() in value.casefold() for s in expected.split("|"))
    raise ValueError("Unrecognized grading rule")
def content_grade(kind,text,expected):
    # Keep strict compliance distinct from correct content with extra formatting.
    value=text.strip()
    fenced=re.fullmatch(r'(?s)```(?:json|python)?\s*(.*?)\s*```',value)
    if fenced and kind in ("json","python_shape"):
        value=fenced.group(1)
    if kind=="exact" and expected=="A" and re.match(r"^A(?:\s*[:.)]|\s*$)",value):
        return True
    if kind=="story_constraints":
        return all(s.casefold() in value.casefold() for s in expected.split("|"))
    return grade(kind,value,expected)
def request(path,key,payload=None):
    req=urllib.request.Request(BASE+path,headers={"Authorization":"Bearer "+key,"Content-Type":"application/json"},data=None if payload is None else json.dumps(payload,ensure_ascii=False).encode())
    with urllib.request.urlopen(req,timeout=120) as f:
        data=f.read(2_000_001)
        if len(data)>2_000_000:raise ValueError("oversized response")
        return json.loads(data)
def vram():
    cmd=["nvidia-smi","--query-gpu=memory.used,temperature.gpu","--format=csv,noheader,nounits"]
    try:
        line=subprocess.check_output(cmd,text=True,timeout=5).strip()
        used,temp=map(int,line.split(","))
        return {"used_mib":used,"temperature_c":temp}
    except (OSError,ValueError,subprocess.SubprocessError):return None
def run(alias,deep=False):
    key=(ROOT/"runtime"/"access.key").read_text(encoding="utf-8").strip()
    models=request("/v1/models",key)
    if [m["id"] for m in models["data"]]!=[alias]:raise ValueError("wrong active model")
    items=[]
    cases=[c for c in CASES if c[0] in ("modular_math","inventory","python_alias","rust_iter")] if deep else CASES
    for name,prompt,expected,rule in cases:
        t=time.monotonic()
        r=request("/v1/chat/completions",key,{"model":alias,"messages":[{"role":"system","content":"Responde a la petición directamente, respetando su formato. No incluyas razonamiento interno ni markdown si no se pide."},{"role":"user","content":prompt}],"temperature":0,"max_tokens":768 if deep else 256,"stream":False})
        ch=r["choices"][0];msg=ch["message"];text=msg.get("content") or ""
        items.append({"name":name,"prompt":prompt,"expected":expected,"rule":rule,"text":text,"passed":grade(rule,text,expected),"content_passed":content_grade(rule,text,expected),"finish":ch.get("finish_reason"),"seconds":round(time.monotonic()-t,3),"usage":r.get("usage"),"gpu":vram()})
    return {"model_alias":alias,"effort":"deep" if deep else "normal","total":len(items),"passed":sum(x["passed"] for x in items),"content_passed":sum(x["content_passed"] for x in items),"items":items,"scope":"Controlled tasks; story grading checks constraints only, not literary quality. Generated code not executed; no external endpoint."}
if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("--alias",required=True,choices=["boddy-1.0","boddy-qwen3.5-9b"]);p.add_argument("--deep",action="store_true");args=p.parse_args()
    print(json.dumps(run(args.alias,args.deep),ensure_ascii=False))
