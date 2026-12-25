# Diagnostic codes

Every message of both compilers starts with a stable code:

```text
error[F0301]: unknown name 'y'
  --> main.fi:3:12
```

`warning[F0450]: ..` is the same for warnings. A code never changes its meaning;
the wording may be improved.

```sh
firn explain F0301   # cause, wrong example, right example
firn explain         # every code with its title; * marks a longer page
```

## Adding a message

Add one line to `lib/diagnostics/codes.tsv`: `code<TAB>title<TAB>pattern`, `{}` for
the parts that vary. `python3 tools/diagcodes/check.py --add` does it for every
literal message that has none. The gate check `diagnostics`
(`bash tools/diagcodes/run.sh`) fails without it.

## Adding an explanation

`lib/diagnostics/explain/F0123.md` with a `## Wrong` and a `## Right` block of
Firn code. Both are compiled by the same gate check.
