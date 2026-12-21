# Prepara copias acotadas. No cambia el toolchain ni el caché original.
$ErrorActionPreference='Stop'
$patchDir=Join-Path $PSScriptRoot 'vendor'
[IO.Directory]::CreateDirectory($patchDir)|Out-Null
$cargoHome=if($env:CARGO_HOME){$env:CARGO_HOME}else{Join-Path $HOME '.cargo'}
$registries=Join-Path $cargoHome 'registry/src'
function Initialize-Crate([string]$id,[string]$version){
    $dest=Join-Path $patchDir $id
    if(Test-Path -LiteralPath (Join-Path $dest '.boddy-compat-v1')){return $null}
    if(Test-Path -LiteralPath $dest){throw "Existe una copia sin comprobar en $dest. No se sobrescribió."}
    Push-Location (Join-Path $PSScriptRoot '../..')
    try {
        & cargo info "$id@$version"|Out-Null
        if($LASTEXITCODE){throw "No se pudo preparar $id $version"}
    } finally { Pop-Location }
    $registry=Get-ChildItem -LiteralPath $registries -Directory |
        Where-Object {$_.Name -like 'index.crates.io-*'} |
        Where-Object {Test-Path -LiteralPath (Join-Path $_.FullName "$id-$version")} |
        Select-Object -First 1
    if(!$registry){throw "Falta la copia oficial de $id"}
    Copy-Item -LiteralPath (Join-Path $registry.FullName "$id-$version") -Destination $dest -Recurse
    return $dest
}
$macros=Initialize-Crate 'gpui-pre-macros' '0.3.16'
if($macros){
    $p=Join-Path $macros 'src/derive_inspector_reflection.rs'
    $s=[IO.File]::ReadAllText($p)
    if(!$s.Contains("line.trim_prefix(' ');")){throw 'El código original de macros no coincide'}
    [IO.File]::WriteAllText($p,$s.Replace("line.trim_prefix(' ');","line.strip_prefix(' ').unwrap_or(line.as_str());"))
    [IO.File]::WriteAllText((Join-Path $macros '.boddy-compat-v1'),'stable str::strip_prefix')
}
$core=Initialize-Crate 'gpui-fast' '0.1.24'
if($core){
    $p=Join-Path $core 'src/app.rs'
    $s=[IO.File]::ReadAllText($p)
    $marker='/// A mutable reference to an entity owned by GPUI'
    if(!$s.Contains($marker) -or !$s.Contains('mem::{self, DropGuard},')){throw 'El código original de GPUI Fast no coincide'}
    $guard=[IO.File]::ReadAllText((Join-Path $PSScriptRoot 'compat/lease_guard.rs'))
    $s=$s.Replace('mem::{self, DropGuard},','mem,')
    $s=$s.Replace($marker,$guard+[char]10+$marker)
    $s=$s.Replace('guard: DropGuard<','guard: LeaseGuard<').Replace('guard: DropGuard::new(','guard: LeaseGuard::new(')
    [IO.File]::WriteAllText($p,$s)
    [IO.File]::WriteAllText((Join-Path $core '.boddy-compat-v1'),'stable Drop lease')
}
