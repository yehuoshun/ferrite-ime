# ferrite-tsf-host 生命周期

## 目标

`ferrite-tsf-host` 把 `ferrite-tsf` 的平台无关事件适配器接到文本上下文。当前 crate 不直接绑定 Windows COM，使用 `TextServiceContext` trait 表达宿主需要执行的四类操作；后续 Windows TSF 实现可以用 `ITfContext` 包装器实现该 trait。

## 生命周期

```text
Created -> Registered -> Focused
             ^             |
             |             v
          Suspended <------+

Created / Registered / Focused / Suspended -> Shutdown
```

- `Created`：对象已经创建，但尚未注册为文本服务。
- `Registered`：完成 TSF 注册，可以获得焦点。
- `Focused`：允许处理键盘事件并更新当前文本上下文。
- `Suspended`：失去焦点或暂时停用；组合串和候选会被清空，重新注册后才能再次聚焦。
- `Shutdown`：清理组合串后终止，后续操作返回 `AlreadyShutdown`。

`handle_key` 只在 `Focused` 状态接受事件。状态不满足时返回 `HostError`，不会修改核心或文本上下文。

## 文本上下文接口

`TextServiceContext` 的实现负责把适配层副作用映射到 Windows TSF：

- `update_composition`：更新预编辑文本和候选快照。
- `clear_composition`：清空预编辑文本和候选窗口。
- `commit_text`：向当前 `ITfContext` 提交最终文本。
- `mode_changed`：更新输入模式指示器或配置状态。

`Commit` 会先提交文本，再清空组合；`ModeChanged` 在标记要求清空时同步清空预编辑文本。候选排序和学习仍完全由 `ferrite-core` 负责。

## 运行时配置、词库与学习数据

`TsfHost::new(context, candidate_limit)` 保持无持久化的轻量构造，供测试和嵌入式使用；`TsfHost::with_runtime(context, &HostRuntime)` 使用从数据目录加载的配置、词库与学习数据：

- `candidate_count` 作为适配层候选上限，`theme` / `shortcuts` 通过 `TsfHost::config()` 暴露；
- 内置基础词库与 `dictionary_file` 指向的用户词库（默认 `dictionary.tsv`）合并后注入 `Engine`，用户词库可新增或按更高权重覆盖词条；
- `learning.tsv` 注入 `Engine`，每次选词成功后由宿主落盘；
- 落盘失败记录在 `TsfHost::learning_error()`，不回滚已提交文本；运行时加载回退默认值时错误记录在 `TsfHost::runtime_warning()`。

数据格式与目录规则见 [配置、学习数据和数据目录](config-and-data.md)。

## Windows 实现边界

真实 Windows TSF 层已实现 COM 类、文本服务注册、焦点事件、`ITfContext` 编辑会话和候选窗口定位（见 [按键边界](tsf-windows-key-sink.md)、[候选窗口](candidate-window.md)），复用 `TsfHost`；Windows 句柄、COM 生命周期或注册表逻辑不在 `ferrite-core` / `ferrite-tsf` 中。
