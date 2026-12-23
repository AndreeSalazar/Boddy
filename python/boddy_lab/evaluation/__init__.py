"""Read-only model-output diagnostics. Never execute generated programs."""
import ast
import collections
import json
import re
from pathlib import Path

NUMBERS=re.compile(r"(?<![\w])[-+]?\d+(?![\w])")
STORIES={
    "paragraph_es": re.compile(r"^A las (\d\d:\d\d), (\w+) entra en (.+?) y encuentra (.+?)\."),
    "paragraph_en": re.compile(r"^At (\d\d:\d\d), (\w+) enters (.+?) and finds (.+?)\."),
}
def audit(path:Path):
    if path.stat().st_size>32*1024*1024: raise ValueError("report exceeds limit")
    report=json.loads(path.read_text(encoding="utf-8-sig"))
    items=report["items"]
    if not isinstance(items,list) or not 1<=len(items)<=5000: raise ValueError("invalid items")
    kinds=collections.defaultdict(collections.Counter)
    for row in items:
        kind=row["kind"];text=row.get("text") or "";expected=row["expected"];q=row["question"]
        counts=kinds[kind]
        counts["total"]+=1;counts["ended"]+=int(row["ended"] is True)
        counts["exact"]+=int(row["ended"] is True and text==expected)
        if kind=="code_python":
            try: ast.parse(text); valid=bool(text.strip())
            except (SyntaxError, ValueError, RecursionError): valid=False
            counts["python_parseable"]+=int(valid)
        if kind.startswith("code_"):
            literals=collections.Counter(NUMBERS.findall(q))
            if literals:
                counts["numeric_prompt_cases"]+=1
                actual=collections.Counter(NUMBERS.findall(text))
                counts["numeric_inputs_preserved"]+=int(all(actual[n]>=v for n,v in literals.items()))
        if kind in STORIES:
            match=STORIES[kind].match(expected)
            if match:
                counts["structured_story_cases"]+=1
                checks=[part.casefold() in text.casefold() for part in match.groups()]
                for label,passed in zip(("time_preserved","name_preserved","location_preserved","clue_preserved"),checks):
                    counts[label]+=int(passed)
                counts["all_four_facts_preserved"]+=int(all(checks))
    return {"schema":1,"id":report["id"],"total":len(items),"exact":sum(c["exact"] for c in kinds.values()),
            "by_kind":dict(kinds),"scope":"Static diagnostics only; parseability and literal preservation do not prove program correctness or narrative quality. No generated code is executed."}
