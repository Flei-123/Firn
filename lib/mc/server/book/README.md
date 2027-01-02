# book

Books of the server: editing and signing, reading, the lectern.

- `book_item.fi`: writable and written book, page count. Cloning in a crafting grid: `menu/special/copies.fi`.
- `book_edit.fi`: `edit_book` packet (`play/play_packets.fi`).
- `book_open.fi`: `open_book` on using a written book (`use/use_item.fi`).
- `lectern.fi`: put, read, take, page pulse, comparator signal. Window: `menu/types/lectern_menu.fi`.

Gate: `tools/mc/server/items_run.sh` (`items/books.cjs`).
