# 一键安装 Ferrite 输入法：复制文件到安装目录并注册 TSF 文本服务（需管理员）。
# 非管理员运行时请求 UAC 提权后继续；用户数据（config.conf / learning.tsv /
# dictionary.tsv）不会被创建或修改。
param(
    [string]$PackageDir,
    [string]$InstallDir
)

$root = Split-Path -Parent $PSScriptRoot
if (-not $PackageDir) {
    $PackageDir = Join-Path $root 'target\release'
}
if (-not (Test-Path -LiteralPath $PackageDir -PathType Container)) {
    Write-Error "找不到打包目录: $PackageDir（请先构建，或用 -PackageDir 指定）"
    exit 1
}
$packageFull = (Resolve-Path -LiteralPath $PackageDir).Path
$installer = Join-Path $packageFull 'ferrite-ime-install.exe'
if (-not (Test-Path -LiteralPath $installer -PathType Leaf)) {
    Write-Error "找不到安装器: $installer（打包目录里应有 ferrite-ime-install.exe）"
    exit 1
}
$installerFull = (Resolve-Path -LiteralPath $installer).Path

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    $arguments = @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', ('"' + $PSCommandPath + '"'),
        '-PackageDir', ('"' + $packageFull + '"')
    )
    if ($InstallDir) {
        $arguments += @('-InstallDir', ('"' + $InstallDir + '"'))
    }
    $process = Start-Process -FilePath 'powershell.exe' -Verb RunAs -ArgumentList $arguments -Wait -PassThru
    exit $process.ExitCode
}

if (-not $InstallDir) {
    $InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\FerriteIme'
}
& $installerFull install $packageFull $InstallDir
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$register = Join-Path $InstallDir 'ferrite-ime-register.exe'
$dll = Join-Path $InstallDir 'ferrite_tsf_windows.dll'
& $register register $dll
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Output 'install ok'
exit 0
