# The Firn Book

Every example marked `firn run`, `firn build` or `firn test` is compiled by `bash tools/book/run.sh`; a `firn run` block is followed by an `output` block that must match.

## Tutorial

1. [Hello](tutorial/01-hello.md)
2. [Types and variables](tutorial/02-types.md)
3. [Control flow](tutorial/03-control-flow.md)
4. [Structs and enums](tutorial/04-structs-enums.md)
5. [Errors](tutorial/05-errors.md)
6. [Libraries](tutorial/06-libraries.md)
7. [Building and testing](tutorial/07-building.md)
8. [Coming from C#](tutorial/08-from-csharp.md)

## Cookbook

- [Read JSON](cookbook/json.md)
- [Read a file](cookbook/files.md)
- [HTTP server](cookbook/http-server.md)
- [Threads](cookbook/threads.md)

Tools: `firn new`, `firn build`, `firn run`, `firn test`, `firn fmt`, `firn check`, `firn add` (`firn doc` needs the source-tree script `tools/firn/firn`).
