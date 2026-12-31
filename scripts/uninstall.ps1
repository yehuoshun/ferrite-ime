# 一键卸载 Ferrite 输入法：反注册 TSF 并删除安装目录内的文件（需管理员）。
# 非管理员运行时请求 UAC 提权后继续；用户数据目录不会被删除，
# 清除用户数据请运行 `ferrite-ime-install purge-data --yes`。
param(
    [string]$InstallDir
)

if (-not $InstallDir) {
    $InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\FerriteIme'
}
$installer = Join-Path $InstallDir 'ferrite-ime-install.exe'
if (-not (Test-Path -LiteralPath $installer -PathType Leaf)) {
    Write-Error "安装目录里没有安装器: $installer（输入法可能未安装，或装在其它目录）"
    exit 1
}
$installerFull = (Resolve-Path -LiteralPath $installer).Path
$installDirFull = (Resolve-Path -LiteralPath $InstallDir).Path

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    $arguments = @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', ('"' + $PSCommandPath + '"'),
        '-InstallDir', ('"' + $installDirFull + '"')
    )
    $process = Start-Process -FilePath 'powershell.exe' -Verb RunAs -ArgumentList $arguments -Wait -PassThru
    exit $process.ExitCode
}

& $installerFull uninstall $installDirFull
exit $LASTEXITCODE
