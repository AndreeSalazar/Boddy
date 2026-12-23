param([ValidateSet('qwen2.5-coder-7b','qwen3.5-9b')][string]$Modelo,
[ValidateSet('Auto','Off','On')][string]$Razonamiento='Off')
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$null=& (Join-Path $PSScriptRoot 'Resolve-Model.ps1') -Modelo $Modelo -VerificarHuella
$path=Join-Path $root 'models/preferred.json'
if(Test-Path -LiteralPath $path){
  $f=Get-Item -LiteralPath $path
  if($f.PSIsContainer -or ($f.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $f.Length -gt 4096){throw 'Preferencia invalida'}
}
$temp=Join-Path $root ('models/preferred-'+[guid]::NewGuid().ToString('N')+'.tmp')
[IO.File]::WriteAllText($temp,(@{schema=1;id=$Modelo;reasoning=$Razonamiento}|ConvertTo-Json -Compress),[Text.UTF8Encoding]::new($false))
if(Test-Path -LiteralPath $path){[IO.File]::Replace($temp,$path,$null)}else{Move-Item -LiteralPath $temp -Destination $path}
"Preferencia guardada: $Modelo ($Razonamiento). No se detuvo ningun motor activo."
