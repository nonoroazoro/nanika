use objc2_core_foundation::CFString;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> *mut objc2_core_foundation::CFType;
    fn AXUIElementCopyAttributeValue(
        element: *const objc2_core_foundation::CFType,
        attribute: *const CFString,
        value: *mut *mut objc2_core_foundation::CFType
    ) -> i32;
    fn AXUIElementPerformAction(
        element: *const objc2_core_foundation::CFType,
        action: *const CFString
    ) -> i32;
}

/// Query or answer only the exact English quit dialog in this isolated test scenario.
pub(crate) fn quit_notification(action: &str) -> Result<bool, String> {
    if !matches!(action, "query" | "cancel" | "confirm") {
        return Err("Expected query, cancel or confirm".into());
    }
    let applications = objc2_app_kit::NSWorkspace::sharedWorkspace().runningApplications();
    let Some(application) = applications.iter().find(|application| {
        application
            .bundleIdentifier()
            .is_some_and(|identifier| identifier.to_string() == "com.apple.UserNotificationCenter")
    }) else {
        return Ok(false);
    };
    let pid = application.processIdentifier();
    use objc2_core_foundation::{CFArray, CFRetained, CFType};
    let pointer = std::ptr::NonNull::new(unsafe { AXUIElementCreateApplication(pid) })
        .ok_or("Could not query the notification process")?;
    let application = unsafe { CFRetained::from_raw(pointer) };
    let windows =
        _attribute(&application, "AXWindows").ok_or("Notification windows unavailable")?;
    let windows = windows
        .downcast_ref::<CFArray>()
        .ok_or("Invalid notification windows")?;
    // Accessibility window and child arrays contain retained AXUIElement CF objects.
    let windows = unsafe { &*(windows as *const CFArray).cast::<CFArray<CFType>>() };
    for window in windows.iter() {
        let mut nodes = vec![window];
        let mut heading = false;
        let mut cancel = None;
        let mut confirm = None;
        let mut count = 0;
        while let Some(node) = nodes.pop() {
            count += 1;
            if count > 512 {
                return Err("Notification tree exceeded its bound".into());
            }
            let mut texts = Vec::new();
            for key in ["AXTitle", "AXDescription", "AXValue"] {
                if let Some(value) = _attribute(&node, key)
                    && let Some(text) = value.downcast_ref::<CFString>()
                {
                    texts.push(text.to_string());
                }
            }
            heading |= texts
                .iter()
                .any(|text| text == "Quit while tasks are running?");
            if texts.iter().any(|text| text == "Keep running")
                && _attribute(&node, "AXRole")
                    .and_then(|value| value.downcast_ref::<CFString>().map(ToString::to_string))
                    .as_deref()
                    == Some("AXButton")
            {
                cancel = Some(node.clone());
            }
            if texts.iter().any(|text| text == "Stop tasks and quit")
                && _attribute(&node, "AXRole")
                    .and_then(|value| value.downcast_ref::<CFString>().map(ToString::to_string))
                    .as_deref()
                    == Some("AXButton")
            {
                confirm = Some(node.clone());
            }
            if let Some(children) = _attribute(&node, "AXChildren")
                && let Some(children) = children.downcast_ref::<CFArray>()
            {
                let children = unsafe { &*(children as *const CFArray).cast::<CFArray<CFType>>() };
                nodes.extend(children.iter());
            }
        }
        if heading && let (Some(cancel), Some(confirm)) = (cancel, confirm) {
            if action == "query" {
                return Ok(true);
            }
            let button = if action == "cancel" { cancel } else { confirm };
            let result =
                unsafe { AXUIElementPerformAction(&*button, &*CFString::from_str("AXPress")) };
            if result != 0 {
                return Err(format!("Could not answer quit notification: {result}"));
            }
            return Ok(true);
        }
    }
    Ok(false)
}

fn _attribute(
    element: &objc2_core_foundation::CFType,
    name: &str
) -> Option<objc2_core_foundation::CFRetained<objc2_core_foundation::CFType>> {
    let mut value = std::ptr::null_mut();
    let result =
        unsafe { AXUIElementCopyAttributeValue(element, &*CFString::from_str(name), &mut value) };
    if result != 0 {
        return None;
    }
    std::ptr::NonNull::new(value)
        .map(|value| unsafe { objc2_core_foundation::CFRetained::from_raw(value) })
}
