use super::super::{Event, EventKind, Target, elf, fixtures};
use std::collections::BTreeSet;

type Outcome = Result<(), Box<dyn std::error::Error>>;

const TOUCHED: &str = "debugger::sys::fixtures::touched";

/// A process of `role`, with its symbols, held where `place` says.
fn held(
    role: &str,
    place: impl Fn(&Target) -> Result<u64, Box<dyn std::error::Error>>,
) -> Result<(Target, Event), Box<dyn std::error::Error>> {
    let program = std::env::current_exe()?;
    let mut target = Target::spawn(&fixtures::debugged(role)?)?;
    let mut event = fixtures::next(&mut target)?;
    let base = fixtures::mapped_at(&target.id()?.to_string(), &program)?;
    target.load_symbols(base, &program)?;
    let address = place(&target)?;
    target.write(address, &[0xcc])?;
    loop {
        target.resume(&event, true)?;
        event = fixtures::next(&mut target)?;
        match event.kind {
            EventKind::Trap { address: at } if at == address => break,
            EventKind::Exited(_) => return Err("it ended before the trap".into()),
            _ => {}
        }
    }
    target.jump(event.thread, address)?;
    Ok((target, event))
}

fn entry_of_touched(target: &Target) -> Result<u64, Box<dyn std::error::Error>> {
    Ok(target.symbol_address(TOUCHED)?.ok_or("no address")?)
}

/// The name of the function of each frame, or nothing where there are no
/// symbols.
fn names(target: &Target, thread: u32) -> std::io::Result<Vec<String>> {
    let frames = target.stack(thread)?.into_iter();
    frames
        .map(|frame| {
            let code = frame.registers.rip - u64::from(frame.returns);
            let name = target.function_at(code)?;
            Ok(name.into_iter().collect())
        })
        .collect()
}

fn place_of(names: &[String], name: &str) -> Result<usize, Box<dyn std::error::Error>> {
    let found = names.iter().position(|held| held == name);
    Ok(found.ok_or_else(|| [name, " is not in ", &names.join(", ")].concat())?)
}

#[test]
fn every_call_of_a_recursion_is_counted_once() -> Outcome {
    let (target, event) = held(fixtures::RECURSES, entry_of_touched)?;
    let found = names(&target, event.thread)?;
    let own = "debugger::sys::fixtures::descend";
    let calls = found.iter().filter(|held| *held == own).count();
    assert_eq!(calls, fixtures::DEEP as usize + 1, "{found:?}");
    assert_eq!(place_of(&found, TOUCHED)?, 0);
    assert_eq!(place_of(&found, own)?, 1);
    // It goes on to where the thread started.
    assert!(place_of(&found, "debugger::sys::fixtures::debuggee")? > calls);
    // At its entry a function has its return address on top of the stack.
    let registers = target.registers(event.thread)?;
    assert_eq!(target.frame_of(&registers)?, Some(registers.rsp + 8));
    Ok(())
}

#[test]
fn a_stack_that_leaves_a_module_and_comes_back_keeps_both_spans() -> Outcome {
    let (target, event) = held(fixtures::SORTS, entry_of_touched)?;
    let found = names(&target, event.thread)?;
    let inner = place_of(&found, "debugger::sys::fixtures::compare")?;
    let outer = place_of(&found, "debugger::sys::fixtures::sort")?;
    assert!(inner + 1 < outer, "{found:?}");
    let frames = target.stack(event.thread)?;
    let modules = frames
        .iter()
        .map(|frame| target.module_of(frame.registers.rip - u64::from(frame.returns)))
        .collect::<std::io::Result<Vec<_>>>()?;
    let own = modules.first().copied().flatten().ok_or("no module")?;
    let between = modules.get(inner + 1..outer).ok_or("no frames between")?;
    let others: BTreeSet<_> = between.iter().collect();
    assert!(!others.contains(&Some(own)), "{modules:?}");
    assert_eq!(modules.get(outer).copied().flatten(), Some(own));
    Ok(())
}

#[test]
fn a_stack_is_followed_out_of_the_handler_of_a_signal() -> Outcome {
    let (target, event) = held(fixtures::SIGNALS, entry_of_touched)?;
    let found = names(&target, event.thread)?;
    let handler = place_of(&found, "debugger::sys::fixtures::handle_signal")?;
    let raised = place_of(&found, "debugger::sys::fixtures::signalled")?;
    assert!(handler + 1 < raised, "{found:?}");
    let frames = target.stack(event.thread)?;
    let exact = frames.iter().skip(1).filter(|frame| !frame.returns);
    assert_eq!(exact.count(), 1, "one frame was interrupted");
    Ok(())
}

/// The system's own image is no file and no module.
#[test]
fn a_stack_is_followed_out_of_the_image_of_the_system() -> Outcome {
    let (target, event) = held(fixtures::CLOCKS, |target| {
        let start = target.vdso()?.ok_or("no image of the system")?;
        let maps =
            std::fs::read_to_string(["/proc/", &target.id()?.to_string(), "/maps"].concat())?;
        let line = maps.lines().find(|line| line.ends_with("[vdso]"));
        let span = line.and_then(|line| line.split(' ').next()?.split_once('-'));
        let (_, end) = span.ok_or("it is not mapped")?;
        let mut image = vec![0; usize::try_from(u64::from_str_radix(end, 16)? - start)?];
        target.read(start, &mut image)?;
        let found = elf::exported(&image, ["__vdso_clock_gettime"]);
        let [offset] = found.ok_or("it has no clock")?;
        Ok(start + offset)
    })?;
    let registers = target.registers(event.thread)?;
    assert_eq!(target.module_of(registers.rip)?, None);
    let found = names(&target, event.thread)?;
    // The first to read the clock is the harness of the tests, under `main`.
    assert!(place_of(&found, "debugger::main")? > 1);
    Ok(())
}
