# Mouse5 Workspace Gesture 开发交接说明

更新日期：2026-05-28

## 项目目标

这个仓库实现的是 GNOME Shell 50 上的 Mouse5 工作区手势，参考 Mac Mouse Fix 的交互思路，但没有复制其 macOS 代码。

目标行为：

- 点按 Mouse5：切换 GNOME Overview 的显示/隐藏。
- 按住 Mouse5 左右拖动：以跟手动画切换虚拟桌面。
- 松开 Mouse5：根据当前位置和速度吸附到目标工作区。

当前目标环境是 Wayland、GNOME Shell 50.1；本机验证环境是 Fedora 44。

## 当前架构

Wayland 下普通进程不能可靠地全局捕获鼠标侧键，也不能直接驱动 GNOME Shell 工作区动画，所以项目拆成两部分：

- GNOME Shell 扩展：`mouse5-workspace-gesture@codex.local/`
- evdev helper daemon：`bin/mouse5-workspace-gesture-daemon`

daemon 负责从 `/dev/input/event*` 读取 Mouse5 和原始相对位移，避免鼠标到屏幕边缘后指针不动、手势也不动的问题。扩展通过 session D-Bus 接收 daemon 的命令，然后调用 GNOME Shell 内部的 workspace animation API。

当前扩展 D-Bus API 版本是 `11`，验证命令：

```bash
gdbus call --session \
  --dest local.codex.Mouse5WorkspaceGesture \
  --object-path /local/codex/Mouse5WorkspaceGesture \
  --method local.codex.Mouse5WorkspaceGesture.Ping
```

期望输出：

```text
('11',)
```

## 当前代码状态

当前开发版已标记为 `0.1.11`，在 `0.1.10` 的 Mac Mouse Fix 几何比例和稳定性基础上，增加状态栏开关，方便游戏时临时关闭 Mouse5 手势。

- daemon 设备发现不再只依赖 `/dev/input/by-id/*event-mouse`。
- 新增 `/dev/input/by-path/*event-mouse` 和带相对 X/Y 轴的 `/dev/input/event*` fallback。
- `make grant-device-access` 现在复用 daemon 的设备发现结果授权，避免换鼠标后授权脚本和 daemon 扫描范围不一致。
- `make test` 增加 Python daemon 语法检查。
- Shell 扩展读取 GSettings 时会先检查 key 是否存在，缺失或 schema 错配时回退默认值，避免 GNOME Shell 被 Gio/GJS 异常拖崩。
- 新增 `udev/70-mouse5-workspace-gesture.rules` 和 `make install-udev-rule`，通过 `TAG+="uaccess"` 让当前活跃图形会话用户持久获得鼠标 event 设备 ACL，避免重启或重插鼠标后反复手动 `setfacl`。
- Mouse5 daemon 手势释放目标改为复用 GNOME `SwipeTracker._getEndProgress()` 的原生速度投影和吸附逻辑；普通跨工作区释放使用普通 cubic 动画，不再弹一下。
- 边缘阻尼现在只看全局首尾工作区边界，不再因为“一次手势只允许切一个工作区”的内部限制触发橡皮筋。
- 首尾边界判定支持正序/倒序 snap point，避免误判中间工作区边界。
- 第一个/最后一个工作区外的边缘回弹改成更柔的 `EASE_OUT_SINE`，并拉长到更自然的 220-380ms 区间；默认 edge resistance 降到 `0.34`，最大 overshoot 降到 `0.16`，减少硬弹感。
- 偏好页现在按 `Feel Profile`、`Motion`、`Edge Behavior`、`Advanced Fallback` 分组，并提供一键恢复 macOS-like 默认值。
- 偏好页现在暴露 `Sensitivity`、`macOS tracking geometry`、`Tracking boost`、`Edge resistance`、`Maximum edge overshoot`、`Fallback flick threshold`、`Allow long swipes`，并提供 `Custom`、`GNOME Native`、`macOS-like`、`Quick`、`Steady` 五个手感预设。
- 顶栏现在新增 Mouse5 鼠标图标状态菜单，可直接开启/关闭 Mouse5 Overview/工作区手势；关闭后扩展仍保持 D-Bus 在线，但会忽略 daemon 的 `OpenOverview` 和 `BeginSwipe` 请求，适合打游戏时临时禁用。
- 偏好页 `Daemon Input` 分组也同步提供 `Enable Mouse5 gestures` 开关，和顶栏菜单使用同一个持久 GSettings key：`enabled`。
- 仍保留命令行游戏模式工具：`bin/mouse5-workspace-gesture-game-mode -- <game command>`，它会在游戏运行期间停掉 daemon，退出后恢复；Makefile 提供 `pause-daemon`、`resume-daemon`、`run-game`。
- 慢速释放不再使用我们手写的 `slow-swipe-threshold` 覆盖 GNOME 判断；Mouse5 只负责把鼠标位移映射成连续 workspace progress，释放目标交给 `SwipeTracker._getEndProgress()` 的原生速度投影和吸附逻辑。
- 拖动过程新增 `macos-tracking`：参考 Mac Mouse Fix 的 Spaces dock swipe 参数，横向比例为 `originOffsetForOneSpace / (screenWidth + 63)`，其中 `originOffsetForOneSpace = 1 + 1 / (workspaceCount - 1)`。这会让可见桌面在相同鼠标位移下滑得更远，尤其是 2-4 个工作区时更接近 macOS Spaces。
- 拖动过程新增 `tracking-boost`：macOS-like 默认 `2.4`，Quick 默认 `3.0`，Steady 默认 `1.8`，并把总跟手倍率封顶到 `3.2x`。在当前 3840 宽屏、4 工作区环境下，macOS-like 总倍率约为 `3.15x`，大滑动会接近完整一屏。
- 稳定性检查补齐倒序 snap point 兜底：`clampToRange()`、`outsideRange()` 和多显示器进度插值都支持 `lower > upper`，避免某些布局或 GNOME 内部进度方向变化时把拖动进度错误夹到单侧边界或副屏跳段。
- 如果 GNOME 私有 `SwipeTracker` 投影 API 变化，daemon 手动拖拽仍会保留，释放阶段回退到保守的最近工作区/相邻工作区吸附逻辑。
- README 已补齐本地安装、release archive 安装、udev 持久权限、手感预设和内部 API fallback 的说明。
- `OpenOverview` 切换现在使用 `Main.overview.visible || Main.overview.visibleTarget` 判断隐藏路径；daemon 在 Overview 中按下 Mouse5 时会忽略轻微移动，释放仍按 click 处理。
- daemon 对 `BeginSwipe` 返回 false 的水平拖拽候选也会保留为 click 释放，而不是吞掉释放；这绕开了当前 GNOME Shell `OverviewActive` 属性不可靠、且 Wayland 会话中扩展 JS 需要注销重登才完全刷新缓存的问题。
- daemon 新增 `--click-release-threshold`，默认 `12.0`。如果轻微抖动已经误启动 workspace swipe，但释放前几乎没有真正提交横向位移，会先取消 swipe 再按 click 切换 Overview，避免“点按 Mouse5 偶发回不到桌面”。
- systemd 用户服务现在安装到 `graphical-session.target.wants`，`make install-daemon-service` 使用 `systemctl --user reenable` 刷新旧 symlink，避免 daemon 在图形会话切换后停在 `inactive (dead)`。
- 性能/冗余审计后，systemd 用户服务默认不再带 `--verbose`，避免每次 Mouse5 press/release 都写 journal；需要诊断时仍可用 `make run-daemon` 或 `make install-daemon-service SERVICE_VERBOSE=1`。
- Shell 扩展已移除旧 `captured-event` 输入路径残留的 pointer grab、按钮号 getter、click-overview getter 和未使用状态；当前输入捕获只走 daemon + D-Bus。
- `gestureMath.js` 已移除只服务旧 Shell 输入路径的拖拽判定/速度采样工具；JS 测试现在聚焦当前 workspace 动画数学，daemon 行为由 Python 单测覆盖。
- 偏好页不再展示不会实时生效的旧输入设置；`button-number`、`drag-threshold`、`click-opens-overview` schema key 仍保留为兼容旧版本设置。

最近本机验证状态：

- `make test` 通过。
- `node --test tests/gestureMath.test.js` 通过，当前共 19 个数学/边界测试。
- `node --check mouse5-workspace-gesture@codex.local/extension.js` 通过。
- `node --check mouse5-workspace-gesture@codex.local/prefs.js` 通过。
- `python3 -m unittest discover -s tests -p '*_test.py'` 通过，覆盖 Overview 中轻微移动仍按 click、swipe 不可用时释放仍按 click、无提交位移的误拖拽回落为 click、有提交位移的真实拖拽正常结束、垂直移动仍忽略。
- `make release` 通过，已生成 `dist/mouse5-workspace-gesture-0.1.11.shell-extension.zip` 和 `dist/mouse5-workspace-gesture-0.1.11.tar.gz`。
- 扩展状态为 `ACTIVE`。
- 磁盘代码 D-Bus `Ping` 版本是 `('11',)`；如果当前 GNOME Shell 运行时仍返回 `('10',)`，说明 Shell 仍在使用旧扩展/schema 缓存，需要注销重登后才会加载状态栏开关。
- 当前会话继续保留用户喜欢的 Custom 手感：`gesture-preset='custom'`、`sensitivity=2.4`、`macos-tracking=true`、`tracking-boost=1.0`、`edge-resistance=0.34`、`edge-max-overshoot=0.16`、`spring-velocity-threshold=0.45`、`allow-long-swipes=false`。
- D-Bus 零位移 smoke test：`BeginSwipe` 返回 `(true,)`，`UpdateSwipe 0.0` 和 `EndSwipe 0.0` 正常返回。
- 用户服务 `mouse5-workspace-gesture.service` 为 `active`。
- 用户服务已从旧的 `default.target.wants` 移到 `graphical-session.target.wants`，当前服务 ExecStart 不带 `--verbose`。
- 性能快照：关闭默认 verbose 前，活跃测试时 daemon RSS 约 `33MB`、CPU 约 `1.1%`；重启为非 verbose 服务后，systemd 显示 `MemoryCurrent≈16MB`、`MemoryPeak≈17.4MB`，空闲后 `ps` 显示 CPU 约 `0.2%`。
- 最近 5 分钟按本扩展关键词过滤 journal，没有 `mouse5-workspace-gesture@codex`、D-Bus API、settings fallback 或 Mouse5 手势相关错误；GNOME Shell 日志中仍有大量 dash-to-dock/blur-my-shell 噪音，与本扩展无关。
- 当前 Fedora 44 测试机器上的 Rapoo 鼠标服务绑定为 `/dev/input/by-id/usb-Rapoo_Rapoo_Gaming_Device_2507-54L-event-mouse`，daemon 实际监听 `/dev/input/event4: Rapoo Rapoo Gaming Device`。
- `/etc/udev/rules.d/70-mouse5-workspace-gesture.rules` 已安装并重新触发 udev；当前会话仍可保留已有 ACL，重插或重新登录后由 `uaccess` 规则接管。
- 安装目录 `/home/zjs/.local/share/gnome-shell/extensions/mouse5-workspace-gesture@codex.local/metadata.json` 已是 `version-name: 0.1.11`；`gnome-extensions info` 可能仍显示旧 metadata 版本，这是 GNOME Shell 运行时缓存，注销重登后会刷新。

## 关键命令

本用户环境要求 shell 命令前缀使用 `rtk`，普通机器上可以去掉此前缀。

安装扩展和 daemon：

```bash
rtk make install-local
rtk make install-udev-rule
rtk make install-daemon-service
```

临时测试仍可使用：

```bash
rtk make grant-device-access
```

检查状态：

```bash
rtk gnome-extensions info mouse5-workspace-gesture@codex.local
rtk systemctl --user status mouse5-workspace-gesture.service --no-pager
rtk ./bin/mouse5-workspace-gesture-daemon --list-devices
```

游戏时临时关闭：

```bash
rtk make pause-daemon
rtk make resume-daemon
rtk ./bin/mouse5-workspace-gesture-game-mode -- <game command>
```

手动给当前鼠标 event 设备授权：

```bash
rtk sudo setfacl -m u:$USER:rw /dev/input/eventX
rtk systemctl --user restart mouse5-workspace-gesture.service
```

打包：

```bash
rtk make release
```

## 已踩过的坑

### 1. GNOME Shell 崩溃原因

一次优化中改过 schema/设置读取路径，后来在热重载过程中出现 JS 与 GSettings schema 不一致。Shell 日志显示：

```text
Settings schema 'org.gnome.shell.extensions.mouse5-workspace-gesture' does not contain a key named 'sensitivity'
GNOME Shell crashed with signal 6
```

根因不是 workspace 动画数学，而是 `settings.get_double('sensitivity')` 在 key 不存在时抛出 Gio/GJS 异常，GNOME Shell 被 abort。现在已通过 `_settingValue()` 防守式读取修复。

以后新增 schema key 时要谨慎：

- 不要在 Shell 运行中随意热替换 schema 和 JS。
- 如果必须改 schema，最好停扩展、停 daemon、安装、注销重登后再启用。
- 任何 settings 读取都要允许 key 缺失并回退默认值。

### 2. 换鼠标后 Mouse5 没反应

本机换鼠标后 `/dev/input/by-id` 不存在，只有 `/dev/input/by-path` 和 `/dev/input/event*`。旧版 daemon 会 fallback 扫 `/dev/input/event*`，但 `make grant-device-access` 只授权 `by-id/*event-mouse`，导致 daemon 能发现设备但打不开，日志反复出现：

```text
permission denied for /dev/input/eventX
```

现在 daemon 和授权脚本共用同一套发现逻辑。如果仍然没反应，先检查：

```bash
rtk ./bin/mouse5-workspace-gesture-daemon --list-devices
rtk getfacl -p /dev/input/eventX
rtk journalctl --user -u mouse5-workspace-gesture.service -n 80 --no-pager
```

### 3. 新鼠标可能按键码不同

默认 evdev code 是 `276`，也就是常见的 `BTN_EXTRA`，对应 X button 9。不同鼠标可能把上侧键报告成别的 code。

如果服务正常但 Mouse5 没日志，使用：

```bash
rtk systemctl --user stop mouse5-workspace-gesture.service
rtk ./bin/mouse5-workspace-gesture-daemon --list-devices
rtk ./bin/mouse5-workspace-gesture-daemon --evdev-code 276 --log-buttons --verbose
```

按一下侧键，看输出里的 `code=`，再用实际 code 重装服务：

```bash
rtk make install-daemon-service EVDEV_CODE=<code>
```

## 当前交互调参

当前 systemd 用户服务命令大致是：

```text
/home/zjs/.local/src/mouse5-workspace-gesture/bin/mouse5-workspace-gesture-daemon --device /dev/input/by-id/usb-Rapoo_Rapoo_Gaming_Device_2507-54L-event-mouse --evdev-code 276 --motion-scale 0.45
```

`MOTION_SCALE=0.45` 是 daemon 层的物理位移缩放，用来降低切换工作区所需的滑动距离。它现在仍建议作为“设备级粗调”，不要拿它替代 Shell 扩展里的手感参数。

默认用户服务不再输出每次按下/释放日志；需要诊断按钮事件时使用 `rtk make run-daemon`，或临时用 `rtk make install-daemon-service SERVICE_VERBOSE=1` 安装 verbose 服务。

优先在扩展偏好页里调这些项：

- `Feel Profile`: 默认 `macOS-like`，如果想更接近 GNOME 原生就选 `GNOME Native`；想更快跨多个工作区就试 `Quick`；如果调乱了可以点 `Restore macOS-like defaults`。
- `Sensitivity`: 只改变 Shell 动画收到的横向位移倍率。
- `macOS tracking geometry`: 按 Mac Mouse Fix 的 Spaces 参数放大拖动中的可见桌面位移。GNOME Native 预设会关闭它，macOS-like/Quick/Steady 默认开启。
- `Tracking boost`: 在几何比例之后继续放大跟手距离。默认 `2.4`，如果仍觉得整屏鼠标位移推不满一屏桌面，可在偏好页继续调高到 `3.0` 或 `3.5`。
- `Edge resistance` 和 `Maximum edge overshoot`: 控制边缘阻尼和拉伸范围。
- `Fallback flick threshold`: 只在 GNOME 原生释放投影不可用时使用，数值越低 fallback 越容易按快甩切到相邻工作区。
- `Allow long swipes`: 允许一次拖动跨越多个工作区。

慢速松手的切换目标现在不再单独暴露百分比阈值，而是交给 GNOME `SwipeTracker` 原生投影决定；如果慢拖仍觉得距离偏长，优先调 `Sensitivity`、`macOS tracking geometry` 和 `Tracking boost`。

如果在笔记本上触感不合适，优先调：

```bash
rtk make install-daemon-service MOTION_SCALE=0.35
rtk make install-daemon-service MOTION_SCALE=0.55
```

## 后续建议

短期优先级：

- 在偏好页里快速试完 `macOS-like`、`Quick`、`Steady` 三个预设，记录最接近 macOS Spaces 的组合。
- 在笔记本上重新验证 GNOME Shell 版本和 `/dev/input` 设备发现。
- 如果 Mouse5 不触发，先用 `--log-buttons` 找真实 evdev code，不要先改 Shell 扩展。
- 如果继续微调 macOS Spaces 手感，优先调偏好页里的 edge 参数，不要先改 daemon 位移。

中期改进：

- 做一轮真实鼠标录屏对比：macOS Spaces、GNOME 触摸板三指滑动、Mouse5 当前实现，然后按释放时长和边缘回弹幅度继续微调默认 `macOS-like` 预设。
- 如果要新增设置项，继续保持 `_settingValue()` 防守式读取，避免再次出现 schema/JS 热更新错配。
- 下一次正式发布可以基于 `0.1.11`，内容是状态栏开关/游戏临时禁用、偏好页手感调参、macOS tracking geometry、Tracking boost、慢速滑动距离、预设、API fallback、release 文档、macOS-like 默认动画、Overview 点按退回桌面的稳定性修复、边缘限定的柔和回弹，以及偏好页分组/恢复默认值。
