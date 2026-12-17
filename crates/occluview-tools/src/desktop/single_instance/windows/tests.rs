use super::super::protocol::MAX_REQUEST_PATHS;
use super::*;

#[test]
fn invalid_request_fails_before_opening_the_pipe() {
    let request = OpenRequest {
        paths: vec![std::path::PathBuf::from("x"); MAX_REQUEST_PATHS + 1],
        activation_token: None,
    };
    let error = send_pipe_open_request(&request)
        .expect_err("a request above the path limit must fail")
        .to_string();
    assert!(error.contains("max is 128"), "unexpected error: {error}");
}
