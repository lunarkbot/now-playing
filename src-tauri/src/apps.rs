//! The players' names as Windows shows them.

use windows::ApplicationModel::AppInfo;
use windows::core::HSTRING;

use crate::snapshot::player_name;

/// The name Windows shows for the app `app_id`. Windows knows packaged apps by their id; a
/// plain program it does not, and gets a name made from the id.
#[must_use]
pub fn display_name(app_id: &str) -> String {
    AppInfo::GetFromAppUserModelId(&HSTRING::from(app_id))
        .and_then(|info| info.DisplayInfo())
        .and_then(|display| display.DisplayName())
        .map(|name| name.to_string_lossy())
        .ok()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| player_name(app_id))
}
