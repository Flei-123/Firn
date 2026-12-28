use super::run;

fn body(lines: &[&str]) -> String {
    let mut s = String::from("f:\n");
    for l in lines {
        s.push_str(if l.ends_with(':') { "" } else { "    " });
        s.push_str(l);
        s.push('\n');
    }
    s
}

fn check(before: &[&str], after: &[&str]) {
    assert_eq!(run(&body(before)), body(after));
}

fn unchanged(lines: &[&str]) {
    check(lines, lines);
}

const TAIL: [&str; 5] = ["test rax, rax", "ret", ".L1:", "test rax, rax", "ret"];

fn with_tail(lines: &[&'static str]) -> Vec<&'static str> {
    lines.iter().chain(TAIL.iter()).copied().collect()
}

#[test]
fn lea_cmp_jl_becomes_sub_js() {
    check(
        &with_tail(&["lea rsi, [rsi-1]", "lea rbx, [r9+rsi*8]", "cmp rsi, 0", "jl .L1"]),
        &with_tail(&["sub rsi, 1", "lea rbx, [r9+rsi*8]", "js .L1"]),
    );
}

#[test]
fn countdown_loop_tail_needs_no_compare() {
    check(
        &with_tail(&[".L9:", "lea rsi, [rsi-1]", "cmp rsi, 0", "jne .L9"]),
        &with_tail(&[".L9:", "sub rsi, 1", "jne .L9"]),
    );
    check(
        &with_tail(&["lea r8, [r8+4]", "cmp r8, 0", "jge .L1"]),
        &with_tail(&["add r8, 4", "jns .L1"]),
    );
}

#[test]
fn unsigned_above_zero_is_not_equal() {
    check(
        &with_tail(&["lea r8d, [r8-1]", "cmp r8d, 0", "ja .L1"]),
        &with_tail(&["sub r8d, 1", "jne .L1"]),
    );
}

#[test]
fn logic_result_keeps_every_condition() {
    check(
        &["and rdx, rcx", "mov rdi, rsi", "cmp rdx, 0", "jle .L1", "ret", ".L1:", "ret"],
        &["and rdx, rcx", "mov rdi, rsi", "jle .L1", "ret", ".L1:", "ret"],
    );
}

#[test]
fn an_overflow_jump_in_between_keeps_the_flags() {
    check(
        &with_tail(&["sub rdx, 1", "jo .L1", "cmp rdx, 0", "jne .L1"]),
        &with_tail(&["sub rdx, 1", "jo .L1", "jne .L1"]),
    );
}

#[test]
fn an_overflow_jump_blocks_the_lea_form() {
    unchanged(&with_tail(&["lea rsi, [rsi-1]", "jo .L1", "cmp rsi, 0", "jne .L1"]));
}

#[test]
fn signed_order_after_a_sum_is_left_alone() {
    unchanged(&with_tail(&["add rsi, rdi", "cmp rsi, 0", "jle .L1"]));
    unchanged(&with_tail(&["lea rsi, [rsi-1]", "cmp rsi, 0", "jle .L1"]));
}

#[test]
fn writes_labels_and_other_widths_block_the_fold() {
    unchanged(&with_tail(&["lea rsi, [rsi-1]", "mov rsi, rdi", "cmp rsi, 0", "jne .L1"]));
    unchanged(&with_tail(&["lea rsi, [rsi-1]", "movzx esi, dil", "cmp rsi, 0", "jne .L1"]));
    unchanged(&with_tail(&["lea rsi, [rsi-1]", ".L2:", "cmp rsi, 0", "jne .L1"]));
    unchanged(&with_tail(&["and rsi, rdi", "cmp esi, 0", "jne .L1"]));
    unchanged(&with_tail(&["and rsi, rdi", "call g", "cmp rsi, 0", "jne .L1"]));
}

#[test]
fn a_second_reader_of_the_flags_blocks_the_sum_form() {
    unchanged(&["add rsi, rdi", "cmp rsi, 0", "je .L1", "jl .L1", "ret", ".L1:", "test rax, rax", "ret"]);
}

#[test]
fn a_shift_by_a_constant_sets_the_zero_flag() {
    check(
        &with_tail(&["shr rsi, 4", "cmp rsi, 0", "je .L1"]),
        &with_tail(&["shr rsi, 4", "je .L1"]),
    );
    unchanged(&with_tail(&["shr rsi, cl", "cmp rsi, 0", "je .L1"]));
}
