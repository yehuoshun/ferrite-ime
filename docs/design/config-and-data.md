# 配置、学习数据与数据目录

本文约定 Ferrite IM 的本地配置、学习数据格式和数据目录位置。

## 数据目录

`ferrite-config` 的 `data_dir()` 按以下顺序解析本地数据目录：

1. 环境变量 `FERRITE_IME_DATA_DIR`（非空时优先）
2. Windows：`%LOCALAPPDATA%\FerriteIme`
3. `~/.ferrite-ime`（依次读取 `HOME`、`USERPROFILE`）
4. 无法确定主目录时退回当前目录下的 `.ferrite-ime`

目录内约定两个文件：

| 文件 | 用途 |
|---|---|
| `config.conf` | 本地配置 |
| `learning.tsv` | 用户选词频次 |

路径由 `config_path(dir)`、`learning_path(dir)` 拼接；调用方负责把目录创建在合适位置，数据不进 git 仓库。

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

`Config::save` 先校验再创建目录并写入规范格式；`Config::from_text` / `to_text` 用于内存级读写和测试。

## 学习数据 `learning.tsv`

每行 `word<TAB>count`，UTF-8。词条中的 `\`、Tab、换行、CR 分别转义为 `\\`、`\t`、`\n`、`\r`，保证任意候选词可往返。`count` 为正整数；空行忽略；格式错误、空词、非数字或零计数返回 `io::ErrorKind::InvalidData`。

- `LearningStore::load(path)`：文件不存在时返回空表；存在时严格解析。
- `LearningStore::save(path)`：按词条排序后写入，父目录不存在则创建。
- `LearningStore::clear()` + `save`：清空用户学习数据。
- `Engine::with_learning(dictionary, learning)` 允许把加载的学习表接入引擎；`Engine::select` 只在内存中累加，TSF 宿主接线后由宿主负责按需落盘。

## 当前接线状态

`ferrite-config` 已完成独立 crate 与单元测试；`LearningStore` 已支持文件读写。TSF 宿主（`ferrite-tsf-host` / `ferrite-tsf-windows`）尚未把配置和学习持久化接入运行时，候选窗也尚未实现；接线时以 `data_dir()` 为默认目录，并保留环境变量覆盖。
