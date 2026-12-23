"""Restricted deterministic Python expression tracer. No eval/exec/imports from input.
This is an interpreter for a deliberately small AST subset, not a Python sandbox."""
import ast
import json
import math
import sys

class Unsupported(Exception): pass
class ReturnValue(Exception):
    def __init__(self,v):self.value=v

def bounded(v,depth=0):
    if depth>12:raise Unsupported("value nesting")
    if isinstance(v,bool) or v is None:return v
    if type(v) is int:
        if abs(v)>10**12:raise Unsupported("integer limit")
    elif type(v) is float:
        if not math.isfinite(v) or abs(v)>10**12:raise Unsupported("float limit")
    elif type(v) in (str,bytes):
        if len(v)>256:raise Unsupported("string limit")
    elif type(v) in (list,tuple,set):
        if len(v)>128:raise Unsupported("collection limit")
        for x in v:bounded(x,depth+1)
    elif type(v) is dict:
        if len(v)>128:raise Unsupported("mapping limit")
        for k,x in v.items():bounded(k,depth+1);bounded(x,depth+1)
    else:raise Unsupported("value type")
    return v

class Machine:
    def __init__(self,record=False):
        self.steps=0;self.lines=[];self.functions={};self.depth=0;self.record=record;self.events=[]
    def tick(self):
        self.steps+=1
        if self.steps>4096:raise Unsupported("step limit")
    def block(self,body,env):
        for node in body:self.statement(node,env)
    def store(self,target,value,env):
        bounded(value)
        if isinstance(target,ast.Name):
            if target.id.startswith("_"):raise Unsupported("private name")
            env[target.id]=value
        elif isinstance(target,(ast.Tuple,ast.List)):
            if not isinstance(value,(list,tuple)) or len(target.elts)!=len(value):raise Unsupported("destructure")
            for k,v in zip(target.elts,value):self.store(k,v,env)
        elif isinstance(target,ast.Subscript):
            obj=self.expression(target.value,env);key=self.expression(target.slice,env)
            if type(obj) not in (list,dict):raise Unsupported("assignment target")
            obj[key]=value;bounded(obj)
        else:raise Unsupported("assignment target")
    def binop(self,op,a,b):
        if isinstance(op,ast.Add) and (type(a)==type(b) and type(a) in (int,list,tuple,str)):return bounded(a+b)
        if isinstance(op,ast.Mult):
            if type(a) is int and type(b) in (str,list,tuple):a,b=b,a
            if type(a) in (str,list,tuple) and type(b) is int:
                if max(0,b)*len(a)>(256 if type(a) is str else 128):raise Unsupported("repeat limit")
                return bounded(a*b)
        if type(a) in (int,float) and type(b) in (int,float):
            if isinstance(op,ast.Add):return bounded(a+b)
            if isinstance(op,ast.Div):return bounded(a/b)
            if isinstance(op,ast.Sub):return bounded(a-b)
            if isinstance(op,ast.Mult):return bounded(a*b)
            if isinstance(op,ast.FloorDiv):return bounded(a//b)
            if isinstance(op,ast.Mod):return bounded(a%b)
        if type(a)==type(b)==set:
            if isinstance(op,ast.BitXor):return bounded(a^b)
            if isinstance(op,ast.BitOr):return bounded(a|b)
            if isinstance(op,ast.BitAnd):return bounded(a&b)
            if isinstance(op,ast.Sub):return bounded(a-b)
        raise Unsupported("binary operation")
    def statement(self,n,env):
        self.tick()
        if isinstance(n,ast.Assign) and len(n.targets)==1:
            self.store(n.targets[0],self.expression(n.value,env),env)
        elif isinstance(n,ast.AugAssign):
            if not isinstance(n.target,ast.Name) and not (isinstance(n.target,ast.Subscript) and isinstance(n.target.value,ast.Name) and isinstance(n.target.slice,(ast.Name,ast.Constant))):
                raise Unsupported("augmented target")
            a=self.expression(n.target,env);b=self.expression(n.value,env)
            if isinstance(n.op,ast.Add) and type(a)==type(b)==list:
                if len(a)+len(b)>128:raise Unsupported("collection limit")
                a.extend(b);bounded(a);self.store(n.target,a,env)
            else:self.store(n.target,self.binop(n.op,a,b),env)
        elif isinstance(n,ast.Expr):self.expression(n.value,env)
        elif isinstance(n,ast.For) and not n.orelse:
            seq=self.expression(n.iter,env)
            if type(seq) not in (list,tuple,str,set,dict):raise Unsupported("loop iterable")
            for value in seq:
                self.tick();self.store(n.target,value,env);self.block(n.body,env)
        elif isinstance(n,ast.While) and not n.orelse:
            while self.expression(n.test,env):
                self.tick();self.block(n.body,env)
        elif isinstance(n,ast.If):self.block(n.body if self.expression(n.test,env) else n.orelse,env)
        elif isinstance(n,ast.FunctionDef):
            a=n.args
            if self.depth or n.decorator_list or a.defaults or a.kwonlyargs or a.posonlyargs or a.kwarg or n.name.startswith("_") or n.returns or getattr(n,"type_params",[]) or any(x.annotation for x in a.args) or (a.vararg and a.vararg.annotation):raise Unsupported("function syntax")
            self.functions[n.name]=n
        elif isinstance(n,ast.Return) and self.depth:raise ReturnValue(self.expression(n.value,env) if n.value else None)
        else:raise Unsupported(type(n).__name__)
        if self.record and len(self.events)<48:
            self.events.append({"line":getattr(n,"lineno",0),"op":type(n).__name__,"state":{k:repr(v)[:96] for k,v in sorted(env.items())[:8]},"printed":self.lines[-1] if self.lines else None})
    def expression(self,n,env):
        self.tick()
        if isinstance(n,ast.Constant):return bounded(n.value)
        if isinstance(n,ast.Name):
            if n.id not in env:raise Unsupported("unknown name")
            return env[n.id]
        if isinstance(n,(ast.List,ast.Tuple,ast.Set)):
            vals=[self.expression(v,env) for v in n.elts]
            return bounded(list(vals) if isinstance(n,ast.List) else tuple(vals) if isinstance(n,ast.Tuple) else set(vals))
        if isinstance(n,ast.Dict):
            if any(k is None for k in n.keys):raise Unsupported("dict unpack")
            return bounded({self.expression(k,env):self.expression(v,env) for k,v in zip(n.keys,n.values)})
        if isinstance(n,ast.BinOp):return self.binop(n.op,self.expression(n.left,env),self.expression(n.right,env))
        if isinstance(n,ast.IfExp):return self.expression(n.body if self.expression(n.test,env) else n.orelse,env)
        if isinstance(n,ast.BoolOp):
            v=None
            for e in n.values:
                v=self.expression(e,env)
                if isinstance(n.op,ast.And) and not v:return v
                if isinstance(n.op,ast.Or) and v:return v
            return v
        if isinstance(n,ast.UnaryOp):
            v=self.expression(n.operand,env)
            if isinstance(n.op,ast.Not):return not v
            if type(v) is int:
                if isinstance(n.op,ast.USub):return bounded(-v)
                if isinstance(n.op,ast.UAdd):return v
            raise Unsupported("unary operation")
        if isinstance(n,ast.Subscript):
            obj=self.expression(n.value,env)
            if type(obj) not in (list,tuple,str,bytes,dict):raise Unsupported("subscript")
            if isinstance(n.slice,ast.Slice):
                key=slice(*(self.expression(a,env) if a else None for a in (n.slice.lower,n.slice.upper,n.slice.step)))
            else:key=self.expression(n.slice,env)
            return bounded(obj[key])
        if isinstance(n,ast.Compare):
            a=self.expression(n.left,env)
            for op,right in zip(n.ops,n.comparators):
                b=self.expression(right,env)
                if isinstance(op,ast.Eq):ok=a==b
                elif isinstance(op,ast.NotEq):ok=a!=b
                elif isinstance(op,ast.Gt):ok=a>b
                elif isinstance(op,ast.Lt):ok=a<b
                elif isinstance(op,ast.GtE):ok=a>=b
                elif isinstance(op,ast.LtE):ok=a<=b
                elif isinstance(op,ast.In):ok=a in b
                elif isinstance(op,ast.NotIn):ok=a not in b
                elif isinstance(op,ast.Is) and (a is None or b is None):ok=a is b
                elif isinstance(op,ast.IsNot) and (a is None or b is None):ok=a is not b
                else:raise Unsupported("comparison")
                if not ok:return False
                a=b
            return True
        if isinstance(n,ast.ListComp):
            if len(n.generators)!=1:raise Unsupported("comprehension nesting")
            g=n.generators[0]
            if g.is_async:raise Unsupported("async")
            seq=self.expression(g.iter,env);out=[];local=env.copy()
            if type(seq) not in (list,tuple,str,set,dict):raise Unsupported("comprehension iterable")
            for x in list(seq):
                self.tick();self.store(g.target,x,local)
                if all(self.expression(v,local) for v in g.ifs):out.append(self.expression(n.elt,local));bounded(out)
            return out
        if isinstance(n,ast.Call):return self.call(n,env)
        raise Unsupported(type(n).__name__)
    def call(self,n,env):
        if n.keywords or any(isinstance(x,ast.Starred) for x in n.args):raise Unsupported("call syntax")
        if any(isinstance(x,ast.GeneratorExp) for x in n.args):
            if not (isinstance(n.func,ast.Name) and n.func.id=="sum" and len(n.args)==1 and isinstance(n.args[0],ast.GeneratorExp)):
                raise Unsupported("lazy generator")
            g=n.args[0]
            args=[self.expression(ast.ListComp(elt=g.elt,generators=g.generators),env)]
        else:args=[self.expression(x,env) for x in n.args]
        if isinstance(n.func,ast.Attribute):
            value=self.expression(n.func.value,env);method=n.func.attr
            if type(value) is list and method=="append" and len(args)==1:
                if len(value)>=128:raise Unsupported("collection limit")
                value.append(args[0]);bounded(value);return None
            if type(value) is list and method=="pop" and len(args)<=1:return bounded(value.pop(*args))
            if type(value) is dict and method=="get" and 1<=len(args)<=2:return bounded(value.get(*args))
            if type(value) is dict and method=="pop" and 1<=len(args)<=2:return bounded(value.pop(*args))
            if type(value) is str and method=="encode" and args==["utf-8"]:return bounded(value.encode("utf-8"))
            if type(value) is str and method=="split" and len(args)<=1:return bounded(value.split(*args))
            if type(value) is str:
                zero={"lower","upper","title","capitalize","swapcase","casefold","isdecimal","isdigit","isnumeric","isalpha","isalnum","isupper","islower","istitle","isspace"}
                if method in zero and not args:return bounded(getattr(value,method)())
                one={"startswith","endswith","count","find","rfind","index","rindex","strip","lstrip","rstrip","removeprefix","removesuffix","join","zfill","center","ljust","rjust"}
                if method in one and len(args)<=1:
                    if method in {"zfill","center","ljust","rjust"} and (len(args)!=1 or type(args[0]) is not int or abs(args[0])>256):raise Unsupported("padding limit")
                    return bounded(getattr(value,method)(*args))
                if method=="replace" and 2<=len(args)<=3:return bounded(value.replace(*args))
                if method in {"split","rsplit","partition","rpartition"} and len(args)<=2:return bounded(getattr(value,method)(*args))
            if type(value) is list:
                if method=="insert" and len(args)==2:
                    if len(value)>=128:raise Unsupported("collection limit")
                    value.insert(*args);bounded(value);return None
                if method=="extend" and len(args)==1 and type(args[0]) in (list,tuple,str):
                    if len(value)+len(args[0])>128:raise Unsupported("collection limit")
                    value.extend(args[0]);bounded(value);return None
                if method=="remove" and len(args)==1:value.remove(args[0]);return None
                if method in {"reverse","sort","clear"} and not args:getattr(value,method)();return None
                if method in {"count","index"} and len(args)==1:return bounded(getattr(value,method)(*args))
                if method=="copy" and not args:return bounded(value.copy())
            if type(value) is tuple and method in {"count","index"} and len(args)==1:return bounded(getattr(value,method)(*args))
            if type(value) is dict and method=="copy" and not args:return bounded(value.copy())
            if type(value) is set and method in {"union","intersection","difference","symmetric_difference"} and len(args)==1 and type(args[0]) in (set,list,tuple,str):return bounded(getattr(value,method)(args[0]))
            raise Unsupported("method not allowed")
        if not isinstance(n.func,ast.Name):raise Unsupported("call target")
        name=n.func.id
        if name in env:raise Unsupported("shadowed callable")
        if name in self.functions:
            if self.depth>=4:raise Unsupported("function nesting")
            f=self.functions[name];names=[a.arg for a in f.args.args]
            if len(args)<len(names) or (len(args)!=len(names) and not f.args.vararg):raise Unsupported("function arity")
            local=dict(zip(names,args))
            if f.args.vararg:local[f.args.vararg.arg]=tuple(args[len(names):])
            self.depth+=1
            try:self.block(f.body,local)
            except ReturnValue as r:return bounded(r.value)
            finally:self.depth-=1
            return None
        if name=="print":
            if any(type(x)==set for x in args):raise Unsupported("unordered output")
            line=" ".join(str(x) for x in args)
            if len(line)+sum(map(len,self.lines))>4096 or len(self.lines)>=128:raise Unsupported("output limit")
            self.lines.append(line);return None
        if name=="range" and 1<=len(args)<=3 and all(type(a) is int for a in args):
            r=range(*args)
            if len(r)>128:raise Unsupported("range limit")
            return list(r)
        if not args and name in {"list","dict","set","tuple","str"}:
            return {"list":[],"dict":{},"set":set(),"tuple":(),"str":""}[name]
        if name=="zip" and 1<=len(args)<=4 and all(type(a) in (list,tuple,str) for a in args):return bounded(list(zip(*args)))
        if name=="round" and 1<=len(args)<=2 and type(args[0]) in (float,int) and (len(args)==1 or type(args[1]) is int and abs(args[1])<=12):return bounded(round(*args))
        if len(args)==1:
            a=args[0]
            if name=="len" and type(a) in (list,tuple,str,bytes,set,dict):return len(a)
            if name=="sum" and type(a) in (list,tuple) and all(type(v) is int for v in a):return bounded(sum(a))
            if name=="sorted" and type(a) in (list,tuple,set,dict,str):return bounded(sorted(a))
            if name=="enumerate" and type(a) in (list,tuple,str):return bounded(list(enumerate(a)))
            if name in {"min","max"} and type(a) in (list,tuple,set,str,dict):return bounded((min if name=="min" else max)(a))
            if name in {"list","tuple","set","reversed"} and type(a) in (list,tuple,str,set,dict):return bounded({"list":lambda:list(a),"tuple":lambda:tuple(a),"set":lambda:set(a),"reversed":lambda:list(reversed(a))}[name]())
            if name=="dict" and type(a) in (list,tuple,dict):return bounded(dict(a))
            if name=="abs" and type(a) in (int,float):return bounded(abs(a))
            if name=="int" and type(a) in (int,float,str,bool):return bounded(int(a))
            if name=="float" and type(a) in (int,float,str,bool):return bounded(float(a))
            if name=="str":return bounded(str(a))
            if name=="bool":return bool(a)
            if name=="ord" and type(a) is str:return bounded(ord(a))
            if name=="chr" and type(a) is int:return bounded(chr(a))
        raise Unsupported("call not allowed")

def trace(source,record=False):
    if not isinstance(source,str) or len(source.encode("utf8"))>4096:return {"status":"unsupported","reason":"source limit"}
    m=Machine(record)
    try:
        tree=ast.parse(source)
        if sum(1 for _ in ast.walk(tree))>256:return {"status":"unsupported","reason":"syntax tree limit"}
        m.block(tree.body,{})
        return {"status":"verified_subset","output":"\n".join(m.lines),"steps":m.steps,**({"events":m.events} if record else {})}
    except Unsupported as e:return {"status":"unsupported","reason":str(e),"steps":m.steps}
    except RecursionError:return {"status":"unsupported","reason":"recursion limit"}
    except (SyntaxError,ZeroDivisionError,IndexError,KeyError,TypeError,ValueError,OverflowError,RuntimeError):
        return {"status":"verified_subset","output":"ERROR","steps":m.steps,"runtime_error":True}
    except RecursionError:return {"status":"unsupported","reason":"recursion limit"}
if __name__=="__main__":
    raw=sys.stdin.buffer.read(16385)
    if len(raw)>16384:raise SystemExit("request too large")
    req=json.loads(raw)
    print(json.dumps(trace(req.get("source")),ensure_ascii=True))
