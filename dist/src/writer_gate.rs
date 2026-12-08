//! Durable local app publication fence. The controller's authoritative state is
//! checked by the app before it grants a slot; this file records the app's own
//! decision across process restarts.

use crate::{ChannelHead, Dist, DistError};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
enum Gate {
    Fenced {
        last_generation: Option<u64>,
    },
    App {
        controller: String,
        holder: String,
        generation: u64,
        granted_seq: Option<u64>,
        granted_id: Option<String>,
    },
}

impl Dist {
    fn gate_path(&self) -> PathBuf {
        self.home.join("dist").join("app-writer.json")
    }

    fn read_writer_gate(&self) -> Result<Option<Gate>, DistError> {
        let path = self.gate_path();
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if !meta.file_type().is_file() => {
                return Err(DistError::Corrupt {
                    path,
                    cause: "app writer gate is not a regular file".into(),
                });
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(DistError::Io { path, source }),
        }
        super::read_json(&path)
    }

    fn write_writer_gate(&self, gate: &Gate) -> Result<(), DistError> {
        use std::io::Write;
        let path = self.gate_path();
        let dir = path.parent().expect("gate has a parent");
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|source| DistError::Io {
            path: path.clone(),
            source,
        })?;
        let bytes = serde_json::to_vec(gate).map_err(|e| DistError::Corrupt {
            path: path.clone(),
            cause: e.to_string(),
        })?;
        tmp.write_all(&bytes)
            .and_then(|_| tmp.as_file().sync_all())
            .map_err(|source| DistError::Io {
                path: path.clone(),
                source,
            })?;
        tmp.persist(&path).map_err(|e| DistError::Io {
            path: path.clone(),
            source: e.error,
        })?;
        std::fs::File::open(dir)
            .and_then(|f| f.sync_all())
            .map_err(|source| DistError::Io { path, source })?;
        Ok(())
    }

    /// Persist the app's enrollment fence before exporting its signed head.
    pub fn fence_app_publication(&self) -> Result<Option<ChannelHead>, DistError> {
        let _guard = self.own_mutex.lock().expect("own mutex poisoned");
        let own = self.require_identity()?;
        let head = self.log.head(&own)?;
        let last_generation = match self.read_writer_gate()? {
            None => None,
            Some(Gate::Fenced { last_generation }) => last_generation,
            Some(Gate::App { .. }) => {
                return Err(DistError::WriterHandoff {
                    cause: "close the app slot first",
                });
            }
        };
        self.write_writer_gate(&Gate::Fenced { last_generation })?;
        Ok(head)
    }

    /// Install one slot only after the app has checked the authenticated
    /// controller state. A closed generation cannot be installed again.
    #[allow(
        dead_code,
        reason = "reserved for the authenticated controller-state reader"
    )]
    pub(crate) fn grant_app_slot(
        &self,
        controller: &str,
        holder: &str,
        generation: u64,
        granted_head: Option<ChannelHead>,
    ) -> Result<(), DistError> {
        let _guard = self.own_mutex.lock().expect("own mutex poisoned");
        if controller.is_empty() || holder.is_empty() {
            return Err(DistError::WriterHandoff {
                cause: "missing controller or holder",
            });
        }
        let Gate::Fenced { last_generation } =
            self.read_writer_gate()?.ok_or(DistError::AppWriterFenced)?
        else {
            return Err(DistError::WriterHandoff {
                cause: "an app slot is already live",
            });
        };
        if last_generation.is_some_and(|last| generation <= last) {
            return Err(DistError::WriterHandoff {
                cause: "slot generation has already closed",
            });
        }
        let own = self.require_identity()?;
        if self.log.head(&own)? != granted_head {
            return Err(DistError::WriterHandoff {
                cause: "granted head differs from local head",
            });
        }
        self.write_writer_gate(&Gate::App {
            controller: controller.into(),
            holder: holder.into(),
            generation,
            granted_seq: granted_head.map(|h| h.seq),
            granted_id: granted_head.map(|h| h.id.to_string()),
        })
    }

    /// Close the live slot before the app emits a return proof.
    #[allow(
        dead_code,
        reason = "reserved for the authenticated controller-state reader"
    )]
    pub(crate) fn close_app_slot(&self) -> Result<Option<ChannelHead>, DistError> {
        let _guard = self.own_mutex.lock().expect("own mutex poisoned");
        let Gate::App { generation, .. } =
            self.read_writer_gate()?.ok_or(DistError::AppWriterFenced)?
        else {
            return Err(DistError::AppWriterFenced);
        };
        let own = self.require_identity()?;
        let head = self.log.head(&own)?;
        self.write_writer_gate(&Gate::Fenced {
            last_generation: Some(generation),
        })?;
        Ok(head)
    }

    pub(crate) fn require_app_writer_slot(&self) -> Result<(), DistError> {
        match self.read_writer_gate()? {
            None => Ok(()),
            // A live controller slot is never inferred from this local record alone.
            // The authenticated protected-state read must be wired here first.
            Some(Gate::App { .. } | Gate::Fenced { .. }) => Err(DistError::AppWriterFenced),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Confirm, Decision, Dist, DistError, Options, SignRequest};
    use std::sync::Arc;

    struct NoConfirm;
    impl Confirm for NoConfirm {
        fn confirm(&self, _: &SignRequest) -> Decision {
            panic!("a fenced app must not reach confirmation");
        }
    }

    fn open(home: &std::path::Path) -> Dist {
        Dist::open(home, Arc::new(NoConfirm), Options::default()).unwrap()
    }

    #[test]
    fn enrollment_fence_survives_restart_and_blocks_app_signing() {
        let home = tempfile::tempdir().unwrap();
        let dist = open(home.path());
        assert!(dist.fence_app_publication().unwrap().is_none());
        assert!(matches!(
            dist.set_name("Name"),
            Err(DistError::AppWriterFenced)
        ));
        drop(dist);
        let dist = open(home.path());
        assert!(matches!(
            dist.set_name("Name"),
            Err(DistError::AppWriterFenced)
        ));
    }

    #[test]
    fn local_record_cannot_authorize_controller_slot_without_remote_check() {
        let home = tempfile::tempdir().unwrap();
        let dist = open(home.path());
        dist.fence_app_publication().unwrap();
        dist.grant_app_slot("controller", "holder", 1, None)
            .unwrap();
        assert!(matches!(
            dist.set_name("Name"),
            Err(DistError::AppWriterFenced)
        ));
        assert!(dist.close_app_slot().unwrap().is_none());
        assert!(matches!(
            dist.grant_app_slot("controller", "holder", 1, None),
            Err(DistError::WriterHandoff { .. })
        ));
    }
}
