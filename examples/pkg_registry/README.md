# examples/pkg_registry

Three small packages that depend on each other: `report` needs `textkit`, `textkit` needs `mathkit`.
`tools/firn/test_registry.sh` publishes them into a temporary index and builds a program from it.
The `needs` lines are not committed: `firn add` writes them when the script publishes each package.
