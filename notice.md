# Mouse5 Workspace Gesture 开发交接说明

更新日期：2026-05-28

## 项目目标

这个仓库实现的是 GNOME Shell 50 上的 Mouse5 工作区手势，参考 Mac Mouse Fix 的交互思路，但没有复制其 macOS 代码。

目标行为：

- 点按 Mouse5：切换 GNOME Overview 的显示/隐藏。
- 按住 Mouse5 左右拖动：以跟手动画切换虚拟桌面。
- 松开 Mouse5：根据当前位置和速度吸附到目标工作区。

当前目标环境是 Ubuntu 26.04、Wayland、GNOME Shell 50.1。

## 当前架构

Wayland 下普通进程不能可靠地全局捕获鼠标侧键，也不能直接驱动 GNOME Shell 工作区动画，所以项目拆成两部分：

- GNOME Shell 扩展：`mouse5-workspace-gesture@codex.local/`
- evdev helper daemon：`bin/mouse5-workspace-gesture-daemon`

daemon 负责从 `/dev/input/event*` 读取 Mouse5 和原始相对位移，避免鼠标到屏幕边缘后指针不动、手势也不动的问题。扩展通过 session D-Bus 接收 daemon 的命令，然后调用 GNOME Shell 内部的 workspace animation API。

当前扩展 D-Bus API 版本是 `4`，验证命令：

```bash
gdbus call --session \
  --dest local.codex.Mouse5WorkspaceGesture \
  --object-path /local/codex/Mouse5WorkspaceGesture \
  --method local.codex.Mouse5WorkspaceGesture.Ping
```

期望输出：

```text
('4',)
```

## 当前代码状态

当前版本仍标记为 `0.1.0`，但在 `v0.1.0` 之后追加了稳定性修复：

- daemon 设备发现不再只依赖 `/dev/input/by-id/*event-mouse`。
- 新增 `/dev/input/by-path/*event-mouse` 和带相对 X/Y 轴的 `/dev/input/event*` fallback。
- `make grant-device-access` 现在复用 daemon 的设备发现结果授权，避免换鼠标后授权脚本和 daemon 扫描范围不一致。
- `make test` 增加 Python daemon 语法检查。
- Shell 扩展读取 GSettings 时会先检查 key 是否存在，缺失或 schema 错配时回退默认值，避免 GNOME Shell 被 Gio/GJS 异常拖崩。

最近本机验证状态：

- `make test` 通过。
- `node --check mouse5-workspace-gesture@codex.local/extension.js` 通过。
- 扩展状态为 `ACTIVE`。
- D-Bus `Ping` 返回 `('4',)`。
- 用户服务 `mouse5-workspace-gesture.service` 为 `active`。
- 当前测试机器上的新鼠标设备被识别为 `/dev/input/event3: Mouse passthrough`。

## 关键命令

本用户环境要求 shell 命令前缀使用 `rtk`，普通机器上可以去掉此前缀。

安装扩展和 daemon：

```bash
rtk make install-local
rtk make grant-device-access
rtk make install-daemon-service
```

检查状态：

```bash
rtk gnome-extensions info mouse5-workspace-gesture@codex.local
rtk systemctl --user status mouse5-workspace-gesture.service --no-pager
rtk ./bin/mouse5-workspace-gesture-daemon --list-devices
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
/home/zjs/文档/codex/bin/mouse5-workspace-gesture-daemon --evdev-code 276 --motion-scale 0.45 --verbose
```

`MOTION_SCALE=0.45` 是为了降低切换工作区所需的物理滑动距离。之前默认值太费劲。

如果在笔记本上触感不合适，优先调：

```bash
rtk make install-daemon-service MOTION_SCALE=0.35
rtk make install-daemon-service MOTION_SCALE=0.55
```

## 后续建议

短期优先级：

- 在笔记本上重新验证 GNOME Shell 版本和 `/dev/input` 设备发现。
- 如果 Mouse5 不触发，先用 `--log-buttons` 找真实 evdev code，不要先改 Shell 扩展。
- 如果要继续做“弹性动画”，优先研究 GNOME Shell 的 workspace animation easing，而不是硬改 daemon 位移。

中期改进：

- 做一个更稳的持久权限方案，例如 udev rule 或 input 组策略，避免每次重插鼠标后重新 `setfacl`。
- 如果要新增设置项，考虑版本化迁移策略，避免再次出现 schema/JS 热更新错配。
- 下一次正式发布可以考虑 bump 到 `0.1.1`，内容是设备发现和 schema 防崩修复。
