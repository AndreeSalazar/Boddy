param()
$ErrorActionPreference='Stop'
$OutputEncoding=[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$cli=Join-Path $root 'target/debug/boddy-cli.exe'
if(!(Test-Path -LiteralPath $cli -PathType Leaf)){throw 'Compila primero boddy-cli.'}
$isolated=Join-Path ([IO.Path]::GetTempPath()) ('boddy-autoescuela-'+[guid]::NewGuid().ToString('N'))
$previous=[Environment]::GetEnvironmentVariable('SUPER_GRAFO_MEMORIA_DIR')
$env:SUPER_GRAFO_MEMORIA_DIR=$isolated
function Run([string]$Flag){
    $out=& $cli autoescuela-rust $Flag
    if($LASTEXITCODE -ne 0){throw "Falló autoescuela-rust $Flag"}
    return ($out | ConvertFrom-Json)
}
try {
    $status=Run '--estado'
    if($status.plan.next -ne 'learn'){throw 'Debe detectar la habilidad ausente.'}
    $first=Run '--ciclo'
    if($first.state -ne 'Completed' -or $first.steps.Count -ne 2 -or
       $first.steps[0].action -ne 'learn' -or $first.steps[1].action -ne 'transfer' -or
       $first.steps[0].result.source_verified -ne 10 -or $first.llm_calls -ne 0 -or $first.network){throw 'Primer ciclo incorrecto.'}
    $saved=$first.steps[0].result
    $firstExam=$first.steps[1].result
    if($firstExam.rule_origin.revision -ne $saved.revision -or $firstExam.source_lesson_rerun -ne $false -or
       $firstExam.strict.with_reuse.exam_passed -ne 8 -or $firstExam.wrapping_control.with_contract.exam_passed -ne 5){throw 'Transferencia inicial incorrecta.'}
    $status=Run '--estado'
    if($status.plan.next -ne 'transfer' -or $status.plan.revision -ne $saved.revision){throw 'No se recuperó la misma revisión.'}
    $second=Run '--ciclo'
    if($second.state -ne 'Completed' -or $second.steps.Count -ne 1 -or $second.steps[0].action -ne 'transfer' -or
       $second.steps[0].result.rule_origin.revision -ne $saved.revision -or $second.steps[0].result.source_lesson_rerun -ne $false -or
       $second.steps[0].result.strict.with_reuse.exam_passed -ne 8 -or $second.steps[0].result.wrapping_control.with_contract.exam_passed -ne 5){throw 'Segundo ciclo reaprendió o falló.'}
    if($saved.proof -cnotmatch '^evals/operative-runs/suma-segura-rust-[0-9]+-[0-9]+\.txt$'){throw 'Comprobante inesperado.'}
    $p=(Resolve-Path -LiteralPath (Join-Path $root $saved.proof)).Path
    $expected=(Resolve-Path -LiteralPath (Join-Path $root 'evals/operative-runs')).Path
    if([IO.Path]::GetDirectoryName($p) -ne $expected){throw 'Prueba fuera de alcance.'}
    $original=[IO.File]::ReadAllBytes($p)
    try {
        [IO.File]::AppendAllText($p,"Cambio de control aislado.",[Text.UTF8Encoding]::new($false))
        $status=Run '--estado'
        if($status.plan.next -ne 'review'){throw 'No detectó evidencia modificada.'}
        $out=& $cli autoescuela-rust --ciclo 2>$null
        if($LASTEXITCODE -eq 0){throw 'El ciclo no se detuvo.'}
        $blocked=$out | ConvertFrom-Json
        if($blocked.state -ne 'Stopped' -or $blocked.steps.Count -ne 0 -or $blocked.reason -ne 'fuente_por_revisar'){throw 'Ejecutó acciones con evidencia obsoleta.'}
    } finally {
        [IO.File]::WriteAllBytes($p,$original)
    }
    [ordered]@{state='passed';first_lesson=10;strict_transfer=8;contract_control=5;
        second_process_reused=$true;revision=$saved.revision;stale_evidence_stopped=$true;llm_calls=0;
        memory_directory=$isolated;proof=$saved.proof;first_report=$firstExam.journal_path;
        second_report=$second.steps[0].result.journal_path} | ConvertTo-Json -Compress
} finally {
    [Environment]::SetEnvironmentVariable('SUPER_GRAFO_MEMORIA_DIR',$previous)
}
