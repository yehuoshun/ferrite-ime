# Ferrite IM MVP 需求

## 1. 项目目标

Ferrite IM 是一个面向个人日常使用的 Windows 中文输入法项目。项目以 Rust 编写可复用的输入法核心，以 Windows TSF 适配层接入系统，优先追求离线、低延迟、可控隐私和可持续维护。

首个版本不追求替代所有主流输入法功能，先完成稳定的中文输入闭环，再根据真实使用反馈扩展能力。

## 2. 已确定范围

### 2.1 首发平台

- Windows。
- 系统接入采用 Text Services Framework（TSF）。
- 核心逻辑保持平台无关，为后续 Linux、macOS 适配留下边界，但首个可用版本不同时交付其他平台。

### 2.2 输入方案

- 简体中文。
- 拼音全拼。
- 默认使用 Shift 在中文和英文模式之间切换。
- Esc 清空当前组合串。
- Backspace 删除组合串中的上一个输入单元。
- 数字键选择候选词并上屏。
- 候选窗口的候选数量、快捷键和主题等设置可配置；候选窗口定位由 TSF 集成层负责适配当前光标位置。

### 2.3 词库和学习

- 默认使用许可证明确、允许再分发的开源基础词库。
- 支持加载用户自定义词库，但具体文件格式在实现前单独确定。
- 默认在本机保存用户词频和学习结果。
- 学习数据不上传；数据目录和清除方式需要在实现阶段明确并提供可操作入口。

### 2.4 网络策略

- MVP 默认完全离线：候选生成、词库查询、排序和学习均在本机完成。
- 架构可以为后续可选联网同步预留接口，但 MVP 不包含账号、云端候选、服务端或自动上传。

## 3. MVP 必须完成

1. Rust 核心可以接收拼音输入，维护组合串并生成候选词。
2. Windows TSF 适配层可以在常见文本编辑器中接收键盘输入、显示候选、提交选中的简体中文文本。
3. 支持中文 / 英文模式切换、Esc 清空、Backspace 回删和数字选词。
4. 候选列表至少支持稳定的默认排序，并能根据本地用户词频调整排序。
5. 基础词库可随项目安装或首次运行加载，许可证和来源在项目文档中可追溯。
6. 用户可以配置候选数量、快捷键和候选窗口主题；配置重启后仍然有效。
7. 在无网络环境下，核心输入和候选功能仍可正常工作。

## 4. MVP 明确不包含

- Linux、macOS、Android、iOS 的系统接入和发布包。
- 在线候选、云端词库、账号体系、跨设备同步。
- 大模型候选、联网翻译或远程日志。
- 繁体中文切换和五笔等其他输入方案。
- 复杂主题商店、账号云同步和完整的商业化运营能力。

## 5. 建议的模块边界

```text
ferrite-core       纯 Rust 输入法引擎：状态机、拼音解析、词库、排序、学习
ferrite-tsf        Windows TSF 适配：键盘事件、组合串、候选 UI、文本提交
ferrite-config     配置读写和数据目录约定
ferrite-installer  Windows 安装、注册和卸载流程（MVP 后段处理）
```

核心模块应尽量不依赖 Windows API，方便单元测试和后续平台适配。TSF 层只负责系统事件、文本服务生命周期、候选窗口交互和提交文本，不把词库排序逻辑复制到平台层。

## 6. 首版验收标准

- 在 Windows 11 的记事本和至少一个常见 Chromium / Electron 文本输入框中，可以完成：输入 `nihao`、打开候选、用数字键选词、将“你好”上屏。
- Shift 可以在中文和英文模式间切换；英文模式原样提交字符。
- Esc 清空未提交组合串；Backspace 按预期回删；候选窗口不会残留在失去焦点的应用上。
- 重复选择同一候选后，用户词频数据会持久化，并在后续相同输入中影响排序。
- 候选数量配置修改后，重启输入法仍然有效（已实现）；快捷键配置目前只做持久化，可配置的按键映射尚未接入。
- 断开网络后，以上核心流程仍能完成。
- 项目文档列出基础词库来源、许可证、版本和再分发条件。

## 7. 技术问题确认结果

- 词库：已选定由 MIT 许可的 pinyin-data、phrase-pinyin-data 与 jieba 数据生成的内置 `base_dictionary.tsv`，来源与再分发条件见 [`docs/design/dictionary.md`](docs/design/dictionary.md)；词库更新随版本发布。
- Windows TSF：采用文本服务 DLL + 注册助手（x64）；注册写 HKLM 需管理员提权（`ferrite-ime-register` + `scripts/register.ps1`）；32 位宿主兼容与 DLL 代码签名尚未实现，列为后续工作。
- 候选窗口：采用原生 Win32 GDI 非激活窗口，见 [`docs/design/candidate-window.md`](docs/design/candidate-window.md)。
- 配置与数据：`data_dir()` 约定 `config.conf`、`learning.tsv`、`dictionary.tsv` 三个文件，可用 `FERRITE_IME_DATA_DIR` 覆盖；清除入口为 `ferrite-ime-install purge-data`（`--yes` 确认），见 [`docs/design/config-and-data.md`](docs/design/config-and-data.md)。
- 首个可安装测试包：GitHub Actions `release.yml` 在 `v*` tag 打包 zip 并附 SHA256 发布 GitHub Release，见 [`docs/development/install-uninstall.md`](docs/development/install-uninstall.md)。

## 8. 调研结论

当前首个里程碑是：**Windows + Rust 核心 + TSF 适配的简体中文全拼离线输入闭环**。后续设计和实现若超出以上范围，需要重新评估 MVP 交付时间和维护成本。
