param([switch]$SoloRegistrar)
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$lock=Get-Content -LiteralPath (Join-Path $root 'models.qwen35.lock.json') -Raw | ConvertFrom-Json
if($lock.id -ne 'qwen3.5-9b' -or $lock.file -ne 'qwen3.5-9b-q4_k_m.gguf' -or
   $lock.repo -ne 'unsloth/Qwen3.5-9B-GGUF' -or $lock.revision -notmatch '^[a-f0-9]{40}$' -or
   $lock.filename -ne 'Qwen3.5-9B-Q4_K_M.gguf' -or $lock.sha256 -notmatch '^[a-f0-9]{64}$'){throw 'Lock de modelo invalido.'}
$dir=Join-Path $root 'models'
$item=Get-Item -LiteralPath $dir
if(!$item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw 'Directorio de modelos invalido'}
$target=Join-Path $dir $lock.file
$part="$target.part"
function Check-File($path){
    $f=Get-Item -LiteralPath $path
    if($f.PSIsContainer -or ($f.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $f.Length -ne [long]$lock.bytes){throw 'Archivo GGUF invalido'}
    if((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $lock.sha256){throw 'Huella incorrecta; archivo conservado para revision'}
}
if(!(Test-Path -LiteralPath $target)){
    if($SoloRegistrar){throw 'Modelo pendiente de descarga'}
    if(Test-Path -LiteralPath $part){
        $f=Get-Item -LiteralPath $part
        if($f.PSIsContainer -or ($f.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw 'Descarga parcial invalida'}
    }
    $url="https://huggingface.co/$($lock.repo)/resolve/$($lock.revision)/$($lock.filename)"
    & curl.exe -L --fail --retry 2 --connect-timeout 20 --max-time 1200 --continue-at - --output $part $url
    if($LASTEXITCODE -ne 0){throw 'Descarga incompleta; conserva el parcial'}
    Check-File $part
    Move-Item -LiteralPath $part -Destination $target
}
Check-File $target
$reg=Join-Path $dir 'registered.json'
$rows=@()
if(Test-Path -LiteralPath $reg){
    $f=Get-Item -LiteralPath $reg
    if($f.Length -gt 32768 -or ($f.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw 'Registro externo o demasiado grande'}
    $previous=Get-Content -LiteralPath $reg -Raw | ConvertFrom-Json
    if($previous.schema -ne 1 -or @($previous.models).Count -gt 12){throw 'Registro invalido'}
    $rows=@($previous.models)
}
$matches=@($rows|Where-Object {$_.id -eq $lock.id -or $_.file -eq $lock.file})
if($matches.Count -gt 0){
    if($matches.Count -ne 1 -or $matches[0].id -ne $lock.id -or $matches[0].file -ne $lock.file -or
       $matches[0].sha256 -ne $lock.sha256 -or [long]$matches[0].bytes -ne [long]$lock.bytes){throw 'Registro conflictivo, no se sobrescribio'}
}else{
    if($rows.Count -ge 12){throw 'Registro lleno'}
    $rows+=@([pscustomobject]@{id=$lock.id;file=$lock.file;bytes=$lock.bytes;sha256=$lock.sha256})
    $new=Join-Path $dir ("registered-"+[guid]::NewGuid().ToString('N')+".tmp")
    $json=ConvertTo-Json -InputObject @{schema=1;models=$rows} -Depth 5
    [IO.File]::WriteAllText($new,$json,[Text.UTF8Encoding]::new($false))
    # Recheck existing registration before replacing to avoid losing a concurrent update.
    if(Test-Path -LiteralPath $reg){
        $now=Get-Content -LiteralPath $reg -Raw | ConvertFrom-Json
        if(($now|ConvertTo-Json -Depth 10 -Compress) -ne ($previous|ConvertTo-Json -Depth 10 -Compress)){throw 'Registro cambio durante descarga'}
        [IO.File]::Replace($new,$reg,$null)
    }else{Move-Item -LiteralPath $new -Destination $reg}
}
[pscustomobject]@{id=$lock.id;bytes=$lock.bytes;sha256=$lock.sha256;verified=$true;file=$target;license=$lock.license}
