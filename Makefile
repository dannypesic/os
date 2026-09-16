TARGET   := riscv64gc-unknown-none-elf

PROFILE  := release

CARGO_FLAGS = $(if $(filter release,$(PROFILE)),--release,)
TARGET_DIR  = target/$(TARGET)/$(PROFILE)
KERNEL      = $(TARGET_DIR)/kernel

HOST    := $(shell rustc -vV | sed -n 's/^host: //p')
TOOLBIN := $(shell rustc --print sysroot)/lib/rustlib/$(HOST)/bin

QEMU     := qemu-system-riscv64
GDB      := riscv64-elf-gdb
CPUS     := 3
QEMUOPTS = -machine virt -bios none -m 128M -smp $(CPUS) -nographic
QEMUOPTS += -kernel $(KERNEL)


.PHONY: all user build qemu qemu-gdb gdb objdump clean

all: build

user:
	for dir in ./user/*/; do $(MAKE) -C "$$dir"; done

build: user
	cargo build $(CARGO_FLAGS)

qemu: build
	$(QEMU) $(QEMUOPTS)

qemu-gdb: PROFILE := release
qemu-gdb: build
	@echo "QEMU frozen on tcp:1234 run 'make gdb' in another terminal"
	$(QEMU) $(QEMUOPTS) -S -s

gdb: PROFILE := release
gdb:
	$(GDB) -q $(KERNEL) -x kernel.gdb

objdump: build
	$(TOOLBIN)/llvm-objdump -d $(KERNEL)

clean:
	cargo clean
	rm -f *.o *.bin
