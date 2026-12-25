# Explorer in glass

The page "file explorer" of a glass desktop (start page and folder page, fixed sample data), built like HTML: `el.*` calls with
class names in Firn, look and layout in one stylesheet. It shows how much design one `.fss` file carries, and it is the program
the hot reload is measured with.

- `main.fi` the desk: wallpaper, window with header, address bar, tools, footer
- `places.fi` sidebar, start page, dock, status
- `folder.fi` the folder page: list and preview
- `icons.fi` icons as SVG text
- `explorer.fss` everything about look and layout; save it while the program runs
- `assets/` wallpaper and app icons

```
explorer [--view folder] [--fss other.fss] [--shot out.png]
```

Checks (`tools/fui/run.sh`): both pages as a picture, `tools/fui/sheetreload.py` (colour, layout and a broken file saved into the
running window), `tools/fui/designlint.py`.
