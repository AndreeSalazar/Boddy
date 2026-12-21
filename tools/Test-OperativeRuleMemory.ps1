param()
$ErrorActionPreference='Stop'
$OutputEncoding=[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$cli=Join-Path $root 'target/debug/boddy-cli.exe'
if(!(Test-Path -LiteralPath $cli -PathType Leaf)){throw 'Compila primero boddy-cli.'}
$isolated=Join-Path ([IO.Path]::GetTempPath()) ('boddy-reglas-'+[guid]::NewGuid().ToString('N'))
$previous=[Environment]::GetEnvironmentVariable('SUPER_GRAFO_MEMORIA_DIR')
$env:SUPER_GRAFO_MEMORIA_DIR=$isolated
function Run([string[]]$Arguments){
    $out=& $cli @Arguments
    if($LASTEXITCODE -ne 0){throw 'Boddy no completó el comando esperado.'}
    return ($out | ConvertFrom-Json)
}
function ExpectFailure([string]$Needle){
    $out=& $cli practica transferencia-rust --desde-memoria 2>&1
    if($LASTEXITCODE -eq 0 -or ($out -join ' ').IndexOf($Needle,[StringComparison]::OrdinalIgnoreCase) -lt 0){
        throw "No se verificó el rechazo esperado: $Needle"
    }
}
try {
    ExpectFailure 'No hay reglas vigentes'
    $saved=Run @('practica','guardar-reglas-rust')
    if($saved.state -ne 'Saved' -or [long]$saved.revision -lt 1 -or $saved.source_verified -ne 10){throw 'No se guardó la regla.'}
    if(-not (Get-ChildItem -LiteralPath $isolated -Filter '*.sqlite3' -File)){throw 'No se creó la base SQLite de SUPER GRAFO.'}
    $runs=Join-Path $root 'data/rust-school/operative'
    $lessonBefore=@(Get-ChildItem -LiteralPath $runs -Directory -Filter 'suma-segura-rust-*').Count
    $exam=Run @('practica','transferencia-rust','--desde-memoria')
    $lessonAfter=@(Get-ChildItem -LiteralPath $runs -Directory -Filter 'suma-segura-rust-*').Count
    if($exam.rule_origin.type -ne 'super_grafo' -or $exam.rule_origin.revision -ne $saved.revision -or
       $exam.source_lesson_rerun -ne $false -or $lessonBefore -ne $lessonAfter -or
       $exam.strict.without_reuse.exam_passed -ne 4 -or $exam.strict.with_reuse.exam_passed -ne 8 -or
       $exam.wrapping_control.forced_reuse.exam_passed -ne 1 -or $exam.wrapping_control.with_contract.exam_passed -ne 5){
        throw 'No se verificó reutilización desde otro proceso.'
    }
    if($saved.proof -cnotmatch '^evals/operative-runs/suma-segura-rust-[0-9]+-[0-9]+\.txt$'){throw 'Ruta de comprobante inesperada.'}
    $p=(Resolve-Path -LiteralPath (Join-Path $root $saved.proof)).Path
    $expectedDir=(Resolve-Path -LiteralPath (Join-Path $root 'evals/operative-runs')).Path
    if([IO.Path]::GetDirectoryName($p) -ne $expectedDir){throw 'Ruta de prueba fuera de alcance.'}
    $original=[IO.File]::ReadAllBytes($p)
    try {
        [IO.File]::AppendAllText($p,"Cambio de control en la prueba aislada.",[Text.UTF8Encoding]::new($false))
        ExpectFailure 'la prueba cambió o falta'
    } finally {
        [IO.File]::WriteAllBytes($p,$original)
    }
    [ordered]@{state='passed';missing_rule_rejected=$true;retrieved_revision=$exam.rule_origin.revision;
        no_source_rerun=$true;product_without=4;product_reused=8;wrapping_forced=1;wrapping_gated=5;
        changed_evidence_rejected=$true;report=$exam.journal_path} | ConvertTo-Json -Compress
} finally {
    [Environment]::SetEnvironmentVariable('SUPER_GRAFO_MEMORIA_DIR',$previous)
}
