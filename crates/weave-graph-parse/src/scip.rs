// 1. Standard library
use std::collections::HashMap;

// 2. Third-party crates
use thiserror::Error;

/// Errors returned while decoding a binary SCIP index buffer.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ScipError {
    #[error("malformed SCIP wire data at offset {0}: {1}")]
    MalformedWireData(usize, &'static str),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScipIndex {
    pub documents: Vec<ScipDocument>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScipDocument {
    pub relative_path: String,
    pub occurrences: Vec<ScipOccurrence>,
    pub symbols: Vec<ScipSymbolInfo>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScipOccurrence {
    pub start_line: u32,
    pub symbol: String,
    pub is_definition: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScipSymbolInfo {
    pub symbol: String,
    pub relationships: Vec<ScipRelationship>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScipRelationship {
    pub symbol: String,
    pub is_reference: bool,
    pub is_implementation: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScipPreciseEdge {
    pub source_path: String,
    /// 1-based source line number matching `Node::line_start..=line_end`.
    pub source_line: u32,
    pub target_path: String,
    pub target_line: u32,
    pub target_symbol: String,
    pub kind: &'static str,
}

/// Decodes a binary `.scip` protobuf payload with zero external protobuf runtime.
pub fn parse_scip_bytes(data: &[u8]) -> Result<ScipIndex, ScipError> {
    let mut reader = WireReader::new(data);
    let mut index = ScipIndex::default();
    while !reader.at_end() {
        let (field, wire) = reader.read_tag()?;
        match (field, wire) {
            (2, 2) => {
                let bytes = reader.read_bytes()?;
                index.documents.push(parse_document(bytes)?);
            }
            _ => reader.skip_field(wire)?,
        }
    }
    Ok(index)
}

/// Extracts resolved cross-symbol edges by pairing SCIP occurrences and relationships
/// with decoded SCIP definitions.
pub fn extract_precise_edges(index: &ScipIndex) -> Vec<ScipPreciseEdge> {
    let mut defs: HashMap<&str, (&str, u32)> = HashMap::new();
    for doc in &index.documents {
        for occ in &doc.occurrences {
            if occ.is_definition && !occ.symbol.is_empty() {
                defs.entry(occ.symbol.as_str())
                    .or_insert((doc.relative_path.as_str(), occ.start_line + 1));
            }
        }
    }

    let mut edges = Vec::new();
    for doc in &index.documents {
        for occ in &doc.occurrences {
            if occ.is_definition || occ.symbol.is_empty() {
                continue;
            }
            if let Some(&(target_path, target_line)) = defs.get(occ.symbol.as_str()) {
                edges.push(ScipPreciseEdge {
                    source_path: doc.relative_path.clone(),
                    source_line: occ.start_line + 1,
                    target_path: target_path.to_string(),
                    target_line,
                    target_symbol: scip_short_name(&occ.symbol).to_string(),
                    kind: "CALLS_EXACT",
                });
            }
        }
        for sym in &doc.symbols {
            let Some(&(src_path, src_line)) = defs.get(sym.symbol.as_str()) else {
                continue;
            };
            for rel in &sym.relationships {
                let Some(&(dst_path, dst_line)) = defs.get(rel.symbol.as_str()) else {
                    continue;
                };
                let kind = if rel.is_implementation {
                    "IMPLEMENTS"
                } else if rel.is_reference {
                    "REFERENCES"
                } else {
                    continue;
                };
                edges.push(ScipPreciseEdge {
                    source_path: src_path.to_string(),
                    source_line: src_line,
                    target_path: dst_path.to_string(),
                    target_line: dst_line,
                    target_symbol: scip_short_name(&rel.symbol).to_string(),
                    kind,
                });
            }
        }
    }
    edges
}

fn scip_short_name(scip_symbol: &str) -> &str {
    let trimmed = scip_symbol.trim_end_matches(['.', '#', '(', ')', '!']);
    let after_slash = trimmed.rsplit('/').next().unwrap_or(trimmed);
    after_slash
        .rsplit(['.', '#'])
        .find(|seg| !seg.is_empty())
        .unwrap_or(trimmed)
}

fn parse_document(data: &[u8]) -> Result<ScipDocument, ScipError> {
    let mut reader = WireReader::new(data);
    let mut doc = ScipDocument::default();
    while !reader.at_end() {
        let (field, wire) = reader.read_tag()?;
        match (field, wire) {
            (1, 2) => doc.relative_path = reader.read_string()?,
            (2, 2) => doc
                .occurrences
                .push(parse_occurrence(reader.read_bytes()?)?),
            (3, 2) => doc.symbols.push(parse_symbol_info(reader.read_bytes()?)?),
            _ => reader.skip_field(wire)?,
        }
    }
    Ok(doc)
}

fn parse_occurrence(data: &[u8]) -> Result<ScipOccurrence, ScipError> {
    let mut reader = WireReader::new(data);
    let mut occ = ScipOccurrence::default();
    let mut have_line = false;
    while !reader.at_end() {
        let (field, wire) = reader.read_tag()?;
        match (field, wire) {
            (1, 2) => {
                let packed = reader.read_bytes()?;
                let mut pr = WireReader::new(packed);
                if !pr.at_end() && !have_line {
                    occ.start_line = pr.read_varint()? as u32;
                    have_line = true;
                }
            }
            (1, 0) => {
                let line = reader.read_varint()? as u32;
                if !have_line {
                    occ.start_line = line;
                    have_line = true;
                }
            }
            (2, 2) => occ.symbol = reader.read_string()?,
            (3, 0) => {
                let roles = reader.read_varint()?;
                occ.is_definition = (roles & 0x1) != 0;
            }
            _ => reader.skip_field(wire)?,
        }
    }
    Ok(occ)
}

fn parse_symbol_info(data: &[u8]) -> Result<ScipSymbolInfo, ScipError> {
    let mut reader = WireReader::new(data);
    let mut info = ScipSymbolInfo::default();
    while !reader.at_end() {
        let (field, wire) = reader.read_tag()?;
        match (field, wire) {
            (1, 2) => info.symbol = reader.read_string()?,
            (4, 2) => info
                .relationships
                .push(parse_relationship(reader.read_bytes()?)?),
            _ => reader.skip_field(wire)?,
        }
    }
    Ok(info)
}

fn parse_relationship(data: &[u8]) -> Result<ScipRelationship, ScipError> {
    let mut reader = WireReader::new(data);
    let mut rel = ScipRelationship::default();
    while !reader.at_end() {
        let (field, wire) = reader.read_tag()?;
        match (field, wire) {
            (1, 2) => rel.symbol = reader.read_string()?,
            (2, 0) => rel.is_reference = reader.read_varint()? != 0,
            (3, 0) => rel.is_implementation = reader.read_varint()? != 0,
            _ => reader.skip_field(wire)?,
        }
    }
    Ok(rel)
}

struct WireReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> WireReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn at_end(&self) -> bool {
        self.pos >= self.data.len()
    }

    fn read_varint(&mut self) -> Result<u64, ScipError> {
        let mut out = 0u64;
        let mut shift = 0u32;
        while self.pos < self.data.len() {
            let b = self.data[self.pos];
            self.pos += 1;
            if shift >= 64 {
                return Err(ScipError::MalformedWireData(self.pos, "varint overflow"));
            }
            out |= u64::from(b & 0x7f) << shift;
            if (b & 0x80) == 0 {
                return Ok(out);
            }
            shift += 7;
        }
        Err(ScipError::MalformedWireData(self.pos, "truncated varint"))
    }

    fn read_tag(&mut self) -> Result<(u32, u8), ScipError> {
        let tag = self.read_varint()?;
        let field = (tag >> 3) as u32;
        let wire = (tag & 0x07) as u8;
        if field == 0 {
            return Err(ScipError::MalformedWireData(self.pos, "zero field number"));
        }
        Ok((field, wire))
    }

    fn read_bytes(&mut self) -> Result<&'a [u8], ScipError> {
        let len = self.read_varint()? as usize;
        let end = self
            .pos
            .checked_add(len)
            .ok_or(ScipError::MalformedWireData(self.pos, "length overflow"))?;
        if end > self.data.len() {
            return Err(ScipError::MalformedWireData(self.pos, "truncated bytes"));
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_string(&mut self) -> Result<String, ScipError> {
        let bytes = self.read_bytes()?;
        std::str::from_utf8(bytes)
            .map(str::to_string)
            .map_err(|_| ScipError::MalformedWireData(self.pos, "invalid utf-8"))
    }

    fn skip_field(&mut self, wire: u8) -> Result<(), ScipError> {
        match wire {
            0 => {
                let _ = self.read_varint()?;
            }
            1 => self.advance(8)?,
            2 => {
                let _ = self.read_bytes()?;
            }
            5 => self.advance(4)?,
            _ => {
                return Err(ScipError::MalformedWireData(
                    self.pos,
                    "unsupported wire type",
                ));
            }
        }
        Ok(())
    }

    fn advance(&mut self, count: usize) -> Result<(), ScipError> {
        let end = self
            .pos
            .checked_add(count)
            .ok_or(ScipError::MalformedWireData(self.pos, "offset overflow"))?;
        if end > self.data.len() {
            return Err(ScipError::MalformedWireData(self.pos, "unexpected eof"));
        }
        self.pos = end;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    fn encode_bytes(field: u32, payload: &[u8], out: &mut Vec<u8>) {
        encode_varint((u64::from(field) << 3) | 2, out);
        encode_varint(payload.len() as u64, out);
        out.extend_from_slice(payload);
    }

    fn encode_varint_field(field: u32, val: u64, out: &mut Vec<u8>) {
        encode_varint(u64::from(field) << 3, out);
        encode_varint(val, out);
    }

    fn encode_occurrence(line: u64, symbol: &str, roles: u64) -> Vec<u8> {
        let mut range = Vec::new();
        encode_varint(line, &mut range);
        encode_varint(0, &mut range);
        encode_varint(8, &mut range);

        let mut occ = Vec::new();
        encode_bytes(1, &range, &mut occ);
        encode_bytes(2, symbol.as_bytes(), &mut occ);
        if roles != 0 {
            encode_varint_field(3, roles, &mut occ);
        }
        occ
    }

    #[test]
    fn parses_scip_documents_and_extracts_precise_edges() {
        let mut rel = Vec::new();
        encode_bytes(1, b"rust-analyzer cargo pkg 0.1.0 mod/Greeter#", &mut rel);
        encode_varint_field(3, 1, &mut rel);

        let mut sym_info = Vec::new();
        encode_bytes(1, b"rust-analyzer cargo pkg 0.1.0 impl/Bot#", &mut sym_info);
        encode_bytes(4, &rel, &mut sym_info);

        let mut doc_b = Vec::new();
        encode_bytes(1, b"src/b.rs", &mut doc_b);
        encode_bytes(
            2,
            &encode_occurrence(4, "rust-analyzer cargo pkg 0.1.0 mod/helper().", 1),
            &mut doc_b,
        );
        encode_bytes(
            2,
            &encode_occurrence(9, "rust-analyzer cargo pkg 0.1.0 mod/Greeter#", 1),
            &mut doc_b,
        );

        let mut doc_a = Vec::new();
        encode_bytes(1, b"src/a.rs", &mut doc_a);
        encode_bytes(
            2,
            &encode_occurrence(1, "rust-analyzer cargo pkg 0.1.0 impl/Bot#", 1),
            &mut doc_a,
        );
        encode_bytes(
            2,
            &encode_occurrence(2, "rust-analyzer cargo pkg 0.1.0 mod/helper().", 0),
            &mut doc_a,
        );
        encode_bytes(3, &sym_info, &mut doc_a);

        let mut index_buf = Vec::new();
        encode_varint_field(1, 0, &mut index_buf);
        encode_bytes(2, &doc_a, &mut index_buf);
        encode_bytes(2, &doc_b, &mut index_buf);

        let parsed = parse_scip_bytes(&index_buf).unwrap();
        assert_eq!(parsed.documents.len(), 2);

        let edges = extract_precise_edges(&parsed);
        assert_eq!(edges.len(), 2);
        assert_eq!(edges[0].source_path, "src/a.rs");
        assert_eq!(edges[0].source_line, 3);
        assert_eq!(edges[0].target_path, "src/b.rs");
        assert_eq!(edges[0].target_line, 5);
        assert_eq!(edges[0].target_symbol, "helper");
        assert_eq!(edges[0].kind, "CALLS_EXACT");
        assert_eq!(edges[1].kind, "IMPLEMENTS");
        assert_eq!(edges[1].target_symbol, "Greeter");
    }

    #[test]
    fn rejects_malformed_scip_wire_data() {
        assert!(parse_scip_bytes(&[0x00]).is_err());
        assert!(parse_scip_bytes(&[0x0f]).is_err());
        assert!(parse_scip_bytes(&[0x12, 0x10, 0x01]).is_err());
    }
}
