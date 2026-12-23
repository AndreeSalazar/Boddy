"""Fast independent schema and audit tests; full code proof lives in --check."""
import json
import tempfile
import unittest
from pathlib import Path
from boddy_lab.programming import code_rows, exercise
from boddy_lab.knowledge import fact_rows
from boddy_lab.writing import story_rows
from boddy_lab.data import pack
from boddy_lab.evaluation import audit

class LabTests(unittest.TestCase):
    def test_splits_and_determinism(self):
        all_rows = [*code_rows(), *story_rows(), *fact_rows()]
        train = [r for s,r in all_rows if s=="train"]
        held = [r for s,r in all_rows if s=="held"]
        self.assertEqual((len(train),len(held)),(1748,260))
        self.assertFalse({r["group"] for r in train}&{r["group"] for r in held})
        self.assertEqual(pack(train),pack([r for s,r in [*code_rows(), *story_rows(), *fact_rows()] if s=="train"]))
        self.assertEqual(exercise(10,0)[-1],"84\n")
    def test_audit_never_executes_generated_code(self):
        malicious="raise RuntimeError('must not execute')"
        with tempfile.TemporaryDirectory() as td:
            p=Path(td)/"test.json"
            p.write_text(json.dumps({"id":"test","items":[{"kind":"code_python","question":"Print 7","expected":"print(7)","text":malicious,"ended":True}]}),encoding="utf-8")
            r=audit(p)
            self.assertEqual(r["exact"],0)
            self.assertEqual(r["by_kind"]["code_python"]["python_parseable"],1)
            self.assertEqual(r["by_kind"]["code_python"]["numeric_inputs_preserved"],0)

if __name__=="__main__":
    unittest.main()