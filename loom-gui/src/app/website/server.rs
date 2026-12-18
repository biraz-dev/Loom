//! Linux hands the connection to Files. Loom never requests a password,
//! stores a destination in the design or sends pictures to a host.
use super::{label, note};
use crate::widgets::segmented;
use eframe::egui::{TextEdit, Ui};
use std::{net::Ipv6Addr, process::Command};

#[derive(Default)]
pub(super) struct Server {
    protocol: usize,
    host: String,
    problem: String,
}

impl Server {
    fn address(&self) -> Option<String> {
        let authority = self.host.trim();
        let (host, port) = if authority.starts_with('[') {
            let (v6, rest) = authority.strip_prefix('[')?.split_once(']')?;
            v6.parse::<Ipv6Addr>().ok()?;
            (
                &authority[..v6.len() + 2],
                if rest.is_empty() {
                    None
                } else {
                    Some(rest.strip_prefix(':')?)
                },
            )
        } else {
            let (host, port) = authority
                .split_once(':')
                .map_or((authority, None), |(h, p)| (h, Some(p)));
            if host.len() > 253
                || !host.split('.').all(|part| {
                    (1..=63).contains(&part.len())
                        && !part.starts_with('-')
                        && !part.ends_with('-')
                        && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                })
            {
                return None;
            }
            (host, port)
        };
        let port = match port {
            None => String::new(),
            Some(p) if p.bytes().all(|b| b.is_ascii_digit()) => {
                let number = p.parse::<std::num::NonZeroU16>().ok()?;
                format!(":{number}")
            }
            _ => return None,
        };
        let scheme = if self.protocol == 0 { "sftp" } else { "ftps" };
        Some(format!("{scheme}://{host}{port}/"))
    }

    pub(super) fn show(&mut self, ui: &mut Ui) {
        ui.collapsing("Connect to server", |ui| {
            if segmented(ui, &["SFTP", "FTPS"], &mut self.protocol, 34.) {
                self.problem.clear();
            }
            label(ui, "Host and optional port");
            if ui.add(TextEdit::singleline(&mut self.host).hint_text("files.example.com")
                .desired_width(f32::INFINITY)).changed() {
                self.problem.clear();
            }
            let address = self.address();
            if !self.host.is_empty() && address.is_none() {
                note(ui, "Enter just the host, for example files.example.com or files.example.com:2222.");
            }
            note(ui, "Sign in through Files. Drag the contents of your website folder to the site’s web root.");
            if ui.add_enabled(address.is_some(), eframe::egui::Button::new("Open in Files")).clicked()
                && let Some(uri) = address {
                let opened = Command::new("nautilus").args(["--new-window", &uri]).spawn()
                    .or_else(|_| Command::new("gio").args(["open", &uri]).spawn());
                match opened {
                    Ok(mut child) => {
                        self.problem.clear();
                        std::thread::spawn(move || { let _ = child.wait(); });
                    }
                    Err(_) => self.problem = "Couldn’t start Files. Open your file transfer app to connect.".into(),
                }
            }
            if !self.problem.is_empty() { note(ui,&self.problem); }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_opens_only_a_host_and_optional_port_in_the_chosen_protocol() {
        let mut target = Server {
            host: "files.example.com:2222".into(),
            ..Default::default()
        };
        assert_eq!(
            target.address().as_deref(),
            Some("sftp://files.example.com:2222/")
        );
        target.host = "[::1]".into();
        target.protocol = 1;
        assert_eq!(target.address().as_deref(), Some("ftps://[::1]/"));
        for entry in [
            "",
            "ftp://example.com",
            "name:pw@host",
            "host/path",
            "host:0",
            "host:65536",
            "host\\share",
            "foo?bar",
            "--other",
            "foo\nbar",
            "host; echo",
            "[::1]:-1",
        ] {
            target.host = entry.to_owned();
            assert_eq!(target.address(), None, "{entry}");
        }
    }
}
