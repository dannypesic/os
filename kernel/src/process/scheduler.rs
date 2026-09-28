use crate::{
    arch::riscv::r_tp,
    println,
    process::{context_switch, cpu::Cpu, ProcessStatus, NUM_PROC, PROCESS_TABLE},
};

/// Runs the scheduler for the calling hart.
pub unsafe fn scheduler() -> ! {
    let cpu = Cpu::get_current_cpu();
    let mut idx = unsafe { (*cpu).sched_idx };

    println!("those who schedule their rs (hart {})", r_tp());

    loop {
        let proc_cell = &PROCESS_TABLE[idx];

        match proc_cell.try_manually_acquire() {
            Some(proc) => {
                if (*proc).process_status == ProcessStatus::Runnable {
                    (*proc).process_status = ProcessStatus::Running;

                    println!("IM BOUTA SRET {}, proc {}", r_tp(), (*proc).pid);

                    (*cpu).sched_idx = (idx + 1) % NUM_PROC; // the next process after this one to avoid a hang
                    (*cpu).proc_idx = Some(idx);
                    context_switch(&raw mut (*cpu).context, &raw const (*proc).context);
                }
                proc_cell.manually_release();
            }
            None => {}
        }
        idx = (idx + 1) % NUM_PROC;
    }
}
