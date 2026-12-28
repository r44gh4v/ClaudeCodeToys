//! Where the window may go. It shows the app and nothing else: a page from
//! anywhere else would sit where the person trusts what they read.

use tauri::Url;

/// Whether `url` is one of the app's own pages. The app's files are served
/// under a name of their own, which differs on Windows. `dev_server` is where
/// a development build takes its pages from instead.
pub fn is_own(url: &Url, dev_server: Option<&Url>, windows: bool) -> bool {
    let (scheme, host) = if windows { ("http", "tauri.localhost") } else { ("tauri", "localhost") };
    let bundled = url.scheme() == scheme && url.host_str() == Some(host) && url.port().is_none();
    bundled
        || dev_server
            .is_some_and(|dev| (url.scheme(), url.host_str(), url.port_or_known_default()) == (dev.scheme(), dev.host_str(), dev.port_or_known_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).expect("address")
    }

    #[test]
    fn only_the_apps_own_pages_are_shown() {
        for (windows, own, other) in [
            (true, "http://tauri.localhost/index.html#/settings", "tauri://localhost/"),
            (false, "tauri://localhost/index.html#/settings", "http://tauri.localhost/"),
        ] {
            assert!(is_own(&url(own), None, windows), "{own}");
            // The other system's name leads elsewhere here.
            assert!(!is_own(&url(other), None, windows), "{other}");
        }
        for elsewhere in [
            "https://example.com/",
            "http://tauri.localhost.example.com/",
            "http://tauri.localhost:8080/",
            "tauri://example.com/",
            "file:///etc/passwd",
            "data:text/html,hello",
            "javascript:alert(1)",
            "about:blank",
            "http://127.0.0.1:1420/",
            "http://localhost/",
        ] {
            for windows in [true, false] {
                assert!(!is_own(&url(elsewhere), None, windows), "{elsewhere}");
            }
        }
    }

    #[test]
    fn a_development_build_also_shows_its_server() {
        let dev = url("http://127.0.0.1:1420");
        assert!(is_own(&url("http://127.0.0.1:1420/#/settings"), Some(&dev), true));
        for elsewhere in ["http://127.0.0.1:1421/", "https://127.0.0.1:1420/", "http://localhost:1420/", "http://127.0.0.1/"] {
            assert!(!is_own(&url(elsewhere), Some(&dev), true), "{elsewhere}");
        }
    }
}
