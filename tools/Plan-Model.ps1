param(
    [string]$Modelo='qwen2.5-coder-7b',
    [ValidateSet('Auto','4K')][string]$Perfil = 'Auto',
    [ValidateRange(-1,262144)][int]$VramLibreMiB = -1
)
$ErrorActionPreference='Stop'
$proyecto=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$elegido=& (Join-Path $PSScriptRoot 'Resolve-Model.ps1') -Modelo $Modelo
$modelo=$elegido.file
$grafo=if($env:BODDY_SG_BIN){$env:BODDY_SG_BIN}else{Join-Path (Split-Path -Parent $proyecto) 'SUPER GRAFO\ultra-carpetas\target\release\ultra-carpetas.exe'}
if(-not (Test-Path -LiteralPath $grafo -PathType Leaf)){throw 'Falta el binario de SUPER GRAFO con Inspector GGUF. Define BODDY_SG_BIN.'}
if(-not (Test-Path -LiteralPath $modelo -PathType Leaf)){throw 'Falta el GGUF local.'}
$salida=& $grafo --gguf-resumen $modelo
if($LASTEXITCODE -ne 0){throw 'SUPER GRAFO no pudo abrir la tabla GGUF. Actualiza su ejecutable; no se inició el motor.'}
$m=$salida|ConvertFrom-Json
$arch=[string]$m.arquitectura
if($arch -notin @('qwen2','qwen35') -or $m.bytes_archivo -ne $elegido.bytes){throw 'Arquitectura GGUF no admitida o tamaño incorrecto.'}
$mt=$m.metadatos
function Meta-Int([string]$name) {
    $prop=$mt.PSObject.Properties["$arch.$name"]
    if($null -eq $prop){return [long]0}
    return [long]$prop.Value
}
$bloques=Meta-Int 'block_count'
$cabezas=Meta-Int 'attention.head_count'
$kv=Meta-Int 'attention.head_count_kv'
$embedding=Meta-Int 'embedding_length'
if($bloques -lt 1 -or $bloques -gt 200 -or $cabezas -lt 1 -or $kv -lt 1 -or $kv -gt $cabezas -or $embedding -lt 1 -or $embedding -gt 65536 -or ($embedding % $cabezas) -ne 0){throw 'Faltan dimensiones válidas para estimar la caché KV.'}
$k=Meta-Int 'attention.key_length'
$v=Meta-Int 'attention.value_length'
if($k -eq 0){$k=[long]($embedding/$cabezas)}
if($v -eq 0){$v=[long]($embedding/$cabezas)}
if($k -lt 1 -or $k -gt 4096 -or $v -lt 1 -or $v -gt 4096){throw 'Dimensiones KV no admitidas.'}
# Qwen3.5 combines attention and recurrent layers. Counting KV as if all
# layers used attention is conservative, plus 512 MiB for recurrent state.
# Limit this previously unverified architecture to 4K until a live profile.
if($arch -eq 'qwen35' -and ($elegido.id -ne 'qwen3.5-9b' -or $bloques -ne 32 -or $cabezas -ne 16 -or $kv -ne 4 -or $embedding -ne 4096 -or $k -ne 256 -or $v -ne 256)){
    throw 'Perfil hibrido Qwen3.5 no validado; requiere medicion propia.'
}
$recurrentMiB=if($arch -eq 'qwen35'){512}else{0}
$simulado=$VramLibreMiB -ge 0
if(-not $simulado){
    $gpu=@(& nvidia-smi --query-gpu=memory.free --format=csv,noheader,nounits)
    if($LASTEXITCODE -ne 0 -or $gpu.Count -ne 1 -or [string]$gpu[0] -notmatch '^\s*[0-9]+\s*$'){throw 'No se pudo medir una única GPU NVIDIA. No se inició el motor.'}
    $VramLibreMiB=[int]([string]$gpu[0]).Trim()
}
$pesosMiB=[int][Math]::Ceiling([double]$m.bytes_archivo/1MB)
$bufferMiB=1536
$reservaMiB=1536
$opciones=if($Perfil -eq '4K' -or $arch -eq 'qwen35'){ @(4096) } else { @(8192,4096) }
foreach($n in $opciones){
    if((Meta-Int 'context_length') -lt $n){continue}
    $kvMiB=[int][Math]::Ceiling(($bloques*$kv*($k+$v)*2.0*$n)/1MB)
    $estimado=$pesosMiB+$kvMiB+$bufferMiB+$recurrentMiB
    if($VramLibreMiB -ge $estimado+$reservaMiB){
        return [pscustomobject]@{perfil=('gpu-'+($n/1024)+'k');contexto=$n;capas_gpu=99;bloques=$bloques;tensores=$m.tensores;tabla_bytes=$m.inicio_pesos;
            arquitectura=$arch; pesos_mib=$pesosMiB;kv_mib=$kvMiB;recurrente_mib=$recurrentMiB;buffers_estimados_mib=$bufferMiB;reserva_mib=$reservaMiB;vram_libre_mib=$VramLibreMiB;vram_estimada_mib=$estimado;simulado=$simulado}
    }
}
throw "VRAM insuficiente para iniciar con margen ($VramLibreMiB MiB libres). Cierra tareas de GPU y reintenta. No se cambia a CPU automáticamente."
