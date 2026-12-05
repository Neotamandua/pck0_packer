# Runtime profiles

Pick a bundled profile by ID (for example, `--profile 9yin`) or pass a path to your own UTF-8 JSON file. The CLI and Workbench reload it at the start of each operation. A batch uses one copy throughout.

## Example

This profile finds `.arc` files. Flag 0 uses a plain index. Flag 7 uses a repeating XOR key.

```json
{
  "schema_version": 1,
  "id": "sample",
  "extensions": ["arc"],
  "target_directories": true,
  "index_layout": {
    "flag_mask": 65535,
    "key_id_mask": 4294901760
  },
  "index_variants": [
    {"flag": 0, "codec": "plain"},
    {"flag": 7, "codec": "xor-repeat", "keys": {"0001": "a1b2"}}
  ]
}
```

## Fields

| Field | What it does |
|---|---|
| `schema_version`, `id` | Use version `1`. IDs can contain ASCII letters, digits, hyphens and underscores. Bundled profiles live in `docs/profiles/<id>.json`. |
| `extensions` | File extensions to find in a batch. List them without dots. Matching ignores case. |
| `target_directories` | Set to `true` to extract patch entries under `<target package>/<inner path>`. Loose files keep their own paths. Defaults to `false`. |
| `index_layout`, `index_variants` | Set both to map header flags to `plain` or `xor-repeat`. Omit both for a plain index. |
| `keys`, `keys_file` | For an XOR variant, map four-digit hex IDs to nonempty hex byte strings. Put the map inline or in a JSON file relative to the profile. You can use both if each ID is unique. |
| `lua` | For script analysis, set `codec` to `lua51-field-xor` and list the script `extensions`. Standard Lua 5.1 chunks need no key. |
| `lua.key_hex` | Supply a known Lua key in hex. |
| `lua.executable_candidates`, `lua.key_marker`, `lua.key_length` | To find the key locally, list files relative to the asset root, the key’s printable ASCII prefix, and its length. The tool reads the files as data. |
| `lua.fallback_min_length` | Minimum printable string length to try if the marker search fails. |

The masks select separate, contiguous fields of 1–16 bits from the 32-bit little-endian word at header offset 6. XOR starts at the first index byte and continues across records. Unknown flags or missing keys stop that archive.

## 9yin

The bundled profile covers plain and flag-4 indexes, patch targets, and Lua scripts from the game and updater. It includes known index keys and reads the Lua key from local game files. Key 0120 is all zeros because a community text pack sets flag 4 but keeps the index plain. [Profile](9yin.json)
