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

在 Windows 目标启用 `com` feature 后，crate 暴露 `ComTsfBridge`。它把 `OnTestKeyDown`、`OnTestKeyUp`、`OnKeyDown` 和 `OnKeyUp` 转发到 `WindowsKeySink`，并在 `OnKeyDown` 把回调携带的 `ITfContext` 绑定到 `TsfEditSessionContext`。由于 `windows` 0.58 不为 Win32 接口生成 `_Impl` trait，`com.rs` 与 `edit_session/bindings.rs` 用 `#[windows::core::interface]` 声明与 TSF 相同 IID、相同 vtable 布局的本地接口，`#[implement]` 实现生成的 COM 包装类型，并在调用 `ITfKeyEventSink` / `ITfContext::RequestEditSession` 前 cast 回 `windows` 导入的 wrapper；单测通过 cast 校验 vtable 布局一致。COM 回调签名保留 ABI 所需的 `*mut c_void` / `*mut BOOL` 指针（out 参数先判空），引用计数由 wrapper 的 clone/cast 管理，不手写 `AddRef` / `Release`。

`WindowsTsfTextService` 在 `com` feature 下把 `ComTsfBridge`、平台无关 `TsfHost` 和当前 `ITfContext` 收口为一个生命周期 façade：`activate(thread_id)` 建立 host 注册状态并记录 TSF 线程 id，`focus_context` 绑定 context 并进入可接收按键的状态，`clear_focus` 调用 host suspend 并释放 context，`deactivate` 清理 host 和 context。`WindowsTsfServiceState` 明确区分 `Created`、`Active`、`Focused`、`Suspended` 和 `Deactivated`，避免失焦后继续消费按键。

## 编辑会话

`TsfEditSessionContext` 实现 `TextServiceContext`：组合串更新、清空与文本提交都通过 `ITfContext::RequestEditSession` 提交同步读写编辑会话，在 `ITfEditSession::DoEditSession` 中创建或更新 composition 的 range，并在提交或清空时结束 composition。`ClearComposition` 在没有活动 composition 时是 no-op，避免提交后再次清空已写入的文本。没有绑定 `ITfContext` 或编辑会话失败时，错误 HRESULT 记录在 `last_error()` 中而不会 panic。

这个 bridge、façade 与编辑会话仍未完成完整的 COM 类工厂注册、TSF profile 注册、`ITfTextInputProcessor` 入口和 DLL 导出；这些 ABI 细节需要在带 Windows SDK 与 MSVC linker 的环境补齐，并在真实宿主窗口中验证组合串显示、候选窗口定位与提交。
