//! Whether the system lets this program use the microphone. Only a Mac asks the person, once, when it is first
//! wanted. Windows and Linux say no by not opening it.

use ows_ui::voice::Mute;

/// Waits for what the person answers, where they are asked.
#[cfg(target_os = "macos")]
pub fn microphone() -> Result<(), Mute> {
    use objc2_av_foundation::{AVAuthorizationStatus as Status, AVCaptureDevice, AVMediaTypeAudio};

    // SAFETY: a constant of the system, there since the macOS this client needs.
    let kind = unsafe { AVMediaTypeAudio }.ok_or(Mute::Missing)?;
    // SAFETY: a kind this method knows, any other raises an exception.
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(kind) } {
        Status::Authorized => return Ok(()),
        Status::NotDetermined => {}
        _ => return Err(Mute::Denied),
    }
    let (answer, answered) = std::sync::mpsc::channel();
    let block = block2::RcBlock::new(move |yes: objc2::runtime::Bool| {
        let _ = answer.send(yes.as_bool());
    });
    // SAFETY: the system keeps a copy of the block, which may be called from any thread.
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(kind, &block) };
    match answered.recv() {
        Ok(true) => Ok(()),
        _ => Err(Mute::Denied),
    }
}
#[cfg(not(target_os = "macos"))]
pub fn microphone() -> Result<(), Mute> {
    Ok(())
}
