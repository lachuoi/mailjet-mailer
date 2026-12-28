// Copyright 2026 Seungjin Kim
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

use futures::join;
use wasip3::http::client;
use wasip3::http::types::{Headers, Method, Request, Response, Scheme};
use wasip3::{wit_future, wit_stream};

use crate::mailjet::Error;

pub async fn post_json(
    url: &str,
    mut headers: Vec<(String, Vec<u8>)>,
    body: Vec<u8>,
) -> Result<(u16, Vec<u8>), Error> {
    let parsed_url = url::Url::parse(url).map_err(|err| {
        Error::Network(format!("invalid API URL '{url}': {err}"))
    })?;
    let scheme = match parsed_url.scheme() {
        "http" => Scheme::Http,
        "https" => Scheme::Https,
        other => Scheme::Other(other.to_string()),
    };

    if !headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("content-length"))
    {
        headers.push((
            "Content-Length".to_string(),
            body.len().to_string().into_bytes(),
        ));
    }
    let request_headers = Headers::from_list(&headers).map_err(|err| {
        Error::Network(format!("failed to build HTTP headers: {err:?}"))
    })?;

    let (mut contents_tx, contents_rx) = wit_stream::new();
    let (trailers_tx, trailers_rx) = wit_future::new(|| Ok(None));
    let (request, transmit) =
        Request::new(request_headers, Some(contents_rx), trailers_rx, None);

    request
        .set_method(&Method::Post)
        .map_err(|_| Error::Network("failed to set HTTP method".to_string()))?;
    request
        .set_scheme(Some(&scheme))
        .map_err(|_| Error::Network("failed to set HTTP scheme".to_string()))?;
    let host = parsed_url
        .host_str()
        .ok_or_else(|| Error::Network(format!("API URL has no host: {url}")))?;
    let authority = match parsed_url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    };
    request.set_authority(Some(&authority)).map_err(|_| {
        Error::Network("failed to set HTTP authority".to_string())
    })?;
    let path_with_query = match parsed_url.query() {
        Some(query) => format!("{}?{query}", parsed_url.path()),
        None => parsed_url.path().to_string(),
    };
    request
        .set_path_with_query(Some(&path_with_query))
        .map_err(|_| Error::Network("failed to set HTTP path".to_string()))?;

    let write_body = async move {
        let remaining = contents_tx.write_all(body).await;
        if !remaining.is_empty() {
            return Err(Error::Network(
                "failed to write request body".to_string(),
            ));
        }
        drop(contents_tx);
        let _ = trailers_tx.write(Ok(None)).await;
        Ok::<(), Error>(())
    };
    let send_request = async move {
        let response = client::send(request).await.map_err(|err| {
            Error::Network(format!("failed to send HTTP request: {err:?}"))
        })?;
        let status = response.get_status_code();
        let (_, result_rx) = wit_future::new(|| Ok(()));
        let (body_rx, trailers_rx) =
            Response::consume_body(response, result_rx);
        let response_body = body_rx.collect().await;
        trailers_rx.await.map_err(|err| {
            Error::Network(format!(
                "failed to read HTTP response trailers: {err:?}"
            ))
        })?;
        Ok::<_, Error>((status, response_body))
    };
    let await_transmit = async {
        transmit.await.map_err(|err| {
            Error::Network(format!("failed to transmit HTTP request: {err:?}"))
        })
    };

    let (send_result, transmit_result, write_result) =
        join!(send_request, await_transmit, write_body);
    transmit_result?;
    write_result?;
    send_result
}
