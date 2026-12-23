import unittest
from boddy_lab.evaluation.grpo_student import advantages
from boddy_lab.evaluation.crux_external import grade
from boddy_lab.verification.python_trace import trace
class NewMethodTests(unittest.TestCase):
    def test_relative_rewards(self):
        self.assertEqual(advantages([0,0,0,0]).tolist(),[0,0,0,0])
        a=advantages([0,1,0,1]).tolist()
        self.assertLess(a[0],0);self.assertGreater(a[1],0)
    def test_external_literal_only(self):
        self.assertTrue(grade("['a', 2]","['a', 2]"))
        self.assertFalse(grade("__import__('os')","'a'"))
        self.assertFalse(grade("True","1"))
    def test_extended_ops(self):
        self.assertEqual(trace("print('abc'.upper()); print([2,3]*2)")["output"],"ABC\n[2, 3, 2, 3]")
        self.assertEqual(trace("n=0\nwhile n<4: n+=1\nprint(n)")["output"],"4")
        self.assertEqual(trace("print(5 if 3 in [1,3] else 0)")["output"],"5")
        self.assertEqual(trace("print(3/2)")["output"],"1.5")
        self.assertEqual(trace("print('x'.center(1000000))")["status"],"unsupported")
        self.assertTrue(trace("print(1//0)")["runtime_error"])
