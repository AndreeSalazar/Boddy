param([ValidateSet('qwen2.5-coder-7b','qwen3.5-9b')][string]$Modelo,[switch]$Deep)
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if(Get-Process blender -ErrorAction SilentlyContinue){throw 'Blender activo; no se inicia benchmark'}
if(Get-NetTCPConnection -LocalPort 17861 -State Listen -ErrorAction SilentlyContinue){throw 'Hay otro motor activo; no se modifica'}
$owned=$null
try {
    if($Deep -and $Modelo -ne 'qwen3.5-9b'){throw 'Deep requiere el modelo Qwen3.5'}
    $effort=if($Deep){'On'}else{'Off'}
    $budget=if($Deep){512}else{-1}
    $owned=& (Join-Path $PSScriptRoot 'Start-Model.ps1') -Modelo $Modelo -Perfil 4K -Prueba -Razonamiento $effort -PresupuestoRazonamiento $budget
    if($owned -isnot [System.Diagnostics.Process]){throw 'No se identifico proceso propio'}
    $alias=if($Modelo -eq 'qwen2.5-coder-7b'){'boddy-1.0'}else{'boddy-qwen3.5-9b'}
    $env:PYTHONIOENCODING='utf-8'
    $argsPy=@('-B',(Join-Path $root 'python/boddy_lab/evaluation/local_llm.py'),'--alias',$alias)
    if($Deep){$argsPy+='--deep'}
    $out=& python @argsPy
    if($LASTEXITCODE -ne 0){throw 'Benchmark fallo'}
    $suffix=if($Deep){"-deep"}else{""}
    $p=Join-Path $root ("evals/llm-comparison-"+$Modelo+$suffix+".json")
    [IO.File]::WriteAllText($p,($out -join [Environment]::NewLine)+[Environment]::NewLine,[Text.UTF8Encoding]::new($false))
    $out | ConvertFrom-Json | Select model_alias,total,passed
}finally{
    if($owned -is [System.Diagnostics.Process] -and !$owned.HasExited){$owned.Kill();$owned.WaitForExit()}
}
