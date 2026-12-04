use std::str::FromStr;

use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ObjectId([u8; 32]);

impl std::fmt::Display for ObjectId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", hex::encode(self.0))
    }
}

impl FromStr for ObjectId {
    type Err = crate::error::Error;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bytes = hex::decode(s).map_err(|_| crate::error::Error::InvalidId(s.to_string()))?;
        let bytes = <[u8; 32]>::try_from(bytes)
            .map_err(|_| crate::error::Error::InvalidId(s.to_string()))?;
        Ok(ObjectId(bytes))
    }
}

pub fn hash(bytes: &[u8]) -> ObjectId {
    let digest = Sha256::digest(bytes);
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    ObjectId(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal() {
        assert_eq!(hash(b"hello"), hash(b"hello"));
    }

    #[test]
    fn n_equal() {
        assert!(!(hash(b"") == hash(b"hello")));
        assert!(!(hash(b"hello") == hash(b"hellob")));
    }

    #[test]
    fn known() {
        let sha_hello: ObjectId =
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
                .parse()
                .unwrap();
        assert_eq!(hash(b"hello"), sha_hello);
    }

    #[test]
    fn round_trip() {
        let id: ObjectId = hash(b"test");
        assert_eq!(id.to_string().parse::<ObjectId>().unwrap(), id);
    }

    #[test]
    fn hex_shape() {
        let id: ObjectId = hash(b"test");
        let s: String = id.to_string();
        assert_eq!(s.len(), 64);
        assert!(
            s.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        )
    }

    #[test]
    fn parse_rejects_non_hex() {
        assert!("nothex".parse::<ObjectId>().is_err());
        assert!("abc".parse::<ObjectId>().is_err());
        assert!("".parse::<ObjectId>().is_err());
    }

    #[test]
    fn parse_rejects_wrong_length() {
        assert!("abcd".parse::<ObjectId>().is_err());
        assert!("00".repeat(33).parse::<ObjectId>().is_err());
    }
}
