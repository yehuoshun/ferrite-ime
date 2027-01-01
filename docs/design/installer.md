# 安装、卸载与数据清除

## 模块定位

`ferrite-installer` 是交付层的薄壳：把构建产物装进固定安装目录、反注册并移除它们、报告安装状态，以及按需清除用户数据。它不参与输入法运行时，唯一的运行时依赖是复用 `ferrite-tsf-windows`（`com` feature）的注册/反注册函数，保证安装器与 TSF 层对注册表的认知完全一致。

## 目录约定

| 目录 | 解析规则 | 内容 |
|---|---|---|
| 安装目录 | `FERRITE_IME_INSTALL_DIR` 优先，否则 `%LOCALAPPDATA%\Programs\FerriteIme` | DLL、注册助手、安装器、README、licenses、清单 |
| 用户数据目录 | `FERRITE_IME_DATA_DIR` 优先，否则 `%LOCALAPPDATA%\FerriteIme`（与 `ferrite-config` 完全一致） | `config.conf`、`learning.tsv`、`dictionary.tsv` |

安装目录放 per-user 路径（`LOCALAPPDATA`）是有意为之：复制与删除文件都不需要管理员；只有 TSF 注册写 `HKLM\SOFTWARE\Microsoft\CTF\TIP` 需要提权，由 `scripts/install.ps1` / `scripts/uninstall.ps1` 或注册助手单独负责。卸载只删安装目录内的文件，永远不碰用户数据目录。

## 安装清单

安装最后一步写 `install-manifest.txt`：`manifest_version=1`、`version=` 加每行一个相对路径。清单是卸载的唯一依据——卸载不扫描目录通配删除，清单里没有的文件不会被删（`licenses/` 子目录内文件也在清单里）。解析时拒绝绝对路径、`..`、带根路径（如 `\Users\x`）与盘符前缀（如 `C:x`），防止被改写的清单把删除指到安装目录之外。

## 载荷与校验

`install` 接受打包目录 + 目标目录。必需载荷：`ferrite_tsf_windows.dll`、`ferrite-ime-register.exe`，缺一个整体失败且不写清单（目录里不留半安装状态）。可选载荷存在才复制：`README.md`、`README_EN.md`、`ferrite-ime-install.exe` 与整个 `licenses/` 目录。运行中的安装器复制自己时会跳过（Windows 锁定运行中 exe）。

`status` 报告安装目录、清单版本、清单声明但磁盘缺失的文件、用户数据目录，以及当前 TSF 注册表项指向的 DLL（直接读注册表，不依赖注册助手在场）。未安装不是错误，正常输出 `installed: false`。

## 清除用户数据

`ferrite-config` 的约定文件有三个：`config.conf`（配置）、`learning.tsv`（词频学习）、`dictionary.tsv`（用户词库）。`purge-data` 只删这三个存在的文件，不做递归删除：

- 不带 `--yes` 是 dry run，打印将删除的清单并以退出码 2 结束；
- `--yes` 执行删除，其他文件与数据目录本身保留；
- `--data-dir` 可覆盖数据目录（CI 用），默认读 `ferrite-config::data_dir()`。

这是用户词频数据的唯一清除入口，对应 REQUIREMENTS §2.3「数据目录和清除方式需要明确并提供可操作入口」。

## 验证

`installer-e2e.yml`（GitHub Actions，windows-latest）：打包目录（三份二进制 + README + licenses）→ `install` 逐文件断言 → `status` 断言 `installed: true` 与版本 → 注册后 `status` 断言注册 DLL 指向安装目录 → `uninstall` 断言文件删除且三个用户数据文件原样 → `ferrite-ime-register status` 断言已反注册（`not registered`）→ `purge-data` dry run 退出码 2 且文件未动、`--yes` 后文件消失。真实 TSF 激活链路仍由 `tsf-e2e.yml` 覆盖，本工作流只验证交付层。
