param([ValidateSet('sm_86','sm_80','sm_89','sm_90')][string]$Arquitectura='sm_86')
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$cuda=[Environment]::GetEnvironmentVariable('CUDA_PATH','Machine')
if(!$cuda){throw 'CUDA Toolkit no instalado.'}
$nvcc=Join-Path $cuda 'bin/nvcc.exe'
if(!(Test-Path -LiteralPath $nvcc -PathType Leaf)){throw 'nvcc no disponible.'}
$vswhere=Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
$vs=& $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if(!$vs){throw 'Falta MSVC.'}
$vars=Join-Path $vs 'VC/Auxiliary/Build/vcvars64.bat'
$source=Join-Path $root 'gpu/cuda/native/multilayer.cu'
$dir=Join-Path $root 'target/cuda'
[IO.Directory]::CreateDirectory($dir)|Out-Null
$binary=Join-Path $dir 'boddy-cuda-multilayer.exe'
$cmd='call "'+$vars+'" >nul && "'+$nvcc+'" -std=c++17 -O2 --fmad=false -lcublas -arch='+$Arquitectura+' "'+$source+'" -o "'+$binary+'"'
& cmd.exe /d /c $cmd
if($LASTEXITCODE -ne 0){throw "nvcc falló: $LASTEXITCODE"}
$runtime=Join-Path $cuda 'bin/x64'
if(!(Test-Path (Join-Path $runtime 'cublas64_13.dll'))){throw 'CUDA cuBLAS runtime ausente'}
[IO.File]::WriteAllText((Join-Path $dir 'multilayer-toolkit.txt'),$runtime,[Text.UTF8Encoding]::new($false))
& $nvcc --version
Write-Output "Backend CUDA preparado: $binary"
