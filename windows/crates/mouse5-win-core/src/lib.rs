pub mod config;
pub mod gesture;
pub mod native_touchpad;
pub mod provider;

pub use config::{
    ActionsConfig, Config, DiagnosticsConfig, DragProviderKind, GestureConfig, InputConfig,
    MouseButton, NativeTouchpadConfig,
};
pub use gesture::{
    Direction, GestureEvent, GestureOutcome, GestureSample, GestureState, GestureStateMachine,
};
pub use native_touchpad::{
    clamp_touch_coord, contact_frame as native_contact_frame,
    contact_frame_for_direction as native_contact_frame_for_direction,
    contact_frame_with_origin as native_contact_frame_with_origin,
    next_touch_dx as native_next_touch_dx, raw_dx_to_touch_dx as native_raw_dx_to_touch_dx,
    touch_origin_x_for_delta as native_touch_origin_x_for_delta,
    touch_origin_x_for_direction as native_touch_origin_x_for_direction, TOUCH_LOGICAL_MAX,
};
pub use provider::{
    Contact, ContactFrame, DragProvider, DragProviderError, DragProviderHealth, DriverStatus,
    ProviderEvent,
};
