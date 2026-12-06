//! Minimal DER encoder for the exact CMS/X.509 structures this crate emits,
//! plus a tiny TLV reader used to pull the issuer and serial out of a cert.
//!
//! مُرمِّز DER مبسّط للبنى التي تنتجها هذه المكتبة فقط، مع قارئ TLV صغير
//! لاستخراج issuer و serial من الشهادة.

fn len_bytes(n: usize) -> Vec<u8> {
    if n < 0x80 {
        vec![n as u8]
    } else {
        let mut b = Vec::new();
        let mut v = n;
        while v > 0 {
            b.push((v & 0xff) as u8);
            v >>= 8;
        }
        b.reverse();
        let mut out = vec![0x80 | b.len() as u8];
        out.extend_from_slice(&b);
        out
    }
}

fn concat(parts: &[&[u8]]) -> Vec<u8> {
    let mut o = Vec::new();
    for p in parts {
        o.extend_from_slice(p);
    }
    o
}

pub fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    out.extend_from_slice(&len_bytes(content.len()));
    out.extend_from_slice(content);
    out
}

pub fn seq(parts: &[&[u8]]) -> Vec<u8> {
    tlv(0x30, &concat(parts))
}

/// DER SET OF: elements sorted by their encoded bytes.
pub fn set_of(mut encoded_parts: Vec<Vec<u8>>) -> Vec<u8> {
    encoded_parts.sort();
    let refs: Vec<&[u8]> = encoded_parts.iter().map(|v| v.as_slice()).collect();
    tlv(0x31, &concat(&refs))
}

fn oid_content(arcs: &[u64]) -> Vec<u8> {
    assert!(arcs.len() >= 2);
    assert!(arcs[0] <= 2 && arcs[1] < 40);
    let mut out = vec![(40 * arcs[0] + arcs[1]) as u8];
    for &a in &arcs[2..] {
        let mut buf = vec![(a & 0x7f) as u8];
        let mut v = a >> 7;
        while v > 0 {
            buf.push(0x80 | (v & 0x7f) as u8);
            v >>= 7;
        }
        buf.reverse();
        out.extend_from_slice(&buf);
    }
    out
}

pub fn oid(arcs: &[u64]) -> Vec<u8> {
    tlv(0x06, &oid_content(arcs))
}

pub fn null() -> Vec<u8> {
    vec![0x05, 0x00]
}

pub fn octet(data: &[u8]) -> Vec<u8> {
    tlv(0x04, data)
}

/// Positive INTEGER from a big-endian magnitude.
pub fn integer_be(magnitude: &[u8]) -> Vec<u8> {
    let mut v: Vec<u8> = magnitude.to_vec();
    while v.len() > 1 && v[0] == 0 {
        v.remove(0);
    }
    if v[0] & 0x80 != 0 {
        v.insert(0, 0);
    }
    tlv(0x02, &v)
}

pub fn integer_u32(n: u32) -> Vec<u8> {
    integer_be(&n.to_be_bytes())
}

/// [n] EXPLICIT/constructed context wrapper (0xA0 + n).
pub fn context(tag_no: u8, inner: &[u8]) -> Vec<u8> {
    tlv(0xA0 + tag_no, inner)
}

/// Read one TLV at the start of `input`; returns (tag, content, rest).
pub fn read_tlv(input: &[u8]) -> anyhow::Result<(u8, &[u8], &[u8])> {
    if input.len() < 2 {
        anyhow::bail!("DER: truncated header");
    }
    let tag = input[0];
    let b = input[1] as usize;
    let (len, hdr) = if b & 0x80 == 0 {
        (b, 2)
    } else {
        let n = b & 0x7f;
        if n == 0 || n > 4 || input.len() < 2 + n {
            anyhow::bail!("DER: bad long length");
        }
        let mut len = 0usize;
        for i in 0..n {
            len = (len << 8) | input[2 + i] as usize;
        }
        (len, 2 + n)
    };
    if input.len() < hdr + len {
        anyhow::bail!("DER: truncated value");
    }
    Ok((tag, &input[hdr..hdr + len], &input[hdr + len..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oid_roundtrip_known_value() {
        // 1.2.840.113549.1.7.2 must encode as 2A 86 48 86 F7 0D 01 07 02
        let e = oid(&[1, 2, 840, 113549, 1, 7, 2]);
        assert_eq!(
            e,
            vec![0x06, 0x09, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x07, 0x02]
        );
    }

    #[test]
    fn integer_positive_padding() {
        assert_eq!(integer_be(&[0x80]), vec![0x02, 0x02, 0x00, 0x80]);
        assert_eq!(integer_be(&[0x01]), vec![0x02, 0x01, 0x01]);
    }

    #[test]
    fn lengths() {
        assert_eq!(tlv(0x30, &vec![0u8; 127])[1], 127);
        assert_eq!(&tlv(0x30, &vec![0u8; 128])[1..3], &[0x81, 0x80]);
    }
}
