//! Events to pages (TECHNICAL 9.3): the page bus, raw channel messages and SSE
//! adapter, which turn lag into one `changed` message and end on shutdown.

use crate::LocalName;
use crate::agent::streams::{ConnGuard, ConnPoll};
use axum::response::sse::{Event, KeepAlive};
use axum::response::{IntoResponse, Response, Sse};
use serde_json::{Value, json};
use std::convert::Infallible;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::sync::{broadcast, watch};
use tokio_stream::wrappers::{BroadcastStream, WatchStream};
use tokio_stream::{Stream, StreamExt};

type Message = (LocalName, Arc<str>);
pub(crate) const CLOSE: &str = "";
pub(crate) const CHANGED: &str = r#"{"type":"changed"}"#;
pub(crate) const CATALOG: &str = r#"{"type":"catalog"}"#;
pub(crate) const RELOAD: &str = r#"{"type":"reload"}"#;

pub(crate) struct Emission {
    pub interface: String,
    pub function: String,
    pub args: Value,
}

#[derive(Debug)]
pub(crate) struct PageBus {
    sender: Mutex<broadcast::Sender<Message>>,
}
impl PageBus {
    pub fn new(capacity: usize) -> Self {
        Self {
            sender: Mutex::new(broadcast::channel(capacity).0),
        }
    }
    // Serialize channel subscription and publication. Per-mod queues preserve commit order.
    pub fn publication(&self) -> MutexGuard<'_, broadcast::Sender<Message>> {
        self.sender
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
    }
    pub fn send(&self, local: &LocalName, message: impl Into<Arc<str>>) {
        let _ = self.publication().send((local.clone(), message.into()));
    }
    pub fn response(
        &self,
        local: LocalName,
        shutdown: watch::Receiver<bool>,
        interval: Duration,
    ) -> Response {
        self.page_response(local, shutdown, interval, None)
    }
    /// A response that also carries a page connection: its id first, then its stream items (8.4).
    pub fn response_with_connection(
        &self,
        local: LocalName,
        shutdown: watch::Receiver<bool>,
        interval: Duration,
        connection: ConnGuard,
    ) -> Response {
        self.page_response(local, shutdown, interval, Some(connection))
    }
    /// Raw JSON messages for the bidirectional page channel (8.4).
    pub fn channel_with_connection(
        &self,
        local: LocalName,
        shutdown: watch::Receiver<bool>,
        connection: ConnGuard,
    ) -> impl Stream<Item = String> + use<> {
        self.page_stream(local, shutdown, Some(connection))
            .map(Result::unwrap)
    }
    /// Async 0.2.0 pages use only the ordinary broadcast bus and a direct
    /// connection ID. They have no legacy host-stream queue to poll.
    pub fn channel_without_connection(
        &self,
        local: LocalName,
        shutdown: watch::Receiver<bool>,
    ) -> impl Stream<Item = String> + use<> {
        self.page_stream(local, shutdown, None).map(Result::unwrap)
    }
    fn page_response(
        &self,
        local: LocalName,
        shutdown: watch::Receiver<bool>,
        interval: Duration,
        connection: Option<ConnGuard>,
    ) -> Response {
        let stream = self.page_stream(local, shutdown, connection);
        Sse::new(stream.map(|message| message.map(|text| Event::default().data(text))))
            .keep_alive(KeepAlive::new().interval(interval).text("ping"))
            .into_response()
    }
    fn page_stream(
        &self,
        local: LocalName,
        shutdown: watch::Receiver<bool>,
        connection: Option<ConnGuard>,
    ) -> PageStream {
        PageStream {
            receiver: BroadcastStream::new(self.publication().subscribe()),
            shutdown: WatchStream::new(shutdown),
            local,
            connection,
            announced: false,
            turn: false,
            closing: false,
        }
    }
}

pub(crate) fn event_message(emitter: &LocalName, event: &crate::EventRecord) -> String {
    json!({"type":"event", "from":emitter, "interface":event.interface,
        "function":event.function, "args":event.args})
    .to_string()
}

struct PageStream {
    receiver: BroadcastStream<Message>,
    shutdown: WatchStream<bool>,
    local: LocalName,
    /// Step 11: the connection of this response and its lossless queue (9.3).
    connection: Option<ConnGuard>,
    announced: bool,
    turn: bool,
    /// The bus said close (disable, removal): the queue is written out first (8.4).
    closing: bool,
}
enum Got {
    Message(String),
    End,
    Nothing,
}
impl PageStream {
    fn bus(&mut self, cx: &mut Context<'_>) -> Got {
        loop {
            match Pin::new(&mut self.receiver).poll_next(cx) {
                Poll::Ready(Some(Ok((local, message)))) if local == self.local => {
                    if message.is_empty() {
                        return Got::End;
                    }
                    return Got::Message(message.to_string());
                }
                Poll::Ready(Some(Ok(_))) => continue,
                Poll::Ready(Some(Err(_))) => return Got::Message(CHANGED.to_owned()),
                Poll::Ready(None) => return Got::End,
                Poll::Pending => return Got::Nothing,
            }
        }
    }
    fn queue(&mut self, cx: &mut Context<'_>) -> Got {
        let Some(connection) = &self.connection else {
            return Got::Nothing;
        };
        match connection.poll(cx.waker()) {
            ConnPoll::Message(message) => Got::Message(message),
            ConnPoll::Pending => Got::Nothing,
            ConnPoll::Closed => Got::End,
        }
    }
}
impl Stream for PageStream {
    type Item = Result<String, Infallible>;
    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        loop {
            match Pin::new(&mut self.shutdown).poll_next(cx) {
                Poll::Ready(Some(false)) => continue,
                Poll::Ready(_) => return Poll::Ready(None),
                Poll::Pending => break,
            }
        }
        if !self.announced
            && let Some(connection) = &self.connection
        {
            let message = format!(r#"{{"type":"connection","id":"{}"}}"#, connection.id());
            self.announced = true;
            return Poll::Ready(Some(Ok(message)));
        }
        if self.closing {
            // The mod was disabled or removed: its streams ended `gone`; write their ends.
            return match self.queue(cx) {
                Got::Message(event) => Poll::Ready(Some(Ok(event))),
                _ => Poll::Ready(None),
            };
        }
        // Alternate, so that neither the bus nor the queue starves the other.
        self.turn = !self.turn;
        let order = if self.turn {
            [true, false]
        } else {
            [false, true]
        };
        for bus in order {
            let got = if bus { self.bus(cx) } else { self.queue(cx) };
            match got {
                Got::Message(event) => return Poll::Ready(Some(Ok(event))),
                Got::End => {
                    // A bus close writes out the queue's ends first; a closed queue ends at once.
                    self.closing = true;
                    return self.poll_next(cx);
                }
                Got::Nothing => {}
            }
        }
        Poll::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ac6_lag_replaces_lost_messages_with_one_changed() {
        let bus = PageBus::new(2);
        let local = LocalName::parse("counter").unwrap();
        let (_stop, rx) = watch::channel(false);
        let mut body = bus
            .response(local.clone(), rx, Duration::from_secs(15))
            .into_body()
            .into_data_stream();
        for message in [
            "lost",
            "also lost",
            r#"{"type":"reload"}"#,
            r#"{"type":"changed"}"#,
        ] {
            bus.send(&local, message);
        }
        for expected in [
            "data: {\"type\":\"changed\"}\n\n",
            "data: {\"type\":\"reload\"}\n\n",
            "data: {\"type\":\"changed\"}\n\n",
        ] {
            assert_eq!(
                body.next().await.unwrap().unwrap().as_ref(),
                expected.as_bytes()
            );
        }
        tokio::time::timeout(Duration::from_millis(20), body.next())
            .await
            .unwrap_err();
    }

    #[tokio::test]
    async fn ac5_a_bus_close_writes_the_queued_stream_ends_before_the_stream_ends() {
        use crate::agent::streams::{Consumer, Hub};
        let bus = PageBus::new(4);
        let local = LocalName::parse("relay").unwrap();
        let hub = Hub::new();
        let conn = hub.open_conn(&local);
        let consumer = Consumer::Page {
            conn: conn.id().to_owned(),
            local: local.clone(),
        };
        let sid = hub.test_open(consumer, "k".to_owned()).unwrap();
        let (_stop, rx) = watch::channel(false);
        let mut body = bus
            .response_with_connection(local.clone(), rx, Duration::from_secs(15), conn)
            .into_body()
            .into_data_stream();
        body.next().await.unwrap().unwrap();
        // Disable: the streams end `gone`, then the bus says close; the bus is polled first.
        hub.end_mod("k");
        bus.send(&local, CLOSE);
        let end = format!(
            "data: {{\"type\":\"stream-end\",\"stream\":\"{sid}\",\"outcome\":\"gone\"}}\n\n"
        );
        assert_eq!(body.next().await.unwrap().unwrap().as_ref(), end.as_bytes());
        assert!(body.next().await.is_none());
    }

    #[tokio::test]
    async fn ac7_keep_alive_pings_after_idle_interval_and_shutdown_ends_stream() {
        let bus = PageBus::new(2);
        let local = LocalName::parse("counter").unwrap();
        let (stop, rx) = watch::channel(false);
        let mut body = bus
            .response(local.clone(), rx, Duration::from_millis(80))
            .into_body()
            .into_data_stream();
        tokio::time::timeout(Duration::from_millis(20), body.next())
            .await
            .unwrap_err();
        bus.send(&local, r#"{"type":"changed"}"#);
        assert_eq!(
            body.next().await.unwrap().unwrap().as_ref(),
            b"data: {\"type\":\"changed\"}\n\n"
        );
        tokio::time::timeout(Duration::from_millis(20), body.next())
            .await
            .unwrap_err();
        assert_eq!(
            tokio::time::timeout(Duration::from_millis(150), body.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap()
                .as_ref(),
            b": ping\n\n"
        );
        stop.send(true).unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(50), body.next())
                .await
                .unwrap()
                .is_none()
        );
    }
}
