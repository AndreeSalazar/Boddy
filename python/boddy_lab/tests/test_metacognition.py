import unittest
from boddy_lab.evaluation.metacognition import split, oracle, features

class ReviewTests(unittest.TestCase):
    def test_split_is_disjoint_and_all_actions_present(self):
        train, held = split()
        self.assertEqual((len(train), len(held)), (144, 48))
        self.assertFalse(set(train) & set(held))
        self.assertEqual({oracle(s) for s in train}, set(range(7)))
        self.assertEqual({oracle(s) for s in held}, set(range(7)))
        self.assertEqual((train, held), split())

    def test_host_fact_priority(self):
        self.assertEqual(oracle((0,1,0,1,3,2)), 0)
        self.assertEqual(oracle((1,1,0,1,3,2)), 1)
        self.assertEqual(oracle((1,0,0,0,3,2)), 3)
        self.assertEqual(oracle((1,0,0,0,0,2)), 4)
        self.assertEqual(oracle((1,0,0,0,0,0)), 6)
        self.assertEqual(len(features((1,0,0,0,0,0), 7)), 19)
