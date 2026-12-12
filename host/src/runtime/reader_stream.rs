//! Provider-owned page readers and bounded writes across async call instances (TECHNICAL 6.6).

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use wasmtime::StoreContextMut;
use wasmtime::component::{Destination, StreamProducer, StreamResult};

const MAX_CHANNELS_PER_MOD: usize = 32;
const MAX_ITEM: usize = 64 << 10;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum End {
    ReaderGone,
    Replaced,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Error {
    BadKey,
    Unknown,
    TooLarge,
    TimedOut,
    ReaderGone,
    Replaced,
}

struct Reader {
    generation: u64,
    connection: String,
    sender: tokio::sync::mpsc::Sender<Vec<u8>>,
    ended: tokio::sync::watch::Sender<Option<End>>,
    active: bool,
    waiting: Arc<AtomicBool>,
}

#[derive(Default)]
struct Channel {
    reader: Option<Reader>,
    last_generation: u64,
}

#[derive(Default)]
struct Inner {
    channels: Mutex<HashMap<(String, String), Channel>>,
    owner_generations: Mutex<HashMap<String, u64>>,
}

struct WaitingWriter(Arc<AtomicBool>);

impl Drop for WaitingWriter {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Clone, Default)]
pub(crate) struct ReaderStreams(Arc<Inner>);

impl std::fmt::Debug for ReaderStreams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReaderStreams").finish_non_exhaustive()
    }
}

impl ReaderStreams {
    fn valid_key(key: &str) -> bool {
        !key.is_empty()
            && key.len() <= 128
            && key
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._/-".contains(&byte))
    }

    pub(crate) fn open(&self, owner: &str, key: &str) -> Result<(), Error> {
        if !Self::valid_key(key) {
            return Err(Error::BadKey);
        }
        let mut channels = self.0.channels.lock().expect("reader streams lock");
        let name = (owner.to_owned(), key.to_owned());
        if !channels.contains_key(&name)
            && channels.keys().filter(|(who, _)| who == owner).count() >= MAX_CHANNELS_PER_MOD
        {
            return Err(Error::TooLarge);
        }
        channels.entry(name).or_default();
        Ok(())
    }

    pub(crate) fn attach(
        &self,
        owner: &str,
        key: &str,
        connection: &str,
    ) -> Result<(u64, ReaderSource), Error> {
        let mut channels = self.0.channels.lock().expect("reader streams lock");
        let channel = channels
            .get_mut(&(owner.to_owned(), key.to_owned()))
            .ok_or(Error::Unknown)?;
        if let Some(old) = channel.reader.take() {
            old.ended.send_replace(Some(End::Replaced));
        }
        let generation = {
            let mut owners = self
                .0
                .owner_generations
                .lock()
                .expect("reader generations lock");
            let next = owners.entry(owner.to_owned()).or_default();
            *next = next.checked_add(1).ok_or(Error::TooLarge)?;
            *next
        };
        let (sender, receiver) = tokio::sync::mpsc::channel(1);
        let (ended, _) = tokio::sync::watch::channel(None);
        channel.last_generation = generation;
        channel.reader = Some(Reader {
            generation,
            connection: connection.to_owned(),
            sender,
            ended,
            active: false,
            waiting: Arc::new(AtomicBool::new(false)),
        });
        Ok((
            generation,
            ReaderSource {
                streams: self.clone(),
                owner: owner.to_owned(),
                key: key.to_owned(),
                generation,
                receiver,
            },
        ))
    }

    /// Called only by the page adapter after it accepted the attachment record.
    pub(crate) fn accept_page(&self, owner: &str, connection: &str, generation: u64) {
        let mut channels = self.0.channels.lock().expect("reader streams lock");
        for ((who, _), channel) in channels.iter_mut() {
            if who == owner
                && let Some(reader) = channel.reader.as_mut()
                && reader.generation == generation
                && reader.connection == connection
            {
                reader.active = true;
                break;
            }
        }
    }

    fn status(channel: &Channel, generation: u64) -> Result<&Reader, Error> {
        if let Some(reader) = channel.reader.as_ref()
            && reader.generation == generation
        {
            return Ok(reader);
        }
        if generation < channel.last_generation {
            Err(Error::Replaced)
        } else {
            Err(Error::ReaderGone)
        }
    }

    #[cfg(test)]
    fn active(&self, owner: &str, key: &str, generation: u64) {
        let mut channels = self.0.channels.lock().expect("reader streams lock");
        if let Some(reader) = channels
            .get_mut(&(owner.to_owned(), key.to_owned()))
            .and_then(|channel| channel.reader.as_mut())
            && reader.generation == generation
        {
            reader.active = true;
        }
    }

    fn end(&self, owner: &str, key: &str, generation: u64, why: End) {
        let mut channels = self.0.channels.lock().expect("reader streams lock");
        if let Some(channel) = channels.get_mut(&(owner.to_owned(), key.to_owned()))
            && channel
                .reader
                .as_ref()
                .is_some_and(|reader| reader.generation == generation)
            && let Some(reader) = channel.reader.take()
        {
            reader.ended.send_replace(Some(why));
        }
    }

    pub(crate) fn finish_harness(&self, owner: &str, key: &str, generation: u64) {
        self.end(owner, key, generation, End::ReaderGone);
    }

    pub(crate) fn close(&self, owner: &str, key: &str) -> Result<(), Error> {
        let mut channels = self.0.channels.lock().expect("reader streams lock");
        let mut channel = channels
            .remove(&(owner.to_owned(), key.to_owned()))
            .ok_or(Error::Unknown)?;
        if let Some(reader) = channel.reader.take() {
            reader.ended.send_replace(Some(End::ReaderGone));
        }
        Ok(())
    }

    pub(crate) fn close_connection(&self, connection: &str) {
        let mut channels = self.0.channels.lock().expect("reader streams lock");
        for channel in channels.values_mut() {
            if channel
                .reader
                .as_ref()
                .is_some_and(|reader| reader.connection == connection)
                && let Some(reader) = channel.reader.take()
            {
                reader.ended.send_replace(Some(End::ReaderGone));
            }
        }
    }

    pub(crate) fn close_owner(&self, owner: &str) {
        let mut channels = self.0.channels.lock().expect("reader streams lock");
        channels.retain(|(who, _), channel| {
            if who == owner {
                if let Some(reader) = channel.reader.take() {
                    reader.ended.send_replace(Some(End::ReaderGone));
                }
                false
            } else {
                true
            }
        });
    }

    pub(crate) async fn write(
        &self,
        owner: &str,
        key: &str,
        generation: u64,
        bytes: Vec<u8>,
        timeout_ms: u32,
    ) -> Result<(), Error> {
        if bytes.len() > MAX_ITEM {
            return Err(Error::TooLarge);
        }
        let (sender, mut ended, waiting) = {
            let channels = self.0.channels.lock().expect("reader streams lock");
            let channel = channels
                .get(&(owner.to_owned(), key.to_owned()))
                .ok_or(Error::Unknown)?;
            let reader = Self::status(channel, generation)?;
            if !reader.active {
                return Err(Error::ReaderGone);
            }
            (
                reader.sender.clone(),
                reader.ended.subscribe(),
                Arc::clone(&reader.waiting),
            )
        };
        let permit = match sender.clone().try_reserve_owned() {
            Ok(permit) => permit,
            Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                return Err(Error::ReaderGone);
            }
            Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                if timeout_ms == 0 || waiting.swap(true, Ordering::AcqRel) {
                    return Err(Error::TimedOut);
                }
                let _waiter = WaitingWriter(waiting);
                let duration = std::time::Duration::from_millis(u64::from(timeout_ms));
                tokio::select! {
                    result = tokio::time::timeout(duration, sender.reserve_owned()) => {
                        result.map_err(|_| Error::TimedOut)?.map_err(|_| Error::ReaderGone)?
                    }
                    _ = ended.changed() => {
                        return Err(match *ended.borrow() {
                            Some(End::Replaced) => Error::Replaced,
                            _ => Error::ReaderGone,
                        });
                    }
                }
            }
        };
        {
            let channels = self.0.channels.lock().expect("reader streams lock");
            let channel = channels
                .get(&(owner.to_owned(), key.to_owned()))
                .ok_or(Error::Unknown)?;
            Self::status(channel, generation)?;
            permit.send(bytes)
        };
        Ok(())
    }

    pub(crate) async fn reader_ended(
        &self,
        owner: &str,
        key: &str,
        generation: u64,
    ) -> Result<End, Error> {
        let mut notice = {
            let channels = self.0.channels.lock().expect("reader streams lock");
            let channel = channels
                .get(&(owner.to_owned(), key.to_owned()))
                .ok_or(Error::Unknown)?;
            let reader = match Self::status(channel, generation) {
                Ok(reader) => reader,
                Err(Error::Replaced) => return Ok(End::Replaced),
                Err(Error::ReaderGone) => return Ok(End::ReaderGone),
                Err(error) => return Err(error),
            };
            reader.ended.subscribe()
        };
        loop {
            if let Some(end) = *notice.borrow_and_update() {
                return Ok(end);
            }
            if notice.changed().await.is_err() {
                return Ok(End::ReaderGone);
            }
        }
    }
}

pub(crate) struct ReaderSource {
    streams: ReaderStreams,
    owner: String,
    key: String,
    generation: u64,
    receiver: tokio::sync::mpsc::Receiver<Vec<u8>>,
}

impl Drop for ReaderSource {
    fn drop(&mut self) {
        self.streams
            .end(&self.owner, &self.key, self.generation, End::ReaderGone);
    }
}

impl StreamProducer<super::Ctx> for ReaderSource {
    type Item = Vec<u8>;
    type Buffer = Option<Vec<u8>>;

    fn poll_produce(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        _: StoreContextMut<'_, super::Ctx>,
        mut destination: Destination<'_, Vec<u8>, Option<Vec<u8>>>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        if finish {
            self.streams
                .end(&self.owner, &self.key, self.generation, End::ReaderGone);
            return Poll::Ready(Ok(StreamResult::Cancelled));
        }
        match self.receiver.poll_recv(cx) {
            Poll::Ready(Some(bytes)) => {
                destination.set_buffer(Some(bytes));
                Poll::Ready(Ok(StreamResult::Completed))
            }
            Poll::Ready(None) => Poll::Ready(Ok(StreamResult::Dropped)),
            Poll::Pending => Poll::Pending,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // HOST-F-85 (part): one queued item and one waiting write bound retained bytes.
    #[tokio::test]
    async fn adv_s460_pending_writes_queue_unbounded() {
        let streams = ReaderStreams::default();
        streams.open("local/provider", "ask/1").unwrap();
        let (reader, mut source) = streams.attach("local/provider", "ask/1", "page-a").unwrap();
        streams.active("local/provider", "ask/1", reader);
        streams
            .write("local/provider", "ask/1", reader, vec![0; MAX_ITEM], 0)
            .await
            .unwrap();
        let mut writers = Vec::new();
        for _ in 0..256 {
            let streams = streams.clone();
            writers.push(tokio::spawn(async move {
                streams
                    .write(
                        "local/provider",
                        "ask/1",
                        reader,
                        vec![1; MAX_ITEM],
                        u32::MAX,
                    )
                    .await
            }));
        }
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        let mut retained = 0_usize;
        while let Ok(Some(item)) = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            source.receiver.recv(),
        )
        .await
        {
            retained += item.len();
        }
        assert!(
            retained <= 2 * MAX_ITEM,
            "a stalled reader retained {retained} bytes behind a one-item channel"
        );
        for writer in writers {
            writer.abort();
        }
    }

    // HOST-F-84 (part): cross-call reader state, replacement and detach.
    #[tokio::test]
    async fn s460_reader_replacement_and_drop_are_events() {
        let streams = ReaderStreams::default();
        streams.open("local/provider", "ask/1").unwrap();
        let (first, old_source) = streams.attach("local/provider", "ask/1", "page-a").unwrap();
        let waiter = {
            let streams = streams.clone();
            tokio::spawn(
                async move { streams.reader_ended("local/provider", "ask/1", first).await },
            )
        };
        tokio::task::yield_now().await;
        let (second, source) = streams.attach("local/provider", "ask/1", "page-b").unwrap();
        assert_ne!(first, second);
        assert_eq!(waiter.await.unwrap(), Ok(End::Replaced));
        drop(old_source);
        streams.close_connection("page-b");
        assert_eq!(
            streams
                .reader_ended("local/provider", "ask/1", second)
                .await,
            Ok(End::ReaderGone)
        );
        drop(source);
    }

    // HOST-F-85 (part): a one-item queue stalls the second write until its bound.
    #[tokio::test(start_paused = true)]
    async fn s460_stalled_writer_times_out_and_owner_is_scoped() {
        let streams = ReaderStreams::default();
        streams.open("local/provider", "ask/1").unwrap();
        let (reader, _source) = streams.attach("local/provider", "ask/1", "page-a").unwrap();
        streams.active("local/provider", "ask/1", reader);
        assert_eq!(
            streams
                .write("local/provider", "ask/1", reader, vec![1], 0)
                .await,
            Ok(())
        );
        let started = tokio::time::Instant::now();
        let writer = {
            let streams = streams.clone();
            tokio::spawn(async move {
                streams
                    .write("local/provider", "ask/1", reader, vec![2], 250)
                    .await
            })
        };
        tokio::task::yield_now().await;
        tokio::time::advance(std::time::Duration::from_millis(250)).await;
        assert_eq!(writer.await.unwrap(), Err(Error::TimedOut));
        assert_eq!(started.elapsed(), std::time::Duration::from_millis(250));
        assert_eq!(
            streams
                .write("local/other", "ask/1", reader, vec![3], 0)
                .await,
            Err(Error::Unknown)
        );
    }

    // HOST-F-84 (part): replacing the page reader wakes a blocked writer.
    #[tokio::test]
    async fn s460_replacement_wakes_blocked_write() {
        let streams = ReaderStreams::default();
        streams.open("local/provider", "ask/1").unwrap();
        let (reader, _source) = streams.attach("local/provider", "ask/1", "page-a").unwrap();
        streams.active("local/provider", "ask/1", reader);
        streams
            .write("local/provider", "ask/1", reader, vec![1], 0)
            .await
            .unwrap();
        let waiter = {
            let streams = streams.clone();
            tokio::spawn(async move {
                streams
                    .write("local/provider", "ask/1", reader, vec![2], 30_000)
                    .await
            })
        };
        tokio::task::yield_now().await;
        let (_replacement, _source) = streams.attach("local/provider", "ask/1", "page-b").unwrap();
        assert_eq!(
            tokio::time::timeout(std::time::Duration::from_secs(5), waiter)
                .await
                .expect("replacement must wake writer")
                .unwrap(),
            Err(Error::Replaced)
        );
    }

    // HOST-F-84 (part): another owner or connection cannot activate a reader.
    #[tokio::test]
    async fn s460_reader_activation_checks_owner_and_connection() {
        let streams = ReaderStreams::default();
        streams.open("local/provider", "ask/1").unwrap();
        let (reader, _source) = streams.attach("local/provider", "ask/1", "page-a").unwrap();
        streams.accept_page("local/other", "page-a", reader);
        streams.accept_page("local/provider", "page-b", reader);
        assert_eq!(
            streams
                .write("local/provider", "ask/1", reader, vec![1], 0)
                .await,
            Err(Error::ReaderGone)
        );
        streams.accept_page("local/provider", "page-a", reader);
        assert_eq!(
            streams
                .write("local/provider", "ask/1", reader, vec![1], 0)
                .await,
            Ok(())
        );
    }

    // HOST-F-85 (part): key grammar, per-owner cap and one-item size refusal.
    #[tokio::test]
    async fn s460_key_cap_and_item_limit() {
        let streams = ReaderStreams::default();
        for key in ["", "a b", "a:b", "é", "a\\b"] {
            assert_eq!(
                streams.open("local/provider", key),
                Err(Error::BadKey),
                "{key}"
            );
        }
        assert_eq!(
            streams.open("local/provider", &"x".repeat(129)),
            Err(Error::BadKey)
        );
        for index in 0..MAX_CHANNELS_PER_MOD {
            streams
                .open("local/provider", &format!("ask/{index}"))
                .unwrap();
        }
        assert_eq!(
            streams.open("local/provider", "ask/extra"),
            Err(Error::TooLarge)
        );
        streams.open("local/other", "ask/extra").unwrap();
        let (reader, _source) = streams.attach("local/provider", "ask/0", "page-a").unwrap();
        streams.accept_page("local/provider", "page-a", reader);
        assert_eq!(
            streams
                .write("local/provider", "ask/0", reader, vec![0; MAX_ITEM + 1], 0)
                .await,
            Err(Error::TooLarge)
        );
        assert_eq!(
            streams
                .write("local/provider", "ask/0", reader, vec![0; MAX_ITEM], 0)
                .await,
            Ok(())
        );
    }

    // HOST-F-84 (part): stale readers, stream drop, explicit close and owner removal.
    #[tokio::test]
    async fn s460_stale_drop_close_and_owner_scope() {
        let streams = ReaderStreams::default();
        streams.open("local/provider", "ask/1").unwrap();
        let (old, _old_source) = streams.attach("local/provider", "ask/1", "page-a").unwrap();
        streams.accept_page("local/provider", "page-a", old);
        let (reader, source) = streams.attach("local/provider", "ask/1", "page-b").unwrap();
        streams.accept_page("local/provider", "page-b", reader);
        assert_eq!(
            streams
                .write("local/provider", "ask/1", old, vec![1], 0)
                .await,
            Err(Error::Replaced)
        );
        assert_eq!(
            streams
                .write("local/other", "ask/1", reader, vec![1], 0)
                .await,
            Err(Error::Unknown)
        );
        streams
            .write("local/provider", "ask/1", reader, vec![1], 0)
            .await
            .unwrap();
        let waiter = {
            let streams = streams.clone();
            tokio::spawn(async move {
                streams
                    .write("local/provider", "ask/1", reader, vec![2], 30_000)
                    .await
            })
        };
        tokio::task::yield_now().await;
        drop(source);
        assert_eq!(
            tokio::time::timeout(std::time::Duration::from_secs(5), waiter)
                .await
                .expect("dropped stream wakes waiting writer")
                .unwrap(),
            Err(Error::ReaderGone)
        );
        assert_eq!(streams.close("local/provider", "ask/1"), Ok(()));
        streams.open("local/provider", "ask/1").unwrap();
        let (next, _source) = streams.attach("local/provider", "ask/1", "page-c").unwrap();
        assert!(next > reader, "generation survives close and reopen");
        let ending = {
            let streams = streams.clone();
            tokio::spawn(async move { streams.reader_ended("local/provider", "ask/1", next).await })
        };
        tokio::task::yield_now().await;
        streams.close_owner("local/provider");
        assert_eq!(
            tokio::time::timeout(std::time::Duration::from_secs(5), ending)
                .await
                .expect("owner removal wakes reader")
                .unwrap(),
            Ok(End::ReaderGone)
        );
    }

    // HOST-F-84 (part): another owner's attaches do not reveal a count in this owner's generation.
    #[tokio::test]
    async fn s460_reader_generation_is_per_owner() {
        let streams = ReaderStreams::default();
        streams.open("local/a", "a").unwrap();
        streams.open("local/b", "b").unwrap();
        let (a1, _) = streams.attach("local/a", "a", "page-a").unwrap();
        for _ in 0..7 {
            streams.attach("local/b", "b", "page-b").unwrap();
        }
        let (a2, _) = streams.attach("local/a", "a", "page-a").unwrap();
        assert_eq!(a2, a1 + 1);
        streams.close("local/a", "a").unwrap();
        streams.open("local/a", "a").unwrap();
        let (a3, _) = streams.attach("local/a", "a", "page-a").unwrap();
        assert_eq!(a3, a2 + 1);
    }

    // HOST-F-84 (part): the one-second wall-clock bound on detach and replacement notices.
    #[tokio::test(start_paused = true)]
    async fn s460_reader_notices_within_one_second() {
        let streams = ReaderStreams::default();
        streams.open("local/provider", "ask/1").unwrap();
        let (first, _source) = streams.attach("local/provider", "ask/1", "page-a").unwrap();
        let first_wait = {
            let streams = streams.clone();
            tokio::spawn(
                async move { streams.reader_ended("local/provider", "ask/1", first).await },
            )
        };
        tokio::task::yield_now().await;
        let start = tokio::time::Instant::now();
        let (second, _source) = streams.attach("local/provider", "ask/1", "page-b").unwrap();
        assert_eq!(first_wait.await.unwrap(), Ok(End::Replaced));
        assert_eq!(start.elapsed(), std::time::Duration::ZERO);

        let second_wait = {
            let streams = streams.clone();
            tokio::spawn(async move {
                streams
                    .reader_ended("local/provider", "ask/1", second)
                    .await
            })
        };
        tokio::task::yield_now().await;
        let start = tokio::time::Instant::now();
        streams.close_connection("page-b");
        assert_eq!(second_wait.await.unwrap(), Ok(End::ReaderGone));
        assert_eq!(start.elapsed(), std::time::Duration::ZERO);
    }
}
