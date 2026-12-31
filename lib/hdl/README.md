# lib/hdl

Describe a clocked circuit by running a Firn program; the result is Verilog-2005 for Verilator, Yosys and other chip
tools. Loops, functions and structs replace Verilog's `generate`, and a width that does not fit stops the program with a
call stack instead of being cut silently.

```firn
import hdl.module as hdl

fn main() {
    var m = hdl.new_module("counter")
    let en = m.input("en", 1)
    let count = m.reg("count", 8, 0)
    m.set_if(count, en, m.add(count, m.lit(1, 8)))
    m.output("value", count)
    print(m.verilog())
}
```

| file | what |
|---|---|
| `module.fi` | `Module`: ports, logic, registers, memories, placing other modules, Verilog output |
| `tree.fi` | adder trees with registers between their levels |

- Every module has one clock `clk` and one synchronous reset `rst`.
- `Sig` is a handle (name and width): pass and copy it freely.
- `add` and `sub` wrap at the common width; `add_signed` and `mul_signed` are exact and return a wider value.
- `read` of a memory is synchronous like an SRAM: the data arrives one clock later.
- `verilog()` prints one module. Print the modules it places as well.
- Not there yet: several clocks, tri-state pins, a simulator in Firn.

Tests: `tests/7970_hdl_module.fi` (text and widths), `tests/7971_hdl_width_error.fi`, and `tools/hdl/run.sh`, which
simulates `tools/hdl/ops.fi` with Verilator against plain C++ arithmetic.
