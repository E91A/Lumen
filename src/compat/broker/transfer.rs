use super::{
    store_count, Api, Arguments, Broker, Effect, ReadRequest, Result, Space, WinError,
    MAX_TRANSFER, STDERR, STDIN, STDOUT,
};

impl Broker {
    pub(super) fn transfer(
        &mut self,
        mem: &mut Space<'_>,
        api: Api,
        args: Arguments,
    ) -> Result<Effect> {
        use Api::*;
        let [handle, buffer, units, count] = args.registers;
        let units = units as u32 as usize;
        let wide = matches!(api, WriteConsoleW | ReadConsoleW);
        let len = units * if wide { 2 } else { 1 };
        if len > MAX_TRANSFER || args.fifth(mem)? != 0 {
            return Err(WinError::Parameter);
        }
        if count != 0 && !mem.writable(count, 4) {
            return Err(WinError::BadPointer);
        }
        if matches!(api, WriteConsoleA | WriteConsoleW | WriteFile) {
            let bytes = mem.read(buffer, len).ok_or(WinError::BadPointer)?;
            if matches!(handle, STDOUT | STDERR) {
                self.output.write(bytes, wide);
            } else if api == WriteFile {
                self.files.write(handle, bytes)?;
            } else {
                return Err(WinError::Handle);
            }
            store_count(mem, count, units)?;
        } else {
            if !mem.writable(buffer, len) {
                return Err(WinError::BadPointer);
            }
            if handle == STDIN && units != 0 {
                return Ok(Effect::Input(ReadRequest {
                    buffer,
                    count,
                    max: units,
                    wide,
                }));
            } else if handle == STDIN {
                store_count(mem, count, 0)?;
            } else if api == ReadFile {
                let bytes = self.files.read(handle, len)?;
                mem.write(buffer, bytes).ok_or(WinError::BadPointer)?;
                store_count(mem, count, bytes.len())?;
            } else {
                return Err(WinError::Handle);
            }
        }
        Ok(Effect::Return(1))
    }
}
