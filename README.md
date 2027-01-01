# ferrite-ime

Rust 核心驱动的 Windows 中文输入法项目。

[English](README_EN.md) · 中文

## 项目状态

首个里程碑（Windows 专用、默认离线的简体中文全拼输入闭环，由可复用的 Rust 核心和 Windows TSF 适配层组成）已完成实现并在 CI 中端到端验证；当前处于真实桌面人工验收与后续完善阶段，详见下方「开发状态」。

## 项目目标

Ferrite IM 面向个人日常使用，优先保证：

- 低延迟的本地输入体验
- 可控的隐私边界
- 本地词库查询和用户词频学习
- 清晰、可持续维护的 Rust 工程结构

## MVP 范围

- 平台：Windows
- 系统接入：Text Services Framework（TSF）
- 输入方案：简体中文全拼
- 默认行为：`Shift` 切换中英文，`Esc` 清空组合串，`Backspace` 回删，数字键选词，空格或回车提交当前高亮候选，方向键移动高亮（可跨页），中文模式标点键直接提交全角标点
- 词库：许可证明确、允许再分发的开源基础词库
- 数据：词频、学习结果和配置默认保存在本机
- 网络：核心输入、候选生成和学习默认完全离线

MVP 暂不包含 Linux、macOS、移动端适配，在线候选，账号与云同步，大模型候选，繁体中文和五笔输入方案。

## 设计方向

```text
ferrite-core       纯 Rust 输入法引擎：状态机、拼音解析、词库、排序、学习
ferrite-tsf        Windows TSF 适配：键盘事件、候选 UI、文本提交
ferrite-config     配置读写和数据目录约定
ferrite-installer  Windows 安装、注册和卸载流程
```

Rust 核心尽量保持平台无关，Windows TSF 层负责系统事件、文本服务生命周期、候选窗口交互和文本提交。Linux、macOS 等平台可以在后续阶段通过新的适配层接入。

## 文档

- [文档目录](docs/README.md)
- [MVP 需求与验收标准](REQUIREMENTS.md)
- [English README](README_EN.md)

## 开发状态

当前仓库已完成项目初始化、MVP 需求调研、`ferrite-core` 的真实开源拼音词库（内置 `base_dictionary.tsv`，数据源与许可证见 [`docs/design/dictionary.md`](docs/design/dictionary.md)）与 `LearningStore` 学习数据 TSV 持久化、`ferrite-config` 的本地配置与数据目录约定，以及 `ferrite-tsf-windows` 的按键边界、生命周期 façade、基于 `ITfEditSession` 的编辑会话，和 `com` feature 下的 TSF 入口（`ITfTextInputProcessor` / `ITfThreadMgrEventSink`）、`IClassFactory`、`DllGetClassObject` / `DllCanUnloadNow` 导出、TSF profile 注册模块与 `ferrite-ime-register` 注册命令行（含 `check` 注册前预检：管理员权限、DLL 存在与 PE/DLL 标志、架构匹配；profile 注册失败时回滚 COM 类并给出提权/回滚提示，仓库提供 `scripts/register.ps1` / `scripts/unregister.ps1` 一键提权注册/反注册脚本）；`ferrite-tsf-host` 会在创建时从 `data_dir()` 加载 `config.conf`（应用 `candidate_count`、`theme` 与 `dictionary_file`；`shortcuts` 目前仅持久化，尚未驱动按键映射）、合并内置基础词库与可选用户词库（`dictionary.tsv`）并把 `learning.tsv` 接入引擎、选词后落盘；候选窗口已实现平台无关布局/命中/主题模型和 Windows GDI 非激活窗口，接入编辑会话按 `ITfRange::GetTextExt` 或光标位置定位，支持 `PageUp` / `PageDown` 翻页、数字键与鼠标点击选词，并按 `theme` 配置解析浅色/深色主题。已在 GitHub Actions（`windows-latest`）通过真实宿主端到端验证：注册 TSF profile 并启用后，前台 EDIT 控件宿主加载 `ferrite_tsf_windows.dll`，`ITfTextInputProcessor::Activate` 与按键 sink 生效，依次验证 `beijing`+空格→`北京`（提交前候选窗可见）、`beijing`+下方向键+空格→`背景`、`beijing`+数字键 `2`→`背景`、`beijing`+回车→`北京`、`beijing`+`.`→`北京。`、单独 `.`→`。`、`Shift` 切英文输入 `ab` 再切回中文得到 `ab北京`、`beijingg`+`Backspace`+空格→`北京`、`beijing`+`Esc`（组合清空且候选窗隐藏）、`PageDown`/`PageUp` 翻页选词、鼠标点击第二候选→`背景`、`zhongguo`+空格→`中国`、失焦隐藏候选窗，以及反注册后按键透传且 DLL 不再加载；`tsf-e2e.yml` 同时断言 `HOST_DLL_LOADED`、`HOST_CANDIDATE_WINDOW_VISIBLE=True`、`HOST_TEXT=北京`、`HOST_TEXT_CLICK=背景`、`HOST_TEXT_NEW_WORD=中国` 等输出与日志中的 `StartComposition ok`。CI 无中文语言环境时临时注册并激活 en-US 测试 profile（`RegisterProfile` + `ActivateLanguageProfile` + `ActivateProfile`），并在结束后反注册、清理已安装布局。交付层已实现 `ferrite-installer`（`ferrite-ime-install` 命令行：`install` / `uninstall` / `status` / `purge-data`，清单制卸载、per-user 安装目录、`--yes` 确认的三个用户数据文件清除入口），配套 `scripts/install.ps1` / `scripts/uninstall.ps1` 一键提权安装/卸载，`installer-e2e.yml` 在 GitHub Actions 上验证安装→注册→卸载→数据保留→`purge-data` 全链，`release.yml` 在打 `v*` tag 时打包 zip 并附 SHA256 发布 GitHub Release。候选窗口的屏幕光标定位与真实鼠标设备点击、UAC 提权完整路径与真实桌面安装使用仍待人工验收；DLL 签名与代码签名将在后续实现阶段继续推进。

## 许可证

项目许可证尚未确定。内置基础词库由 MIT 许可的 pinyin-data、phrase-pinyin-data 与 jieba 数据生成，来源、许可证原文与再分发条件见 [`docs/design/dictionary.md`](docs/design/dictionary.md)。
