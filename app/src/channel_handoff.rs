//! Participant-controlled app handoff proofs. These signatures are in a control
//! domain separate from channel entries and cannot be decoded as entries.

use ring::signature::{Ed25519KeyPair, KeyPair};

const DOMAIN: &[u8] = b"watane/channel-handoff/1\0";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Handoff {
    Enroll {
        controller: String,
        channel: String,
        state_revision: Option<String>,
        head: Option<String>,
    },
    Return {
        controller: String,
        channel: String,
        holder: String,
        generation: u64,
        granted_head: Option<String>,
        final_head: Option<String>,
    },
}

impl Handoff {
    /// Length-prefix every field so no two handoffs share signing bytes.
    pub(crate) fn signing_bytes(&self) -> Vec<u8> {
        let mut bytes = DOMAIN.to_vec();
        match self {
            Self::Enroll {
                controller,
                channel,
                state_revision,
                head,
            } => {
                field(&mut bytes, b"enroll");
                field(&mut bytes, controller.as_bytes());
                field(&mut bytes, channel.as_bytes());
                optional(&mut bytes, state_revision.as_deref());
                optional(&mut bytes, head.as_deref());
            }
            Self::Return {
                controller,
                channel,
                holder,
                generation,
                granted_head,
                final_head,
            } => {
                field(&mut bytes, b"return");
                field(&mut bytes, controller.as_bytes());
                field(&mut bytes, channel.as_bytes());
                field(&mut bytes, holder.as_bytes());
                field(&mut bytes, &generation.to_be_bytes());
                optional(&mut bytes, granted_head.as_deref());
                optional(&mut bytes, final_head.as_deref());
            }
        }
        bytes
    }

    pub(crate) fn sign(&self, seed: &[u8; 32]) -> Result<Proof, ring::error::KeyRejected> {
        let key = Ed25519KeyPair::from_seed_unchecked(seed)?;
        Ok(Proof {
            public_key: key
                .public_key()
                .as_ref()
                .try_into()
                .expect("Ed25519 key is 32 bytes"),
            signature: key
                .sign(&self.signing_bytes())
                .as_ref()
                .try_into()
                .expect("Ed25519 signature is 64 bytes"),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Proof {
    pub(crate) public_key: [u8; 32],
    pub(crate) signature: [u8; 64],
}

impl Proof {
    pub(crate) fn verify(&self, handoff: &Handoff) -> bool {
        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, self.public_key)
            .verify(&handoff.signing_bytes(), &self.signature)
            .is_ok()
    }
}

fn field(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(&(value.len() as u32).to_be_bytes());
    out.extend_from_slice(value);
}

fn optional(out: &mut Vec<u8>, value: Option<&str>) {
    match value {
        Some(value) => {
            out.push(1);
            field(out, value.as_bytes());
        }
        None => out.push(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proof_binds_revision_kind_and_generation() {
        let seed = [7; 32];
        let enroll = Handoff::Enroll {
            controller: "owner/repo".into(),
            channel: "publisher".into(),
            state_revision: Some("abc".into()),
            head: None,
        };
        let proof = enroll.sign(&seed).unwrap();
        assert!(proof.verify(&enroll));
        let changed = Handoff::Enroll {
            controller: "owner/repo".into(),
            channel: "publisher".into(),
            state_revision: Some("def".into()),
            head: None,
        };
        assert!(!proof.verify(&changed));
        let returned = Handoff::Return {
            controller: "owner/repo".into(),
            channel: "publisher".into(),
            holder: "app".into(),
            generation: 1,
            granted_head: None,
            final_head: None,
        };
        let proof = returned.sign(&seed).unwrap();
        assert!(proof.verify(&returned));
        let changed = Handoff::Return {
            controller: "owner/repo".into(),
            channel: "publisher".into(),
            holder: "app".into(),
            generation: 2,
            granted_head: None,
            final_head: None,
        };
        assert!(!proof.verify(&changed));
        assert_ne!(enroll.signing_bytes(), returned.signing_bytes());
    }
}
