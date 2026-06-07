# Mouse5 Workspace Gesture Windows 版计划书

更新日期：2026-06-01

## 1. 项目目标

开发一个 Windows 版本的 Mouse5 工作区手势工具，延续当前 GNOME 版和 Mac Mouse Fix 的核心交互思路：

- 点按 Mouse5：打开或关闭 Windows Task View。
- 按住 Mouse5 左右拖动：切换 Windows 虚拟桌面。
- 松开 Mouse5：根据拖动距离和速度决定是否切到相邻桌面。
- 尽量接近 macOS Spaces / Mac Mouse Fix 的“跟手”感觉。

目标系统：

- Windows 11 优先。
- Windows 10 作为次级兼容目标。
- 普通用户态运行，默认不要求管理员权限。

## 2. 关键可行性结论

Windows 版不能直接照搬 GNOME 版架构。GNOME 版能跟手，是因为扩展可以调用 GNOME Shell 内部 workspace animation / SwipeTracker。Windows 目前没有公开 API 可以让第三方程序直接控制“虚拟桌面切换动画进度”。

因此 Windows 版需要分三条能力路线：

- MVP 路线：可靠捕获 Mouse5，点按打开 Task View，拖拽释放后离散切换桌面。
- 近似跟手路线：自己绘制全屏 overlay，让拖动过程视觉上跟手，释放时再切换真实虚拟桌面。
- 原生跟手探索路线：研究虚拟 Precision Touchpad / HID 驱动，把 Mouse5 拖动转换成系统原生触控板手势。这条最接近目标体验，但复杂度和维护风险最高。

推荐先做 MVP，再做 overlay 近似跟手。不要一开始就投入驱动路线。

## 3. 当前 GNOME 版经验迁移

可复用的设计经验：

- 使用状态机区分 click、horizontal drag、vertical ignore。
- 使用原始相对鼠标位移，而不是屏幕指针坐标，避免光标到屏幕边缘后手势失效。
- 使用最近约 150ms 的采样计算释放速度。
- 支持 sensitivity、tracking boost、slow swipe threshold、edge resistance 等手感参数。
- Mouse5 可能因设备不同而报告成不同按键，需要诊断模式。
- 默认不要输出高频日志，只在诊断模式开启 verbose。

不能直接复用的部分：

- GNOME Shell 扩展、D-Bus、GSettings、udev、systemd。
- `Main.wm._workspaceAnimation` / `SwipeTracker` 这类 GNOME 内部动画接口。
- Linux evdev 设备扫描和 ACL 授权逻辑。

## 4. Windows 技术架构

### 4.1 进程形态

推荐做成一个 per-user tray app，而不是 Windows Service。

原因：

- Windows Service 默认运行在 Session 0，不适合捕获当前桌面用户输入。
- 低层鼠标 hook、Raw Input、Task View、虚拟桌面切换都应该运行在当前交互用户会话里。
- 托盘程序方便提供启停、配置、诊断、开机自启。

进程组成：

- `mouse5-win-agent`：主托盘进程，负责输入捕获、手势状态机、虚拟桌面动作。
- `mouse5-win-core`：手势数学和配置模型，便于单元测试。
- `mouse5-win-overlay`：可选，负责近似跟手动画的全屏 overlay。
- `mouse5-win-driver`：远期可选，虚拟 HID / Precision Touchpad 实验。

### 4.2 输入捕获层

推荐同时使用两种 Win32 输入机制：

- Low-level mouse hook：用 `WH_MOUSE_LL` 捕获 `WM_XBUTTONDOWN` / `WM_XBUTTONUP`，识别 Mouse4 / Mouse5，并在需要时返回非零值吞掉事件，避免浏览器收到前进/后退。
- Raw Input：用 `RegisterRawInputDevices` 注册 mouse，接收后台 `WM_INPUT`，读取原始相对位移和设备信息。

原因：

- Raw Input 适合读原始 delta，类似 Linux evdev 的角色。
- Low-level hook 适合拦截 XBUTTON，Raw Input 本身不负责阻止目标应用收到侧键。
- hook 回调必须非常快，不能在回调里做动画、COM 或磁盘 I/O；只记录事件并投递给工作线程。

输入状态机：

- `Idle`：等待 Mouse5 down。
- `Pressed`：记录按下位置、时间和 raw delta 累积。
- `Dragging`：水平位移超过阈值且大于垂直位移后进入拖拽。
- `Ignored`：垂直移动占优或当前环境不允许手势，等待 release。
- `Cancelled`：设备消失、release 丢失、超时 watchdog 触发。

默认参数：

- mouse button：`XBUTTON2` 作为 Mouse5，允许改成 `XBUTTON1`。
- drag threshold：`16px` 或 raw delta 等效值。
- vertical reject：`abs(dx) <= abs(dy)` 时忽略工作区拖拽。
- velocity window：`150ms`。
- stuck timeout：`2.5s`。

### 4.3 点击动作层

点按 Mouse5 的第一版行为：

- 如果 Task View 未显示：发送 `Win+Tab` 打开 Task View。
- 如果工具认为 Task View 已显示：发送 `Esc` 关闭 Task View。

实现方式：

- 使用 `SendInput` 合成快捷键。
- 维护一个轻量内部状态 `task_view_open_guess`，并在焦点变化、Esc、点击外部、超时后清理。
- 后续再研究更可靠的 Task View 状态检测。

注意：

- `Win+Tab` 是否能“toggle”不能完全依赖系统行为，建议自己做状态判断。
- 如果活动窗口是管理员权限进程，普通完整性级别进程的输入注入可能受 UIPI 影响。默认不要求管理员运行，但要在诊断页显示注入失败。

### 4.4 虚拟桌面控制层

第一版虚拟桌面切换：

- 左拖释放：发送 `Ctrl+Win+Right`。
- 右拖释放：发送 `Ctrl+Win+Left`。
- 快甩可降低切换距离阈值。

更高级控制：

- 官方 `IVirtualDesktopManager` 只适合查询窗口所在桌面、移动窗口到桌面，不提供公开的“切换到某桌面”或“控制切换动画进度”能力。
- 可选研究 Windows Shell 内部 COM 接口，例如社区常用的 `IVirtualDesktopManagerInternal` 一类接口。但这些接口未公开，Windows 版本更新可能破坏 ABI，不应作为 1.0 的唯一基础。

推荐策略：

- `0.1`：使用 `SendInput` 快捷键离散切换。
- `0.2`：封装虚拟桌面 provider，保留 `KeyboardShortcutProvider` 和 `InternalComProvider` 两种后端。
- `0.3`：若 internal COM 稳定，再用于获取桌面数量、当前索引、边界判断和直接切换。

### 4.5 跟手动画方案

#### 方案 A：离散切换，先不跟手

行为：

- 拖动中不移动桌面。
- 到达阈值时可显示轻量提示。
- release 后执行一次桌面切换。

优点：

- 最快可交付。
- 稳定。
- 不需要 undocumented API。

缺点：

- 不满足最终“鼠标滑多少桌面滑多少”的体验。

适合作为 `0.1`。

#### 方案 B：自绘 overlay 近似跟手

行为：

- Mouse5 drag 开始后，创建全屏 topmost overlay。
- overlay 显示当前桌面截图，并按 raw dx 横向移动。
- 旁边显示相邻桌面的占位/模糊/最近缓存截图。
- release 后隐藏 overlay，并执行真实虚拟桌面切换。

优点：

- 可在用户态实现。
- 能给出“跟着鼠标移动”的视觉反馈。
- 可复用 GNOME 版 sensitivity、tracking boost、edge resistance、slow swipe threshold。

缺点：

- 不是真正移动 Windows 虚拟桌面。
- 相邻桌面实时截图较难，可能只能使用缓存截图或占位背景。
- overlay 期间不能保证所有窗口内容实时更新。
- 多显示器、HDR、高 DPI、游戏全屏窗口会增加复杂度。

适合作为 `0.2`。

#### 方案 C：虚拟 Precision Touchpad / HID 驱动

行为：

- 安装一个虚拟 Precision Touchpad 或 HID 设备。
- Mouse5 drag 被转换成系统认可的触控板多指桌面切换手势。
- Windows Shell 自己执行原生跟手动画。

优点：

- 最接近 macOS / GNOME 原生手势体验。
- 理论上能获得真正系统级动画。

缺点：

- 需要驱动或虚拟 HID 框架。
- 可能需要代码签名、安装权限、Windows 版本适配。
- 调试难度高，容易被安全软件或系统策略拦截。
- 发布和维护成本显著高于用户态工具。

适合作为长期研究，不建议作为第一版目标。

## 5. 推荐技术栈

优先方案：Rust + windows-rs。

理由：

- 适合写长期运行的托盘后台工具。
- 调用 Win32、COM、Raw Input、hook、DirectComposition 都比较直接。
- 手势核心可以做成纯 Rust crate，方便测试。
- 未来若需要 native overlay 或 internal COM，Rust/C++ 比 C# 更好控。

备选方案：

- C# / .NET 8：开发快，托盘和配置 UI 方便，但 Raw Input、low-level hook、COM 细节需要大量 P/Invoke。
- C++ / Win32：最贴近系统 API，但工程维护成本更高。

建议仓库结构：

```text
windows/
  README.md
  Cargo.toml
  crates/
    mouse5-win-core/
    mouse5-win-agent/
    mouse5-win-overlay/
  installer/
    wix/
  docs/
    api-research.md
```

## 6. 功能拆分

### 6.1 `mouse5-win-core`

职责：

- 手势状态机。
- 参数模型。
- 位移到进度的映射。
- 释放目标选择。
- 速度计算。
- 边缘阻尼数学。

测试：

- click vs drag 阈值。
- 水平/垂直判定。
- velocity window。
- slow swipe threshold。
- sensitivity / invert / tracking boost。
- release target。

### 6.2 `mouse5-win-agent`

职责：

- 托盘菜单。
- 开机自启。
- 配置读写。
- Win32 message loop。
- `WH_MOUSE_LL` hook。
- Raw Input receiver。
- `SendInput` 快捷键注入。
- 诊断日志。

托盘菜单：

- Enable / Disable。
- Open Task View on click。
- Drag mode：Discrete / Overlay / Experimental Native。
- Button：Mouse4 / Mouse5。
- Sensitivity。
- Diagnostics。
- Exit。

### 6.3 `mouse5-win-overlay`

职责：

- 全屏 overlay。
- 多显示器布局。
- DPI awareness。
- 当前桌面截图。
- 横向跟随动画。
- edge rubber band。
- release settle animation。

可选实现技术：

- DirectComposition + Direct3D。
- WinUI 3 + transparent topmost window。
- WPF 只适合快速 prototype，不建议长期用于高帧率 overlay。

### 6.4 `mouse5-win-driver`

远期实验模块。

职责：

- 探索虚拟 HID / Precision Touchpad 设备。
- 把 Mouse5 drag 转成系统原生多指手势。
- 验证 Windows Shell 是否接受虚拟触控板桌面切换手势。

进入条件：

- 用户态 MVP 和 overlay 版已经可用。
- 明确愿意承担驱动签名和维护成本。

## 7. 开发里程碑

### M0：API 调研和输入 PoC

目标：

- Win32 托盘程序能启动。
- `WH_MOUSE_LL` 能识别 `XBUTTON1` / `XBUTTON2` down/up。
- Raw Input 能在后台读取 raw mouse delta。
- 能吞掉 Mouse5，浏览器不再收到前进/后退。

验收：

- 控制台/日志显示 press、release、dx、dy。
- Mouse5 click 不触发浏览器前进。
- hook 回调没有明显卡顿。

### M1：离散切换 MVP

目标：

- 点按 Mouse5 打开/关闭 Task View。
- 按住 Mouse5 横向拖动，release 后切换相邻虚拟桌面。
- 支持基本配置文件。
- 支持开机自启。

验收：

- Mouse5 click 打开 Task View。
- Task View 打开时再次 click 可关闭。
- 左右拖动 release 后切换桌面。
- 短距离误触仍按 click。
- 垂直移动不触发桌面切换。
- 禁用程序后 Mouse5 恢复给应用。

### M2：手感参数和诊断

目标：

- 移植 GNOME 版的 gesture math。
- 加入 sensitivity、tracking boost、slow swipe threshold、invert、velocity threshold。
- 增加 button logger，帮助确认 Mouse4/Mouse5。
- 增加 hook watchdog 和 stuck release 恢复。

验收：

- 不同鼠标都能找出 XBUTTON 编号。
- Mouse5 松开丢失时不会卡在 dragging。
- 参数改变后无需重启即可生效。

### M3：overlay 跟手 prototype

目标：

- 拖动中显示全屏 overlay。
- overlay 横向跟随 mouse delta。
- 边缘使用 rubber-band。
- release 后根据目标执行真实桌面切换。

验收：

- 视觉上能看到当前桌面随鼠标横向移动。
- 多显示器下 overlay 覆盖正确区域。
- DPI 缩放 100%、150%、200% 下坐标正确。
- ESC 或 Mouse5 release 异常时 overlay 必定消失。

### M4：虚拟桌面 provider 抽象

目标：

- 抽象 `VirtualDesktopController`。
- 默认 provider 使用 `SendInput`。
- 实验 provider 使用 internal COM 获取桌面数量、当前索引、边界。

验收：

- 没有 internal COM 时仍可用。
- internal COM 失败时自动回退快捷键 provider。
- Windows 10/11 版本差异不会导致程序崩溃。

### M5：发布和安装包

目标：

- 生成 installer。
- 支持开机自启。
- 支持卸载清理。
- 支持日志导出。

验收：

- 普通用户安装后能运行。
- 卸载后不残留自启项。
- 配置文件路径清晰。
- 崩溃日志可定位输入、注入、overlay、虚拟桌面 provider。

## 8. 默认配置建议

```toml
[input]
button = "xbutton2"
drag_threshold = 16
vertical_reject = true
stuck_timeout_ms = 2500

[gesture]
sensitivity = 1.0
tracking_boost = 2.0
slow_swipe_threshold = 0.30
velocity_window_ms = 150
invert_direction = false
allow_long_swipes = false

[actions]
click_action = "task_view_toggle"
drag_mode = "discrete"
switch_provider = "send_input"

[diagnostics]
verbose = false
log_buttons = false
```

## 9. 主要风险

- Windows 没有公开的虚拟桌面动画进度 API，真正原生跟手很可能需要虚拟触控板/HID 驱动。
- Low-level hook 回调超时会被系统移除，必须快速返回。
- Raw Input 可以读后台输入，但不能单独吞掉 Mouse5，需要 hook 配合。
- `SendInput` 会受完整性级别和安全策略影响，某些高权限窗口或安全软件场景可能失败。
- internal virtual desktop COM 是未公开接口，Windows 更新后可能失效。
- overlay 方案不是真正系统桌面动画，截图、全屏游戏、多显示器、HDR、DPI 都有边角问题。
- 安全软件和游戏反作弊可能对全局 hook / input injection 敏感。

## 10. 测试计划

自动化测试：

- 手势状态机单元测试。
- 位移/速度/阈值数学测试。
- 配置解析测试。
- 虚拟输入事件 replay 测试。
- provider fallback 测试。

手动测试：

- Chrome / Edge 中 Mouse5 不再触发前进。
- 管理员窗口前台时 click / drag 行为。
- 多虚拟桌面边界：第一个桌面右拖、最后一个桌面左拖。
- 多显示器。
- 不同 DPI。
- 睡眠恢复后 hook 是否仍工作。
- 鼠标拔插后 Raw Input 是否恢复。
- RDP / 远程桌面会话。
- 游戏全屏或独占窗口。

验收标准：

- 程序启用时 Mouse5 click / drag 行为稳定。
- 程序禁用或退出后 Mouse5 恢复原始行为。
- 任何异常情况下不会卡住鼠标按钮状态。
- overlay 或 Task View 异常时可以自动清理。
- 日志能定位按键码、输入捕获、动作注入和桌面切换失败原因。

## 11. 推荐第一阶段任务清单

第一周：

- 建立 `windows/` Rust workspace。
- 做 Win32 message-only window。
- 接入 `WH_MOUSE_LL`，记录 XBUTTON down/up。
- 接入 Raw Input，记录 raw dx/dy。
- 做最小状态机和日志。

第二周：

- 用 `SendInput` 实现 `Win+Tab`、`Esc`、`Ctrl+Win+Left/Right`。
- 完成 click / drag MVP。
- 增加配置文件。
- 增加托盘 Enable / Disable。

第三周：

- 移植 GNOME 版手感数学。
- 增加诊断页面或日志导出。
- 做 stuck release watchdog。
- 打包第一个 alpha。

第四周：

- 开始 overlay prototype。
- 做当前桌面截图和横向跟手。
- 验证多显示器和 DPI。
- 决定是否值得继续深入 overlay，或转向虚拟 HID 研究。

## 12. 参考资料

- Microsoft Learn: LowLevelMouseProc / `WH_MOUSE_LL`：https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelmouseproc
- Microsoft Learn: Raw Input Overview：https://learn.microsoft.com/en-us/windows/win32/inputdev/about-raw-input
- Microsoft Learn: `WM_INPUT`：https://learn.microsoft.com/en-us/windows/win32/inputdev/wm-input
- Microsoft Learn: `SendInput`：https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput
- Microsoft Learn: `IVirtualDesktopManager`：https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-ivirtualdesktopmanager