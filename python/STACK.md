# Python LLM stack (optional laboratory)

Windows x64, Python 3.13.14, isolated python/.venv; not a dependency of
the deployed Rust application. Installation uses binary wheels from the
official PyTorch CUDA 12.8 index and PyPI, never source setup scripts.
68 locked distributions; exact versions in requirements.lock.txt.
No changes to global Python or the existing GGUF models.

## Capabilities

- huggingface-hub: inspect public model metadata, pinned revision, license,
  requested weight files and hashes. Does not implicitly download weights.
- datasets, pyarrow: streaming and columnar datasets, Parquet.
- tokenizers, sentencepiece: tokenization experiments.
- numpy, scipy: numeric reference; safetensors: tensor serialization.
- torch 2.11.0+cu128, transformers 5.27.1: reference training from model configs
  and compatible open weights. No trust_remote_code permitted by our workflow.
- accelerate, peft, trl: adapter and training experimentation, not unrestricted
  execution of arbitrary models or model-generated code.
- evaluate: metrics infrastructure.

GPU, RAM and storage limits still apply. Installing libraries does not install
all models or make Boddy knowledgeable automatically. GGUF Qwen3.5 and Qwen
Coder continue to run through Rust's existing llama.cpp adapter.

## Reproduction (PowerShell from repo root)

    pwsh -NoProfile -File tools/Install-PythonStack.ps1
    # To reuse existing .venv explicitly:
    pwsh -NoProfile -File tools/Install-PythonStack.ps1 -Reusar
    $env:PYTHONPATH = "$PWD/python"
    .\python\.venv\Scripts\python.exe -B -m boddy_lab.stack_proof
    .\python\.venv\Scripts\python.exe -B -m boddy_lab.models unsloth/Qwen3.5-9B-GGUF --revision 42c29f9ead88634cbc48378a71d1f55f7c76ad70

The offline stack proof uses only existing original curriculum and randomly
initialized mini-Llama (no external weights). Hugging Face cache for this
proof is under data/cache/python-stack, not global. It verifies:
- Parquet roundtrip exact, 1,748 training and 260 held rows.
- Reference tokenizer trained only on training rows: 521/521 lossless
  roundtrip checks, including UTF-8, spaces and newline.
- PyTorch CUDA on actual RTX 3060, numerical gradient matches NumPy exactly.
- 23,584-parameter miniature Llama, 896 trainable adapter parameters: 40
  updates, loss 4.1574 -> 3.5775; frozen base unchanged, Safetensors exact.
  This is a mechanism proof, not a trained LLM or production Qwen LoRA.
- Public Hub metadata for the registered Qwen3.5 GGUF confirmed the same
  file size, pinned revision and SHA-256 already in models.qwen35.lock.json.

Results: evals/python-stack-proof-v1.json. Python remains optional to the
runtime. For full QLoRA/adaptation of the 9B model, measure GPU budget and
use a compatible low-precision training approach; do not try to load
all model weights simultaneously.
