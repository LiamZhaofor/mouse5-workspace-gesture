use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub input: InputConfig,
    #[serde(default)]
    pub gesture: GestureConfig,
    #[serde(default)]
    pub actions: ActionsConfig,
    #[serde(default)]
    pub native_touchpad: NativeTouchpadConfig,
    #[serde(default)]
    pub diagnostics: DiagnosticsConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            input: InputConfig::default(),
            gesture: GestureConfig::default(),
            actions: ActionsConfig::default(),
            native_touchpad: NativeTouchpadConfig::default(),
            diagnostics: DiagnosticsConfig::default(),
        }
    }
}

impl Config {
    pub fn sanitized(mut self) -> Self {
        self.input.drag_threshold = self.input.drag_threshold.clamp(1, 256);
        self.input.click_max_move = self.input.click_max_move.clamp(1, 256);
        self.input.click_max_time_ms = self.input.click_max_time_ms.clamp(1, 5_000);
        self.input.stuck_timeout_ms = self.input.stuck_timeout_ms.clamp(100, 30_000);
        self.gesture.velocity_window_ms = self.gesture.velocity_window_ms.clamp(1, 2_000);
        self.gesture.sensitivity = clamp_f32(self.gesture.sensitivity, 0.1, 10.0);
        self.gesture.tracking_boost = clamp_f32(self.gesture.tracking_boost, 0.0, 10.0);
        self.gesture.slow_swipe_threshold = clamp_f32(self.gesture.slow_swipe_threshold, 0.01, 1.0);
        self.gesture.commit_distance = clamp_f32(self.gesture.commit_distance, 0.05, 1.0);
        self.native_touchpad.raw_to_touch_scale =
            self.native_touchpad.raw_to_touch_scale.clamp(1, 256);
        self.native_touchpad.live_max_delta =
            self.native_touchpad.live_max_delta.clamp(1_000, 20_000);
        self.native_touchpad.max_step_per_frame =
            self.native_touchpad.max_step_per_frame.clamp(32, 14_000);
        self.native_touchpad.frame_interval_ms =
            self.native_touchpad.frame_interval_ms.clamp(1, 33);
        self.native_touchpad.commit_delta = self
            .native_touchpad
            .commit_delta
            .clamp(self.native_touchpad.live_max_delta, 20_000);
        self.native_touchpad.commit_frames = self.native_touchpad.commit_frames.clamp(1, 40);
        if self.actions.preferred_drag_provider == DragProviderKind::Overlay {
            self.actions.preferred_drag_provider = DragProviderKind::NativeTouchpad;
        }
        self.actions
            .fallback_order
            .retain(|provider| *provider != DragProviderKind::Overlay);
        if self.actions.fallback_order.is_empty() {
            self.actions.fallback_order.push(DragProviderKind::Shortcut);
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NativeTouchpadConfig {
    #[serde(default = "default_native_raw_to_touch_scale")]
    pub raw_to_touch_scale: i32,
    #[serde(default = "default_native_live_max_delta")]
    pub live_max_delta: i32,
    #[serde(default = "default_native_max_step_per_frame")]
    pub max_step_per_frame: i32,
    #[serde(default = "default_native_frame_interval_ms")]
    pub frame_interval_ms: u64,
    #[serde(default = "default_native_commit_delta")]
    pub commit_delta: i32,
    #[serde(default = "default_native_commit_frames")]
    pub commit_frames: u32,
}

impl Default for NativeTouchpadConfig {
    fn default() -> Self {
        Self {
            raw_to_touch_scale: default_native_raw_to_touch_scale(),
            live_max_delta: default_native_live_max_delta(),
            max_step_per_frame: default_native_max_step_per_frame(),
            frame_interval_ms: default_native_frame_interval_ms(),
            commit_delta: default_native_commit_delta(),
            commit_frames: default_native_commit_frames(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InputConfig {
    #[serde(default)]
    pub button: MouseButton,
    #[serde(default = "default_drag_threshold")]
    pub drag_threshold: i32,
    #[serde(default = "default_click_max_move")]
    pub click_max_move: i32,
    #[serde(default = "default_click_max_time_ms")]
    pub click_max_time_ms: u64,
    #[serde(default = "default_true")]
    pub vertical_reject: bool,
    #[serde(default = "default_stuck_timeout_ms")]
    pub stuck_timeout_ms: u64,
}

impl Default for InputConfig {
    fn default() -> Self {
        Self {
            button: MouseButton::XButton2,
            drag_threshold: default_drag_threshold(),
            click_max_move: default_click_max_move(),
            click_max_time_ms: default_click_max_time_ms(),
            vertical_reject: true,
            stuck_timeout_ms: default_stuck_timeout_ms(),
        }
    }
}

#[derive(Debug, Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    XButton1,
    XButton2,
}

impl Default for MouseButton {
    fn default() -> Self {
        Self::XButton2
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GestureConfig {
    #[serde(default = "default_sensitivity")]
    pub sensitivity: f32,
    #[serde(default = "default_tracking_boost")]
    pub tracking_boost: f32,
    #[serde(default = "default_slow_swipe_threshold")]
    pub slow_swipe_threshold: f32,
    #[serde(default = "default_velocity_window_ms")]
    pub velocity_window_ms: u64,
    #[serde(default)]
    pub invert_direction: bool,
    #[serde(default)]
    pub allow_long_swipes: bool,
    #[serde(default = "default_commit_distance")]
    pub commit_distance: f32,
}

impl Default for GestureConfig {
    fn default() -> Self {
        Self {
            sensitivity: default_sensitivity(),
            tracking_boost: default_tracking_boost(),
            slow_swipe_threshold: default_slow_swipe_threshold(),
            velocity_window_ms: default_velocity_window_ms(),
            invert_direction: false,
            allow_long_swipes: false,
            commit_distance: default_commit_distance(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionsConfig {
    #[serde(default = "default_click_action")]
    pub click_action: String,
    #[serde(default)]
    pub preferred_drag_provider: DragProviderKind,
    #[serde(default = "default_fallback_order")]
    pub fallback_order: Vec<DragProviderKind>,
}

impl Default for ActionsConfig {
    fn default() -> Self {
        Self {
            click_action: default_click_action(),
            preferred_drag_provider: DragProviderKind::NativeTouchpad,
            fallback_order: default_fallback_order(),
        }
    }
}

#[derive(Debug, Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DragProviderKind {
    NativeTouchpad,
    // Kept for config compatibility. Sanitization maps it back to native touchpad.
    Overlay,
    Shortcut,
}

impl Default for DragProviderKind {
    fn default() -> Self {
        Self::NativeTouchpad
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct DiagnosticsConfig {
    #[serde(default)]
    pub verbose: bool,
    #[serde(default)]
    pub log_buttons: bool,
}

fn clamp_f32(value: f32, min: f32, max: f32) -> f32 {
    if value.is_nan() {
        return min;
    }
    value.clamp(min, max)
}

fn default_drag_threshold() -> i32 {
    16
}

fn default_click_max_move() -> i32 {
    16
}

fn default_click_max_time_ms() -> u64 {
    350
}

fn default_true() -> bool {
    true
}

fn default_stuck_timeout_ms() -> u64 {
    2_500
}

fn default_sensitivity() -> f32 {
    1.0
}

fn default_tracking_boost() -> f32 {
    2.0
}

fn default_slow_swipe_threshold() -> f32 {
    0.30
}

fn default_velocity_window_ms() -> u64 {
    150
}

fn default_commit_distance() -> f32 {
    0.30
}

fn default_click_action() -> String {
    "task_view_toggle".to_owned()
}

fn default_fallback_order() -> Vec<DragProviderKind> {
    vec![DragProviderKind::Shortcut]
}

fn default_native_raw_to_touch_scale() -> i32 {
    20
}

fn default_native_live_max_delta() -> i32 {
    20_000
}

fn default_native_max_step_per_frame() -> i32 {
    620
}

fn default_native_frame_interval_ms() -> u64 {
    8
}

fn default_native_commit_delta() -> i32 {
    13_200
}

fn default_native_commit_frames() -> u32 {
    18
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_drag_provider_is_native_touchpad() {
        assert_eq!(
            Config::default().actions.preferred_drag_provider,
            DragProviderKind::NativeTouchpad
        );
        assert_eq!(
            Config::default().actions.fallback_order,
            vec![DragProviderKind::Shortcut]
        );
    }

    #[test]
    fn sanitized_config_normalizes_legacy_overlay_provider() {
        let mut config = Config::default();
        config.actions.preferred_drag_provider = DragProviderKind::Overlay;
        config.actions.fallback_order = vec![DragProviderKind::Overlay, DragProviderKind::Shortcut];

        let sanitized = config.sanitized();
        assert_eq!(
            sanitized.actions.preferred_drag_provider,
            DragProviderKind::NativeTouchpad
        );
        assert_eq!(
            sanitized.actions.fallback_order,
            vec![DragProviderKind::Shortcut]
        );
    }

    #[test]
    fn native_touchpad_config_is_sanitized() {
        let mut config = Config::default();
        config.native_touchpad.raw_to_touch_scale = 0;
        config.native_touchpad.live_max_delta = 50_000;
        config.native_touchpad.max_step_per_frame = 0;
        config.native_touchpad.frame_interval_ms = 0;
        config.native_touchpad.commit_delta = 10;
        config.native_touchpad.commit_frames = 0;

        let sanitized = config.sanitized();
        assert_eq!(sanitized.native_touchpad.raw_to_touch_scale, 1);
        assert_eq!(sanitized.native_touchpad.live_max_delta, 20_000);
        assert_eq!(sanitized.native_touchpad.max_step_per_frame, 32);
        assert_eq!(sanitized.native_touchpad.frame_interval_ms, 1);
        assert_eq!(sanitized.native_touchpad.commit_delta, 20_000);
        assert_eq!(sanitized.native_touchpad.commit_frames, 1);
    }
}
