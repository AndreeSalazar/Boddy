param(
    [ValidateSet('iniciar','estado','pausa','reanudar','detener')][string]$Accion='estado',
    [ValidateRange(60,86400)][int]$IntervaloSegundos=900,
    [switch]$Web,
    [switch]$Cuda,
    [switch]$PC
)
$ErrorActionPreference='Stop'
$OutputEncoding=[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$cli=Join-Path $root 'target/debug/boddy-cli.exe'
if(!(Test-Path -LiteralPath $cli -PathType Leaf)){throw 'Compila primero boddy-cli.'}
function State {
    $raw=& $cli resident --estado
    if($LASTEXITCODE -ne 0){throw 'No se pudo leer Resident.'}
    $s=$raw | ConvertFrom-Json
    $alive=$false
    if($s.lock -and $s.lock.pid -gt 0){
        $proc=Get-Process -Id $s.lock.pid -ErrorAction SilentlyContinue
        if($proc -and $proc.Path -eq $cli){$alive=$true}
    }
    $s | Add-Member -NotePropertyName process_alive -NotePropertyValue $alive
    return $s
}
switch($Accion){
    'iniciar'{
        $s=State
        if($s.process_alive){$s|ConvertTo-Json -Depth 10;return}
        if($s.lock){throw 'Bloqueo previo sin proceso confirmado. No se borra ni se duplica Resident automáticamente.'}
        if($Cuda -and !(Test-Path -LiteralPath (Join-Path $root 'target/cuda/boddy-cuda-trainer.exe'))){
            throw 'Compila primero tools/Build-Cuda.ps1.'
        }
        $args2=@('resident','--run',[string]$IntervaloSegundos)
        if($Web){$args2+='--web'}
        if($Cuda){$args2+='--cuda'}
        if($PC){$args2+='--pc'}
        $logDir=Join-Path $root 'runtime/resident'
        [IO.Directory]::CreateDirectory($logDir)|Out-Null
        $p=Start-Process -FilePath $cli -ArgumentList $args2 -WorkingDirectory $root -WindowStyle Hidden -RedirectStandardError (Join-Path $logDir 'stderr.log') -RedirectStandardOutput (Join-Path $logDir 'stdout.log') -PassThru
        for($i=0;$i -lt 40;$i++){
            Start-Sleep -Milliseconds 250
            if($p.HasExited){throw "Resident terminó con código $($p.ExitCode). Revisa runtime/resident/stderr.log."}
            $s=State
            if($s.process_alive -and $s.lock.pid -eq $p.Id){$s|ConvertTo-Json -Depth 10;return}
        }
        throw 'No se confirmó el bloqueo del proceso. Consulta estado.'
    }
    'estado'{State|ConvertTo-Json -Depth 10}
    default{
        $flag=switch($Accion){'pausa'{'--pausa'};'reanudar'{'--reanudar'};'detener'{'--detener'}}
        $null=& $cli resident $flag
        if($LASTEXITCODE -ne 0){throw "Falló $Accion"}
        if($Accion -eq 'detener'){
            for($i=0;$i -lt 20;$i++){
                $s=State
                if(!$s.process_alive){break}
                Start-Sleep -Milliseconds 500
            }
        }
        State|ConvertTo-Json -Depth 10
    }
}
