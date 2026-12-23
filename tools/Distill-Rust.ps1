param(
    [ValidateRange(1,1000)][int]$Pasos=1000,
    [ValidateRange(1,4)][int]$Ciclos=1,
    [ValidateRange(1,100)][int]$EpocasPosicional=50,
    [switch]$CompararAtencion,
    [switch]$Cuda
)
$ErrorActionPreference='Stop'
$OutputEncoding=[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$cli=Join-Path $root 'target/debug/boddy-cli.exe'
if(!(Test-Path -LiteralPath $cli -PathType Leaf)){throw 'Compila boddy-cli primero.'}
function Assert-GpuLibre {
    if(Get-Process blender,llama-server -ErrorAction SilentlyContinue){
        throw 'Cierra Blender y el profesor local antes del laboratorio GPU. No se cerró ninguna aplicación.'
    }
}
Assert-GpuLibre
$owned=$null
try {
    $owned=& (Join-Path $PSScriptRoot 'Start-Model.ps1') -Perfil 4K -Prueba
    if($owned -isnot [System.Diagnostics.Process]){throw 'No se identificó el profesor propio de este laboratorio.'}
    $data=& $cli destilar-rust --reunir | ConvertFrom-Json
    if($LASTEXITCODE -ne 0 -or $data.answers_verified -ne 6){throw 'Corpus no verificado.'}
} finally {
    if($owned -is [System.Diagnostics.Process] -and !$owned.HasExited){$owned.Kill();$owned.WaitForExit()}
}
if($Cuda){
    Assert-GpuLibre
    $pos=& $cli destilar-rust --posicional-cuda $data.id $EpocasPosicional | ConvertFrom-Json
}else{
    $pos=& $cli destilar-rust --posicional $data.id $EpocasPosicional | ConvertFrom-Json
}
if($LASTEXITCODE -ne 0 -or !$pos.checkpoint_roundtrip -or $pos.corpus -ne $data.id){throw 'Entrenamiento posicional incompleto.'}
$models=@()
$parent=$null
for($cycle=1;$CompararAtencion -and $cycle -le $Ciclos;$cycle++){
    Assert-GpuLibre
    if($parent){$raw=& $cli destilar-rust --entrenar $data.id $Pasos $parent}
    else{$raw=& $cli destilar-rust --entrenar $data.id $Pasos}
    if($LASTEXITCODE -ne 0){throw "Fallo el entrenamiento $cycle"}
    $r=$raw|ConvertFrom-Json
    if(!$r.checkpoint_roundtrip -or $r.provenance.dataset -ne $data.id){throw 'Checkpoint incompatible'}
    $models+= [ordered]@{id=$r.id;steps=$r.completed_steps;loss=$r.loss;generated=$r.generation_exam.after.passed;total=$r.generation_exam.after.total}
    $parent=$r.id
    if($r.generation_exam.after.passed -eq $r.generation_exam.after.total){break}
}
[ordered]@{dataset=$data;positional=$pos;attention=$models;teacher_released=$true;production_model_changed=$false}|ConvertTo-Json -Depth 7
