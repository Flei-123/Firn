# lib/mc/entity_data

Everything the server says about an entity beyond its position: synced metadata (flags, pose, name, per-type values), equipment,
vehicle, leash and spawn extras. One reader for all consumers (protocol 763).

| File | Job |
|---|---|
| `state.fi` | `EntData` (a field of every `mc_entity.Entity`) and its getters |
| `read.fi` | metadata, equipment and spawn-tail wire format |
| `read_item.fi` | one item stack |
| `facing.fi` | head and body yaw as vanilla simulates them on the client |
| `animal.fi` | per tick ramps of panda and fox, axolotl joint memory (`tests/8600`) |

Callers: `lib/mc/client/entity_data/feature.fi` (packets), `mc_entity.fi` (spawn), the drawing features.
Tests: `tests/8000_mc_entity_data.fi`, `tools/mc/play/run_entity_data.sh`.
