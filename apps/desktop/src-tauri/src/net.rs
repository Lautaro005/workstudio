//! HTTP on top of ureq 3. Every agent ignores HTTP(S)_PROXY from the environment (as ureq 2 did):
//! most calls go to 127.0.0.1, and the web tools' public-only resolver must see the real target.

use std::time::Duration;

/// An agent with a connect timeout and an overall timeout for the whole call.
pub fn agent(connect: Duration, total: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(connect))
        .timeout_global(Some(total))
        .proxy(None)
        .build()
        .into()
}

/// An agent for streamed answers (chat): a limit to connect and to get the response headers,
/// none for the body, and HTTP errors come back as responses so their message can be read.
pub fn streaming_agent(connect: Duration, first_byte: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(connect))
        .timeout_recv_response(Some(first_byte))
        .http_status_as_error(false)
        .proxy(None)
        .build()
        .into()
}

/// An agent whose HTTP errors come back as responses (to show the server's message).
pub fn lenient_agent(connect: Duration, total: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(connect))
        .timeout_global(Some(total))
        .http_status_as_error(false)
        .proxy(None)
        .build()
        .into()
}

/// The status code and body of a response that failed (status 400 or more), or `None`.
pub fn failure(res: &mut ureq::http::Response<ureq::Body>) -> Option<(u16, String)> {
    let code = res.status().as_u16();
    (code >= 400).then(|| (code, res.body_mut().read_to_string().unwrap_or_default()))
}
