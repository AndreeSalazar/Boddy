import unittest
import torch
from boddy_lab.evaluation.preference_school import negative
from boddy_lab.evaluation.preference_train import BETA
from torch.nn.functional import logsigmoid

class PreferenceTests(unittest.TestCase):
    def test_negative_never_equals_positive(self):
        for i in range(20):
            for a in ["0","-3","[1, 2]","ERROR","None","1 5"]:
                self.assertNotEqual(negative(a,i),a)
    def test_penalty_reduces_with_correct_margin(self):
        x=torch.tensor([-5.0,0.0,5.0])
        loss=-logsigmoid(BETA*x)
        self.assertGreater(float(loss[0]),float(loss[1]))
        self.assertGreater(float(loss[1]),float(loss[2]))
        self.assertAlmostEqual(float(loss[1]),0.693147,places=5)
