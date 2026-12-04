/// Publisher-owned UTF-8 boundaries and UTF-16 metadata. Appends index only new bytes.
#[derive(Debug)]
pub struct TextDocumentIndex {
    pub document: crate::TextDocument,
    _ranges: Vec<std::ops::Range<usize>>,
    _characters: usize,
    _bytes: usize,
    _line_length: usize,
    _completed_maximum: usize,
    _carriage_return: bool
}

impl TextDocumentIndex {
    pub fn new(id: String, revision: String, text: &str) -> Result<Self, String> {
        let mut index = Self {
            document: crate::TextDocument {
                id,
                revision: revision.clone(),
                utf16_length: 0,
                line_count: 1,
                max_line_length: 0,
                total_chunks: 1
            },
            _ranges: std::iter::once(0..0).collect(),
            _characters: 0,
            _bytes: 0,
            _line_length: 0,
            _completed_maximum: 0,
            _carriage_return: false
        };
        index.append(text, revision)?;
        Ok(index)
    }

    /// Preserve chunk boundaries across streaming deltas, including split CRLF pairs.
    pub fn append(&mut self, text: &str, revision: String) -> Result<(), String> {
        crate::view::validate_id("text document revision", &revision)?;
        let next_bytes = self
            ._bytes
            .checked_add(text.len())
            .ok_or("text length overflow")?;
        let added = text.chars().count();
        let count = self
            ._characters
            .checked_add(added)
            .ok_or("text length overflow")?;
        if count.div_ceil(crate::DETAIL_TEXT_BATCH_CHARS).max(1) > crate::MAX_DETAIL_TEXT_CHUNKS {
            return Err("text document exceeds addressable size".into());
        }
        let mut ranges = self._ranges.clone();
        let mut characters = self._characters;
        let mut utf16_length = self.document.utf16_length;
        let mut line_count = self.document.line_count;
        let mut line_length = self._line_length;
        let mut completed_maximum = self._completed_maximum;
        let mut carriage_return = self._carriage_return;
        for (offset, character) in text.char_indices() {
            if characters > 0 && characters.is_multiple_of(crate::DETAIL_TEXT_BATCH_CHARS) {
                let boundary = self._bytes + offset;
                ranges.last_mut().unwrap().end = boundary;
                ranges.push(boundary..boundary);
            }
            characters += 1;
            utf16_length = utf16_length
                .checked_add(character.len_utf16())
                .ok_or("text length overflow")?;
            if character == '\n' {
                completed_maximum =
                    completed_maximum.max(line_length.saturating_sub(usize::from(carriage_return)));
                line_length = 0;
                line_count = line_count.checked_add(1).ok_or("text length overflow")?;
            } else {
                line_length = line_length
                    .checked_add(character.len_utf16())
                    .ok_or("text length overflow")?;
            }
            carriage_return = character == '\r';
        }
        ranges.last_mut().unwrap().end = next_bytes;
        let candidate = crate::TextDocument {
            id: self.document.id.clone(),
            revision,
            utf16_length,
            line_count,
            max_line_length: completed_maximum.max(line_length),
            total_chunks: ranges.len()
        };
        candidate.validate()?;
        self.document = candidate;
        self._ranges = ranges;
        self._characters = characters;
        self._bytes = next_bytes;
        self._line_length = line_length;
        self._completed_maximum = completed_maximum;
        self._carriage_return = carriage_return;
        Ok(())
    }

    pub fn range(&self, request: &crate::TextRead) -> Result<std::ops::Range<usize>, String> {
        if !request.matches(&self.document) {
            return Err("text source changed".into());
        }
        self._ranges
            .get(request.index)
            .cloned()
            .ok_or_else(|| "text chunk is unavailable".into())
    }

    /// The caller owns the immutable source/revision pair and its lifecycle.
    pub fn read(
        &self,
        source: &str,
        request: &crate::TextRead
    ) -> Result<crate::TextChunk, String> {
        let range = self.range(request)?;
        let value = source
            .get(range)
            .ok_or("text source does not match its index")?;
        Ok(crate::TextChunk {
            document_id: self.document.id.clone(),
            revision: self.document.revision.clone(),
            index: request.index,
            value: value.to_owned()
        })
    }
}
