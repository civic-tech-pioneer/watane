//! Participant-controlled app handoff proofs. These signatures are in a control
//! domain separate from channel entries and cannot be decoded as entries.

use ring::signature::{Ed25519KeyPair, KeyPair};
use std::path::Path;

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
    #[cfg(test)]
    pub(crate) fn verify(&self, handoff: &Handoff) -> bool {
        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, self.public_key)
            .verify(&handoff.signing_bytes(), &self.signature)
            .is_ok()
    }
}

pub(crate) fn load_or_create_seed(home: &Path) -> std::io::Result<[u8; 32]> {
    let dir = home.join("handoff");
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
        let metadata = std::fs::symlink_metadata(&dir)?;
        if !metadata.file_type().is_dir() || metadata.permissions().mode() & 0o077 != 0 {
            return Err(std::io::Error::other("handoff directory is not private"));
        }
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("key");
    match std::fs::symlink_metadata(&path) {
        Ok(meta) => {
            if !meta.file_type().is_file() {
                return Err(std::io::Error::other("handoff key is not a regular file"));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if meta.permissions().mode() & 0o077 != 0 {
                    return Err(std::io::Error::other("handoff key is not private"));
                }
            }
            std::fs::read(path)?
                .try_into()
                .map_err(|_| std::io::Error::other("invalid handoff key"))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut seed = [0; 32];
            getrandom::fill(&mut seed).map_err(|e| std::io::Error::other(e.to_string()))?;
            let mut opts = std::fs::OpenOptions::new();
            opts.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600)
            };
            let mut file = opts.open(&path)?;
            use std::io::Write;
            file.write_all(&seed)?;
            file.sync_all()?;
            Ok(seed)
        }
        Err(e) => Err(e),
    }
}

pub(crate) fn public_key_hex(seed: &[u8; 32]) -> Result<String, ring::error::KeyRejected> {
    let key = Ed25519KeyPair::from_seed_unchecked(seed)?;
    Ok(key
        .public_key()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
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

    // #506 AC2: the literal is the Ed25519 public key of seed [7;32], computed
    // outside this code (python `cryptography`, checked against the issue).
    #[test]
    fn ac2_public_key_hex_known_answer() {
        assert_eq!(
            public_key_hex(&[7; 32]).unwrap(),
            "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c"
        );
    }

    #[test]
    fn s428_enroll_wire_known_answer_matches_dist() {
        // Generated independently from the canonical control-domain wire format.
        let enroll = Handoff::Enroll {
            controller: "me/controller".into(),
            channel: "abc".into(),
            state_revision: None,
            head: None,
        };
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(
            hex(&enroll.signing_bytes()),
            "776174616e652f6368616e6e656c2d68616e646f66662f310000000006656e726f6c6c0000000d6d652f636f6e74726f6c6c6572000000036162630000"
        );
        let proof = enroll.sign(&[7; 32]).unwrap();
        assert_eq!(
            hex(&proof.public_key),
            "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c"
        );
        assert_eq!(
            hex(&proof.signature),
            "60b49513620f53ef8fa56727fc79c11f9cd1214fdb6d4cda6f0723ffc30f90ffd24b27d9f70d76df5145caae6783c2f94734db0a36b34cafa8f58587e2d5ae08"
        );
    }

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
        assert_eq!(
            proof,
            returned.sign(&seed).unwrap(),
            "re-export after restart must give the same proof"
        );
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
