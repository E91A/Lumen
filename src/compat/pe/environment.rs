use crate::compat::{
    abi::Abi,
    memory::{Space, PAGE, PROCESS, RUNTIME, SIZE, THREAD},
};

pub(super) fn populate(mem: &mut Space<'_>, abi: Abi, command: &str) -> Option<()> {
    let w = abi.width();
    let pointer = |memory: &mut Space<'_>, at: usize, field: usize| {
        abi.put_pointer(memory, at, memory.at(field))
    };
    if abi == Abi::X86 {
        abi.put_pointer(mem, THREAD, u64::from(u32::MAX))?;
    }
    pointer(mem, THREAD + w, SIZE)?;

    pointer(mem, THREAD + 6 * w, THREAD)?;
    pointer(mem, THREAD + 12 * w, PROCESS)?;
    pointer(mem, PROCESS + 2 * w, 0)?;
    let table = RUNTIME + 512;
    pointer(mem, RUNTIME + 8, table)?;

    let mut buffer = [0; 1024];
    let (len, count) = arguments(command.as_bytes(), &mut buffer, |i, pos| {
        pointer(mem, table + i * w, RUNTIME + PAGE + pos)
    })?;
    mem.initialize(RUNTIME, &(count as u32).to_le_bytes())?;
    mem.initialize(RUNTIME + PAGE, &buffer[..len])
}

fn arguments(
    input: &[u8],
    out: &mut [u8],
    mut push: impl FnMut(usize, usize) -> Option<()>,
) -> Option<(usize, usize)> {
    let (mut n, mut used, mut count) = (0, 0, 0);
    while n < input.len() {
        if matches!(input[n], b' ' | b'\t') {
            n += 1;
            continue;
        }
        if count >= 64 {
            return None;
        }
        push(count, used)?;
        count += 1;
        let mut quoted = false;
        while n < input.len() && (quoted || !matches!(input[n], b' ' | b'\t')) {
            let start = n;
            while input.get(n) == Some(&b'\\') {
                n += 1;
            }
            let slashes = n - start;
            let quote = input.get(n) == Some(&b'"');
            let literal = if quote { slashes / 2 } else { slashes };
            out.get_mut(used..used + literal)?.fill(b'\\');
            used += literal;
            if n == input.len() {
                break;
            }
            if quote && slashes % 2 == 0 {
                if quoted && input.get(n + 1) == Some(&b'"') {
                    n += 1;
                } else {
                    quoted = !quoted;
                    n += 1;
                    continue;
                }
            }
            if !quoted && matches!(input[n], b' ' | b'\t') {
                break;
            }
            *out.get_mut(used)? = input[n];
            used += 1;
            n += 1;
        }
        *out.get_mut(used)? = 0;
        used += 1;
    }
    Some((used, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_names_trailing_escapes_and_empty_arguments() {
        let mut out = [0; 256];
        let (len, count) = arguments(
            br#""My App.exe"  "two words" "" plain \"quote\" slash\"#,
            &mut out,
            |_, _| Some(()),
        )
        .unwrap();
        assert_eq!(count, 6);
        assert_eq!(
            &out[..len],
            b"My App.exe\0two words\0\0plain\0\"quote\"\0slash\\\0"
        );
    }
}
