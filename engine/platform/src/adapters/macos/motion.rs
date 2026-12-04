/// Read the current system policy so an in-progress native transition can settle immediately.
pub fn prefers_reduced_motion() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}
