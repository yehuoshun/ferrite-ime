# 一键反注册 Ferrite 输入法：移除 HKLM 的 TSF 语言配置与 HKCU 的 COM 类注册（需管理员）。
# 非管理员运行时请求 UAC 提权后继续；不删除安装文件、用户配置与学习数据。
param(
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

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    $arguments = @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', ('"' + $PSCommandPath + '"'),
        '-HelperPath', ('"' + $helperFull + '"')
    )
    $process = Start-Process -FilePath 'powershell.exe' -Verb RunAs -ArgumentList $arguments -Wait -PassThru
    exit $process.ExitCode
}

& $helperFull unregister
$code = $LASTEXITCODE
if ($code -ne 0) {
    exit $code
}
& $helperFull status
exit $LASTEXITCODE
