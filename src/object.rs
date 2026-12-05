use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    hash::ObjectId,
};

pub enum Kind {
    Document,
    Collection,
}

pub struct TreeEntry {
    kind: Kind,
    name: String,
    id: ObjectId,
}

pub struct Tree {
    entries: Vec<TreeEntry>,
}

impl Tree {
    pub fn encode(&self) {
        todo!();
    }

    pub fn decode(&self) {
        todo!();
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Change {
    Set { key: String, blob: String },
    Delete { key: String },
}

impl Change {
    pub fn key(&self) -> &str {
        match self {
            Change::Set { key, blob: _ } => key,
            Change::Delete { key } => key,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Commit {
    pub version: u32,
    pub parent: Option<String>,
    pub time: u64,
    pub message: String,
    pub changes: Vec<Change>,
}

impl Commit {
    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut canonical = self.clone();
        canonical.changes.sort_by(|a, b| a.key().cmp(b.key()));

        let json = serde_json::to_vec(&canonical)?;

        let mut out = format!("commit {}\0", json.len()).into_bytes();
        out.extend_from_slice(&json);
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let pos = bytes
            .iter()
            .position(|b| *b == 0)
            .ok_or_else(|| Error::Corrupt(String::from("no header terminator")))?;

        let header = std::str::from_utf8(&bytes[..pos])
            .map_err(|_| Error::Corrupt(String::from("header is not utf-8")))?;
        let body = &bytes[pos + 1..];

        let rest = header
            .strip_prefix("commit ")
            .ok_or_else(|| Error::Corrupt(String::from("no commit")))?;
        let length: usize = rest
            .parse()
            .map_err(|_| Error::Corrupt(String::from("not a number")))?;
        if length != body.len() {
            return Err(Error::Corrupt(format!(
                "length mismatch: header says {}, body is {}",
                length,
                body.len()
            )));
        }
        Ok(serde_json::from_slice::<Commit>(body)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_commit() -> Commit {
        Commit {
            version: 1,
            parent: None,
            time: 1_796_378_400,
            message: "seed".into(),
            changes: vec![
                Change::Set {
                    key: "a".into(),
                    blob: "ab12".into(),
                },
                Change::Delete { key: "b".into() },
            ],
        }
    }

    #[test]
    fn round_trip_encode_decode() {
        let sample = sample_commit();

        assert_eq!(Commit::decode(&sample.encode().unwrap()).unwrap(), sample);
    }

    #[test]
    fn encode_canonicalises_change_order() {
        let mut shuffled = sample_commit();
        shuffled.changes.reverse();

        let decoded = Commit::decode(&shuffled.encode().unwrap()).unwrap();

        assert_eq!(decoded, sample_commit());
    }

    #[test]
    fn decode_rejects_malformed_objects() {
        // no NULL byte
        assert!(matches!(
            Commit::decode(b"{\"version\": 1}"),
            Err(Error::Corrupt(_))
        ));

        // valid header, length mismatched
        let mut bytes = sample_commit().encode().unwrap();
        bytes.truncate(bytes.len() - 1);
        assert!(matches!(Commit::decode(&bytes), Err(Error::Corrupt(_))));
    }
}
