// simdjson DOM parse. check = number of values plus object keys, as std.json counts nodes.
#include "harness.h"
#include "simdjson.h"

static uint64_t count(simdjson::dom::element e) {
    uint64_t n = 1;
    if (e.is_array()) {
        for (auto child : simdjson::dom::array(e)) n += count(child);
    } else if (e.is_object()) {
        for (auto field : simdjson::dom::object(e)) n += count(field.value);
    }
    return n;
}

int main(int argc, char **argv) {
    if (argc < 4) return 2;
    size_t n;
    uint8_t *p = load(argv[2], &n);
    uint64_t best, values = 0;
    bool ok = true;
    // A fresh parser per run: std.json also allocates a new document each time.
    MEASURE(atoi(argv[3]), best, {
        simdjson::dom::parser parser;
        simdjson::dom::element doc;
        ok = ok && parser.parse(p, n, false).get(doc) == simdjson::SUCCESS;
    });
    simdjson::dom::parser parser;
    simdjson::dom::element doc;
    if (ok && parser.parse(p, n, false).get(doc) == simdjson::SUCCESS) values = count(doc);
    report(values, best);
    return 0;
}
