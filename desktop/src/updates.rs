use crate::{dialog_kit as kit, App};
use eframe::egui;
use openxer_chat::{http, CancelToken};
use std::{sync::mpsc, time::Duration};

const AUTO: &str = "check_updates_startup";
const LAST: &str = "last_update_check";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const API: &str = "https://api.github.com/repos/OpenXER/openxer/releases/latest";
const RELEASES: &str = "https://github.com/OpenXER/openxer/releases";

struct Release {
    version: String,
    notes: String,
}

#[derive(Default)]
pub(super) struct State {
    open: bool,
    notify: bool,
    auto: bool,
    pending: Option<mpsc::Receiver<Result<Option<Release>, ()>>>,
    release: Option<Release>,
    failed: bool,
}

fn version(s: &str) -> Option<[u32; 3]> {
    let mut result = [0; 3];
    let mut parts = s.split('.');
    for value in &mut result {
        let part = parts.next()?;
        *value = part.parse().ok()?;
        if value.to_string() != part {
            return None;
        }
    }
    parts.next().is_none().then_some(result)
}

fn parse(bytes: &[u8], current: &str) -> Result<Option<Release>, ()> {
    let data: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| ())?;
    if data["draft"] != false || data["prerelease"] != false {
        return Err(());
    }
    let tag = data["tag_name"]
        .as_str()
        .and_then(|s| s.strip_prefix('v'))
        .ok_or(())?;
    if version(tag).ok_or(())? <= version(current).ok_or(())? {
        return Ok(None);
    }
    Ok(Some(Release {
        version: tag.to_owned(),
        notes: data["body"]
            .as_str()
            .unwrap_or("See GitHub for release notes.")
            .chars()
            .take(5000)
            .collect(),
    }))
}

fn fetch() -> Result<Option<Release>, ()> {
    let url = http::Url::parse(API).map_err(|_| ())?;
    let cfg = http::HttpConfig {
        connect_timeout: Duration::from_secs(6),
        read_timeout: Duration::from_secs(10),
    };
    let response = http::send(
        "GET",
        &url,
        &[("Accept", "application/vnd.github+json")],
        b"",
        &cfg,
        &CancelToken::new(),
    )
    .map_err(|_| ())?;
    if response.status != 200 {
        return Err(());
    }
    parse(&response.read_all(1024 * 1024).map_err(|_| ())?, CURRENT)
}

fn due(now: i64, last: i64) -> bool {
    last > now || now.saturating_sub(last) >= 86400
}

impl App {
    pub(super) fn startup_update_check(&mut self, ctx: &egui::Context) {
        self.updates.auto = self.store.preference(AUTO).ok().flatten().as_deref() == Some("1");
        if self.updates.auto {
            let last = self
                .store
                .preference(LAST)
                .ok()
                .flatten()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            if due(chrono::Utc::now().timestamp(), last) {
                self.check_updates(ctx, false);
            }
        }
    }

    pub(super) fn check_updates(&mut self, ctx: &egui::Context, manual: bool) {
        let state = &mut self.updates;
        state.open |= manual;
        state.notify = !manual;
        if state.pending.is_some() {
            return;
        }
        state.release = None;
        state.failed = false;
        if self
            .store
            .set_preference(LAST, &chrono::Utc::now().timestamp().to_string())
            .is_err()
            && !manual
        {
            return;
        }
        let (tx, rx) = mpsc::channel();
        state.pending = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            #[cfg(not(test))]
            let result = fetch();
            #[cfg(test)]
            let result = Ok(None);
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    pub(super) fn updates_dialog(&mut self, ctx: &egui::Context) {
        let state = &mut self.updates;
        if let Some(rx) = &state.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                response => {
                    let background = state.notify && state.auto;
                    state.pending = None;
                    match response {
                        Ok(Ok(release)) => {
                            state.open |= background && release.is_some();
                            state.release = release;
                        }
                        _ => state.failed = true,
                    }
                }
            }
        }
        if !state.open {
            return;
        }
        let old = state.auto;
        let status = if state.pending.is_some() {
            "Checking GitHub for updates...".into()
        } else if state.failed {
            "Could not check GitHub. You can still use OpenXER offline.".into()
        } else if let Some(release) = &state.release {
            format!("OpenXER {} is available", release.version)
        } else {
            "You have the latest version of OpenXER.".into()
        };
        let (clicks, closed, actions) = kit::modal(
            ctx,
            "updates",
            "OpenXER Updates",
            egui::vec2(500., 290.),
            |c| {
                c.bold(16., 12., 20., &status);
                c.label(
                    16.,
                    36.,
                    18.,
                    &format!("Installed version: {CURRENT}"),
                    true,
                );
                if let Some(release) = &mut state.release {
                    kit::text_area_with(
                        c,
                        "release_notes",
                        (16., 62., 468., 98.),
                        &mut release.notes,
                        kit::dialog_font(),
                        egui::Color32::BLACK,
                        kit::TextArea {
                            enabled: false,
                            scroll: true,
                            ..Default::default()
                        },
                    );
                } else {
                    c.label(
                        16.,
                        72.,
                        18.,
                        "Updates are available from the official OpenXER releases on GitHub.",
                        true,
                    );
                    c.label(
                        16.,
                        98.,
                        18.,
                        "Save your work and close OpenXER before running the installer.",
                        true,
                    );
                }
                c.checkbox(
                    "updates_auto",
                    16.,
                    174.,
                    468.,
                    20.,
                    "Check GitHub at startup, at most once a day",
                    &mut state.auto,
                    true,
                );
                c.label(
                    16.,
                    199.,
                    18.,
                    "No schedule data is sent. Downloads open in your browser.",
                    true,
                );
                let retry = c.button(
                    "updates_retry",
                    16.,
                    247.,
                    kit::BUTTON.x,
                    kit::BUTTON.y,
                    "Check Again",
                    false,
                    state.pending.is_none(),
                );
                let browse = c.button(
                    "updates_browse",
                    196.,
                    247.,
                    172.,
                    kit::BUTTON.y,
                    "GitHub Downloads...",
                    false,
                    true,
                );
                let close = c.button(
                    "updates_close",
                    376.,
                    247.,
                    kit::BUTTON.x,
                    kit::BUTTON.y,
                    if state.release.is_some() {
                        "Remind Me Later"
                    } else {
                        "Close"
                    },
                    true,
                    true,
                );
                (retry, browse, close)
            },
        );
        if state.auto != old {
            if let Err(e) = self
                .store
                .set_preference(AUTO, if state.auto { "1" } else { "0" })
            {
                state.auto = old;
                self.error = Some(e);
            }
        }
        if closed || clicks.2 {
            state.open = false;
        }
        if clicks.1 {
            let url = state.release.as_ref().map_or_else(
                || format!("{RELEASES}/latest"),
                |r| format!("{RELEASES}/tag/v{}", r.version),
            );
            if let Err(e) = crate::util::open_in_default_app(std::path::Path::new(&url)) {
                self.error = Some(e);
            }
        }
        self.record_dialog_actions(actions);
        if clicks.0 {
            self.check_updates(ctx, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_versions_only_and_no_downgrades() {
        let check = |tag: &str| {
            parse(
                serde_json::json!({"tag_name":tag,"draft":false,"prerelease":false,"body":"Notes"})
                    .to_string()
                    .as_bytes(),
                "0.2.0",
            )
        };
        assert_eq!(check("v0.10.0").unwrap().unwrap().version, "0.10.0");
        for tag in ["v0.2.0", "v0.1.9"] {
            assert!(check(tag).unwrap().is_none());
        }
        for tag in ["v1.0.0-rc1", "v1.0.0/other", "v1.0", "v+1.0.0", "v01.0.0"] {
            assert!(check(tag).is_err());
        }
        assert!(parse(b"{}", CURRENT).is_err());
        assert!(parse(
            br#"{"tag_name":"v1.0.0","prerelease":true,"draft":false}"#,
            CURRENT
        )
        .is_err());
    }
    #[test]
    fn menu_opens_and_saves_the_opt_in() {
        let mut d = crate::qa_sweep::Driver::new("updates_opt_in", openxer_xer::starter());
        d.frames(3);
        assert!(!d.app.updates.auto);
        d.click("menu_bar_help");
        d.click("menu_updates");
        d.frames(3);
        assert!(d.has("updates_browse"));
        d.click("updates_auto");
        assert_eq!(d.app.store.preference(AUTO).unwrap().as_deref(), Some("1"));
        d.key(egui::Key::Escape);
        d.frames(2);
        assert!(!d.app.updates.open);
        d.app.startup_update_check(&d.ctx);
        assert!(d.app.updates.pending.is_none());
    }

    #[test]
    fn daily_limit() {
        assert!(!due(86500, 101));
        assert!(due(86501, 101));
        assert!(due(100, 101));
    }
    #[test]
    #[ignore = "manual check against the public releases endpoint"]
    fn public_endpoint() {
        assert!(fetch().is_ok());
    }
}
