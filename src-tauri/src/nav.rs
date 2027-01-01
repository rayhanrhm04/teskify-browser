use tauri::Url;

pub(crate) fn permitted(url: &Url) -> bool {
    let web = matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some_and(|host| {
            let host = host.trim_end_matches('.');
            !host.ends_with(".localhost")
                && !(url.port() == Some(1420)
                    && (host == "localhost" || host == "[::1]" || host.starts_with("127.")))
        });
    web && url.username().is_empty() && url.password().is_none()
}

pub(crate) fn popup_allowed(url: &Url) -> bool {
    url.as_str() == "about:blank" || permitted(url)
}

pub(crate) fn shell_navigation_allowed(url: &Url) -> bool {
    match url.scheme() {
        "about" => url.as_str() == "about:blank",
        "tauri" | "ipc" | "asset" => url.host_str() == Some("localhost") || url.host_str().is_none(),
        "http" | "https" => url.host_str().is_some_and(|host| {
            let host = host.trim_end_matches('.');
            host == "tauri.localhost"
                || host == "ipc.localhost"
                || host == "asset.localhost"
                || ((host == "localhost" || host == "127.0.0.1" || host == "[::1]")
                    && url.port() == Some(1420))
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(value: &str) -> Url {
        Url::parse(value).unwrap()
    }

    #[test]
    fn permitted_allows_public_http_and_https() {
        assert!(permitted(&parse("https://example.com/docs")));
        assert!(permitted(&parse("http://127.0.0.1:4317/?tab=A")));
    }

    #[test]
    fn permitted_rejects_dangerous_or_local_shell_urls() {
        for value in [
            "file:///C:/Windows",
            "javascript:alert(1)",
            "data:text/html,hi",
            "about:blank",
            "https://user:pass@example.com/",
            "http://tauri.localhost/",
            "https://asset.localhost/index.html",
            "http://127.0.0.1:1420/",
            "http://localhost:1420/",
        ] {
            assert!(!permitted(&parse(value)), "{value}");
        }
    }

    #[test]
    fn popup_allows_blank_and_permitted_pages_only() {
        assert!(popup_allowed(&parse("about:blank")));
        assert!(popup_allowed(&parse("https://example.com/login")));
        assert!(!popup_allowed(&parse("javascript:alert(1)")));
        assert!(!popup_allowed(&parse("file:///C:/secret.txt")));
        assert!(!popup_allowed(&parse("http://127.0.0.1:1420/")));
    }

    #[test]
    fn shell_navigation_stays_on_the_trusted_ui() {
        for value in [
            "about:blank",
            "https://tauri.localhost/",
            "http://tauri.localhost/index.html",
            "http://127.0.0.1:1420/",
            "http://localhost:1420/src/main.tsx",
            "ipc://localhost/probe",
        ] {
            assert!(shell_navigation_allowed(&parse(value)), "{value}");
        }
        for value in [
            "https://example.com/",
            "http://127.0.0.1:4317/",
            "file:///C:/Windows",
            "javascript:alert(1)",
        ] {
            assert!(!shell_navigation_allowed(&parse(value)), "{value}");
        }
    }
}
