//! A failure to talk to the server, in words a person reads: web's, where web has them.

/// What a server's answer that could not be read is called.
pub const UNREADABLE: &str = "the server's answer could not be read";

/// A failure to reach the server in short words, as web's `issue` says it ("the server did not answer"), never as
/// the system does (`io: Connection refused (os error 61)`). A server that was not reached, whatever the reason
/// (refused, reset, no network, an address that is nowhere), did not answer; the other words are for what the person
/// can act on.
pub fn plain(error: ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(code) => format!("{REFUSED} ({code})"),
        ureq::Error::Timeout(_) => "the server did not answer in time".to_owned(),
        ureq::Error::HostNotFound => "the server's address was not found".to_owned(),
        ureq::Error::Tls(_) | ureq::Error::Pem(_) | ureq::Error::NativeTls(_) => {
            "the server's certificate was not accepted".to_owned()
        }
        ureq::Error::Io(error) => plain_io(&error),
        ureq::Error::BodyExceedsLimit(_) => "the server's answer was too big".to_owned(),
        _ => "the server did not answer".to_owned(),
    }
}

/// `plain` for the error of a read that already began (an event stream).
pub fn plain_io(error: &std::io::Error) -> String {
    // ureq hands its own failures through `io::Error`.
    if let Some(inner) = error
        .get_ref()
        .and_then(|source| source.downcast_ref::<ureq::Error>())
    {
        return match inner {
            ureq::Error::Timeout(_) => "the server did not answer in time".to_owned(),
            ureq::Error::HostNotFound => "the server's address was not found".to_owned(),
            _ => "the server did not answer".to_owned(),
        };
    }
    match error.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => {
            "the server did not answer in time".to_owned()
        }
        _ => "the server did not answer".to_owned(),
    }
}

/// How the words of a status the server refused with start; a caller that knows what was refused says it itself.
pub const REFUSED: &str = "the server refused the request";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_to_reach_the_server_is_said_in_web_s_words_and_not_the_system_s() {
        let refused = std::io::Error::from_raw_os_error(61);
        assert!(
            refused.to_string().contains("os error"),
            "what it must not say"
        );
        for (error, said) in [
            (ureq::Error::Io(refused), "the server did not answer"),
            (ureq::Error::ConnectionFailed, "the server did not answer"),
            (
                ureq::Error::Timeout(ureq::Timeout::Global),
                "the server did not answer in time",
            ),
            (
                ureq::Error::HostNotFound,
                "the server's address was not found",
            ),
            (
                ureq::Error::Tls("handshake"),
                "the server's certificate was not accepted",
            ),
            (
                ureq::Error::StatusCode(503),
                "the server refused the request (503)",
            ),
        ] {
            assert_eq!(plain(error), said);
        }
        // A read of a stream that began: the timeout ureq hands through `io::Error`, or the socket's own.
        let through = std::io::Error::other(ureq::Error::Timeout(ureq::Timeout::PerRead));
        assert_eq!(plain_io(&through), "the server did not answer in time");
        assert_eq!(
            plain_io(&std::io::ErrorKind::TimedOut.into()),
            "the server did not answer in time"
        );
        assert_eq!(
            plain_io(&std::io::ErrorKind::ConnectionReset.into()),
            "the server did not answer"
        );
    }
}
