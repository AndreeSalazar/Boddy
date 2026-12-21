param()
$ErrorActionPreference='Stop'
$OutputEncoding=[Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding=$OutputEncoding
$project=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$cli=Join-Path $project 'target\debug\boddy-cli.exe'
$cases=@(
    @{id='original';q='¿Cómo compilo las pruebas sin ejecutarlas?';expects=@('no-run')},
    @{id='sin-correr';q='Necesito que compiles los tests sin correrlos.';expects=@('no-run')},
    @{id='english';q='Build tests without running them.';expects=@('no-run')},
    @{id='imperativo';q='Compila los tests, pero no los ejecutes.';expects=@('no-run')},
    @{id='doble-intencion';q='Compila las pruebas sin conexión y no las ejecutes.';expects=@('no-run','offline')},
    @{id='negacion-compilar';q='No quiero compilar las pruebas.';expects=@()},
    @{id='si-ejecutar';q='Ejecuta las pruebas sin conexión.';expects=@('offline')},
    @{id='dato-local';q='¿Cuánta VRAM usa --no-run en mi RTX?';expects=@()}
)
$results=foreach($case in $cases){
    $q=@{action='consultar';modo='bilingue';fuente='cargo-test';pregunta=$case.q}|ConvertTo-Json -Compress
    $r=$q|& $cli web-rust|ConvertFrom-Json
    if($LASTEXITCODE){throw "Falló la consulta: $($case.id)"}
    $seen=@($r.citas|ForEach-Object {($_.ancla -split '---')[-1]})
    $same=(($seen|Sort-Object)-join ',') -eq (($case.expects|Sort-Object)-join ',')
    $state=if($case.expects.Count){'citas_encontradas'}else{'evidencia_insuficiente'}
    [ordered]@{id=$case.id;ok=$same -and $r.estado -eq $state;estado=$r.estado;banderas=$seen}
}
$result=[ordered]@{total=$cases.Count;aciertos=@($results|Where-Object {$_.ok}).Count;casos=@($results)}
$result|ConvertTo-Json -Depth 6
if($result.aciertos -ne $result.total){throw 'Falló un control dirigido de no-run'}
