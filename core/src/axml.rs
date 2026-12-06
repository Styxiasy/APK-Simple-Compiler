//! Binary Android XML (AXML) reading, and patching a single attribute value.
//!
//! Every APK carries `AndroidManifest.xml` compiled to Android's binary XML
//! format. Reading package name, versions, SDK levels, permissions and the
//! app label means decoding that format; changing the label means writing it
//! back without disturbing anything else.
//!
//! The patch is deliberately narrow: append one string to the pool, point the
//! `<application android:label>` attribute at it, and re-emit the string pool
//! in UTF-8. Element and attribute chunks are copied through untouched, so
//! their string indices stay valid.
//!
//! قراءة ملف AndroidManifest.xml بصيغته الثنائية وتعديل قيمة سمة واحدة:
//! تُضاف سلسلة نصية واحدة إلى جدول السلاسل، ويُوجَّه إليها attribute الخاص
//! بـ label، ثم يُعاد بناء الجدول فقط دون المساس بباقي البنية.

use anyhow::{bail, Context, Result};

const RES_STRING_POOL_TYPE: u16 = 0x0001;
const RES_XML_TYPE: u16 = 0x0003;
const RES_XML_START_ELEMENT_TYPE: u16 = 0x0102;
const RES_XML_RESOURCE_MAP_TYPE: u16 = 0x0180;

/// Resolve an attribute by its android resource id, e.g. 0x01010001 = label.
pub const ATTR_LABEL: u32 = 0x0101_0001;
pub const ATTR_NAME: u32 = 0x0101_0003;
pub const ATTR_VERSION_CODE: u32 = 0x0101_021b;
pub const ATTR_VERSION_NAME: u32 = 0x0101_021c;
pub const ATTR_MIN_SDK: u32 = 0x0101_020c;
pub const ATTR_TARGET_SDK: u32 = 0x0101_0270;

pub const TYPE_REFERENCE: u8 = 0x01;
pub const TYPE_STRING: u8 = 0x03;
pub const TYPE_INT_DEC: u8 = 0x10;
pub const TYPE_INT_HEX: u8 = 0x11;
pub const TYPE_INT_BOOLEAN: u8 = 0x12;

#[derive(Debug, Clone)]
pub struct Attr {
    pub ns: Option<String>,
    pub name: String,
    pub res_id: u32,
    pub dtype: u8,
    pub data: u32,
    /// Byte offset of this attribute's 20-byte record inside `rest`.
    pub offset: usize,
}

#[derive(Debug, Clone)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<Attr>,
}

#[derive(Debug, Clone)]
pub enum Value {
    Str(String),
    Int(i64),
    Ref(u32),
    Bool(bool),
    Other(u8, u32),
}

pub struct Axml {
    pub strings: Vec<String>,
    style_raw: Vec<u8>,
    style_count: usize,
    /// Everything after the string pool chunk: resource map and elements.
    rest: Vec<u8>,
    pub elements: Vec<Element>,
}

fn rd16(d: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([d[o], d[o + 1]])
}
fn rd32(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

impl Axml {
    pub fn parse(data: &[u8]) -> Result<Axml> {
        if data.len() < 8 || rd16(data, 0) != RES_XML_TYPE {
            bail!("not a binary XML file");
        }
        let mut p = rd16(data, 2) as usize;
        if p + 8 > data.len() {
            bail!("truncated binary XML header");
        }
        if rd16(data, p) != RES_STRING_POOL_TYPE {
            bail!("binary XML does not start with a string pool");
        }
        let pool_size = rd32(data, p + 4) as usize;
        let pool_end = p.checked_add(pool_size).context("bad string pool size")?;
        if pool_end > data.len() {
            bail!("string pool runs past end of file");
        }

        let string_count = rd32(data, p + 8) as usize;
        let style_count = rd32(data, p + 12) as usize;
        let flags = rd32(data, p + 16);
        let strings_start = rd32(data, p + 20) as usize;
        let styles_start = rd32(data, p + 24) as usize;
        let header_size = rd16(data, p + 2) as usize;
        let utf8 = flags & 0x100 != 0;

        let mut strings = Vec::with_capacity(string_count);
        for i in 0..string_count {
            let off_pos = p + header_size + i * 4;
            if off_pos + 4 > pool_end {
                bail!("string offset table truncated");
            }
            let off = rd32(data, off_pos) as usize;
            let s_pos = p + strings_start + off;
            if s_pos >= pool_end {
                bail!("string offset out of range");
            }
            strings.push(decode_string(data, s_pos, pool_end, utf8)?);
        }

        let style_raw = if style_count > 0 && styles_start > 0 {
            let start = p + styles_start;
            if start > pool_end {
                bail!("style data out of range");
            }
            data[start..pool_end].to_vec()
        } else {
            Vec::new()
        };

        let rest = data[pool_end..].to_vec();
        let mut axml = Axml {
            strings,
            style_raw,
            style_count,
            rest,
            elements: Vec::new(),
        };
        let res_map = parse_resource_map(&axml.rest);
        axml.elements = parse_elements(&axml.strings, &axml.rest, &res_map)?;
        Ok(axml)
    }

    pub fn element(&self, name: &str) -> Option<&Element> {
        self.elements.iter().find(|e| e.name == name)
    }

    /// Attribute by android resource id, falling back to the attribute name.
    pub fn attr<'a>(&'a self, el: &'a Element, res_id: u32, name: &str) -> Option<&'a Attr> {
        el.attrs
            .iter()
            .find(|a| a.res_id == res_id)
            .or_else(|| el.attrs.iter().find(|a| a.name == name))
    }

    pub fn value(&self, a: &Attr) -> Value {
        match a.dtype {
            TYPE_STRING => self
                .strings
                .get(a.data as usize)
                .cloned()
                .map(Value::Str)
                .unwrap_or(Value::Other(a.dtype, a.data)),
            TYPE_INT_DEC => Value::Int(a.data as i32 as i64),
            TYPE_INT_HEX => Value::Int(a.data as i32 as i64),
            TYPE_INT_BOOLEAN => Value::Bool(a.data != 0),
            TYPE_REFERENCE => Value::Ref(a.data),
            other => Value::Other(other, a.data),
        }
    }

    pub fn string_attr(&self, el: &Element, res_id: u32, name: &str) -> Option<String> {
        let a = self.attr(el, res_id, name)?;
        match self.value(a) {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn int_attr(&self, el: &Element, res_id: u32, name: &str) -> Option<i64> {
        let a = self.attr(el, res_id, name)?;
        match self.value(a) {
            Value::Int(n) => Some(n),
            _ => None,
        }
    }

    /// Point `<application android:label>` at `label`, adding the string to
    /// the pool. Returns false when the APK has no label attribute to change.
    pub fn set_application_label(&mut self, label: &str) -> Result<bool> {
        let app = match self.element("application") {
            Some(e) => e.clone(),
            None => return Ok(false),
        };
        let target = match app
            .attrs
            .iter()
            .find(|a| a.res_id == ATTR_LABEL || a.name == "label")
        {
            Some(a) => a.clone(),
            None => return Ok(false),
        };
        let idx = self.strings.len() as u32;
        self.strings.push(label.to_string());
        let off = target.offset;
        if off + 20 > self.rest.len() {
            bail!("label attribute offset out of range");
        }
        // rawValue index
        self.rest[off + 8..off + 12].copy_from_slice(&idx.to_le_bytes());
        // typed value: size(2) res0(1) dataType(1) data(4)
        self.rest[off + 12..off + 14].copy_from_slice(&8u16.to_le_bytes());
        self.rest[off + 14] = 0;
        self.rest[off + 15] = TYPE_STRING;
        self.rest[off + 16..off + 20].copy_from_slice(&idx.to_le_bytes());
        Ok(true)
    }

    /// Serialize back to bytes: a fresh UTF-8 string pool, then the original
    /// resource map and element chunks unchanged.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let pool = self.encode_pool();
        let total = 8 + pool.len() + self.rest.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&RES_XML_TYPE.to_le_bytes());
        out.extend_from_slice(&8u16.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&pool);
        out.extend_from_slice(&self.rest);
        Ok(out)
    }

    fn encode_pool(&self) -> Vec<u8> {
        let mut data: Vec<u8> = Vec::new();
        let mut offsets: Vec<u32> = Vec::with_capacity(self.strings.len());
        for s in &self.strings {
            offsets.push(data.len() as u32);
            let utf16_len = s.chars().count();
            let bytes = s.as_bytes();
            push_len8(&mut data, utf16_len);
            push_len8(&mut data, bytes.len());
            data.extend_from_slice(bytes);
            data.push(0);
        }
        let string_count = self.strings.len();
        let strings_start = 28 + 4 * string_count + 4 * self.style_count;
        let styles_start = if self.style_count > 0 {
            strings_start + data.len()
        } else {
            0
        };
        let size = strings_start + data.len() + self.style_raw.len();

        let mut out = Vec::with_capacity(size);
        out.extend_from_slice(&RES_STRING_POOL_TYPE.to_le_bytes());
        out.extend_from_slice(&28u16.to_le_bytes());
        out.extend_from_slice(&(size as u32).to_le_bytes());
        out.extend_from_slice(&(string_count as u32).to_le_bytes());
        out.extend_from_slice(&(self.style_count as u32).to_le_bytes());
        // UTF-8 flag, sorted flag deliberately cleared: we appended strings.
        out.extend_from_slice(&0x0000_0100u32.to_le_bytes());
        out.extend_from_slice(&(strings_start as u32).to_le_bytes());
        out.extend_from_slice(&(styles_start as u32).to_le_bytes());
        for o in &offsets {
            out.extend_from_slice(&o.to_le_bytes());
        }
        out.extend_from_slice(&data);
        out.extend_from_slice(&self.style_raw);
        out
    }
}

fn push_len8(out: &mut Vec<u8>, len: usize) {
    if len > 0x7f {
        out.push(((len >> 8) as u8) | 0x80);
        out.push(len as u8);
    } else {
        out.push(len as u8);
    }
}

fn decode_string(d: &[u8], pos: usize, end: usize, utf8: bool) -> Result<String> {
    if utf8 {
        let (chars, p1) = read_len8(d, pos, end)?;
        let (bytes, p2) = read_len8(d, p1, end)?;
        if p2 + bytes > end {
            bail!("utf8 string runs past pool");
        }
        let _ = chars;
        Ok(String::from_utf8_lossy(&d[p2..p2 + bytes]).into_owned())
    } else {
        if pos + 2 > end {
            bail!("utf16 string truncated");
        }
        let mut len = rd16(d, pos) as usize;
        let mut p = pos + 2;
        if len & 0x8000 != 0 {
            if p + 2 > end {
                bail!("utf16 length truncated");
            }
            let low = rd16(d, p) as usize;
            len = ((len & 0x7fff) << 16) | low;
            p += 2;
        }
        if p + len * 2 > end {
            bail!("utf16 string runs past pool");
        }
        let units: Vec<u16> = (0..len).map(|i| rd16(d, p + i * 2)).collect();
        Ok(String::from_utf16_lossy(&units))
    }
}

fn read_len8(d: &[u8], pos: usize, end: usize) -> Result<(usize, usize)> {
    if pos >= end {
        bail!("string length byte out of range");
    }
    let b0 = d[pos] as usize;
    if b0 & 0x80 != 0 {
        if pos + 1 >= end {
            bail!("string length truncated");
        }
        Ok((((b0 & 0x7f) << 8) | d[pos + 1] as usize, pos + 2))
    } else {
        Ok((b0, pos + 1))
    }
}

/// The resource map chunk maps string-pool indices to android attribute ids.
fn parse_resource_map(rest: &[u8]) -> Vec<u32> {
    let mut p = 0usize;
    while p + 8 <= rest.len() {
        let ty = rd16(rest, p);
        let hsize = rd16(rest, p + 2) as usize;
        let size = rd32(rest, p + 4) as usize;
        if size < 8 || p + size > rest.len() {
            break;
        }
        if ty == RES_XML_RESOURCE_MAP_TYPE {
            let mut ids = Vec::new();
            let mut q = p + hsize;
            while q + 4 <= p + size {
                ids.push(rd32(rest, q));
                q += 4;
            }
            return ids;
        }
        p += size;
    }
    Vec::new()
}

fn parse_elements(strings: &[String], rest: &[u8], res_map: &[u32]) -> Result<Vec<Element>> {
    let mut elements = Vec::new();
    let mut p = 0usize;
    while p + 8 <= rest.len() {
        let ty = rd16(rest, p);
        let hsize = rd16(rest, p + 2) as usize;
        let size = rd32(rest, p + 4) as usize;
        if size < 8 || p + size > rest.len() {
            break;
        }
        if ty == RES_XML_START_ELEMENT_TYPE && hsize >= 16 {
            let name_idx = rd32(rest, p + hsize + 4) as usize;
            let attr_start = rd16(rest, p + hsize + 8) as usize;
            let attr_size = rd16(rest, p + hsize + 10) as usize;
            let attr_count = rd16(rest, p + hsize + 12) as usize;
            let name = strings
                .get(name_idx)
                .cloned()
                .unwrap_or_else(|| format!("?{name_idx}"));
            let mut attrs = Vec::with_capacity(attr_count);
            let base = p + hsize + attr_start;
            for i in 0..attr_count {
                let a = base + i * attr_size;
                if a + 20 > rest.len() {
                    break;
                }
                let ns_idx = rd32(rest, a) as usize;
                let an_idx = rd32(rest, a + 4) as usize;
                let dtype = rest[a + 15];
                let data = rd32(rest, a + 16);
                attrs.push(Attr {
                    ns: if ns_idx == u32::MAX as usize {
                        None
                    } else {
                        strings.get(ns_idx).cloned()
                    },
                    name: strings.get(an_idx).cloned().unwrap_or_default(),
                    res_id: res_map.get(an_idx).copied().unwrap_or(0),
                    dtype,
                    data,
                    offset: a,
                });
            }
            elements.push(Element { name, attrs });
        }
        p += size;
    }
    Ok(elements)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a minimal but valid binary XML: one <application label="Old">.
    fn build_axml(strings: &[&str], label_index: u32) -> Vec<u8> {
        // string pool, UTF-8
        let mut data = Vec::new();
        let mut offsets = Vec::new();
        for s in strings {
            offsets.push(data.len() as u32);
            push_len8(&mut data, s.chars().count());
            push_len8(&mut data, s.len());
            data.extend_from_slice(s.as_bytes());
            data.push(0);
        }
        let count = strings.len();
        let strings_start = 28 + 4 * count;
        let pool_size = strings_start + data.len();
        let mut pool = Vec::new();
        pool.extend_from_slice(&RES_STRING_POOL_TYPE.to_le_bytes());
        pool.extend_from_slice(&28u16.to_le_bytes());
        pool.extend_from_slice(&(pool_size as u32).to_le_bytes());
        pool.extend_from_slice(&(count as u32).to_le_bytes());
        pool.extend_from_slice(&0u32.to_le_bytes()); // styles
        pool.extend_from_slice(&0x100u32.to_le_bytes()); // utf8
        pool.extend_from_slice(&(strings_start as u32).to_le_bytes());
        pool.extend_from_slice(&0u32.to_le_bytes());
        for o in &offsets {
            pool.extend_from_slice(&o.to_le_bytes());
        }
        pool.extend_from_slice(&data);

        // start element: <application android:label="Old">
        let mut el = Vec::new();
        let mut body = Vec::new();
        body.extend_from_slice(&u32::MAX.to_le_bytes()); // ns
        body.extend_from_slice(&1u32.to_le_bytes()); // name = "application"
        body.extend_from_slice(&20u16.to_le_bytes()); // attributeStart
        body.extend_from_slice(&20u16.to_le_bytes()); // attributeSize
        body.extend_from_slice(&1u16.to_le_bytes()); // attributeCount
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        // attribute: ns=android uri(0), name=label(3), raw=label_index, typed string
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&3u32.to_le_bytes());
        body.extend_from_slice(&label_index.to_le_bytes());
        body.extend_from_slice(&8u16.to_le_bytes());
        body.push(0);
        body.push(TYPE_STRING);
        body.extend_from_slice(&label_index.to_le_bytes());

        let chunk_size = 16 + body.len();
        el.extend_from_slice(&RES_XML_START_ELEMENT_TYPE.to_le_bytes());
        el.extend_from_slice(&16u16.to_le_bytes());
        el.extend_from_slice(&(chunk_size as u32).to_le_bytes());
        el.extend_from_slice(&1u32.to_le_bytes()); // line
        el.extend_from_slice(&u32::MAX.to_le_bytes()); // comment
        el.extend_from_slice(&body);

        let total = 8 + pool.len() + el.len();
        let mut out = Vec::new();
        out.extend_from_slice(&RES_XML_TYPE.to_le_bytes());
        out.extend_from_slice(&8u16.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&pool);
        out.extend_from_slice(&el);
        out
    }

    #[test]
    fn reads_and_patches_label() {
        let strings = [
            "http://schemas.android.com/apk/res/android",
            "application",
            "android",
            "label",
            "Old",
        ];
        let bytes = build_axml(&strings, 4);
        let mut doc = Axml::parse(&bytes).unwrap();
        assert_eq!(doc.element("application").unwrap().name, "application");
        let app = doc.element("application").unwrap().clone();
        assert_eq!(doc.string_attr(&app, ATTR_LABEL, "label").unwrap(), "Old");

        assert!(doc.set_application_label("New Name").unwrap());
        let out = doc.to_bytes().unwrap();
        let doc2 = Axml::parse(&out).unwrap();
        let app2 = doc2.element("application").unwrap().clone();
        assert_eq!(
            doc2.string_attr(&app2, ATTR_LABEL, "label").unwrap(),
            "New Name"
        );
        // element chunk preserved
        assert_eq!(
            doc2.element("application").unwrap().attrs.len(),
            1
        );
    }
}
