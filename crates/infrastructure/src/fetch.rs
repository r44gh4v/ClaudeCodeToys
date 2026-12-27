//! Fetching a public page with the system's `curl`, which Windows 10 and
//! later, macOS and most Linux systems already have. The app links no
//! network code of its own.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use cct_application::ports::{PortError, PortResult, ProcessRunner, ProcessSpec, ReferenceFetcher};

use crate::probe::host_environment;

const TIMEOUT: Duration = Duration::from_secs(30);

pub struct CurlFetcher {
    runner: Arc<dyn ProcessRunner>,
    /// The protocols `curl` may use, in its `--proto` syntax.
    protocols: &'static str,
}

impl CurlFetcher {
    pub fn new(runner: Arc<dyn ProcessRunner>) -> Self {
        Self { runner, protocols: "=https" }
    }
}

/// On Windows the system's own copy, not whatever a `PATH` names first.
fn program() -> String {
    match std::env::var("SystemRoot") {
        Ok(root) if cfg!(windows) => format!("{root}\\System32\\curl.exe"),
        _ => "curl".to_owned(),
    }
}

#[async_trait]
impl ReferenceFetcher for CurlFetcher {
    async fn fetch(&self, url: &str, max_bytes: usize) -> PortResult<Vec<u8>> {
        let limit = max_bytes.to_string();
        let time = TIMEOUT.as_secs().to_string();
        // `-q` first: a user's `.curlrc` must not add to this. Redirects are
        // not followed, and the status is printed last to be checked.
        let args = [
            "-q",
            "--silent",
            "--show-error",
            "--proto",
            self.protocols,
            "--max-redirs",
            "0",
            "--max-time",
            &time,
            "--max-filesize",
            &limit,
            "--write-out",
            "\n%{http_code}",
            "--url",
            url,
        ];
        let spec = ProcessSpec::new(program(), &args).timeout(TIMEOUT + Duration::from_secs(5));
        let output = self.runner.run(&host_environment(), spec).await.map_err(|error| match error {
            PortError::NotFound(_) => PortError::NotFound("curl, which fetches the pages, is not installed.".to_owned()),
            other => other,
        })?;
        if !output.success() {
            return Err(PortError::Io(output.stderr.trim().to_owned()));
        }
        let (body, status) = output.stdout.rsplit_once('\n').unwrap_or(("", &output.stdout));
        if status.trim() != "200" {
            return Err(PortError::Io(format!("the server answered {}", status.trim())));
        }
        if body.len() > max_bytes {
            return Err(PortError::Io("the answer was larger than expected".to_owned()));
        }
        Ok(body.as_bytes().to_vec())
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;
    use crate::process::SystemRunner;

    /// Answers one request with `response`, then closes.
    fn serve(response: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let url = format!("http://{}/page", listener.local_addr().expect("address"));
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let _ = stream.read(&mut [0; 4096]);
                let _ = stream.write_all(response.as_bytes());
            }
        });
        url
    }

    fn local() -> CurlFetcher {
        CurlFetcher { runner: Arc::new(SystemRunner), protocols: "=http" }
    }

    fn ok(body: &str) -> String {
        format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    #[tokio::test]
    async fn a_page_arrives_as_it_is() {
        let body = local().fetch(&serve(ok("one\ntwo\n")), 1000).await.expect("fetched");
        assert_eq!(body, b"one\ntwo\n");
    }

    #[tokio::test]
    async fn redirects_errors_oversized_answers_and_silence_are_refused() {
        let redirect = "HTTP/1.1 301 Moved\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned();
        assert!(local().fetch(&serve(redirect), 1000).await.is_err());
        let missing = "HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\nConnection: close\r\n\r\nno".to_owned();
        assert!(local().fetch(&serve(missing), 1000).await.is_err());
        assert!(local().fetch(&serve(ok(&"x".repeat(5000))), 1000).await.is_err());
        // Nothing listens on port 1.
        assert!(local().fetch("http://127.0.0.1:1/", 1000).await.is_err());
    }

    #[tokio::test]
    async fn only_secure_addresses_are_fetched_by_default() {
        let url = serve(ok("secret"));
        assert!(CurlFetcher::new(Arc::new(SystemRunner)).fetch(&url, 1000).await.is_err());
    }
}
