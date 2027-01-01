# 安装与卸载（ferrite-installer）

本文记录交付层 `ferrite-installer` 的使用方式与验证状态。设计依据见 [`docs/design/installer.md`](../design/installer.md)；TSF 注册细节见 [`register-unregister.md`](register-unregister.md)。

## 构建与打包

```powershell
cargo build --release -p ferrite-installer -p ferrite-tsf-windows --features ferrite-tsf-windows/com
```

产物：`target\release\ferrite_tsf_windows.dll`、`ferrite-ime-register.exe`、`ferrite-ime-install.exe`。发布包由 `.github/workflows/release.yml` 在打 `v*` tag 时组装：三份二进制 + `README.md` / `README_EN.md` / `REQUIREMENTS.md` + `licenses/`（词库数据源许可证原文）+ `scripts/*.ps1`，压缩为 zip 并输出 SHA256，随 GitHub Release 发布。

## 安装

开发环境直接用 CLI（不需要管理员，TSF 注册单独做）：

```powershell
.\target\release\ferrite-ime-install.exe install .\target\release
.\scripts\install.ps1   # 一键版：UAC 提权后安装并注册 TSF 文本服务
```

- 安装目录：`FERRITE_IME_INSTALL_DIR` 优先，否则 `%LOCALAPPDATA%\Programs\FerriteIme`；
- `install <package-dir> [install-dir]`：必需载荷（DLL、注册助手）缺失时整体失败，成功后写 `install-manifest.txt`；
- TSF 注册需要管理员：`scripts/install.ps1` 非管理员运行会弹 UAC；或手动在管理员 PowerShell 执行 `ferrite-ime-register.exe register <安装目录>\ferrite_tsf_windows.dll`。

## 状态与卸载

```powershell
.\target\release\ferrite-ime-install.exe status   # 安装目录/清单版本/缺失文件/注册的 DLL
.\scripts\uninstall.ps1                            # 一键版：UAC 提权后反注册并删除安装文件
```

卸载按清单删文件（清单没有的文件不动），先反注册 TSF，反注册失败则中止卸载且不删除任何文件；全部成功后再删除安装目录（仅当已空）。**用户数据永远保留**：`config.conf`、`learning.tsv`、`dictionary.tsv` 原样留在数据目录。

## 清除用户数据

```powershell
.\target\release\ferrite-ime-install.exe purge-data            # dry run，打印将删除的文件，退出码 2
.\target\release\ferrite-ime-install.exe purge-data --yes      # 真正删除三个数据文件
```

只处理 `config.conf` / `learning.tsv` / `dictionary.tsv` 三个存在的文件，不递归删除目录；`--data-dir` 可指定数据目录（CI 用）。

## 验证状态

已验证（GitHub Actions，windows-latest，`installer-e2e.yml`）：install 载荷复制与清单写入、status 安装/版本/注册 DLL 断言、uninstall 文件删除且用户数据保留、purge-data dry run 与 `--yes` 两个分支；另由单元测试覆盖反注册失败时中止卸载且不删除文件的分支。未验证（需要真实桌面，由人工验收）：`scripts/install.ps1` / `uninstall.ps1` 的 UAC 提权完整路径、真实桌面安装后系统级输入法激活与日常使用、DLL 签名（当前未签名，SmartScreen 可能提示）。
