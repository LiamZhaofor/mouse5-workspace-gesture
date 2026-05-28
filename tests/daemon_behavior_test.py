import importlib.machinery
import importlib.util
from pathlib import Path
from types import SimpleNamespace
import unittest


ROOT = Path(__file__).resolve().parents[1]
DAEMON_PATH = ROOT / "bin" / "mouse5-workspace-gesture-daemon"

loader = importlib.machinery.SourceFileLoader(
    "mouse5_workspace_gesture_daemon",
    str(DAEMON_PATH))
spec = importlib.util.spec_from_loader(loader.name, loader)
daemon = importlib.util.module_from_spec(spec)
spec.loader.exec_module(daemon)


class FakeBridge:
    def __init__(self, begin_result=True):
        self.begin_result = begin_result
        self.begin_calls = 0
        self.update_calls = []
        self.cancel_calls = 0
        self.end_calls = []
        self.open_calls = 0

    def begin_swipe(self):
        self.begin_calls += 1
        return self.begin_result

    def update_swipe(self, pointer_dx):
        self.update_calls.append(pointer_dx)

    def cancel_swipe(self):
        self.cancel_calls += 1

    def end_swipe(self, swipe_velocity):
        self.end_calls.append(swipe_velocity)

    def open_overview(self):
        self.open_calls += 1


def make_daemon(*, pressed_in_overview=False, begin_result=True):
    instance = daemon.Mouse5Daemon.__new__(daemon.Mouse5Daemon)
    instance.args = SimpleNamespace(
        motion_scale=1.0,
        threshold=16.0,
        velocity_window=150.0,
        click_release_threshold=12.0,
        click_opens_overview=True,
        verbose=False,
    )
    instance.bridge = FakeBridge(begin_result)
    instance.dragging = False
    instance.ignored_until_release = False
    instance.pressed_in_overview = pressed_in_overview
    instance.swipe_unavailable_until_release = False
    instance.total_dx = 0.0
    instance.total_dy = 0.0
    instance.pending_dx = 20.0
    instance.pending_dy = 0.0
    instance.swipe_offset = 0.0
    instance.samples = []
    return instance


def make_dragging_daemon(*, swipe_offset):
    instance = make_daemon()
    instance.pressed = True
    instance.dragging = True
    instance.active_device = None
    instance.swipe_offset = swipe_offset
    instance.samples = [(0.0, 0.0), (100.0, swipe_offset)]
    return instance


class DaemonBehaviorTest(unittest.TestCase):
    def test_overview_press_motion_stays_clickable(self):
        instance = make_daemon(pressed_in_overview=True)

        instance._flush_motion()

        self.assertFalse(instance.dragging)
        self.assertFalse(instance.ignored_until_release)
        self.assertEqual(instance.bridge.begin_calls, 0)

    def test_failed_swipe_begin_stays_clickable(self):
        instance = make_daemon(pressed_in_overview=False, begin_result=False)

        instance._flush_motion()

        self.assertFalse(instance.dragging)
        self.assertFalse(instance.ignored_until_release)
        self.assertTrue(instance.swipe_unavailable_until_release)
        self.assertEqual(instance.bridge.begin_calls, 1)

    def test_vertical_motion_still_ignores_release(self):
        instance = make_daemon()
        instance.pending_dx = 0.0
        instance.pending_dy = 20.0

        instance._flush_motion()

        self.assertFalse(instance.dragging)
        self.assertTrue(instance.ignored_until_release)
        self.assertEqual(instance.bridge.begin_calls, 0)

    def test_drag_with_no_committed_motion_falls_back_to_click(self):
        instance = make_dragging_daemon(swipe_offset=0.0)

        instance._release()

        self.assertEqual(instance.bridge.cancel_calls, 1)
        self.assertEqual(instance.bridge.open_calls, 1)
        self.assertEqual(instance.bridge.end_calls, [])

    def test_drag_with_committed_motion_ends_swipe(self):
        instance = make_dragging_daemon(swipe_offset=12.0)

        instance._release()

        self.assertEqual(instance.bridge.cancel_calls, 0)
        self.assertEqual(instance.bridge.open_calls, 0)
        self.assertEqual(len(instance.bridge.end_calls), 1)


if __name__ == "__main__":
    unittest.main()
