# 候选窗口

## 目标

候选窗口把 `ferrite-tsf-host` 产出的当前页候选绘制成原生 Win32 非激活窗口，并支持鼠标点击选择、翻页、主题适配和跟随光标定位。候选生成、排序与学习仍留在核心与适配层，平台层只负责布局输入、绘制和输入事件转换。

## 分层

- **`ferrite-tsf-host::candidate_window`**：平台无关模型，包括 `Rect`、`CandidateWindowTheme`（把 `Theme::Light / Dark / System` 解析为浅色或深色 `COLORREF` 调色板）、`CandidateWindowMetrics`、`CandidateWindowLayout::compute`（单行排布、多页时预留页码区、锚点下方空间不足时翻到上方、再夹回工作区）、`hit_test`（屏幕坐标到页内候选下标）。
- **`ferrite-tsf-windows::candidate_window`**：平台适配，使用 GDI 绘制（`WM_PAINT`、双缓冲位图、抗锯齿字体）、`WS_POPUP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` 非激活窗口，避免抢走宿主应用焦点；鼠标移动更新高亮，左键点击命中候选后通过点击回调触发选择。
- **`WindowPresenter`**：按需创建窗口，`show(candidates, page, page_count, anchor, highlighted)` 在候选为空或没有可用锚点时先隐藏；否则定位并重绘。窗口位置来自 `ITfContext::GetActiveView` + `ITfRange::GetTextExt` 的屏幕矩形，失败时回退到光标位置；没有可用锚点时不显示（避免窗口飘到屏幕角落）。

## 与编辑会话的接线

- `TsfEditSessionContext` 保存组合串、当前候选页的 `page / page_count`、页内高亮下标 `highlighted` 和 `WindowPresenter`；`update_composition` 记录页信息并请求编辑会话。
- `TextEditSession::apply` 在完成 composition 写入后读取新 range 的屏幕矩形作为锚点，把当前页候选交给 `WindowPresenter::show`；提交、清空或其他编辑动作会隐藏候选窗口。
- `ComTsfBridge` 把 `TsfEditSessionContext` 的点击回调接到自己的 `WindowsKeySink`：鼠标点击把候选页内下标转换为数字键（`DIGIT_0 + digit`）送进既有按键链路，复用候选选择、学习落盘和提交逻辑，不在平台层重复实现选词。

## 翻页与按键

- `ferrite-tsf-windows` 的 `virtual_key` 与 `map_virtual_key` 增加 `PageUp`（`0x21`）和 `PageDown`（`0x22`），分别映射为 `KeyEvent::PageUp / PageDown`；`Space`、`Enter` 提交当前高亮候选，方向键移动高亮并可跨页，中文模式标点键提交全角标点；页内候选仍用 `1..=9` 选择。
- 绘制候选时高亮取 `hover.unwrap_or(highlighted)`：键盘移动与鼠标悬停共用同一套高亮样式。
- 页码区只在 `page_count > 1` 时绘制，例如 `1/2`；没有组合串时翻页键不被消费。

## 主题与限制

- 主题来自 `config.conf` 的 `theme`：`Light` / `Dark` / `System`；`System` 在窗口创建/展示时按系统浅色/深色状态解析。
- 当前候选为单行展示，不换行、不横向滚动；鼠标仅支持左键选择，右键/滚轮/触摸不改状态；候选窗口尚未接入 `ITfCandidateList`，也不处理 DPI 变化时的动态重建。
- 单元测试覆盖布局、翻转/夹取、命中测试、主题解析、编辑会话分页状态、Windows 按键映射（含翻页）、点击回调走按键链路；真实宿主中的窗口显示、数字选词、Shift 切换、回删、Esc 清空、翻页、鼠标点击回调与失焦隐藏已在 `.github/workflows/tsf-e2e.yml` 的 EDIT 宿主 E2E 中断言；屏幕光标定位与真实鼠标设备点击仍需真实桌面环境人工验收。
