// Compares every output of the simulated `ops` module with C++ arithmetic.
#include <cstdint>
#include <cstdio>
#include <deque>
#include <memory>
#include <random>

#include "Vops_top.h"
#include "verilated.h"

namespace {

constexpr int kRounds = 20000;
constexpr int kTerms = 5;

int errors = 0;

void expect(const char* what, uint32_t got, uint32_t want) {
  if (got != want && errors++ < 10) std::printf("%s: got %u, want %u\n", what, got, want);
}

void check_logic(const Vops_top& top, uint8_t a, uint8_t b) {
  const int sa = int8_t(a), sb = int8_t(b);
  expect("add", top.o_add, uint8_t(a + b));
  expect("sub", top.o_sub, uint8_t(a - b));
  expect("and", top.o_and, a & b);
  expect("or", top.o_or, a | b);
  expect("xor", top.o_xor, a ^ b);
  expect("not", top.o_not, uint8_t(~a));
  expect("equal", top.o_equal, a == b);
  expect("add_signed", top.o_add_signed, (sa + sb) & 0x1ff);
  expect("mul_signed", top.o_mul_signed, uint16_t(sa * sb));
  expect("mux", top.o_mux, (a & 1) ? a : b);
  expect("slice", top.o_slice, (a >> 2) & 0x1f);
  expect("zero_extend", top.o_zero_extend, a);
  expect("sign_extend", top.o_sign_extend, sa & 0xfff);
  expect("pack", top.o_pack, a | (b << 8));
}

}  // namespace

int main() {
  auto top = std::make_unique<Vops_top>();
  std::mt19937 random(1);
  uint8_t bank[16] = {}, total = 7;
  bool known[16] = {};
  std::deque<uint8_t> past(3, 0);

  auto clock = [&] {
    top->clk = 0;
    top->eval();
    top->clk = 1;
    top->eval();
  };
  top->rst = 1;
  clock();
  top->rst = 0;

  for (int round = 0; round < kRounds; ++round) {
    const uint8_t a = random(), b = random() % 4 ? random() : a;
    const bool write = random() & 1;
    uint64_t terms = 0;
    int sum = 0;
    for (int i = 0; i < kTerms; ++i) {
      const uint8_t term = random();
      terms |= uint64_t(term) << (8 * i);
      sum += int8_t(term);
    }
    top->a = a;
    top->b = b;
    top->write = write;
    top->terms = terms;
    clock();
    check_logic(*top, a, b);
    const int addr = b & 15;
    // The read sees the word from before the write of the same clock.
    if (known[addr]) expect("read", top->o_read, bank[addr]);
    if (write) {
      bank[addr] = a;
      known[addr] = true;
      total += a;
    }
    expect("total", top->o_total, total);
    past.push_back(a);
    past.pop_front();
    expect("delay3", top->o_delay3, past.front());
    expect("sum", top->o_sum, uint16_t(sum));
  }
  std::printf("rounds=%d errors=%d\n", kRounds, errors);
  return errors == 0 ? 0 : 1;
}
