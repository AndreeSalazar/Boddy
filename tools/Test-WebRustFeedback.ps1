param()
$ErrorActionPreference='Stop'
$OutputEncoding=[Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding=$OutputEncoding
$project=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$cli=Join-Path $project 'target\debug\boddy-cli.exe'
if(!(Test-Path -LiteralPath $cli)){throw 'Primero compila boddy-cli.'}
$tempBase=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd([IO.Path]::DirectorySeparatorChar)
$temp=Join-Path $tempBase ('boddy-web-eval-'+[guid]::NewGuid().ToString('N'))
$previous=[Environment]::GetEnvironmentVariable('SUPER_GRAFO_MEMORIA_DIR','Process')
[IO.Directory]::CreateDirectory($temp)|Out-Null
$env:SUPER_GRAFO_MEMORIA_DIR=$temp
function Invoke-WebRust($request){
    $json=($request|ConvertTo-Json -Compress)|& $cli web-rust
    if($LASTEXITCODE){throw "Falló el comando web-rust ($($request.action))."}
    $json|ConvertFrom-Json
}
function Is-Evidence($c,$case){
    $c -and $c.ancla -match $case.anchor -and $c.cita -match $case.evidence
}
try {
    $snap=Invoke-WebRust @{action='actualizar';fuente='cargo-test'}
    # Etiquetas fijadas antes de comparar. No se guardan votos de las preguntas de evaluación.
    $cases=@(
      @{id='locked';anchor='---locked$';evidence='Cargo\.lock|lock file';train='--locked cargo lockfile dependency change';held=@(
          '--locked lockfile dependency', 'cargo --locked dependency change lockfile')},
      @{id='offline';anchor='---offline$';evidence='Prevent.*network';train='--offline cargo network access prevent';held=@(
          '--offline network access', 'prevent network access --offline')},
      @{id='frozen';anchor='---frozen$';evidence='Equivalent';train='--frozen equivalent specifying flags';held=@(
          '--frozen equivalent flags', 'is specifying --frozen equivalent') }
    )
    foreach($case in $cases){
        $found=Invoke-WebRust @{action='consultar';fuente='cargo-test';pregunta=$case.train}
        $good=@($found.citas|Where-Object {Is-Evidence $_ $case})
        if(!$good.Count){throw "No se encontró la cita esperada para el ejemplo $($case.id)."}
        $rule=@{action='valorar';pregunta=$case.train;revision=$good[0].revision;bloque=$good[0].bloque;util=$true}
        $null=Invoke-WebRust $rule
        $bad=@($found.citas|Where-Object {-not (Is-Evidence $_ $case)})
        if($bad.Count){
            $null=Invoke-WebRust @{action='valorar';pregunta=$case.train;revision=$bad[0].revision;bloque=$bad[0].bloque;util=$false}
        }
    }
    $results=@(foreach($case in $cases){
        foreach($q in $case.held){
            $before=Invoke-WebRust @{action='consultar';fuente='cargo-test';pregunta=$q}
            $after=Invoke-WebRust @{action='consultar';fuente='cargo-test';pregunta=$q;transferir=$true}
            $keyBefore=@($before.citas|ForEach-Object {"$($_.revision):$($_.bloque)"}|Sort-Object)-join ','
            $keyAfter=@($after.citas|ForEach-Object {"$($_.revision):$($_.bloque)"}|Sort-Object)-join ','
            if($keyBefore -ne $keyAfter){throw 'La transferencia alteró la lista de candidatas.'}
            [ordered]@{tema=$case.id;pregunta=$q;base=[bool](Is-Evidence ($before.citas|Select-Object -First 1) $case);
                transfer=[bool](Is-Evidence ($after.citas|Select-Object -First 1) $case);
                votos=@($after.citas|Where-Object {$_.votos_transferidos -gt 0}).Count}
        }
    })
    $unknown=Invoke-WebRust @{action='consultar';pregunta='zzrgpznkxr';transferir=$true}
    $separate=Invoke-WebRust @{action='consultar';fuente='cargo-test';pregunta='--release equivalent network lockfile';transferir=$true}
    if(@($unknown.citas).Count -or @($separate.citas|Where-Object {$_.votos_transferidos -gt 0}).Count){throw 'Falló un control de transferencia.'}
    if(!@($results|Where-Object {$_.votos -gt 0}).Count){throw 'El piloto no ejerció ninguna transferencia.'}
    [ordered]@{fuente='cargo-test';sha256=$snap.sha256;casos=$results.Count;
        primera_cita_correcta_base=@($results|Where-Object base).Count;
        primera_cita_correcta_transfer=@($results|Where-Object transfer).Count;
        controles=2;resultados=$results}|ConvertTo-Json -Depth 7
} finally {
    [Environment]::SetEnvironmentVariable('SUPER_GRAFO_MEMORIA_DIR',$previous,'Process')
    # El SQLite usa una carpeta exclusiva de esta ejecución. No borrar recursivamente.
    if(Test-Path -LiteralPath $temp){
        $resolved=(Resolve-Path -LiteralPath $temp).Path
        if((Split-Path -Parent $resolved) -eq $tempBase -and (Split-Path -Leaf $resolved) -match '^boddy-web-eval-[a-f0-9]{32}$'){
            Get-ChildItem -LiteralPath $resolved -File|Where-Object Name -Match '^[a-f0-9]{16}\.sqlite3(?:-shm|-wal|-journal)?$'|ForEach-Object {Remove-Item -LiteralPath $_.FullName}
            if(-not (Get-ChildItem -LiteralPath $resolved -Force|Select-Object -First 1)){Remove-Item -LiteralPath $resolved}
        }
    }
}
