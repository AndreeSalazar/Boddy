import json

def row(kind, q, a, group, source, **meta):
    return dict(kind=kind, q=q, a=a, group=group, source=source, **meta)

def pack(rows):
    return "".join(json.dumps(r,ensure_ascii=False,separators=(",",":"))+"\n" for r in rows).encode("utf-8")

