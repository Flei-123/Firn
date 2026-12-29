# lib/@web/fui/themeio

`themeback.fi`: the theme store in the browser's `localStorage`, the web side of
`lib/fui/themeio/themeback.fi`. Used by `themestore` / `themefollow`; other tabs are
heard through the "store" event of `demos/webdemo/firn.js`, which
`lib/@web/fui/apphost.fi` passes on. Test: `tools/fui/themeweb.sh`.
