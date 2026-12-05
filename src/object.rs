use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    hash::ObjectId,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Document,
    Collection,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TreeEntry {
    kind: Kind,
    name: String,
    id: ObjectId,
}

impl TreeEntry {
    pub fn new(kind: Kind, name: impl Into<String>, id: ObjectId) -> Self {
        TreeEntry {
            kind,
            name: name.into(),
            id,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn id(&self) -> ObjectId {
        self.id
    }

    pub fn kind(&self) -> &Kind {
        &self.kind
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    entries: Vec<TreeEntry>,
}

impl Tree {
    pub fn new() -> Self {
        Tree {
            entries: Vec::<TreeEntry>::new(),
        }
    }

    pub fn push(&mut self, entry: TreeEntry) {
        self.entries.push(entry);
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut canonical = self.clone();
        canonical.entries.sort_by(|a, b| a.name.cmp(&b.name));

        let mut body = Vec::<u8>::new();
        for entry in canonical.entries.iter() {
            let mode: &[u8] = match entry.kind {
                Kind::Document => b"100644",
                Kind::Collection => b"40000",
            };
            body.extend_from_slice(mode);
            body.push(b' ');
            body.extend_from_slice(entry.name.as_bytes());
            body.push(0);

            let raw_id: &[u8; 20] = entry.id.as_ref();
            body.extend_from_slice(raw_id);
        }

        let mut out = format!("tree {}\0", body.len()).into_bytes();
        out.extend_from_slice(&body);
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let header_end = bytes
            .iter()
            .position(|b| *b == 0)
            .ok_or_else(|| Error::Corrupt(String::from("no header terminator")))?;

        let header = std::str::from_utf8(&bytes[..header_end])
            .map_err(|_| Error::Corrupt(String::from("header is not utf-8")))?;
        let rest = header
            .strip_prefix("tree ")
            .ok_or_else(|| Error::Corrupt(String::from("not a tree object")))?;
        let length: usize = rest
            .parse()
            .map_err(|_| Error::Corrupt(String::from("header length is not a number")))?;

        let body = &bytes[header_end + 1..];
        if length != body.len() {
            return Err(Error::Corrupt(format!(
                "length mismatch: header says {}, body is {}",
                length,
                body.len()
            )));
        }

        let mut tree = Tree::new();
        let mut cursor = 0;
        while cursor < body.len() {
            let space = body[cursor..]
                .iter()
                .position(|b| *b == b' ')
                .ok_or_else(|| Error::Corrupt(String::from("no mode separator")))?;
            let mode_end = cursor + space;
            let mode = std::str::from_utf8(&body[cursor..mode_end])
                .map_err(|_| Error::Corrupt(String::from("mode is not utf-8")))?;
            let kind = match mode {
                "100644" => Kind::Document,
                "40000" => Kind::Collection,
                _ => return Err(Error::Corrupt(format!("invalid mode '{mode}'"))),
            };

            let name_start = mode_end + 1;
            let nul = body[name_start..]
                .iter()
                .position(|b| *b == 0)
                .ok_or_else(|| Error::Corrupt(String::from("no name terminator")))?;
            let name_end = name_start + nul;
            let name = std::str::from_utf8(&body[name_start..name_end])
                .map_err(|_| Error::Corrupt(String::from("name is not utf-8")))?
                .to_string();

            let id_start = name_end + 1;
            let id_end = id_start + 20;
            if id_end > body.len() {
                return Err(Error::Corrupt(format!("truncated id after name '{name}'")));
            }
            let mut raw_id = [0u8; 20];
            raw_id.copy_from_slice(&body[id_start..id_end]);

            tree.entries.push(TreeEntry {
                kind,
                name,
                id: ObjectId::from(&raw_id),
            });
            cursor = id_end;
        }

        Ok(tree)
    }

    pub fn entries(&self) -> &[TreeEntry] {
        &self.entries
    }

    pub fn get(&self, name: &str) -> Option<&TreeEntry> {
        self.entries.iter().find(|e| e.name == name)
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

#[derive(Clone, Debug, PartialEq)]
pub struct Identity {
    pub name: String,
    pub email: String,
    pub time: u64,
    pub offset: String,
}

impl Identity {
    fn encode(&self, out: &mut String) {
        out.push_str(&format!(
            "{} <{}> {} {}\n",
            self.name, self.email, self.time, self.offset
        ));
    }

    fn decode(value: &str) -> Result<Self> {
        let open = value
            .rfind('<')
            .ok_or_else(|| Error::Corrupt(String::from("identity has no '<'")))?;
        let close = value[open..]
            .find('>')
            .map(|i| open + i)
            .ok_or_else(|| Error::Corrupt(String::from("identity has no '>'")))?;

        let name = value[..open].trim_end().to_string();
        let email = value[open + 1..close].to_string();
        let rest = value[close + 1..].trim();

        let (time, offset) = rest
            .split_once(' ')
            .ok_or_else(|| Error::Corrupt(String::from("identity has no timestamp")))?;
        let time: u64 = time
            .parse()
            .map_err(|_| Error::Corrupt(format!("identity timestamp '{time}' is not a number")))?;

        Ok(Identity {
            name,
            email,
            time,
            offset: offset.to_string(),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Commit {
    pub tree: String,
    pub parent: Option<String>,
    pub author: Identity,
    pub committer: Identity,
    pub message: String,
}

impl Commit {
    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut body = String::new();

        body.push_str(&format!("tree {}\n", self.tree));
        if let Some(parent) = &self.parent {
            body.push_str(&format!("parent {parent}\n"));
        }
        body.push_str("author ");
        self.author.encode(&mut body);
        body.push_str("committer ");
        self.committer.encode(&mut body);
        body.push('\n');
        body.push_str(&self.message);
        if !self.message.ends_with('\n') {
            body.push('\n');
        }

        let mut out = format!("commit {}\0", body.len()).into_bytes();
        out.extend_from_slice(body.as_bytes());
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let nul = bytes
            .iter()
            .position(|b| *b == 0)
            .ok_or_else(|| Error::Corrupt(String::from("no header terminator")))?;

        let header = std::str::from_utf8(&bytes[..nul])
            .map_err(|_| Error::Corrupt(String::from("header is not utf-8")))?;
        let body = &bytes[nul + 1..];

        let rest = header
            .strip_prefix("commit ")
            .ok_or_else(|| Error::Corrupt(String::from("not a commit object")))?;
        let length: usize = rest
            .parse()
            .map_err(|_| Error::Corrupt(String::from("header length is not a number")))?;
        if length != body.len() {
            return Err(Error::Corrupt(format!(
                "length mismatch: header says {length}, body is {}",
                body.len()
            )));
        }

        let text = std::str::from_utf8(body)
            .map_err(|_| Error::Corrupt(String::from("commit body is not utf-8")))?;
        let (header_block, message) = text.split_once("\n\n").ok_or_else(|| {
            Error::Corrupt(String::from("commit has no header/message separator"))
        })?;

        let mut tree = None;
        let mut parent = None;
        let mut author = None;
        let mut committer = None;

        for line in header_block.lines() {
            let (key, value) = line
                .split_once(' ')
                .ok_or_else(|| Error::Corrupt(format!("malformed header line '{line}'")))?;
            match key {
                "tree" => tree = Some(value.to_string()),
                "parent" => parent = Some(value.to_string()),
                "author" => author = Some(Identity::decode(value)?),
                "committer" => committer = Some(Identity::decode(value)?),
                _ => {}
            }
        }

        Ok(Commit {
            tree: tree.ok_or_else(|| Error::Corrupt(String::from("commit has no tree")))?,
            parent,
            author: author.ok_or_else(|| Error::Corrupt(String::from("commit has no author")))?,
            committer: committer
                .ok_or_else(|| Error::Corrupt(String::from("commit has no committer")))?,
            message: message.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::hash;

    fn identity() -> Identity {
        Identity {
            name: "Thijs".into(),
            email: "thijs@example.com".into(),
            time: 1_796_378_400,
            offset: "+0000".into(),
        }
    }

    fn sample_commit() -> Commit {
        Commit {
            tree: "0e31991d16c7a95bf8f46f1714025f6e67b5e867".into(),
            parent: None,
            author: identity(),
            committer: identity(),
            message: "seed\n".into(),
        }
    }

    #[test]
    fn round_trip_encode_decode() {
        let sample = sample_commit();

        assert_eq!(Commit::decode(&sample.encode().unwrap()).unwrap(), sample);
    }

    #[test]
    fn decode_rejects_malformed_objects() {
        assert!(matches!(
            Commit::decode(b"{\"version\": 1}"),
            Err(Error::Corrupt(_))
        ));

        let mut bytes = sample_commit().encode().unwrap();
        bytes.truncate(bytes.len() - 1);
        assert!(matches!(Commit::decode(&bytes), Err(Error::Corrupt(_))));
    }

    fn sample_tree() -> Tree {
        let mut tree = Tree::new();
        tree.push(TreeEntry {
            kind: Kind::Document,
            name: "anna".into(),
            id: hash(b"anna-document"),
        });
        tree.push(TreeEntry {
            kind: Kind::Document,
            name: "bob".into(),
            id: hash(b"bob-document"),
        });
        tree.push(TreeEntry {
            kind: Kind::Collection,
            name: "users".into(),
            id: hash(b"users-collection"),
        });
        tree
    }

    #[test]
    fn tree_round_trip() {
        let sample = sample_tree();

        assert_eq!(Tree::decode(&sample.encode().unwrap()).unwrap(), sample);
    }

    #[test]
    fn tree_encode_canonicalises_entry_order() {
        let mut shuffled = sample_tree();
        shuffled.entries.reverse();

        let decoded = Tree::decode(&shuffled.encode().unwrap()).unwrap();

        assert_eq!(decoded, sample_tree());
    }

    #[test]
    fn tree_encodes_ids_as_twenty_raw_bytes() {
        let bytes = sample_tree().encode().unwrap();

        assert_eq!(bytes.len(), 103);
        assert!(bytes.starts_with(b"tree 95\0"));

        let hex_of_anna = hash(b"anna-document").to_string();
        assert!(
            !bytes
                .windows(hex_of_anna.len())
                .any(|w| w == hex_of_anna.as_bytes()),
            "tree contains the hex form of an id"
        );

        assert!(bytes.windows(4).any(|w| w == b"anna"));
    }

    #[test]
    fn tree_empty_is_valid() {
        let encoded = Tree::new().encode().unwrap();

        assert_eq!(encoded, b"tree 0\0");
        assert_eq!(Tree::decode(&encoded).unwrap(), Tree::new());
    }

    #[test]
    fn tree_decode_rejects_truncated_id() {
        let mut bytes = b"tree 22\0".to_vec();
        bytes.extend_from_slice(b"100644");
        bytes.push(b' ');
        bytes.extend_from_slice(b"anna");
        bytes.push(0);
        bytes.extend_from_slice(&[0xaa; 10]);

        assert!(matches!(Tree::decode(&bytes), Err(Error::Corrupt(_))));
    }

    #[test]
    fn tree_decode_rejects_malformed_objects() {
        let good = sample_tree().encode().unwrap();

        let mut short = good.clone();
        short.pop();
        assert!(matches!(Tree::decode(&short), Err(Error::Corrupt(_))));

        let bad_mode = b"tree 27\0100755 anna\0aaaaaaaaaaaaaaaaaaaa";
        assert!(matches!(Tree::decode(bad_mode), Err(Error::Corrupt(_))));

        assert!(matches!(
            Tree::decode(b"100644 anna\0"),
            Err(Error::Corrupt(_))
        ));
    }
}
