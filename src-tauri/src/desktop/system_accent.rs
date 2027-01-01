#[cfg(target_os = "macos")]
pub(crate) fn system_accent() -> Option<String> {
    use objc2_app_kit::{NSColor, NSColorSpace};
    let color =
        NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    let byte = |component: f64| (component.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some(format!(
        "#{:02x}{:02x}{:02x}",
        byte(color.redComponent()),
        byte(color.greenComponent()),
        byte(color.blueComponent())
    ))
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn system_accent() -> Option<String> {
    None
}
