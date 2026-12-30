# ferrite-tsf-windows 按键边界

## 目标

`ferrite-tsf-windows` 是 Windows TSF 与平台无关宿主之间的窄边界。当前阶段提供安全的 `WindowsKeySink` façade，模拟 `ITfKeyEventSink` 的三个按键回调职责，把 Windows 虚拟键转换为 `ferrite-tsf::KeyEvent`，再交给 `ferrite-tsf-host::TsfHost`。

## 虚拟键映射

- `A` 到 `Z`（`0x41..=0x5A`）映射为小写 `Character` 事件。
- `1` 到 `9`（`0x31..=0x39`）映射为 `Digit(1..=9)`。
- `Backspace`（`0x08`）、`Escape`（`0x1B`）和 `Shift`（`0x10`）映射到同名事件。
- 其他虚拟键返回 `UnsupportedVirtualKey`，不会修改输入状态。

真实 COM sink 可以在 `OnTestKeyDown` 中调用 `on_test_key_down`，在 `OnKeyDown` 中调用 `on_key_down`，在 `OnKeyUp` 中调用 `on_key_up`。只有宿主处于 `Focused` 生命周期状态时，`OnTestKeyDown` 才会声明接管按键。

## 生命周期映射

- `activate`：调用 `TsfHost::register`。
- `focus`：调用 `TsfHost::focus`。
- `deactivate`：调用 `TsfHost::shutdown`，清理当前组合。

`WindowsKeySink` 不直接持有 COM 接口、窗口句柄或 `ITfContext`。文本提交和预编辑更新仍通过 `TextServiceContext` 注入；候选排序、学习和组合输入由核心及平台无关适配层负责。

## 后续 COM 实现

后续 Windows 专用实现需要在本 crate 内增加 COM 类和 TSF 注册代码，把 `ITfKeyEventSink` 的 ABI 方法转发到 `WindowsKeySink`，并用真实 `ITfContext` 包装器实现 `TextServiceContext`。该实现需要在带 Windows SDK 和 MSVC linker 的环境验证；当前仓库的 GNU 目标验证只覆盖安全 façade 与跨平台状态机。
