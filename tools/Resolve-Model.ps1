param([string]$Modelo='qwen2.5-coder-7b',[switch]$VerificarHuella)
$ErrorActionPreference='Stop'
if($Modelo -cnotmatch '^[a-z][a-z0-9._-]{0,47}$'){throw 'Identificador de modelo inválido.'}
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$h=Join-Path $root 'models'
$d=Get-Item -LiteralPath $h
if(-not $d.PSIsContainer -or ($d.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw 'No se acepta un directorio de modelos enlazado.'}
$lock=Get-Content -LiteralPath (Join-Path $root 'models.lock.json') -Raw|ConvertFrom-Json
$base='qwen2.5-coder-7b'
$local=$Modelo -cne $base
if($local){
 $config=Join-Path $h 'registered.json'
 $item=Get-Item -LiteralPath $config
 if($item.Length -gt 32768 -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw 'Registro externo o demasiado grande.'}
 $spec=Get-Content -LiteralPath $config -Raw -Encoding UTF8|ConvertFrom-Json
 if($spec.schema -ne 1 -or @($spec.models).Count -gt 12){throw 'Registro de modelos inválido.'}
 $matches=@($spec.models|Where-Object {$_.id -ceq $Modelo})
 if($matches.Count -ne 1){throw 'ID no registrado o duplicado.'}
 $entry=$matches[0]
 if($entry.file -ceq 'qwen2.5-coder-7b-instruct-q4_k_m.gguf' -or $entry.file -notmatch '^[a-z0-9_-][a-z0-9._-]{0,121}\.gguf$') {throw 'Nombre GGUF no permitido.'}
 if($entry.sha256 -notmatch '^[0-9a-f]{64}$' -or [long]$entry.bytes -lt 1){throw 'Falta huella o tamaño válido.'}
 $name=[string]$entry.file;$bytes=[long]$entry.bytes;$digest=[string]$entry.sha256;$alias="boddy-$Modelo"
}else{
 $name='qwen2.5-coder-7b-instruct-q4_k_m.gguf';$bytes=[long]$lock.model_size;$digest=[string]$lock.model_sha256;$alias='boddy-1.0'
}
$full=Join-Path $h $name
$item=Get-Item -LiteralPath $full
if($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $item.Length -ne $bytes){throw 'El GGUF no es el archivo regular con el tamaño registrado.'}
if($VerificarHuella -and $local -and (Get-FileHash -LiteralPath $full -Algorithm SHA256).Hash -ne $digest){throw 'La huella del GGUF no coincide con el registro.'}
[pscustomobject]@{id=$Modelo;file=$full;bytes=$bytes;alias=$alias;externo=$local}