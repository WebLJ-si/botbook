# Bounded script CLI event output

- Context: task events can contain task output, and a page can contain up to 100 records.
- Decision: script event polling preserves IDs/types but truncates each event's UTF-8 data at a 16 KiB boundary and reports `data_truncated` per event plus for the batch.
- Consequence: one response carries at most about 1.6 MiB of event data before JSON framing; scripts that need complete large outputs must use the existing authenticated API stream. The cursor still advances to the last fetched event, so callers should use the API when truncation is reported.
