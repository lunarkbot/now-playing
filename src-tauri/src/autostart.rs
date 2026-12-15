//! "Start with Windows": the package's startup task, which only an app installed as a package
//! has. The `Run` registry key would not do: a package's registry writes are virtualized.

use serde::{Serialize, Serializer};

/// The startup task's id in `msix/AppxManifest.xml`.
#[cfg(windows)]
const TASK_ID: &str = "NowPlayingStatus";

/// Whether Windows starts the app when the user signs in, and who may change that.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Autostart {
    /// Not running from a package, so there is no startup task.
    Unavailable,
    Off,
    On,
    /// Turned off in Task Manager or Windows Settings: only the user turns it on again there.
    OffByUser,
    /// Kept off by an administrator's policy.
    OffByPolicy,
    /// Kept on by an administrator's policy.
    OnByPolicy,
}

/// Windows could not read or change the startup task.
#[derive(Debug, thiserror::Error)]
pub enum AutostartError {
    #[cfg(windows)]
    #[error("Windows could not read or change the startup task: {0}")]
    Windows(#[from] windows::core::Error),
}

impl Serialize for AutostartError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

#[cfg(windows)]
mod task {
    use windows::ApplicationModel::{Package, StartupTask, StartupTaskState};
    use windows::core::HSTRING;

    use super::{Autostart, AutostartError, TASK_ID};

    impl Autostart {
        pub(super) fn of(state: StartupTaskState) -> Self {
            match state {
                StartupTaskState::Enabled => Self::On,
                StartupTaskState::DisabledByUser => Self::OffByUser,
                StartupTaskState::DisabledByPolicy => Self::OffByPolicy,
                StartupTaskState::EnabledByPolicy => Self::OnByPolicy,
                // `Disabled`, and any state a later Windows adds: the app may ask to turn it on.
                _ => Self::Off,
            }
        }
    }

    /// The app's startup task; `None` without package identity, where there is none.
    async fn task() -> Result<Option<StartupTask>, AutostartError> {
        if Package::Current().is_err() {
            return Ok(None);
        }
        Ok(Some(StartupTask::GetAsync(&HSTRING::from(TASK_ID))?.await?))
    }

    /// Whether Windows starts the app at sign-in.
    ///
    /// # Errors
    ///
    /// [`AutostartError::Windows`] if the startup task cannot be read.
    pub async fn current() -> Result<Autostart, AutostartError> {
        Ok(match task().await? {
            Some(task) => Autostart::of(task.State()?),
            None => Autostart::Unavailable,
        })
    }

    /// Asks Windows to start the app at sign-in, or not; returns the state Windows kept,
    /// which a user's or a policy's choice may override.
    ///
    /// # Errors
    ///
    /// [`AutostartError::Windows`] if the startup task cannot be read or changed.
    pub async fn set(on: bool) -> Result<Autostart, AutostartError> {
        let Some(task) = task().await? else {
            return Ok(Autostart::Unavailable);
        };
        if on {
            return Ok(Autostart::of(task.RequestEnableAsync()?.await?));
        }
        if task.State()? == StartupTaskState::Enabled {
            task.Disable()?;
        }
        Ok(Autostart::of(task.State()?))
    }
}

#[cfg(windows)]
pub use task::{current, set};

//region Unit Tests
#[cfg(test)]
mod tests {
    #[cfg(windows)]
    #[test]
    fn only_a_plain_off_can_be_turned_on_by_the_app() {
        use windows::ApplicationModel::StartupTaskState;

        use super::Autostart;

        let cases = [
            (StartupTaskState::Disabled, Autostart::Off),
            (StartupTaskState::Enabled, Autostart::On),
            (StartupTaskState::DisabledByUser, Autostart::OffByUser),
            (StartupTaskState::DisabledByPolicy, Autostart::OffByPolicy),
            (StartupTaskState::EnabledByPolicy, Autostart::OnByPolicy),
        ];
        for (state, expected) in cases {
            assert_eq!(Autostart::of(state), expected, "{state:?}");
        }
    }

    // Tests never run from a package: this is the dev build's and the NSIS install's case.
    #[cfg(windows)]
    #[tokio::test]
    #[expect(
        clippy::disallowed_methods,
        reason = "the runtime `tokio::test` builds fails loudly"
    )]
    async fn outside_a_package_there_is_no_startup_task() {
        use super::{Autostart, current, set};

        assert!(matches!(current().await, Ok(Autostart::Unavailable)));
        assert!(matches!(set(true).await, Ok(Autostart::Unavailable)));
    }

    #[test]
    fn serializes_in_the_shape_the_window_reads() {
        let json = serde_json::to_string(&super::Autostart::OffByUser);
        assert!(matches!(json.as_deref(), Ok("\"offByUser\"")), "{json:?}");
    }
}
//endregion
