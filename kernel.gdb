set confirm off
set pagination off
set print pretty on
set print asm-demangle on

target remote 127.0.0.1:1234

break kernel::panic
break core::panicking::panic_fmt
break core::panicking::panic
break core::panicking::panic_bounds_check

define harts
  info threads
end
document harts
List every hart (QEMU exposes each hart as a gdb thread) and mark the current one.
end

define bta
  thread apply all backtrace
end
document bta
Backtrace every hart in one shot (thread apply all backtrace).
end

define hart
  thread $arg0
  backtrace
end
document hart
Usage: hart N: switch to gdb thread N (from `harts`) and print its backtrace.
end

echo \nkernel debug\n
echo   c        continue (run the kernel)\n
echo   bt       backtrace of the current/panicking hart\n
echo   bta      backtrace of ALL harts\n
echo   harts    list harts and show which is selected\n
echo   hart N   switch to hart/thread N and backtrace it\n
echo Panic breakpoints are armed. Type `c` to boot.\n\n
