//! Launch at login with `SMAppService.mainAppService` (macOS 13+; needs the app bundle).
use objc2_service_management::{SMAppService, SMAppServiceStatus};

pub fn enabled() -> bool {
    unsafe { SMAppService::mainAppService().status() == SMAppServiceStatus::Enabled }
}

pub fn set_enabled(enabled: bool) -> featherclip_core::history::Result<()> {
    let service = unsafe { SMAppService::mainAppService() };
    let result = unsafe {
        if enabled { service.registerAndReturnError() } else { service.unregisterAndReturnError() }
    };
    result.map_err(|error| error.localizedDescription().to_string().into())
}
