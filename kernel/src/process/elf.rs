use crate::{
    klib::{FromBytes, KResult},
    memory::virtual_mem::{PTE_R, PTE_U, PTE_W, PTE_X},
};

#[repr(C)]
pub struct ElfIdent {
    /// 0x7f
    pub magic0: u8,
    /// 0x45 'E'
    pub magic1: u8,
    /// 0x4C 'L'
    pub magic2: u8,
    /// 0x46 'F'
    pub magic3: u8,
    /// - 0: None
    /// - 1: 32-bit
    /// - 2: 64-bit
    pub class: u8,
    /// - 0: None,
    /// - 1: Little-endian
    /// - 2: Big-endian
    pub data_encoding: u8,
    /// - 0: Invalid
    /// - 1: Current ELF
    pub version: u8,
    /// We just use 0.
    pub os_abi: u8,
    /// We just use 0.
    pub abi_version: u8,
    pub pad0: u8,
    pub pad1: u8,
    pub pad2: u8,
    pub pad3: u8,
    pub pad4: u8,
    pub pad5: u8,
    pub pad6: u8,
}

#[repr(C)]
pub struct ElfHeader {
    pub ident: ElfIdent,
    /// Kind of ELF (2 is executable)
    pub file_type: u16,
    /// We just use 0.
    pub machine: u16,
    /// - 0: Invalid version
    /// - 1: Valid version
    pub version: u32,
    /// Virtual address where execution begins
    pub entry: usize,
    /// Offset to program header table (or 0 if none)
    pub phoff: usize,
    /// Offset to setcion header table (or 0 if none)
    pub shoff: usize,
    /// Processor specific flags
    pub flags: u32,
    /// ELF header size in bytes
    pub ehsize: u16,
    /// Size of program header entries
    pub phentsize: u16,
    /// Number of program header entries
    pub phnum: u16,
    /// Size of section header entries
    pub shentsize: u16,
    /// Number of section header entries
    pub shnum: u16,
    /// Section header table index of the string table
    pub shstrndx: u16,
}

unsafe impl FromBytes for ElfHeader {}

impl ElfHeader {
    pub fn valid(&self) -> KResult<()> {
        // does the magic match?
        if self.ident.magic0 != 0x7f
            || self.ident.magic1 != 0x45
            || self.ident.magic2 != 0x4C
            || self.ident.magic3 != 0x46
        {
            return Err("tried spawning a non-ELF");
        }

        // locking to LE for now...
        if self.ident.class != 2 {
            return Err("elf: invalid class");
        }

        if self.file_type != 2 {
            return Err("elf: cannot spawn a non-executable");
        }

        if self.version != 1 {
            return Err("elf: cannot spawn an elf with invalid version");
        }

        Ok(())
    }
}

#[repr(C)]
pub struct ElfProgramHeader {
    /// - 0: Null
    /// - 1: Load
    /// - _: Unsupported
    pub kind: u32,
    /// Memory permissions: b'111' = RWX
    pub flags: u32,
    /// Offset from beginning of file
    pub offset: usize,
    /// Where the first byte of this segment exists in VM
    pub virt_addr: usize,
    /// Unused in this OS
    pub phys_addr: usize,
    /// The number of bytes this section uses in the ELF image
    pub file_size: usize,
    /// The number of bytes this section needs in memory
    pub mem_size: usize,
    /// - 0 or 1: No alignment needed
    /// - _: `virt_addr` must be congruent to `offset` under mod `align`.
    /// Note that _ must be a power of two.
    pub align: usize,
}

unsafe impl FromBytes for ElfProgramHeader {}

impl ElfProgramHeader {
    pub fn get_perms(&self, is_user: bool) -> usize {
        let mut result: usize = 0;

        if self.flags & 1u32 != 0 {
            result |= PTE_X;
        }
        if self.flags & (1u32 << 1) != 0 {
            result |= PTE_W;
        }
        if self.flags & (1u32 << 2) != 0 {
            result |= PTE_R
        }
        if is_user {
            result |= PTE_U
        }

        result
    }
}
