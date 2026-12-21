param([ValidateSet("Auto","4K","Fijo")][string]$Perfil="Auto",[ValidateRange(-1,3600)][int]$ReposoSegundos=120,[switch]$Prueba,[string]$Modelo='qwen2.5-coder-7b')
$ErrorActionPreference = 'Stop'
$projectRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$server = Join-Path $projectRoot 'runtime\llama\llama-server.exe'
$seleccion=& (Join-Path $PSScriptRoot 'Resolve-Model.ps1') -Modelo $Modelo
$model=$seleccion.file
$keyFile = Join-Path $projectRoot 'runtime\access.key'
if (-not (Test-Path -LiteralPath $keyFile)) {
    [IO.Directory]::CreateDirectory((Split-Path -Parent $keyFile)) | Out-Null
    [IO.File]::WriteAllText($keyFile, ([Guid]::NewGuid().ToString('N') + [Guid]::NewGuid().ToString('N')))
}
$localHeaders = @{Authorization = 'Bearer ' + [IO.File]::ReadAllText($keyFile).Trim()}
function Test-Ready {
    try {
        $health = Invoke-RestMethod 'http://127.0.0.1:17861/health' -TimeoutSec 2
        $models = Invoke-RestMethod 'http://127.0.0.1:17861/v1/models' -Headers $localHeaders -TimeoutSec 2
        return ($health.status -eq 'ok' -and @($models.data.id) -contains $seleccion.alias)
    } catch { return $false }
}
if (Test-Ready) { if ($Prueba) {throw 'Ya hay un motor disponible; no se modificó.'}; 'Boddy: motor local disponible.'; return }
if (-not (Test-Path -LiteralPath $server) -or -not (Test-Path -LiteralPath $model)) { throw 'Falta el motor o modelo. Ejecuta tools/Install-Model.ps1.' }
if ($null -ne (Get-NetTCPConnection -LocalPort 17861 -State Listen -ErrorAction SilentlyContinue)) {
    throw 'Hay otro motor atendiendo. Usa Stop-Model.ps1 si quieres cambiarlo; no se detuvo nada.'
}
$null=& (Join-Path $PSScriptRoot 'Resolve-Model.ps1') -Modelo $Modelo -VerificarHuella
if ($seleccion.externo -and $Perfil -eq 'Fijo') {throw 'Un GGUF registrado requiere el plan automático o 4K.'}
$contexto=8192
$perfilEfectivo='fijo-8k'
if($Perfil -ne 'Fijo'){
    $plan = & (Join-Path $PSScriptRoot 'Plan-Model.ps1') -Perfil $Perfil -Modelo $Modelo
    $contexto=[int]$plan.contexto
    $perfilEfectivo=$plan.perfil
    Write-Host "Boddy: $perfilEfectivo; $($plan.vram_libre_mib) MiB libres, $($plan.vram_estimada_mib) MiB estimados y $($plan.reserva_mib) MiB de margen solicitado."
}
$arguments = '--model "' + $model + '" --alias ' + $seleccion.alias + ' --host 127.0.0.1 --port 17861 --ctx-size ' + $contexto + ' --parallel 1 --gpu-layers 99 --device Vulkan0 --flash-attn on --batch-size 256 --ubatch-size 128 --load-mode mmap --sleep-idle-seconds ' + $ReposoSegundos
$arguments += ' --api-key-file "' + $keyFile + '" --cors-origins http://127.0.0.1:17861 --no-webui'
$log = if ($Prueba) { Join-Path ([IO.Path]::GetTempPath()) ('boddy-gguf-' + [guid]::NewGuid().ToString('N')) } else { Join-Path $projectRoot 'runtime\server' }
$process = Start-Process -FilePath $server -ArgumentList $arguments -WorkingDirectory (Split-Path -Parent $server) -WindowStyle Hidden -RedirectStandardOutput "$log.out.log" -RedirectStandardError "$log.err.log" -PassThru
if (-not $Prueba) { [IO.File]::WriteAllText((Join-Path $projectRoot 'runtime\server.pid'), [string]$process.Id) }
for ($i = 0; $i -lt 150; $i++) {
    if (Test-Ready) { if ($Prueba) {return $process}; "Boddy: modelo listo en GPU ($perfilEfectivo)."; return }
    if ($process.HasExited) { throw ('El motor termino. Revisa runtime/server.err.log. Codigo: ' + $process.ExitCode) }
    Start-Sleep -Milliseconds 1000
}
if (-not $process.HasExited) { $process.Kill() }
throw 'El modelo no estuvo listo en el tiempo permitido. Revisa runtime/server.err.log.'
