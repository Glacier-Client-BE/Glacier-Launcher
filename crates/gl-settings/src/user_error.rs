//! Turns raw technical error strings into short, user-facing messages with a
//! single fix suggestion. Pure string mapping, no I/O.

/// Builds a user-facing error message from an operation `context` and the
/// `raw` error text. Known error patterns become `"<context>: <cause>. Try:
/// <hint>"`; anything unrecognised is returned as `"<context>: <raw>"`.
pub fn friendly(context: &str, raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();

    let mapped: Option<(&str, &str)> =
        if lower.contains("access is denied") || lower.contains("permission") {
            Some((
                "Windows denied access to a file or folder",
                "run the launcher as the same user that owns the game folder, or close the game",
            ))
        } else if lower.contains("not found") || lower.contains("no such file") {
            Some((
                "a file or folder is missing",
                "check the folder still exists or reinstall the instance",
            ))
        } else if lower.contains("timed out")
            || lower.contains("timeout")
            || lower.contains("connection")
        {
            Some((
                "the network connection failed or timed out",
                "check your internet connection and try again",
            ))
        } else if lower.contains("http 403") || lower.contains("http 429") {
            Some((
                "the server refused the request (rate limited)",
                "the server is rate limiting; wait a few minutes and retry",
            ))
        } else if lower.contains("http 5") {
            Some((
                "the server returned an error",
                "the server is having problems; try again later",
            ))
        } else if lower.contains("hash") || lower.contains("checksum") {
            Some((
                "a downloaded file failed its integrity check",
                "the download was corrupted; retry it",
            ))
        } else {
            None
        };

    match mapped {
        Some((cause, hint)) => format!("{context}: {cause}. Try: {hint}"),
        None => format!("{context}: {raw}"),
    }
}

#[cfg(test)]
mod tests {
    use super::friendly;

    #[test]
    fn access_denied_maps_to_permission_hint() {
        let out = friendly("Launch failed", "Access is denied. (os error 5)");
        assert_eq!(
            out,
            "Launch failed: Windows denied access to a file or folder. Try: run the launcher as the same user that owns the game folder, or close the game"
        );
    }

    #[test]
    fn permission_word_maps_to_permission_hint() {
        let out = friendly("Launch failed", "permission denied");
        assert!(out.ends_with(
            "Try: run the launcher as the same user that owns the game folder, or close the game"
        ));
    }

    #[test]
    fn not_found_maps_to_missing_hint() {
        let out = friendly("Launch failed", "Java instance not found: abc");
        assert_eq!(
            out,
            "Launch failed: a file or folder is missing. Try: check the folder still exists or reinstall the instance"
        );
    }

    #[test]
    fn no_such_file_maps_to_missing_hint() {
        let out = friendly("Launch failed", "No such file or directory");
        assert!(out.ends_with("Try: check the folder still exists or reinstall the instance"));
    }

    #[test]
    fn timeout_maps_to_network_hint() {
        let out = friendly("Download failed", "operation timed out");
        assert_eq!(
            out,
            "Download failed: the network connection failed or timed out. Try: check your internet connection and try again"
        );
    }

    #[test]
    fn timeout_word_maps_to_network_hint() {
        let out = friendly("Download failed", "request timeout");
        assert!(out.ends_with("Try: check your internet connection and try again"));
    }

    #[test]
    fn connection_maps_to_network_hint() {
        let out = friendly("Download failed", "connection reset by peer");
        assert!(out.ends_with("Try: check your internet connection and try again"));
    }

    #[test]
    fn http_403_maps_to_rate_limit_hint() {
        let out = friendly("Download failed", "HTTP 403 Forbidden");
        assert_eq!(
            out,
            "Download failed: the server refused the request (rate limited). Try: the server is rate limiting; wait a few minutes and retry"
        );
    }

    #[test]
    fn http_429_maps_to_rate_limit_hint() {
        let out = friendly("Download failed", "HTTP 429 Too Many Requests");
        assert!(out.ends_with("Try: the server is rate limiting; wait a few minutes and retry"));
    }

    #[test]
    fn http_5xx_maps_to_server_hint() {
        let out = friendly("Download failed", "HTTP 503 Service Unavailable");
        assert_eq!(
            out,
            "Download failed: the server returned an error. Try: the server is having problems; try again later"
        );
    }

    #[test]
    fn hash_maps_to_corrupted_hint() {
        let out = friendly("Install failed", "hash mismatch for client.jar");
        assert_eq!(
            out,
            "Install failed: a downloaded file failed its integrity check. Try: the download was corrupted; retry it"
        );
    }

    #[test]
    fn checksum_maps_to_corrupted_hint() {
        let out = friendly("Install failed", "Checksum did not match");
        assert!(out.ends_with("Try: the download was corrupted; retry it"));
    }

    #[test]
    fn unknown_error_is_passed_through() {
        assert_eq!(
            friendly("Launch failed", "something odd happened"),
            "Launch failed: something odd happened"
        );
    }
}
