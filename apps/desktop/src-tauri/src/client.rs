//! Calls to a server's API. They go out from here, not from the window, so the token never
//! reaches the page and the server needs no CORS rules for the app.

use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

use crate::error::AppError;

/// The methods the API answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    Get,
    Post,
    Delete,
}

/// The address of `segments` under the API's address, each segment percent-encoded, with `query`.
pub fn address(base: &str, segments: &[String], query: &[(String, String)]) -> Result<url::Url, AppError> {
    if segments.is_empty()
        || segments
            .iter()
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(AppError::BadPath);
    }

    let mut url = url::Url::parse(base).map_err(|_| AppError::BadAddress)?;
    url.path_segments_mut()
        .map_err(|()| AppError::BadAddress)?
        .pop_if_empty()
        .extend(segments);

    let query: Vec<&(String, String)> = query.iter().filter(|(_, value)| !value.is_empty()).collect();
    if !query.is_empty() {
        url.query_pairs_mut()
            .extend_pairs(query.iter().map(|(key, value)| (key, value)));
    }

    Ok(url)
}

/// Sends the request with the token and returns the JSON the server answered.
pub async fn send(
    base: &str,
    token: &str,
    method: Method,
    segments: &[String],
    query: &[(String, String)],
) -> Result<Value, AppError> {
    let url = address(base, segments, query)?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("wident-horizon-desktop/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| AppError::Network(error.to_string()))?;
    let request = match method {
        Method::Get => client.get(url),
        Method::Post => client.post(url),
        Method::Delete => client.delete(url),
    };

    let response = request
        .bearer_auth(token)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|error| AppError::Network(error.without_url().to_string()))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| AppError::Network(error.to_string()))?;

    if !status.is_success() {
        return Err(AppError::from_status(status.as_u16(), &body));
    }

    serde_json::from_str(&body).map_err(|_| AppError::Server {
        status: status.as_u16(),
        message: "the answer was not JSON".to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segments(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| (*part).to_owned()).collect()
    }

    #[test]
    fn builds_the_address_under_the_api_with_each_segment_encoded() {
        let url = address(
            "https://example.com/horizon/api",
            &segments(&["queues", "redis", "mail/urgent", "history"]),
            &[
                ("hours".to_owned(), "24".to_owned()),
                ("search".to_owned(), String::new()),
            ],
        )
        .unwrap();

        assert_eq!(
            url.as_str(),
            "https://example.com/horizon/api/queues/redis/mail%2Furgent/history?hours=24"
        );
    }

    #[test]
    fn refuses_a_path_that_would_leave_the_api() {
        assert!(matches!(
            address("https://example.com/horizon/api", &segments(&[".."]), &[]),
            Err(AppError::BadPath)
        ));
        assert!(matches!(
            address("https://example.com/horizon/api", &[], &[]),
            Err(AppError::BadPath)
        ));
    }

    #[test]
    fn names_the_usual_refusals_in_plain_words() {
        assert!(matches!(AppError::from_status(401, ""), AppError::Unauthorized));
        assert!(matches!(AppError::from_status(404, ""), AppError::NotFound));
        assert_eq!(
            AppError::from_status(422, r#"{"message":"The outcome field is invalid."}"#).to_string(),
            "The server answered 422: The outcome field is invalid."
        );
    }
}
