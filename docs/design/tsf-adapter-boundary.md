# ferrite-tsf 适配边界

## 目标

`ferrite-tsf` 定义核心引擎与 Windows Text Services Framework 宿主之间的最小事件边界。当前 crate 不依赖 Windows API，因此可以在 GNU 目标和普通单元测试中验证输入状态机；后续 TSF 宿主只需把系统键盘事件映射为 `KeyEvent`，再执行 `AdapterEffect`。

## 输入事件

- `Character(char)`：中文模式交给 `ferrite-core` 维护拼音组合串；英文模式直接产生同字符提交。
- `Digit(u8)`：中文模式按 1 到 9 选择候选；英文模式原样提交数字。
- `Backspace`：请求核心删除一个拼音字符并刷新组合与候选。
- `Escape`：清空组合串，并返回 `ClearComposition`。
- `Shift`：切换中文 / 英文模式并清空现有组合串。
- `Space` / `Enter`：有组合串时提交当前高亮候选（无候选时提交原始组合串）；没有组合串时返回 `None`，不消费按键。
- `Up` / `Down` / `Left` / `Right`：在候选列表中移动高亮（跨页时同步切换当前页）；没有组合串时返回 `None`。
- `Punctuation { ascii, chinese }`：中文模式下无组合串时直接提交全角标点，有组合串时先提交高亮候选再拼接标点；英文模式返回 `None`，把按键交还应用。

系统层负责把真实键盘消息转换成这些事件，也负责决定是否吞掉原始按键。`ferrite-tsf` 不处理窗口句柄、焦点、TSF `ITfContext` 或 COM 生命周期。

## 输出副作用

- `UpdateComposition`：宿主更新预编辑文本、候选窗口、当前页 / 总页数和页内高亮下标（0-based `highlighted`）。候选是从核心复制出的快照，宿主可以跨事件保存，不会持有核心内部借用。
- `Commit(String)`：宿主将文本提交到当前文本上下文，并结束当前组合。
- `ClearComposition`：宿主清除预编辑文本和候选窗口。
- `ModeChanged { mode, clear_composition }`：宿主更新模式指示器；`clear_composition` 表示切换模式时必须同时清除预编辑文本和候选窗口。
- `None`：没有需要应用到文本上下文的副作用。

候选数量由 `TsfAdapter::new` 的 `candidate_limit` 控制。候选显示索引从 1 开始；数字选择超出当前显示范围时返回 `None`，不会提交文本。

## 责任边界

`ferrite-core` 负责拼音组合、词典查询、排序和学习；`ferrite-tsf` 负责把按键映射成核心操作并复制 UI 快照；`ferrite-tsf-host` 负责加载配置、词库与学习数据并在选词后落盘；Windows 宿主负责 TSF 生命周期、焦点变化、候选窗口定位和文本提交。
