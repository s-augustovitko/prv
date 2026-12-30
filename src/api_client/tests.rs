use std::net::TcpListener;

use super::*;
use crate::test_support::{http_response, serve_once};

#[test]
fn error_statuses_are_returned_as_responses() {
    let (host, _request) = serve_once(http_response("500 Internal Server Error", "boom"));
    let mut response = http_agent(Duration::from_secs(5))
        .post(&host)
        .send_empty()
        .unwrap();
    assert_eq!(response.status().as_u16(), 500);
    assert_eq!(response.body_mut().read_to_string().unwrap(), "boom");
}

#[test]
fn a_server_that_never_answers_times_out() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let result = http_agent(Duration::from_millis(50))
        .post(&host)
        .send_empty();
    assert!(matches!(result, Err(ureq::Error::Timeout(_))), "{result:?}");
}

#[test]
fn api_key_state_never_shows_the_key() {
    for (api_key, state) in [("", "empty"), ("secret", "set")] {
        assert_eq!(api_key_state(api_key), state, "{api_key:?}");
    }
}
