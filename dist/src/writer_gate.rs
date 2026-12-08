//! Durable local app publication fence. The controller's authoritative state is
//! checked by the app before it grants a slot; this file records the app's own
//! decision across process restarts.

use crate::writer_state::ClosedAppSlot;
use crate::{AppSlot, ChannelHead, Dist, DistError, EntryId, Exported};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub type AppSlotVerifier = dyn Fn(&AppSlot) -> Result<bool, DistError> + Send + Sync;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
enum Gate {
    Fenced {
        last_generation: Option<u64>,
    },
    App {
        controller: String,
        state_ref: String,
        holder: String,
        generation: u64,
        granted_seq: Option<u64>,
        granted_id: Option<String>,
    },
    Closed {
        controller: String,
        state_ref: String,
        holder: String,
        generation: u64,
        granted_seq: Option<u64>,
        granted_id: Option<String>,
        final_seq: Option<u64>,
        final_id: Option<String>,
    },
}

impl Dist {
    /// Validate and write the site export while the slot is still live, then
    /// durably close it. A missing CI package leaves the slot open for retry.
    pub fn close_app_slot_with_export(
        &self,
        dir: &std::path::Path,
    ) -> Result<(Option<ChannelHead>, Exported), DistError> {
        let _guard = self.own_mutex.lock().expect("own mutex poisoned");
        let gate = self.read_writer_gate()?.ok_or(DistError::AppWriterFenced)?;
        let Gate::App {
            controller,
            state_ref,
            holder,
            generation,
            granted_seq,
            granted_id,
        } = gate
        else {
            if let Gate::Closed {
                final_seq,
                final_id,
                ..
            } = gate
            {
                let export = self.export_unlocked(dir)?;
                return Ok((head_from_parts(final_seq, final_id)?, export));
            }
            return Err(DistError::AppWriterFenced);
        };
        self.verify_slot(&AppSlot {
            controller_repo: controller.clone(),
            state_ref: state_ref.clone(),
            holder: holder.clone(),
            generation,
            granted_head: head_from_parts(granted_seq, granted_id.clone())?,
        })?;
        let own = self.require_identity()?;
        let head = self.log.head(&own)?;
        let export = self.export_unlocked(dir)?;
        self.write_writer_gate(&Gate::Closed {
            controller,
            state_ref,
            holder,
            generation,
            granted_seq,
            granted_id,
            final_seq: head.map(|h| h.seq),
            final_id: head.map(|h| h.id.to_string()),
        })?;
        Ok((head, export))
    }
    pub fn set_app_slot_verifier(&self, verify: std::sync::Arc<AppSlotVerifier>) {
        *self
            .app_slot_verifier
            .lock()
            .expect("slot verifier mutex poisoned") = Some(verify);
    }

    fn verify_slot(&self, slot: &AppSlot) -> Result<(), DistError> {
        let verifier = self
            .app_slot_verifier
            .lock()
            .expect("slot verifier mutex poisoned");
        match verifier.as_ref() {
            Some(verify) if verify(slot)? => Ok(()),
            _ => Err(DistError::AppWriterFenced),
        }
    }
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
            Some(Gate::Closed { .. }) => {
                return Err(DistError::WriterHandoff {
                    cause: "finish the app return first",
                });
            }
        };
        self.write_writer_gate(&Gate::Fenced { last_generation })?;
        Ok(head)
    }

    /// Install one slot only after the app has checked the authenticated
    /// controller state. A closed generation cannot be installed again.
    pub fn grant_app_slot(&self, slot: AppSlot) -> Result<(), DistError> {
        let _guard = self.own_mutex.lock().expect("own mutex poisoned");
        if slot.controller_repo.is_empty() || slot.state_ref.is_empty() || slot.holder.is_empty() {
            return Err(DistError::WriterHandoff {
                cause: "missing controller or holder",
            });
        }
        let last_generation = match self.read_writer_gate()?.ok_or(DistError::AppWriterFenced)? {
            Gate::Fenced { last_generation } => last_generation,
            Gate::Closed { generation, .. } => Some(generation),
            Gate::App { .. } => {
                return Err(DistError::WriterHandoff {
                    cause: "an app slot is already live",
                });
            }
        };
        if last_generation.is_some_and(|last| slot.generation <= last) {
            return Err(DistError::WriterHandoff {
                cause: "slot generation has already closed",
            });
        }
        let own = self.require_identity()?;
        if self.log.head(&own)? != slot.granted_head {
            return Err(DistError::WriterHandoff {
                cause: "granted head differs from local head",
            });
        }
        self.verify_slot(&slot)?;
        self.write_writer_gate(&Gate::App {
            controller: slot.controller_repo,
            state_ref: slot.state_ref,
            holder: slot.holder,
            generation: slot.generation,
            granted_seq: slot.granted_head.map(|h| h.seq),
            granted_id: slot.granted_head.map(|h| h.id.to_string()),
        })
    }

    /// Close the live slot before the app emits a return proof.
    pub fn close_app_slot(&self) -> Result<Option<ChannelHead>, DistError> {
        let _guard = self.own_mutex.lock().expect("own mutex poisoned");
        let gate = self.read_writer_gate()?.ok_or(DistError::AppWriterFenced)?;
        let Gate::App {
            controller,
            state_ref,
            holder,
            generation,
            granted_seq,
            granted_id,
        } = gate
        else {
            if let Gate::Closed {
                final_seq,
                final_id,
                ..
            } = gate
            {
                return head_from_parts(final_seq, final_id);
            }
            return Err(DistError::AppWriterFenced);
        };
        self.verify_slot(&AppSlot {
            controller_repo: controller.clone(),
            state_ref: state_ref.clone(),
            holder: holder.clone(),
            generation,
            granted_head: head_from_parts(granted_seq, granted_id.clone())?,
        })?;
        let own = self.require_identity()?;
        let head = self.log.head(&own)?;
        self.write_writer_gate(&Gate::Closed {
            controller,
            state_ref,
            holder,
            generation,
            granted_seq,
            granted_id,
            final_seq: head.map(|h| h.seq),
            final_id: head.map(|h| h.id.to_string()),
        })?;
        Ok(head)
    }

    pub fn closed_app_slot(&self) -> Result<Option<ClosedAppSlot>, DistError> {
        let _guard = self.own_mutex.lock().expect("own mutex poisoned");
        let Some(Gate::Closed {
            controller,
            state_ref,
            holder,
            generation,
            granted_seq,
            granted_id,
            final_seq,
            final_id,
        }) = self.read_writer_gate()?
        else {
            return Ok(None);
        };
        Ok(Some(ClosedAppSlot {
            slot: AppSlot {
                controller_repo: controller,
                state_ref,
                holder,
                generation,
                granted_head: head_from_parts(granted_seq, granted_id)?,
            },
            final_head: head_from_parts(final_seq, final_id)?,
        }))
    }

    pub(crate) fn require_app_writer_slot(&self) -> Result<(), DistError> {
        match self.read_writer_gate()? {
            None => Ok(()),
            Some(Gate::Fenced { .. }) => Err(DistError::AppWriterFenced),
            Some(Gate::Closed { .. }) => Err(DistError::AppWriterFenced),
            Some(Gate::App {
                controller,
                state_ref,
                holder,
                generation,
                granted_seq,
                granted_id,
            }) => {
                let granted_head = head_from_parts(granted_seq, granted_id)?;
                self.verify_slot(&AppSlot {
                    controller_repo: controller,
                    state_ref,
                    holder,
                    generation,
                    granted_head,
                })
            }
        }
    }
}

fn head_from_parts(seq: Option<u64>, id: Option<String>) -> Result<Option<ChannelHead>, DistError> {
    match (seq, id) {
        (Some(seq), Some(id)) => Ok(Some(ChannelHead {
            seq,
            id: id
                .parse::<EntryId>()
                .map_err(|_| DistError::WriterHandoff {
                    cause: "corrupt persisted head",
                })?,
        })),
        (None, None) => Ok(None),
        _ => Err(DistError::WriterHandoff {
            cause: "corrupt persisted head",
        }),
    }
}

#[cfg(test)]
mod tests {
    use crate::{AppSlot, Confirm, Decision, Dist, DistError, Options, SignRequest};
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
        let slot = AppSlot {
            controller_repo: "controller".into(),
            state_ref: "refs/heads/state".into(),
            holder: "holder".into(),
            generation: 1,
            granted_head: None,
        };
        assert!(matches!(
            dist.grant_app_slot(slot.clone()),
            Err(DistError::AppWriterFenced)
        ));
        dist.set_app_slot_verifier(Arc::new(|_| Ok(true)));
        dist.grant_app_slot(slot.clone()).unwrap();
        dist.set_app_slot_verifier(Arc::new(|_| Ok(false)));
        assert!(matches!(
            dist.set_name("Name"),
            Err(DistError::AppWriterFenced)
        ));
        dist.set_app_slot_verifier(Arc::new(|_| Ok(true)));
        assert!(dist.close_app_slot().unwrap().is_none());
        assert!(matches!(
            dist.grant_app_slot(slot),
            Err(DistError::WriterHandoff { .. })
        ));
    }

    #[test]
    fn closed_slot_blocks_append_and_preserves_return_record() {
        let home = tempfile::tempdir().unwrap();
        let dist = open(home.path());
        dist.fence_app_publication().unwrap();
        dist.set_app_slot_verifier(Arc::new(|_| Ok(true)));
        dist.grant_app_slot(AppSlot {
            controller_repo: "owner/controller".into(),
            state_ref: "refs/heads/state".into(),
            holder: "device".into(),
            generation: 1,
            granted_head: None,
        })
        .unwrap();
        dist.close_app_slot().unwrap();
        assert!(matches!(
            dist.set_name("Name"),
            Err(DistError::AppWriterFenced)
        ));
        let closed = dist.closed_app_slot().unwrap().unwrap();
        assert_eq!(closed.slot.generation, 1);
        assert!(closed.final_head.is_none());
    }

    #[test]
    fn verifier_failure_after_confirmation_refuses_append() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        struct Yes;
        impl Confirm for Yes {
            fn confirm(&self, _: &SignRequest) -> Decision {
                Decision::Approve
            }
        }
        let home = tempfile::tempdir().unwrap();
        let dist = Dist::open(home.path(), Arc::new(Yes), Options::default()).unwrap();
        let checks = Arc::new(AtomicUsize::new(0));
        dist.fence_app_publication().unwrap();
        let checks_for_verify = Arc::clone(&checks);
        dist.set_app_slot_verifier(Arc::new(move |_| {
            Ok(checks_for_verify.fetch_add(1, Ordering::SeqCst) < 2)
        }));
        dist.grant_app_slot(AppSlot {
            controller_repo: "owner/controller".into(),
            state_ref: "refs/heads/state".into(),
            holder: "device".into(),
            generation: 1,
            granted_head: None,
        })
        .unwrap();
        assert!(matches!(
            dist.set_name("Name"),
            Err(DistError::AppWriterFenced)
        ));
        assert!(dist.own().unwrap().head.is_none());
    }

    #[test]
    fn verifier_error_cause_is_preserved() {
        let home = tempfile::tempdir().unwrap();
        let dist = open(home.path());
        dist.fence_app_publication().unwrap();
        dist.set_app_slot_verifier(Arc::new(|_| {
            Err(DistError::WriterHandoff {
                cause: "controller unreachable",
            })
        }));
        let error = dist
            .grant_app_slot(AppSlot {
                controller_repo: "owner/controller".into(),
                state_ref: "refs/heads/state".into(),
                holder: "device".into(),
                generation: 1,
                granted_head: None,
            })
            .unwrap_err();
        assert!(matches!(
            error,
            DistError::WriterHandoff {
                cause: "controller unreachable"
            }
        ));
    }
}
