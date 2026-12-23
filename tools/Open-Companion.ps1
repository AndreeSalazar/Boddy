param([switch]$Shortcut)
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$exe=Join-Path $root 'window/native/target/debug/boddy-native.exe'
$icon=Join-Path $root 'window/native/assets/boddy.ico'
if(!(Test-Path -LiteralPath $exe -PathType Leaf)){throw 'Compila window/native primero.'}
if($Shortcut){
    $desktop=[Environment]::GetFolderPath('DesktopDirectory')
    if(!(Test-Path -LiteralPath $desktop -PathType Container)){throw 'Escritorio no disponible.'}
    $link=Join-Path $desktop 'Boddy Companion.lnk'
    $shell=New-Object -ComObject WScript.Shell
    $sc=$shell.CreateShortcut($link)
    if((Test-Path -LiteralPath $link) -and $sc.TargetPath -ne $exe){throw 'Ya existe un acceso directo distinto con ese nombre.'}
    $sc.TargetPath=$exe
    $sc.Arguments='--companion'
    $sc.WorkingDirectory=$root
    $sc.IconLocation=$icon+',0'
    $sc.Description='Boddy: compañero local de escritorio'
    $sc.Save()
    Write-Output "Acceso directo: $link"
}
$active=Get-CimInstance Win32_Process -Filter "Name='boddy-native.exe'" | Where-Object {$_.ExecutablePath -eq $exe -and $_.CommandLine -match '(?:^|\s)--companion(?:\s|$)'}
if(!$active){
    $env:BODDY_PROJECT_ROOT=$root
    Start-Process -FilePath $exe -ArgumentList '--companion' -WorkingDirectory $root
    Write-Output 'Compañero abierto.'
}else{Write-Output 'Compañero ya activo.'}