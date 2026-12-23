import unittest
from boddy_lab.verification.python_trace import trace
class TracerTests(unittest.TestCase):
    def test_alias_and_comprehension(self):
        self.assertEqual(trace("a=[1]; b=a; b += [2]; print(a)")["output"],"[1, 2]")
        self.assertEqual(trace("print(sum(x*x for x in range(4)))")["output"],"14")
        self.assertEqual(trace("print(5//0)")["output"],"ERROR")
    def test_forbidden_or_unsupported(self):
        for src in ["import os", "open('secret')", "print((1).__class__)", "while True: pass", "print(range(10000000))", "sum=2; print(sum([1,2]))", "g=(x for x in [1,2]); print(g)","a=[]; a.append(a)"]:
            self.assertEqual(trace(src)["status"],"unsupported",src)