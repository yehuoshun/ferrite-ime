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

## COM feature 边界

在 Windows MSVC 目标启用 `com` feature 后，crate 暴露 `ComTsfBridge`。它使用 `windows` crate 生成的 `ITfContext` wrapper 保存当前上下文引用，并把 `ITfKeyEventSink` 的 `OnTestKeyDown`、`OnTestKeyUp`、`OnKeyDown` 和 `OnKeyUp` 转发到 `WindowsKeySink`。COM 引用计数由生成的 wrapper 管理；本桥接层不使用裸指针或手动 `AddRef` / `Release`。

`WindowsTsfTextService` 在 `com` feature 下把 `ComTsfBridge`、平台无关 `TsfHost` 和当前 `ITfContext` 收口为一个生命周期 façade：`activate` 建立 host 注册状态，`focus_context` 绑定 context 并进入可接收按键的状态，`clear_focus` 调用 host suspend 并释放 context，`deactivate` 清理 host 和 context。`WindowsTsfServiceState` 明确区分 `Created`、`Active`、`Focused`、`Suspended` 和 `Deactivated`，避免失焦后继续消费按键。

这个 bridge 和 façade 只定义安全状态与回调转发，不宣称已经完成完整的 COM 类注册、TSF profile 注册、edit session 或 DLL 导出。下一阶段需要在带 Windows SDK 和 MSVC linker 的环境补齐这些 ABI 细节，并用真实 `ITfContext` edit session 实现 `TextServiceContext`。
