// SPDX-License-Identifier: MPL-2.0
//! What the front end leaves in the registries of the compiler for the
//! optimizer and the code generator, besides the functions.

use crate::extfn::{self, Symbols};
use crate::fir::Module;
use crate::fncache::wire::{wire_struct, Reader, Wire};
use crate::gc::{self, TypeRow};
use crate::iface::{self, MethodTable};
use crate::statics::{self, StaticInfo};
use crate::{dwarf, fnval, panic_rt};

/// The optimizer splits async functions with the help of a registry that is
/// empty afterwards; a program that has some carries this function.
const ASYNC_RUNTIME: &str = "coro__enter";

pub(super) struct Tables {
    pub statics: Vec<StaticInfo>,
    /// functions used as a value
    pub records: Vec<String>,
    pub method_tables: Option<Vec<MethodTable>>,
    pub types: Vec<TypeRow>,
    pub symbols: Symbols,
    pub panic_handler: Option<String>,
    pub has_collector: bool,
    /// where the functions are declared: name, (file, line)
    pub lines: Vec<(String, (u32, u32))>,
}

wire_struct!(MethodTable { key, targets });
wire_struct!(TypeRow { name, tid, base_tid, size, strong_offs, weak_offs });
wire_struct!(Symbols { externs, exported, libs });
wire_struct!(Tables { statics, records, method_tables, types, symbols, panic_handler, has_collector, lines });

impl Wire for StaticInfo {
    fn put(&self, out: &mut Vec<u8>) {
        let StaticInfo { name, mutable, bytes, align, relocs, text } = self;
        name.put(out);
        mutable.put(out);
        bytes.len().put(out);
        out.extend_from_slice(bytes);
        align.put(out);
        relocs.put(out);
        text.put(out);
    }

    fn get(r: &mut Reader) -> Option<StaticInfo> {
        let (name, mutable) = (Wire::get(r)?, Wire::get(r)?);
        let size = usize::get(r)?;
        let bytes = r.take(size)?.to_vec();
        Some(StaticInfo { name, mutable, bytes, align: Wire::get(r)?, relocs: Wire::get(r)?, text: Wire::get(r)? })
    }
}

pub(super) fn can_be_kept(module: &Module) -> bool {
    !module.funcs.iter().any(|f| f.name == ASYNC_RUNTIME)
}

/// The registries as they are now.
pub(super) fn collect(module: &Module) -> Tables {
    let line = |name: &String| Some((name.clone(), dwarf::fn_line(name)?));
    Tables {
        statics: statics::snapshot(),
        records: fnval::records().into_iter().collect(),
        method_tables: iface::has_interfaces().then(iface::method_tables),
        types: gc::type_rows(),
        symbols: extfn::symbols(),
        panic_handler: panic_rt::handler(),
        has_collector: gc::runtime_active(),
        lines: module.funcs.iter().filter_map(|f| line(&f.name)).collect(),
    }
}

pub(super) fn install(tables: Tables) {
    statics::restore(tables.statics);
    tables.records.iter().for_each(|name| {
        fnval::record_of(name);
    });
    if let Some(method_tables) = tables.method_tables {
        iface::restore_tables(method_tables);
    }
    gc::restore_rows(tables.types);
    extfn::restore_symbols(tables.symbols);
    panic_rt::set_handler(tables.panic_handler);
    gc::runtime_set(tables.has_collector);
    for (name, (file, line)) in tables.lines {
        dwarf::set_fn(&name, file, line);
    }
}
