"""Controlled stronger-penalty ablation. Same prior, same train pairs/order."""
from .preference_train import main
from .preference_strong_challenge import OUT as CHALLENGE,ROOT
if __name__=="__main__":
    main(out=ROOT/"data/lab/preference-strong-v1",beta=.35,preference_weight=4.,ce_weight=.75,strong_challenge=CHALLENGE)