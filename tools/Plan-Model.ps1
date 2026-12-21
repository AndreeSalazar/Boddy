param(
    [ValidateSet('Auto','4K')][string]$Perfil = 'Auto',
    [ValidateRange(-1,262144)][int]$VramLibreMiB = -1
)
$ErrorActionPreference='Stop'
$proyecto=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$modelo=Join-Path $proyecto 'models\qwen2.5-coder-7b-instruct-q4_k_m.gguf'
$grafo=if($env:BODDY_SG_BIN){$env:BODDY_SG_BIN}else{Join-Path (Split-Path -Parent $proyecto) 'SUPER GRAFO\ultra-carpetas\target\release\ultra-carpetas.exe'}
if(-not (Test-Path -LiteralPath $grafo -PathType Leaf)){throw 'Falta el binario de SUPER GRAFO con Inspector GGUF. Define BODDY_SG_BIN.'}
if(-not (Test-Path -LiteralPath $modelo -PathType Leaf)){throw 'Falta el GGUF local.'}
$bloqueo=Get-Content -LiteralPath (Join-Path $proyecto 'models.lock.json') -Raw | ConvertFrom-Json
if((Get-Item -LiteralPath $modelo).Length -ne $bloqueo.model_size){throw 'El tamaño del GGUF no coincide con el modelo fijado.'}
$salida=& $grafo --gguf $modelo
if($LASTEXITCODE -ne 0){throw 'SUPER GRAFO no pudo abrir la tabla GGUF. Actualiza su ejecutable; no se inició el motor.'}
$m=$salida|ConvertFrom-Json
if($m.arquitectura -ne 'qwen2' -or $m.bytes_archivo -ne $bloqueo.model_size){throw 'Este plan solo admite el modelo Qwen2 fijado.'}
$mt=$m.metadatos
$bloques=[long]$mt.'qwen2.block_count'
$cabezas=[long]$mt.'qwen2.attention.head_count'
$kv=[long]$mt.'qwen2.attention.head_count_kv'
$embedding=[long]$mt.'qwen2.embedding_length'
if($bloques -lt 1 -or $bloques -gt 200 -or $cabezas -lt 1 -or $kv -lt 1 -or $kv -gt $cabezas -or $embedding -lt 1 -or $embedding -gt 65536 -or ($embedding % $cabezas) -ne 0){throw 'Faltan dimensiones válidas para estimar la caché KV.'}
$k=[long]$mt.'qwen2.attention.key_length'
$v=[long]$mt.'qwen2.attention.value_length'
if($k -eq 0){$k=[long]($embedding/$cabezas)}
if($v -eq 0){$v=[long]($embedding/$cabezas)}
if($k -lt 1 -or $k -gt 4096 -or $v -lt 1 -or $v -gt 4096){throw 'Dimensiones KV no admitidas.'}
$simulado=$VramLibreMiB -ge 0
if(-not $simulado){
    $gpu=@(& nvidia-smi --query-gpu=memory.free --format=csv,noheader,nounits)
    if($LASTEXITCODE -ne 0 -or $gpu.Count -ne 1 -or [string]$gpu[0] -notmatch '^\s*[0-9]+\s*$'){throw 'No se pudo medir una única GPU NVIDIA. No se inició el motor.'}
    $VramLibreMiB=[int]([string]$gpu[0]).Trim()
}
$pesosMiB=[int][Math]::Ceiling([double]$m.bytes_archivo/1MB)
$bufferMiB=1536
$reservaMiB=1536
$opciones=if($Perfil -eq '4K'){ @(4096) } else { @(8192,4096) }
foreach($n in $opciones){
    if([long]$mt.'qwen2.context_length' -lt $n){continue}
    $kvMiB=[int][Math]::Ceiling(($bloques*$kv*($k+$v)*2.0*$n)/1MB)
    $estimado=$pesosMiB+$kvMiB+$bufferMiB
    if($VramLibreMiB -ge $estimado+$reservaMiB){
        return [pscustomobject]@{perfil=('gpu-'+($n/1024)+'k');contexto=$n;capas_gpu=99;bloques=$bloques;tensores=@($m.tensores).Count;tabla_bytes=$m.inicio_pesos;
            pesos_mib=$pesosMiB;kv_mib=$kvMiB;buffers_estimados_mib=$bufferMiB;reserva_mib=$reservaMiB;vram_libre_mib=$VramLibreMiB;vram_estimada_mib=$estimado;simulado=$simulado}
    }
}
throw "VRAM insuficiente para iniciar con margen ($VramLibreMiB MiB libres). Cierra tareas de GPU y reintenta. No se cambia a CPU automáticamente."
