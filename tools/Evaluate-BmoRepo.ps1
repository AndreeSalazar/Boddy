param([Parameter(Mandatory=$true)][string]$Bmo)
$ErrorActionPreference='Stop'
$proyecto=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
Push-Location $proyecto
$motor=$null
try {
 $bmo=(Resolve-Path -LiteralPath $Bmo).Path
 $revision=git -C $bmo rev-parse HEAD
 if($LASTEXITCODE -ne 0 -or $revision -notmatch '^767a4ff'){throw "Esta pauta fue revisada para BMO-X2 767a4ff; revisión local: $revision"}
 $dir=Join-Path $proyecto ('data/evaluations/repo-qa-'+[guid]::NewGuid().ToString('N').Substring(0,8))
 $null=New-Item -ItemType Directory -Path $dir
 $zip=Join-Path $dir 'snapshot.zip'
 $copia=Join-Path $dir 'bmo'
 git -C $bmo archive HEAD --format=zip "--output=$zip" -- README.md REFERENCE.es.md Doc kernel ring3
 if($LASTEXITCODE -ne 0){throw 'No se obtuvo la instantánea de Git.'}
 Expand-Archive -LiteralPath $zip -DestinationPath $copia
 Remove-Item -LiteralPath $zip
 cargo build -p boddy-cli --locked --offline
 if($LASTEXITCODE -ne 0){throw 'Boddy no compiló.'}
 if(Get-NetTCPConnection -LocalPort 17861 -State Listen -ErrorAction SilentlyContinue){throw 'Ya hay otro motor atendiendo. No se detuvo ni se hizo una comparación con un modelo sin verificar.'}
 $motor=& .\tools\Start-Model.ps1 -Perfil Auto -Prueba -ReposoSegundos -1
 [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
 $OutputEncoding=[Console]::OutputEncoding
 $casos=Get-Content -LiteralPath evals/bmo-repo-qa-v1.json -Raw -Encoding UTF8|ConvertFrom-Json
 $modes=@('nombre','grafo','neuronal');$rows=[Collections.Generic.List[object]]::new();$i=0
 foreach($caso in $casos){
   for($j=0;$j -lt 3;$j++){
      $modo=$modes[($i+$j)%3]
      $p=@{pregunta=$caso.pregunta;claves=$caso.claves;modo=$modo}|ConvertTo-Json -Compress
      $watch=[Diagnostics.Stopwatch]::StartNew()
      try{
        $raw=$p | & .\target\debug\boddy-cli.exe repo-qa $copia
        if($LASTEXITCODE -ne 0){throw 'La CLI no devolvió un resultado.'}
        $r=$raw|ConvertFrom-Json
      }catch{$r=[pscustomobject]@{estado='error';fuentes=@();tokens_entrada=0;ms=$watch.ElapsedMilliseconds;error=$_.Exception.Message}}
      $positivo=$caso.rutas.Count -gt 0
      $hit=$positivo -and @($r.fuentes|Where-Object{$_ -in $caso.rutas}).Count -gt 0
      $apoyada=$positivo -and $r.estado -eq 'cita_verificada' -and $r.cita.ruta -in $caso.rutas -and $r.respuesta -match $caso.respuesta -and $r.cita.cita -match $caso.cita
      $abstiene=-not $positivo -and $r.estado -eq 'sin_evidencia'
      $rows.Add([pscustomobject]@{id=$caso.id;modo=$modo;positivo=$positivo;fuente=$hit;apoyada=$apoyada;abstiene=$abstiene;resultado=$r})
   }
   $i++
   [IO.File]::WriteAllText((Join-Path $dir 'detalle.json'),(ConvertTo-Json -InputObject @($rows.ToArray()) -Depth 16),[Text.UTF8Encoding]::new($false))
   Write-Host "$i/$($casos.Count) casos comparados"
 }
 $resumen=foreach($modo in $modes){
   $m=@($rows|Where-Object modo -eq $modo)
   [pscustomobject]@{modo=$modo;fuentes=@($m|Where-Object fuente).Count;apoyadas_por_pauta=@($m|Where-Object apoyada).Count;
     abstenciones=@($m|Where-Object abstiene).Count;errores=@($m|Where-Object {$_.resultado.estado -eq 'error'}).Count;
     rechazadas=@($m|Where-Object {$_.resultado.estado -eq 'rechazado'}).Count;
     tokens_total=($m.resultado.tokens_entrada|Measure-Object -Sum).Sum;
     ms_media=[Math]::Round(($m.resultado.ms|Measure-Object -Average).Average)}
 }
 $report=[pscustomobject]@{revision=$revision;positivas=@($casos|Where-Object{$_.rutas.Count -gt 0}).Count;negativas=@($casos|Where-Object{$_.rutas.Count -eq 0}).Count;resumen=@($resumen);directorio=$dir}
 $json=$report|ConvertTo-Json -Depth 10
 [IO.File]::WriteAllText((Join-Path $dir 'resumen.json'),$json,[Text.UTF8Encoding]::new($false))
 $json
}finally{
 if($null -ne $motor -and -not $motor.HasExited){Stop-Process -InputObject $motor -ErrorAction SilentlyContinue}
 Pop-Location
}
