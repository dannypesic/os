TARGET   := riscv64gc-unknown-none-elf
PROFILE  := release

CARGO_FLAGS :=
ifeq ($(PROFILE),release)
  CARGO_FLAGS += --release
endif

TARGET_DIR := target/$(TARGET)/$(PROFILE)
KERNEL     := $(TARGET_DIR)/kernel

HOST    := $(shell rustc -vV | sed -n 's/^host: //p')
TOOLBIN := $(shell rustc --print sysroot)/lib/rustlib/$(HOST)/bin

QEMU     := qemu-system-riscv64
CPUS     := 2
QEMUOPTS := -machine virt -bios none -m 128M -smp $(CPUS) -nographic
QEMUOPTS += -kernel $(KERNEL)


.PHONY: all build qemu qemu-gdb objdump clean

all: build

build:
	cargo build $(CARGO_FLAGS)

qemu: build
	$(QEMU) $(QEMUOPTS)

qemu-gdb: build
	@echo "==> QEMU waiting for a debugger on tcp::26000 (Ctrl-A X to quit)."
	$(QEMU) $(QEMUOPTS) -S -gdb tcp::26000

objdump: build
	$(TOOLBIN)/llvm-objdump -d $(KERNEL) | less

clean:
	cargo clean
	rm -f *.o *.bin
