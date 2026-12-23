# webfw -- the web framework

Routing, request context, static files, sessions, templates and uploads on top
of `lib/http`. Entry point: `wf_web` (`web_app`, `get`, `post`, `serve`);
handlers read and answer through `wf_ctx`, file uploads through `wf_multipart`.

Tests: `tests/6710_webfw_units.fi`, `tests/6711_webfw_inproc.fi`,
`tests/7229_webfw_multipart.fi`.
