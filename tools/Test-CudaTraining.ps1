param([Parameter(Mandatory=$true)][string]$DatasetId)
$ErrorActionPreference='Stop'
$OutputEncoding=[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$cli=Join-Path $root 'target/debug/boddy-cli.exe'
if($DatasetId -cnotmatch '^distill-[0-9]{1,30}$'){throw 'ID de corpus inválido.'}
if(!(Test-Path -LiteralPath $cli)){throw 'Compila boddy-cli.'}
if(Get-Process blender,llama-server -ErrorAction SilentlyContinue){throw 'GPU ocupada; no se cierran aplicaciones.'}
function Train([int]$epochs,[string]$parent){
    if($parent){$raw=& $cli destilar-rust --posicional-cuda $DatasetId $epochs $parent}
    else{$raw=& $cli destilar-rust --posicional-cuda $DatasetId $epochs}
    if($LASTEXITCODE -ne 0){throw 'Entrenamiento CUDA falló.'}
    $r=$raw|ConvertFrom-Json
    if(!$r.checkpoint_roundtrip -or !$r.parity.exam_identical -or
        $r.parity.weight_max_abs -gt 0.0001 -or $r.parity.loss_abs -gt 0.00001 -or $r.exam.after.passed -ne 12){
        throw 'Paridad o examen falló.'
    }
    if($r.id -cnotmatch '^pos-[0-9]{1,30}$'){throw 'ID del alumno inesperado.'}
    return $r
}
function Hash([string]$id){
    (Get-FileHash -LiteralPath (Join-Path $root "data/distillation/$id/weights.f32le") -Algorithm SHA256).Hash
}
$a=Train 50 ''
$parentHash=Hash $a.id
$b=Train 50 $a.id
$c=Train 100 ''
if((Hash $a.id) -ne $parentHash -or (Hash $b.id) -ne (Hash $c.id) -or $b.parent_id -ne $a.id -or $b.completed_epochs -ne 100){
    throw 'Continuación incorrecta.'
}
$generated=& $cli destilar-rust --generar $b.id 'calcula el producto de a y b'|ConvertFrom-Json
if($LASTEXITCODE -ne 0 -or $generated.text -ne 'a * b' -or $generated.llm_calls -ne 0){throw 'Generación sin maestro falló.'}
[ordered]@{state='passed';dataset=$DatasetId;first=$a.id;continued=$b.id;direct=$c.id;parent_unchanged=$true;weights_identical=$true;exam=$b.exam.after.passed;parity=$c.parity;loss=$c.loss;generated=$generated.text}|ConvertTo-Json -Depth 6
