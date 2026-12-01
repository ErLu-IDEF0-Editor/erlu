use eframe::egui::{Context, Theme};
use std::{process::Command, sync::mpsc, time::Duration};

pub(super) struct SystemTheme {
    updates: mpsc::Receiver<Option<Theme>>,
    current: Option<Theme>,
    _stop: mpsc::Sender<()>,
}

impl SystemTheme {
    pub(super) fn watch(ctx: Context) -> Self {
        let (updates, receiver) = mpsc::channel();
        let (stop, lifetime) = mpsc::channel();
        std::thread::spawn(move || {
            if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
                return;
            }
            let mut previous = None;
            loop {
                let command = Command::new("dbus-send")
                    .args([
                        "--session",
                        "--print-reply=literal",
                        "--reply-timeout=1000",
                        "--dest=org.freedesktop.portal.Desktop",
                        "/org/freedesktop/portal/desktop",
                        "org.freedesktop.portal.Settings.Read",
                        "string:org.freedesktop.appearance",
                        "string:color-scheme",
                    ])
                    .output();
                let theme = match command {
                    Ok(reply) if reply.status.success() => portal_theme(&reply.stdout),
                    Ok(_) => None,
                    Err(_) => break,
                };
                if theme != previous {
                    if updates.send(theme).is_err() {
                        break;
                    }
                    previous = theme;
                    ctx.request_repaint();
                }
                if lifetime.recv_timeout(Duration::from_secs(2))
                    != Err(mpsc::RecvTimeoutError::Timeout)
                {
                    break;
                }
            }
        });
        Self {
            updates: receiver,
            current: None,
            _stop: stop,
        }
    }

    pub(super) fn current(&mut self) -> Option<Theme> {
        if let Some(theme) = self.updates.try_iter().last() {
            self.current = theme;
        }
        self.current
    }
}

fn portal_theme(reply: &[u8]) -> Option<Theme> {
    let mut fields = std::str::from_utf8(reply).ok()?.split_whitespace();
    if fields.next()? != "variant" || fields.next()? != "variant" || fields.next()? != "uint32" {
        return None;
    }
    match fields.next()? {
        "1" => Some(Theme::Dark),
        "2" => Some(Theme::Light),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_preferences_and_leaves_no_preference_unspecified() {
        assert_eq!(
            portal_theme(b"  variant variant uint32 1\n"),
            Some(Theme::Dark)
        );
        assert_eq!(
            portal_theme(b"  variant variant uint32 2\n"),
            Some(Theme::Light)
        );
        assert_eq!(portal_theme(b"  variant variant uint32 0\n"), None);
        assert_eq!(portal_theme(b"  variant variant string 1\n"), None);
    }
}
