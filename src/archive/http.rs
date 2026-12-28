//! Shared transport limits and sanitized errors; redirects stay provider-specific.
use super::Server;
use crate::Result;
use reqwest::{
    StatusCode, Url,
    blocking::{Client, Response},
    redirect::Policy,
};
use std::{io::Read, time::Duration};

/// Failures that change what a sync does next, beyond showing the message.
#[derive(Debug)]
pub(super) enum Failure {
    SignInRequired(&'static str),
    /// The server asked for fewer requests, so more downloads would only add load.
    Overloaded(String),
}
impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SignInRequired(message) => f.write_str(message),
            Self::Overloaded(message) => f.write_str(message),
        }
    }
}
impl std::error::Error for Failure {}
#[derive(Clone)]
pub(super) struct Http {
    client: Client,
    server: Server,
}
impl Http {
    pub fn new(server: Server) -> Result<Self> {
        Ok(Self {
            client: Client::builder()
                .timeout(Duration::from_secs(20))
                .connect_timeout(Duration::from_secs(10))
                .redirect(Policy::none())
                .referer(false)
                .cookie_store(server == Server::Pandanet)
                .user_agent("Katastro/0.1 (personal game archive sync)")
                .build()?,
            server,
        })
    }
    pub fn send(&self, url: Url, form: Option<&[(&str, &str)]>) -> Result<Response> {
        let request = match form {
            Some(fields) => self.client.post(url).form(fields),
            None => self.client.get(url),
        };
        request.send().map_err(|error| {
            // reqwest errors can expose session-bearing URLs. Never surface them.
            if self.server == Server::Pandanet && error.is_timeout() {
                "Pandanet request timed out; sync will retry".into()
            } else {
                format!(
                    "Could not connect to {}; sync will retry",
                    self.server.label()
                )
                .into()
            }
        })
    }
    pub fn read(&self, response: Response) -> Result<Vec<u8>> {
        let server = self.server.label();
        let status = response.status();
        if !status.is_success() {
            let message = format!(
                "{server} returned HTTP {}; sync will retry",
                status.as_u16()
            );
            return Err(match status {
                StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => {
                    Failure::Overloaded(message).into()
                }
                _ => message.into(),
            });
        }
        const LIMIT: u64 = 16 * 1024 * 1024;
        let mut bytes = Vec::new();
        response
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| format!("Could not read {server} response"))?;
        if bytes.len() as u64 > LIMIT {
            return Err(format!("{server} response exceeds the download limit").into());
        }
        Ok(bytes)
    }
}
