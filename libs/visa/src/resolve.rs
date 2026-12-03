//! `visa.resolve` (`libs/visa/README.md`, "Where a name goes"): where a resource name goes in this run, a `visa.Route`. It
//! reaches no device and asks no question: its result depends on the name and on whether the run has a simulation file.
//! A real name is read by `runtime::io::endpoint`, the code that reduces the names of `--allow-hardware` (io.md 2 and 4).

use std::sync::Arc;

use labcraft_runtime::io::endpoint::{VisaTarget, visa_later, visa_target};
use labcraft_runtime::io::unsupported;
use labcraft_runtime::native::NativeOutcome;
use labcraft_runtime::stream::shown;
use labcraft_runtime::{Value, VariantValue};

use crate::file::is_sim;
use crate::run::resource_not_found;

/// The variants of `visa.Route`, in the order of `Route.lct`.
const SIMULATED: u32 = 0;
const TCP: u32 = 1;
const SERIAL: u32 = 2;

/// The outputs of `visa.resolve(resource)`, `route` then `err`, or its error. Under `--sim` every name that `visa` opens is
/// `Simulated`, the name as it was given, so that a typo in the file never reaches a real supply (io.md 3); without it a
/// real name is `Tcp` or `Serial`, and a `SIM::` name is `Simulated` still, which `visa.sim.open` does not find. A form of
/// VISA name that comes later is `io.unsupported`, code 0, and any other text `visa.resource_not_found`, at once.
pub(crate) fn route(resource: &str, simulated: bool) -> NativeOutcome {
    let target = (!is_sim(resource)).then(|| visa_target(resource));
    let route = match target {
        None => variant(SIMULATED, Value::string(resource.to_owned())),
        Some(Some(_)) if simulated => variant(SIMULATED, Value::string(resource.to_owned())),
        Some(Some(VisaTarget::Tcp { host, port })) => variant(TCP, Value::Struct(Arc::from([Value::string(host), Value::U16(port)]))),
        Some(Some(VisaTarget::Serial(port))) => variant(SERIAL, Value::string(port)),
        Some(None) if visa_later(resource) => {
            return unsupported(&format!(
                "`{}`: this form of VISA name (GPIB, USB, VXI-11, HiSLIP) comes later; `visa` opens `TCPIP0::HOST::PORT::SOCKET`, `ASRL<n>::INSTR` and `ASRL/dev/ttyUSB0::INSTR`",
                shown(resource)
            ));
        }
        Some(None) => {
            return resource_not_found(format!(
                "`{}` is no resource name that `visa` opens: `SIM::NAME`, `TCPIP0::HOST::PORT::SOCKET`, `ASRL<n>::INSTR` (`n` from 1) or `ASRL/dev/ttyUSB0::INSTR`",
                shown(resource)
            ));
        }
    };
    NativeOutcome::Outputs(vec![route, Value::NONE])
}

fn variant(index: u32, value: Value) -> Value {
    Value::Variant(Arc::new(VariantValue { index, values: Box::new([value]) }))
}
