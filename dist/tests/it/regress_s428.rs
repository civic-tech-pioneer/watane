//! S428 user-sim regressions.
use watane_dist::*;

struct Mem(String, Option<WriterState>, usize);
impl StateRef for Mem {
    fn read(&self) -> Result<(String, Option<WriterState>), WriterStateError> {
        Ok((self.0.clone(), self.1.clone()))
    }
    fn compare_and_swap(
        &mut self,
        expected_tip: &str,
        next: &WriterState,
    ) -> Result<String, WriterStateError> {
        assert_eq!(expected_tip, self.0);
        self.0 = format!("{:040x}", next.revision);
        self.1 = Some(next.clone());
        self.2 += 1;
        Ok(self.0.clone())
    }
}

#[test]
fn regress_s428_same_signature_resume_is_refused() {
    let seed = [5u8; 32];
    let key = PublicKey::from_bytes(
        &ring::signature::KeyPair::public_key(
            &ring::signature::Ed25519KeyPair::from_seed_unchecked(&seed).unwrap(),
        )
        .as_ref()
        .try_into()
        .unwrap(),
    )
    .unwrap();
    let body = b"body".to_vec();
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let state = WriterState {
        version: 1,
        controller_repo: "me/controller".into(),
        state_ref: "refs/heads/state".into(),
        control_ref: "refs/heads/control".into(),
        channel: key.to_string(),
        site: "https://site.example/".into(),
        participant_actor_id: 1,
        handoff_key: "07".repeat(32),
        revision: 1,
        last_generation: 0,
        head: None,
        mode: WriterMode::Unattended,
        pending: Some(PendingRelease {
            request_id: "r".into(),
            source_repo: "me/mod".into(),
            source_commit: "a".repeat(40),
            mod_path: "mod".into(),
            artifact_id: "1".into(),
            run_id: 1,
            run_attempt: 1,
            artifact_digest: format!("sha256:{}", "0".repeat(64)),
            package_digest: "0".repeat(64),
            body_hex: hex(&body),
            seq: 0,
            prev: None,
            time: 1,
            site: "https://site.example/".into(),
            signed_entry_hex: None,
        }),
    };
    let signed = watane_log::encode_reserved_release(&seed, key, None, 0, None, 1, &body).unwrap();
    let mut store = Mem("0".repeat(40), Some(state), 0);
    let (tip, st) = transition(&mut store, &"0".repeat(40), 1, |s| {
        s.record_signature(hex(&signed))
    })
    .unwrap();
    let resumed = transition(&mut store, &tip, st.revision, |s| {
        s.record_signature(hex(&signed))
    });
    assert!(
        resumed.is_ok(),
        "resume with the same entry was refused: {resumed:?}"
    );
    assert_eq!(store.2, 1, "same-entry retry must not update the state ref");
}
