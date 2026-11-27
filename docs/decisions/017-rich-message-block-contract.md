# Rich message block contract

Status: provisional feature contract.

Text content remains bounded to 32 KiB. The server accepts at most eight typed rich blocks and 8 KiB of serialized block JSON per collaboration message. Charts have at most 24 labels, four series, and integer values bounded to 10^12. Labels are at most 128 UTF-8 bytes; fallback text is required and at most 512 bytes. Key/value custom components have at most 16 rows. Image blocks reference an organization artifact by UUID; arbitrary URL fields, markup/script payload fields, component source, and unknown JSON fields are rejected. All string values are plain data; clients must escape them as text and use a sandboxed component host. Custom element variants come from a fixed server registry (`status_badge`, `metric_card`, `key_value_list`); clients own sandboxed rendering.

Web clients receive structured blocks. Telegram and Slack currently use the shared text fallback. The F5 Discord rich-block adapter is a pure bounded JSON renderer: it converts charts and registered custom elements to Discord embeds when they fit; artifact images and Discord-over-budget embeds remain represented by the required alt-text fallback. It chunks text at Discord's 2,000-character limit and disables all mention parsing. It performs no artifact lookup, HTTP request, credential access, or channel activation. Artifact authorization remains enforced by the artifact read endpoint; the message block itself grants no access.

Migration040/schema40 is provisional and collides with sibling F4/F5 branches. It is valid only on this branch's F3 schema39 lineage until the migration stack is coordinated.
