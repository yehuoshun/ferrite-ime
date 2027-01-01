# 配置、学习数据与数据目录

本文约定 Ferrite IM 的本地配置、学习数据格式和数据目录位置。

## 数据目录

`ferrite-config` 的 `data_dir()` 按以下顺序解析本地数据目录：

1. 环境变量 `FERRITE_IME_DATA_DIR`（非空时优先）
2. Windows：`%LOCALAPPDATA%\FerriteIme`
3. `~/.ferrite-ime`（依次读取 `HOME`、`USERPROFILE`）
4. 无法确定主目录时退回当前目录下的 `.ferrite-ime`

目录内约定三个文件：

| 文件 | 用途 |
|---|---|
| `config.conf` | 本地配置 |
| `learning.tsv` | 用户选词频次 |
| `dictionary.tsv` | 可选的用户自定义词库（默认路径，可由 `dictionary_file` 改写） |

路径由 `config_path(dir)`、`learning_path(dir)` 拼接；用户词库路径经 `resolve_dictionary_path(dir, configured)` 解析：绝对路径原样返回，相对路径拼到数据目录下。调用方负责把目录创建在合适位置，数据不进 git 仓库。

## 配置文件 `config.conf`

UTF-8 纯文本，每行 `key=value`；空行和 `#` 开头的注释忽略。文件缺失时 `Config::load` 返回默认值；未知键、非法行或越界值返回 `ConfigError`，不会静默回退。

| 键 | 默认值 | 取值范围 |
|---|---|---|
| `version` | `1` | 仅支持 `1` |
| `candidate_count` | `5` | `1..=9` |
| `theme` | `system` | `light` / `dark` / `system` |
| `toggle_mode` | `shift` | 1–32 位 ASCII 字母、数字、`-`、`_` |
| `prev_page` | `pageup` | 同上 |
| `next_page` | `pagedown` | 同上 |
| `dictionary_file` | `dictionary.tsv` | 1–260 字节、无控制字符；相对路径相对数据目录，绝对路径原样使用 |

`Config::save` 先校验再创建目录并写入规范格式；`Config::from_text` / `to_text` 用于内存级读写和测试。

## 学习数据 `learning.tsv`

每行 `word<TAB>count`，UTF-8。词条中的 `\`、Tab、换行、CR 分别转义为 `\\`、`\t`、`\n`、`\r`，保证任意候选词可往返。`count` 为正整数；空行忽略；格式错误、空词、非数字或零计数返回 `io::ErrorKind::InvalidData`。

- `LearningStore::load(path)`：文件不存在时返回空表；存在时严格解析。
- `LearningStore::save(path)`：按词条排序后写入，父目录不存在则创建。
- `LearningStore::clear()` + `save`：清空用户学习数据。
- `Engine::with_learning(dictionary, learning)` 允许把加载的学习表接入引擎；`Engine::select` 只在内存中累加，TSF 宿主在每次选词成功后负责落盘。

## 当前接线状态

`ferrite-config` 已完成独立 crate 与单元测试；`LearningStore` 已支持文件读写，词库与学习数据均已接入 TSF 宿主运行时（`ferrite-tsf-host` / `ferrite-tsf-windows`）：

- `ferrite-tsf-host::HostRuntime` 负责从数据目录加载 `config.conf`、`learning.tsv` 与用户词库（`dictionary_file`，默认 `dictionary.tsv`）：
  - `HostRuntime::load(dir)` 严格加载，配置/学习/词库文件缺失时得到默认配置、空学习表、仅内置词库；文件损坏或词库非法时返回 `RuntimeLoadError`；
  - `HostRuntime::load_or_default(dir)` 在文件损坏时让损坏项回退默认值（配置损坏→默认配置，学习文件损坏→空学习表，词库损坏→内置词库，另一份有效数据保留）并把错误写入 `load_warning`，避免本地文件损坏阻止文本服务激活；
  - `HostRuntime::from_default_data_dir()` 以 `data_dir()` 为默认目录，因此 `FERRITE_IME_DATA_DIR` 覆盖仍然生效；
  - 内置词库随 `ferrite-core` 二进制分发，来源、许可证和 TSV 格式见 [词库格式与候选排序](dictionary.md)。
- `TsfHost::with_runtime(context, &HostRuntime)` 用加载的配置、词库与学习数据创建适配层：
  - `candidate_count` 直接作为 `TsfAdapter` 的候选上限生效；
  - 词库采用内置基础词库与 `dictionary_file` 用户词库合并后的结果注入 `Engine`；候选排序先看学习频次，再看词典权重；
  - `theme` 已用于候选窗口的浅色/深色主题解析；`shortcuts` 已载入并通过 `TsfHost::config()` 暴露，但尚未驱动按键映射（`Shift` 切换模式、`PageUp` / `PageDown` 翻页仍为固定实现）；
  - 学习表通过 `Engine::with_learning` 注入，选词后候选排序立即使用新频次。
- 学习数据落盘：`TsfHost::handle_key` 在选词成功后把 `LearningStore` 保存到 `learning_path`（`Engine` 内部只在选词时累加内存频次）；保存失败不会回滚已提交文本，错误记录在 `TsfHost::learning_error()`，下次保存成功后清空，`shutdown` 时也会重试未落盘的改动。输入普通字母或移动光标不会写盘。
- Windows TSF 层：`IClassFactory::CreateInstance` 通过 `TsfTextServiceCom::from_default_runtime()` 创建对象，链路为 `TsfTextServiceCom::from_default_runtime` → `WindowsTsfTextService::with_runtime` → `ComTsfBridge::with_runtime` → `WindowsKeySink::with_runtime` → `TsfHost::with_runtime`；运行时加载警告通过 `TsfHost::runtime_warning()` 可查。
- 尚未接入：`shortcuts` 的可配置按键映射与翻页键（候选窗口 UI 与 `theme` 渲染已接入）。
