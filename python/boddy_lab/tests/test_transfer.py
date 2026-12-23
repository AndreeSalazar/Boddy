import unittest
from boddy_lab.evaluation.transfer_school import curriculum
from boddy_lab.evaluation.transfer_teacher import grade

class TransferTests(unittest.TestCase):
    def test_train_held_separated(self):
        rows=curriculum()
        tr=[r for r in rows if r["split"]=="train"]
        held=[r for r in rows if r["split"]=="held"]
        self.assertEqual((len(tr),len(held)),(384,24))
        self.assertFalse({r["source_code"] for r in tr}&{r["source_code"] for r in held})
        self.assertEqual(rows,curriculum())
        self.assertEqual({r["lang"] for r in held},{"rust","python"})
    def test_grader_does_not_execute_text(self):
        self.assertFalse(grade("raise RuntimeError('do not execute')","ERROR"))
        self.assertTrue(grade("[1, 2]","[1,2]"))
        self.assertFalse(grade("-8","8"))
        self.assertTrue(grade("ERROR","ERROR"))
