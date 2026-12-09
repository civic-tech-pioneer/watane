//! Calls wasi:http@0.3 from a WASIp3 guest and reads its body in small parts.
wit_bindgen::generate!({ path: "wit", world: "probe", generate_all });
use std::{future::Future, task::Poll};
use wasi::http::{client, types};

struct Probe;
impl Guest for Probe {
    async fn exercise(
        authority: String,
        path: String,
        https: bool,
        parts: u32,
    ) -> Result<Vec<u8>, String> {
        let headers = types::Fields::new();
        if path == "/request-big" {
            headers
                .set("content-length", &[b"9".to_vec()])
                .map_err(|e| format!("headers:{e:?}"))?;
        }
        let (writer, trailers) = wit_future::new(|| Ok(None));
        drop(writer);
        let (body_writer, body_reader) = if path == "/request-actual-big" {
            let (writer, reader) = wit_stream::new();
            (Some(writer), Some(reader))
        } else {
            (None, None)
        };
        let (request, _request_result) = types::Request::new(headers, body_reader, trailers, None);
        request
            .set_scheme(Some(if https {
                &types::Scheme::Https
            } else {
                &types::Scheme::Http
            }))
            .map_err(|e| format!("scheme:{e:?}"))?;
        request
            .set_authority(Some(&authority))
            .map_err(|e| format!("authority:{e:?}"))?;
        request
            .set_path_with_query(Some(&path))
            .map_err(|e| format!("path:{e:?}"))?;
        let sent = if let Some(mut writer) = body_writer {
            let mut send = Box::pin(client::send(request));
            let mut write = Box::pin(writer.write_all(vec![b'x'; 9]));
            let mut answer = None;
            let mut written = false;
            std::future::poll_fn(|cx| {
                if !written && write.as_mut().poll(cx).is_ready() {
                    written = true;
                }
                if answer.is_none() {
                    if let Poll::Ready(result) = send.as_mut().poll(cx) {
                        answer = Some(result);
                    }
                }
                if written && answer.is_some() {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                }
            })
            .await;
            answer.unwrap()
        } else {
            client::send(request).await
        };
        let response = sent.map_err(|e| format!("send:{e:?}"))?;
        let (mut body, _trailers) =
            types::Response::consume_body(response, wit_future::new(|| Ok(())).1);
        let mut bytes = Vec::new();
        for _ in 0..parts {
            let (_status, part) = body.read(Vec::with_capacity(2)).await;
            if part.is_empty() {
                break;
            }
            bytes.extend(part);
        }
        drop(body);
        Ok(bytes)
    }
}
export!(Probe);
