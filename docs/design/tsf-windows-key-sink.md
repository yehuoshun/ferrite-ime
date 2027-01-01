# ferrite-tsf-windows 按键边界

## 目标

`ferrite-tsf-windows` 是 Windows TSF 与平台无关宿主之间的窄边界。当前阶段提供安全的 `WindowsKeySink` façade，模拟 `ITfKeyEventSink` 的三个按键回调职责，把 Windows 虚拟键转换为 `ferrite-tsf::KeyEvent`，再交给 `ferrite-tsf-host::TsfHost`。

## 虚拟键映射

- `A` 到 `Z`（`0x41..=0x5A`）映射为小写 `Character` 事件。
- `1` 到 `9`（`0x31..=0x39`）映射为 `Digit(1..=9)`。
- `Backspace`（`0x08`）、`Escape`（`0x1B`）、`Shift`（`0x10`）、`PageUp`（`0x21`）和 `PageDown`（`0x22`）映射到同名事件。
- `Space`（`0x20`）、`Enter`（`0x0D`）、方向键 `Left/Up/Right/Down`（`0x25..=0x28`）映射到同名事件。
- `OEM_COMMA`（`0xBC`）、`OEM_PERIOD`（`0xBE`）、`OEM_1`（`0xBA`）、`OEM_2`（`0xBF`）、`OEM_4`（`0xDB`）、`OEM_6`（`0xDD`）映射为 `Punctuation { ascii, chinese }`，中文模式提交 `，。；、【】`。
- 其他虚拟键返回 `UnsupportedVirtualKey`，不会修改输入状态。
- 真实 COM sink 可以在 `OnTestKeyDown` 中调用 `on_test_key_down`，在 `OnKeyDown` 中调用 `on_key_down`，在 `OnKeyUp` 中调用 `on_key_up`。只有宿主处于 `Focused` 生命周期状态时，`OnTestKeyDown` 才会声明接管按键；`Space`、`Enter` 与方向键只在组合输入进行中才 claim，标点只在中文模式才 claim，英文模式下把这些键交还宿主应用。`Shift` 仍按既有行为立即切换模式。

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

## COM 入口、DLL 导出与注册

`com` feature 下 crate 同时产出 `cdylib` 与 `rlib`。`TsfTextServiceCom` 用 `#[implement(ITfTextInputProcessor, ITfThreadMgrEventSink)]` 实现 TSF 文本服务入口：`Activate` 校验非空的 `ITfThreadMgr`、通过 `WindowsTsfTextService::activate(tid)` 建立宿主状态、把 `ITfKeyEventSink` 包装对象注册到 `ITfKeystrokeMgr::AdviseKeyEventSink` 并向 `ITfSource::AdviseSink` 注册线程事件监听（`ITfThreadMgrEventSink::OnSetFocus / OnPushContext / OnPopContext` 把当前焦点上下文同步给编辑会话）；任一 advice 失败时回滚已建立的注册与状态。`key_sink` 随运行态一起保存，`Deactivate` 反注册两台 sink 并清理上下文。

`class_factory.rs` 实现 `IClassFactory`（`CreateInstance` 只接受 `TEXT_SERVICE_CLSID`、拒绝非空 outer、按 `TEXT_SERVICE_LANGID`/profile 校验，`LockServer` 原子维护对象/锁计数）并导出 `DllGetClassObject`、`DllCanUnloadNow`。`tsf_bindings.rs` 保存 CLSID、profile GUID、LangID、描述与 DLL 名等常量。`registration.rs`（含 `registry_keys.rs`、`preflight.rs`、`tsf_profile.rs` 子模块）在 `HKCU\Software\Classes\CLSID\...\InprocServer32` 写入 DLL 路径与 `ThreadingModel=Apartment`，并通过 `ITfInputProcessorProfiles::Register`、`ITfCategoryMgr::RegisterCategory`（5 个 TIP 分类：`GUID_TFCAT_CATEGORY_OF_TIP` → `GUID_TFCAT_TIP_KEYBOARD`、`GUID_TFCAT_TIP_KEYBOARD` → CLSID、`GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT` / `UIELEMENTENABLED` / `SYSTRAYSUPPORT` → CLSID）、`ITfInputProcessorProfileMgr::RegisterProfile`、`ITfInputProcessorProfiles::EnableLanguageProfile` 注册并启用简体中文全拼 profile，再尽力调用 `input.dll` 的 `InstallLayoutOrTip`（经 `LoadLibraryW` + `GetProcAddress` 动态加载，因为 Windows SDK 不提供 `input.lib`）把输入法加入当前用户输入法列表；`unregister_text_service` 反向调用 `InstallLayoutOrTip(ILOT_UNINSTALL)`、`UnregisterProfile`、`UnregisterCategory` 与 `Unregister`，并提供 `registered_dll_path` 查询。命令行工具 `ferrite-ime-register` 提供 `register [dll-path]` / `unregister` / `check [dll-path]` / `status` / `describe`；注册与反注册前用 `CoInitializeEx(COINIT_APARTMENTTHREADED)` 初始化 COM（TSF 接口要求已初始化 COM），且 `ITfInputProcessorProfiles::Register` 写 HKLM，`register` / `unregister` 需要管理员权限。`check` 与 `register` 会先做预检：校验目标 DLL 存在、是 PE 的 DLL 文件且架构匹配运行进程，并检查管理员权限（`IsUserAnAdmin`）；权限不足或访问被拒绝时 `RegistrationError::needs_elevation()` 为真，命令行会打印需要管理员 PowerShell 与完整提权命令的提示；profile 注册失败时会回滚已写入的 COM 类并置 `rolled_back()`，提示“未留下半注册状态”。仓库提供 `scripts/register.ps1` / `scripts/unregister.ps1` 封装提权与注册/反注册，默认使用 `target\debug\ferrite-ime-register.exe`，也支持 `-HelperPath` / `-DllPath` 覆盖；脚本不删除文件、用户配置或学习数据。

## 候选窗口

候选窗口的平台无关布局/主题/命中模型在 `ferrite-tsf-host::candidate_window`，Windows GDI 非激活窗口在 `ferrite-tsf-windows::candidate_window`，由 `WindowPresenter` 接到 `TsfEditSessionContext` 的编辑会话。候选页位置优先取自 `ITfRange::GetTextExt` 的屏幕矩形，失败回退光标位置；鼠标点击命中候选后转成数字键事件复用按键链路选词。详见[候选窗口](candidate-window.md)。

## 组合与宿主验证

`edit_session/session.rs` 在建立组合时必须向 `ITfContextComposition::StartComposition` 传入非空 `ITfCompositionSink`（本地接口与相同 IID 的 `CompositionSink` 对象，再 cast 为 `windows` 导入类型）：该 API 文档虽把 sink 标为可选，但 Windows 实现传 NULL 会返回 `E_INVALIDARG`，导致组合串和候选窗都不出现。编辑框宿主里的端到端验证由 `.github/workflows/tsf-e2e.yml` 执行：CI 注册 TSF profile、启动带 EDIT 控件的前台宿主，用真实按键依次验证 `beijing`+空格→`北京`（并在提交前断言候选窗可见）、`beijing`+下方向键+空格→`背景`、`beijing`+数字键 `2`→`背景`、`beijing`+回车→`北京`、`beijing`+`.`→`北京。`、单独 `.`→`。`、`Shift` 切英文输入 `ab` 再切回中文得到 `ab北京`、`beijingg`+`Backspace`+空格→`北京`、`beijing`+`Esc` 清空组合并隐藏候选窗、`candidate_count=1` 下 `PageDown`/`PageUp` 翻页选词、鼠标点击第二候选→`背景`、`zhongguo`+空格→`中国`、切到另一窗口失焦后候选窗隐藏，以及反注册后按键透传且 `HOST_DLL_LOADED=False`；断言 `HOST_DLL_LOADED`、`HOST_CANDIDATE_WINDOW_VISIBLE=True`、`HOST_TEXT_CLICK=背景`、`HOST_TEXT_NEW_WORD=中国` 以及上述各 `HOST_*` 输出，并检查调试日志中的 `StartComposition ok`。CI 无中文语言环境时临时注册并激活 en-US 测试 profile，结束时清理；日志以 artifact 形式上传。

## 验证状态

已用 `cargo +stable-x86_64-pc-windows-gnu test --workspace --features ferrite-tsf-windows/com` 验证 GNU 工具链下全量单测通过（104 个），并构建 `ferrite_tsf_windows.dll` 检查导出；`cargo fmt --all -- --check` 保持格式一致。GitHub Actions `tsf-e2e.yml` 已在 `windows-latest` 上完成真实宿主验证（见上节），并验证管理员权限下 `ferrite-ime-register register` / `unregister` 与 TSF profile 写入（`check` 成功路径与注册失败回滚路径未在 CI 覆盖；非管理员失败分支在本地验证，见 [注册与反注册](../development/register-unregister.md)）。注意 `ITfKeystrokeMgr::AdviseKeyEventSink` 只接受 TSF 分配给文本服务的 client id，测试进程用 `ITfThreadMgr::Activate()` 得到的普通客户端 id 会被 Windows 以 `E_INVALIDARG` 拒绝，因此激活失败的路径已覆盖回滚，成功路径要在真实 TSF 宿主（已注册的 DLL）中验证；候选窗的可见性、数字选词、回删、Esc 清空、翻页、鼠标点击回调与失焦隐藏已在 CI 真实宿主验证，屏幕光标定位与真实鼠标设备点击尚未做真实桌面人工验收；测试包由 `release.yml` 在 `v*` tag 发布（zip + SHA256），DLL 代码签名尚未提供。
