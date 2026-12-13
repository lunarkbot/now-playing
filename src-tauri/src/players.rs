//! Finds the players on this PC for the Sources list, whether or not the bot is set up.

use std::collections::HashSet;
use std::time::Duration;

use tauri::async_runtime;
use tokio::time::MissedTickBehavior;

use crate::apps;
use crate::media::smtc::Smtc;
use crate::media::{AllowList, is_browser};
use crate::settings::{KnownPlayer, SettingsStore};

/// How often the media sessions are listed.
const DISCOVERY_INTERVAL: Duration = Duration::from_secs(2);

/// Adds to the settings each player whose media session appears, browsers left out. Spotify
/// is allowed as it is added. A player is added when its session appears, not for as long as
/// it lasts: one the user removes comes back only once its session closes and opens again.
pub fn discover(store: SettingsStore) {
    async_runtime::spawn(async move {
        let smtc = match Smtc::connect().await {
            Ok(smtc) => smtc,
            Err(error) => {
                eprintln!("players will not be listed: {error}");
                return;
            }
        };
        let mut present = HashSet::new();
        let mut tick = tokio::time::interval(DISCOVERY_INTERVAL);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let app_ids = match smtc.app_ids() {
                Ok(app_ids) => app_ids,
                Err(error) => {
                    eprintln!("{error}");
                    continue;
                }
            };
            let settings = store.current();
            let found: Vec<String> = appeared(&mut present, app_ids)
                .into_iter()
                .filter(|app_id| {
                    !app_id.trim().is_empty() && !is_browser(app_id) && !settings.knows(app_id)
                })
                .collect();
            if found.is_empty() {
                continue;
            }
            let store = store.clone();
            // Names come from Windows and the write flushes to disk: off the runtime's workers.
            let added = async_runtime::spawn_blocking(move || {
                let first_allowed = AllowList::default();
                store.add_players(
                    found
                        .into_iter()
                        .map(|app_id| KnownPlayer {
                            name: apps::display_name(&app_id),
                            allowed: first_allowed.permits(&app_id),
                            app_id,
                        })
                        .collect(),
                )
            })
            .await;
            match added {
                Ok(Ok(_)) => {}
                Ok(Err(error)) => eprintln!("could not list the new players: {error}"),
                Err(error) => eprintln!("could not list the new players: {error}"),
            }
        }
    });
}

/// The ids in `now` that were not in `before`, compared ignoring case as Windows does;
/// `before` becomes `now`.
fn appeared(before: &mut HashSet<String>, now: Vec<String>) -> Vec<String> {
    let current: HashSet<String> = now.iter().map(|id| id.to_ascii_lowercase()).collect();
    let fresh = now
        .into_iter()
        .filter(|id| !before.contains(&id.to_ascii_lowercase()))
        .collect();
    *before = current;
    fresh
}

//region Unit Tests
#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|&id| id.to_owned()).collect()
    }

    #[test]
    fn every_session_is_new_at_first() {
        let mut present = HashSet::new();
        assert_eq!(
            appeared(&mut present, ids(&["Spotify.exe", "vlc.exe"])),
            ids(&["Spotify.exe", "vlc.exe"])
        );
    }

    #[test]
    fn a_session_that_lasts_does_not_appear_again() {
        let mut present = HashSet::new();
        appeared(&mut present, ids(&["Spotify.exe"]));
        assert!(appeared(&mut present, ids(&["SPOTIFY.EXE"])).is_empty());
    }

    #[test]
    fn a_session_that_closes_and_opens_appears_again() {
        let mut present = HashSet::new();
        appeared(&mut present, ids(&["Spotify.exe"]));
        appeared(&mut present, Vec::new());
        assert_eq!(
            appeared(&mut present, ids(&["Spotify.exe"])),
            ids(&["Spotify.exe"])
        );
    }
}
//endregion
