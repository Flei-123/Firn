// SPDX-License-Identifier: MPL-2.0
// tools/db/linkbench_sqlite.c -- tools/db/linkbench.fi against SQLite in C: same
// statements, same data, same order, same arguments.
#include <sqlite3.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define ROWS 10000
static const char ALPHABET[] = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
static const char URL[] = "https://example.com/some/reasonably/long/path?with=query&and=more";
static sqlite3 *db;

static uint64_t now_ns(clockid_t clock)
{
    struct timespec ts;
    clock_gettime(clock, &ts);
    return (uint64_t)ts.tv_sec * 1000000000u + (uint64_t)ts.tv_nsec;
}

static void die(const char *what)
{
    fprintf(stderr, "%s: %s\n", what, sqlite3_errmsg(db));
    exit(1);
}

static void run_sql(const char *sql)
{
    if (sqlite3_exec(db, sql, 0, 0, 0) != SQLITE_OK) die(sql);
}

static sqlite3_stmt *prepare(const char *sql)
{
    sqlite3_stmt *st;
    if (sqlite3_prepare_v2(db, sql, -1, &st, 0) != SQLITE_OK) die(sql);
    return st;
}

static void code_of(uint64_t i, char out[7])
{
    uint64_t v = (i * 2654435761u + 12345) % 3521614606208u;
    for (int k = 0; k < 7; k++) {
        out[k] = ALPHABET[v % 62];
        v /= 62;
    }
}

static uint64_t run_for(sqlite3_stmt *st, uint64_t i)
{
    char code[7];
    code_of(i, code);
    sqlite3_bind_text(st, 1, code, 7, SQLITE_TRANSIENT);
    uint64_t rows = 0;
    int rc;
    while ((rc = sqlite3_step(st)) == SQLITE_ROW) {
        if (!sqlite3_column_text(st, 0) || sqlite3_column_bytes(st, 0) != (int)strlen(URL)) die("wrong row");
        rows++;
    }
    if (rc != SQLITE_DONE) die("step");
    sqlite3_reset(st);
    return rows;
}

static void insert_row(sqlite3_stmt *st, uint64_t i)
{
    char code[7];
    code_of(i, code);
    sqlite3_bind_text(st, 1, code, 7, SQLITE_TRANSIENT);
    sqlite3_bind_text(st, 2, URL, -1, SQLITE_TRANSIENT);
    if (sqlite3_step(st) != SQLITE_DONE) die("insert");
    sqlite3_reset(st);
}

static const char *main_sql(const char *op)
{
    if (!strcmp(op, "insert")) return "INSERT INTO links(code, url) VALUES(?1, ?2)";
    if (!strcmp(op, "redirect")) return "UPDATE links SET clicks = clicks + 1 WHERE code = ?1 RETURNING url";
    if (!strcmp(op, "redirect2")) return "UPDATE links SET clicks = clicks + 1 WHERE code = ?1";
    return "SELECT url, clicks FROM links WHERE code = ?1";
}

static void setup(const char *path, const char *journal, const char *synchronous)
{
    char sql[64];
    if (sqlite3_open(path, &db) != SQLITE_OK) die("open");
    snprintf(sql, sizeof sql, "PRAGMA journal_mode=%s", journal);
    run_sql(sql);
    snprintf(sql, sizeof sql, "PRAGMA synchronous=%s", synchronous);
    run_sql(sql);
    run_sql("CREATE TABLE links(code TEXT PRIMARY KEY, url TEXT NOT NULL, clicks INTEGER NOT NULL DEFAULT 0)");
    run_sql("BEGIN");
    sqlite3_stmt *st = prepare(main_sql("insert"));
    for (uint64_t i = 0; i < ROWS; i++) insert_row(st, i);
    sqlite3_finalize(st);
    run_sql("COMMIT");
}

static void one_op(const char *op, sqlite3_stmt *main_st, sqlite3_stmt *read_st, uint64_t i)
{
    uint64_t old = (i * 7919) % ROWS;
    if (!strcmp(op, "insert")) {
        insert_row(main_st, ROWS + i);
    } else if (!strcmp(op, "redirect2")) {
        run_for(main_st, old);
        if (run_for(read_st, old) != 1) die("redirect2");
    } else if (run_for(main_st, old) != 1) {
        die(op);
    }
}

int main(int argc, char **argv)
{
    if (argc < 7) {
        fprintf(stderr, "usage: linkbench <db> <op> <delete|wal> <off|normal|full> <batch> <n>\n");
        return 2;
    }
    const char *op = argv[2];
    uint64_t batch = strtoull(argv[5], 0, 10), n = strtoull(argv[6], 0, 10);
    setup(argv[1], argv[3], argv[4]);
    sqlite3_stmt *main_st = prepare(main_sql(op));
    sqlite3_stmt *read_st = prepare("SELECT url FROM links WHERE code = ?1");
    uint64_t c0 = now_ns(CLOCK_PROCESS_CPUTIME_ID), w0 = now_ns(CLOCK_MONOTONIC);
    for (uint64_t i = 0; i < n;) {
        if (batch > 1 && i % batch == 0) run_sql("BEGIN IMMEDIATE");
        one_op(op, main_st, read_st, i);
        i++;
        if (batch > 1 && (i % batch == 0 || i == n)) run_sql("COMMIT");
    }
    printf("cpu_ns %llu wall_ns %llu\n", (unsigned long long)(now_ns(CLOCK_PROCESS_CPUTIME_ID) - c0),
           (unsigned long long)(now_ns(CLOCK_MONOTONIC) - w0));
    sqlite3_finalize(main_st);
    sqlite3_finalize(read_st);
    sqlite3_close(db);
    return 0;
}
