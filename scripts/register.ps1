# 一键注册 Ferrite 输入法：写入 HKCU 的 COM 类与 HKLM 的 TSF 语言配置（需管理员）。
# 非管理员运行时请求 UAC 提权后继续；不修改用户配置，不删除任何文件。
param(
    [string]$DllPath,
    [string]$HelperPath
)

$root = Split-Path -Parent $PSScriptRoot
if (-not $HelperPath) {
    $HelperPath = Join-Path $root 'target\debug\ferrite-ime-register.exe'
}
if (-not (Test-Path -LiteralPath $HelperPath -PathType Leaf)) {
    Write-Error "找不到注册助手: $HelperPath（请先构建 ferrite-ime-register，或用 -HelperPath 指定路径）"
    exit 1
}
$helperFull = (Resolve-Path -LiteralPath $HelperPath).Path

if (-not $DllPath) {
    $DllPath = Join-Path (Split-Path -Parent $helperFull) 'ferrite_tsf_windows.dll'
}
if (-not (Test-Path -LiteralPath $DllPath -PathType Leaf)) {
    Write-Error "找不到 DLL: $DllPath（请先构建 ferrite_tsf_windows.dll，或用 -DllPath 指定路径）"
    exit 1
}
$dllFull = (Resolve-Path -LiteralPath $DllPath).Path

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    $arguments = @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', ('"' + $PSCommandPath + '"'),
        '-DllPath', ('"' + $dllFull + '"'), '-HelperPath', ('"' + $helperFull + '"')
    )
    $process = Start-Process -FilePath 'powershell.exe' -Verb RunAs -ArgumentList $arguments -Wait -PassThru
    exit $process.ExitCode
}

& $helperFull register $dllFull
exit $LASTEXITCODE
