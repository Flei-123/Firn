# Turns `strace -f -y -qq -e trace=%file,%process,%network,...` output into the inputs of a run.
# Output lines: "R<TAB>path" (content), "D<TAB>path" (directory listing), "M<TAB>path" (absent),
# or "X<TAB>reason" when the run must not be recorded.
# Variables: start (cwd of the first process), strict (1 for test programs), skipre (ignored paths).

function refuse(why) { if (!(why in refused)) { refused[why] = 1; print "X\t" why } }

function absolute(base, p,    n, parts, i, out, top, stack) {
    if (p !~ /^\//) {
        if (base == "") { refuse("unknown working directory for " p); return "" }
        p = base "/" p
    }
    n = split(p, parts, "/")
    top = 0
    for (i = 1; i <= n; i++) {
        if (parts[i] == "" || parts[i] == ".") continue
        if (parts[i] == "..") { if (top > 0) top--; continue }
        stack[++top] = parts[i]
    }
    out = ""
    for (i = 1; i <= top; i++) out = out "/" stack[i]
    return out == "" ? "/" : out
}

function ignored(p,    d) {
    if (p == "" || p ~ skipre) return 1
    # Whatever lives below a directory the run made itself is its own output.
    d = p
    while (sub(/\/[^\/]*$/, "", d) && d != "") if (d in made) return 1
    return p in made
}

function read_event(kind, p) {
    if (ignored(p) || state[p] == "W") return
    if (kind == "M" && state[p] != "") return
    if (kind == "R" && state[p] == "D") return
    state[p] = kind
}

function write_event(p) {
    if (ignored(p)) return
    # An absent probe before creating a file is the normal way to make an output.
    if (state[p] == "R" || state[p] == "D") refuse("read and then written: " p)
    else state[p] = "W"
}

# The nth quoted argument, resolved against the directory fd in front of it if there is one.
function path_arg(args, nth, pid,    i, base, s, pre) {
    s = args
    for (i = 1; i <= nth; i++) {
        if (!match(s, /"([^"\\]|\\.)*"/)) return ""
        pre = substr(s, 1, RSTART - 1)
        raw = substr(s, RSTART + 1, RLENGTH - 2)
        s = substr(s, RSTART + RLENGTH)
    }
    if (index(raw, "\\")) { refuse("path with escaped characters"); return "" }
    if (match(pre, /(AT_FDCWD|[0-9]+)<[^>]*>, $/)) {
        base = substr(pre, RSTART, RLENGTH - 2)
        if (base ~ /^AT_FDCWD/) { sub(/^[^<]*</, "", base); sub(/>$/, "", base); cwd[pid] = base }
        sub(/^[^<]*</, "", base); sub(/>$/, "", base)
    } else base = cwd[pid]
    if (raw == "") return ""
    return absolute(base, raw)
}

function network(call, args, ret,    p) {
    if (strict && call == "socket") refuse("uses a socket")
    if (ret ~ /^-1/ && ret !~ /EINPROGRESS/) return
    if (args ~ /AF_INET6?[,}]/ && call ~ /^(connect|sendto|sendmsg|sendmmsg)$/) {
        if (args ~ /inet_addr\("127\./ || args ~ /inet_pton\(AF_INET6, "::1"/) loopback = 1
        else refuse("network connection")
    }
    if (args ~ /AF_INET6?[,}]/ && call == "bind") listening = 1
    if (args ~ /sun_path="/ && (call == "bind" || call == "connect")) {
        p = args; sub(/.*sun_path=@?"/, "", p); sub(/".*/, "", p)
        if (call == "bind") served[p] = 1
        else if (!(p in served)) refuse("talks to a service started outside the run: " p)
    }
}

function adopt(child, parent) { if (!(child in cwd)) cwd[child] = cwd[parent] }

function handle(pid, line,    call, args, ret, p, q, failed, absent) {
    if (!match(line, /^[a-z0-9_]+\(/)) return
    call = substr(line, 1, RLENGTH - 1)
    args = substr(line, RLENGTH + 1)
    ret = ""
    if (match(line, /\) += [^=]*$/)) { ret = substr(line, RSTART, RLENGTH); sub(/^\) += /, "", ret) }
    failed = ret ~ /^-1/
    absent = ret ~ /^-1 (ENOENT|ENOTDIR)/

    if (strict) {
        if (call ~ /^(clock_gettime|gettimeofday|time|nanosleep|clock_nanosleep|times)$/) refuse("reads the clock")
        if (call == "getrandom" || args ~ /"\/dev\/u?random"/) refuse("reads random bytes")
        if (call ~ /^(clone|clone3|fork|vfork)$/) refuse("starts threads or processes")
    }
    if (call ~ /^(clone|clone3|fork|vfork)$/) { if (ret ~ /^[0-9]+/) adopt(ret + 0, pid); return }
    if (call ~ /^(socket|connect|bind|sendto|sendmsg|sendmmsg)$/) { network(call, args, ret); return }
    if (call == "ptrace") { refuse("uses ptrace"); return }
    if (call == "fchdir") { if (!failed && match(args, /<[^>]*>/)) cwd[pid] = substr(args, RSTART + 1, RLENGTH - 2); return }
    if (call ~ /^(getcwd|wait4|waitid|exit|exit_group|kill|tgkill|rt_sigqueueinfo|pidfd_open)$/) return

    p = path_arg(args, 1, pid)
    if (p == "") return
    # A shared library can read the clock through the vDSO, which no tracer sees.
    if (strict && !failed && p ~ /\.so(\.[0-9]+)*$/) refuse("loads a shared library")
    if (absent) { read_event("M", p); return }
    if (call == "chdir") { if (!failed) { cwd[pid] = p; read_event("R", p) } return }
    if (call ~ /^(open|openat|openat2|creat)$/) {
        if (!failed && match(ret, /<[^>]*>/)) { q = substr(ret, RSTART + 1, RLENGTH - 2); if (q ~ /^\// && q != p) { read_event("R", p); p = q } }
        if (args ~ /O_(WRONLY|RDWR|CREAT|TRUNC)/ || call == "creat") {
            if (args ~ /O_RDWR/ && args !~ /O_(TRUNC|EXCL)/) read_event("R", p)
            if (!failed) write_event(p)
        } else read_event(args ~ /O_DIRECTORY/ ? "D" : "R", p)
        return
    }
    if (call ~ /^mkdir/) { if (failed) read_event("R", p); else { write_event(p); made[p] = 1 } return }
    if (call ~ /^(unlink|unlinkat|rmdir|truncate|chmod|fchmodat|fchmodat2|chown|lchown|fchownat|utime|utimes|utimensat|futimesat|mknod|mknodat|setxattr|removexattr)$/) {
        if (!failed) write_event(p)
        return
    }
    if (call ~ /^(rename|renameat|renameat2)$/) { if (!failed) { write_event(p); write_event(path_arg(args, 2, pid)) } return }
    if (call ~ /^(link|linkat)$/) { read_event("R", p); if (!failed) write_event(path_arg(args, 2, pid)); return }
    if (call ~ /^(symlink|symlinkat)$/) { if (!failed) write_event(path_arg(args, 2, pid)); return }
    read_event("R", p)
}

{
    pid = $1 + 0
    line = $0
    sub(/^[0-9]+ +/, "", line)
    if (!(pid in cwd)) {
        if (NR == 1) cwd[pid] = start
        else if (waiting == 1) adopt(pid, spawner)
    }
    if (line ~ /<unfinished \.\.\.>$/) {
        sub(/ *<unfinished \.\.\.>$/, "", line)
        partial[pid] = line
        if (line ~ /^(clone|clone3|fork|vfork)\(/) { waiting++; spawner = pid }
        next
    }
    if (line ~ /^<\.\.\. [a-z0-9_]+ resumed>/) {
        sub(/^<\.\.\. [a-z0-9_]+ resumed> ?/, "", line)
        if (partial[pid] ~ /^(clone|clone3|fork|vfork)\(/) waiting--
        line = partial[pid] line
        delete partial[pid]
    }
    handle(pid, line)
}

END {
    if (loopback && !listening) refuse("connects to a local server it did not start")
    for (p in state) if (state[p] != "W") print state[p] "\t" p
}
