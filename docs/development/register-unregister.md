# 注册与反注册（开发构建）

本文记录开发构建 `ferrite-tsf-windows` 的注册前检查、注册与反注册流程。**当前验证状态：** 非管理员预检失败提示、缺失 DLL 校验、PowerShell 脚本语法与缺文件错误分支已在本地验证；管理员权限下的 `register` / `unregister` 与 TSF profile 写入，以及真实宿主加载 DLL 激活输入法已由 GitHub Actions `tsf-e2e.yml` 在 `windows-latest` 上验证；注册失败时的 COM 类 / category 回滚已实现但未在 CI 触发，UAC 提权重启脚本的完整路径仍待人工验收。

## 前置构建

在仓库根目录用 GNU 工具链构建（需 `gcc` / `dlltool` 在 `PATH`）：

```powershell
cargo +stable-x86_64-pc-windows-gnu build -p ferrite-tsf-windows --features com --lib --bin ferrite-ime-register
```

产物在 `target\debug\ferrite_tsf_windows.dll` 与 `target\debug\ferrite-ime-register.exe`。缺省输出目录是 `target\debug`（没有加 `--target` 时）；若用 `--target x86_64-pc-windows-gnu`，需给脚本传 `-HelperPath` / `-DllPath` 指向对应目录。

## 预检（非管理员即可运行，已验证失败分支）

```powershell
.\target\debug\ferrite-ime-register.exe check .\target\debug\ferrite_tsf_windows.dll
```

- 非管理员：退出码 1，输出 `preflight failed: preflight: administrator privileges are required (TSF registration writes HKLM\SOFTWARE\Microsoft\CTF\TIP); rerun from an elevated PowerShell`，并附带中文 hint 与精确的“以管理员身份运行”命令。
- DLL 不存在：退出码 1，输出 `preflight failed: validate DLL: ...`。
- DLL 非 PE / 非 DLL / 机器类型与预期不匹配：由 `validate_dll` 拒绝并返回具体原因。

## 注册

非管理员在 PowerShell 中运行脚本会通过 UAC 重新拉起自身：

```powershell
.\scripts\register.ps1
```

参数：`-DllPath` 指定 DLL，`-HelperPath` 指定 `ferrite-ime-register.exe`；缺省从 `target\debug` 取。提权后脚本调用 `ferrite-ime-register.exe register <dll>`。

注册步骤写入 `HKCU\Software\Classes\CLSID\{8F3C2B7A-4D56-4E2F-9A1B-6C7D8E9F0A1B}\InprocServer32`，调用 `ITfInputProcessorProfiles::Register` + `ITfCategoryMgr::RegisterCategory` 注册 5 个 TIP 分类（含 `GUID_TFCAT_CATEGORY_OF_TIP` → `GUID_TFCAT_TIP_KEYBOARD`、`GUID_TFCAT_TIP_KEYBOARD` → CLSID 及 3 个能力分类），再用 `ITfInputProcessorProfileMgr::RegisterProfile` 与 `EnableLanguageProfile` 注册并启用简体中文全拼 profile；最后尽力调用 `input.dll` 的 `InstallLayoutOrTip`（运行时经 `LoadLibraryW` / `GetProcAddress` 动态加载——Windows SDK 没有 `input.lib` 导入库）把输入法加入当前用户输入法列表，失败不阻断注册。若 profile 注册失败，命令会回滚分类、profile 与已写入的 COM 类并提示“已回滚本次写入的 COM 类注册，未留下半注册状态”。

完成后检查状态：

```powershell
.\target\debug\ferrite-ime-register.exe status
```

## 反注册

```powershell
.\scripts\unregister.ps1
```

脚本提权后调用 `ferrite-ime-register.exe unregister`，随后输出 `status`。反注册只移除 TSF profile 与 HKCU COM 类注册，不删除安装文件、用户配置（`data_dir()` 下的 `config.conf`）、学习数据（`learning.tsv`）或用户词库（`dictionary.tsv`）。

## 已验证 / 未验证边界

已验证（非管理员，2026-12-31，GNU 工具链）：

- `ferrite-ime-register check / register / unregister` 在非管理员环境下 exit 1、打印 preflight 错误与提权 hint，且不创建 HKCU CLSID 键；
- `check` 对缺失 DLL 返回校验错误；
- `scripts/register.ps1` / `scripts/unregister.ps1` 在 Windows PowerShell 5.1 与 PowerShell 7 下语法解析无错误，缺少 helper / DLL 时 exit 1 且不触发 UAC。

已验证（GitHub Actions `tsf-e2e.yml`，`windows-latest`）：

- 管理员权限下 `register` / `unregister` 的真实写入与 TSF profile 写入；
- 系统 TSF 宿主加载 DLL、激活输入法、按键与候选窗显示。

未验证：

- UAC 提权重启脚本的完整路径；
- 注册失败时的 COM 类 / category 回滚路径（已实现，未在 CI 触发）；
- 32 位宿主兼容（当前只构建 x64）；
- DLL 签名（测试包已由 `release.yml` 提供）。
