param([switch]$Reusar)
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$venvRoot=Join-Path $root 'python/.venv'
if(Test-Path -LiteralPath $venvRoot){
    $d=Get-Item -LiteralPath $venvRoot
    if(!$Reusar -or !$d.PSIsContainer -or ($d.Attributes -band [IO.FileAttributes]::ReparsePoint) -or !(Test-Path -LiteralPath (Join-Path $venvRoot 'pyvenv.cfg'))){throw 'Entorno existente; usa -Reusar solo si deseas actualizar este venv.'}
}else{
    & python -m venv $venvRoot
    if($LASTEXITCODE -ne 0){throw 'No se pudo crear el venv.'}
}
$py=Join-Path $venvRoot 'Scripts/python.exe'
if(!(Test-Path -LiteralPath $py -PathType Leaf)){throw 'Falta Python en el venv'}
& $py -m pip install --disable-pip-version-check --only-binary=:all: --no-cache-dir --index-url https://download.pytorch.org/whl/cu128 --timeout 60 --retries 2 'torch==2.11.0+cu128'
if($LASTEXITCODE -ne 0){throw 'PyTorch CUDA no instalado'}
$lock=Join-Path $root 'python/requirements.lock.txt'
if(Test-Path -LiteralPath $lock){
  & $py -m pip install --disable-pip-version-check --only-binary=:all: --no-cache-dir --index-url https://pypi.org/simple --timeout 60 --retries 2 -r $lock
}else{
  & $py -m pip install --disable-pip-version-check --only-binary=:all: --no-cache-dir --index-url https://pypi.org/simple --timeout 60 --retries 2 -r (Join-Path $root 'python/requirements.in')
}
if($LASTEXITCODE -ne 0){throw 'Paquetes pendientes'}
& $py -m pip check
if($LASTEXITCODE -ne 0){throw 'Conflicto de dependencias'}
& $py -m pip freeze
