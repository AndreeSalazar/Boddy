param([switch]$ConInternet)
$ErrorActionPreference='Stop'
$OutputEncoding=[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$cli=Join-Path $root 'target/debug/boddy-cli.exe'
if(!(Test-Path -LiteralPath $cli -PathType Leaf)){throw 'Compila primero boddy-cli.'}
$prior=[Environment]::GetEnvironmentVariable('SUPER_GRAFO_MEMORIA_DIR')
$env:SUPER_GRAFO_MEMORIA_DIR=Join-Path ([IO.Path]::GetTempPath()) ('boddy-auto-web-'+[guid]::NewGuid().ToString('N'))
try {
    $initial=& $cli autoescuela-web | ConvertFrom-Json
    if($LASTEXITCODE -ne 0 -or $initial.passed -ne 0 -or $initial.next_source -ne 'cargo-test' -or $initial.network_requested){throw 'Memoria vacía incorrecta.'}
    if(!$ConInternet){
        [ordered]@{state='passed';network=$false;next=$initial.next_source}|ConvertTo-Json -Compress
        return
    }
    $rows=@()
    foreach($n in 1..4){
        $r=& $cli autoescuela-web --actualizar | ConvertFrom-Json
        if($LASTEXITCODE -ne 0 -or $r.llm_calls -ne 0 -or $r.auto_publish -ne $false){throw "Ciclo $n incorrecto."}
        $rows+= [ordered]@{cycle=$n;passed=$r.passed;next=$r.next_source;updated=$r.updated.fuente;revision=$r.updated.revision}
    }
    if(($rows.passed -join ',') -ne '3,4,5,5' -or
        ($rows.updated -join ',') -ne 'cargo-test,cargo-build,rust-hola,' -or $rows[3].next -ne $null){
        throw 'Secuencia de estudio inesperada.'
    }
    $null=& $cli autoescuela-web --actualizar 'https://example.com' 2>$null
    if($LASTEXITCODE -eq 0){throw 'Aceptó fuente externa no permitida.'}
    $cache=& $cli autoescuela-web | ConvertFrom-Json
    if($LASTEXITCODE -ne 0 -or $cache.passed -ne 5 -or $cache.network_requested){throw 'No reutilizó las tres capturas.'}
    [ordered]@{state='passed';initial=0;cycles=$rows;cache_passed=$cache.passed;external_rejected=$true}|ConvertTo-Json -Depth 5 -Compress
} finally {
    [Environment]::SetEnvironmentVariable('SUPER_GRAFO_MEMORIA_DIR',$prior)
}
