"""Compatibility launcher for the modular Boddy data laboratory."""
import sys
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"python"))
from boddy_lab.pipeline import main

if __name__=="__main__":
    main()