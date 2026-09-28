/// `usize`-aligned byte buffer with N bytes.
#[repr(align(8))]
pub struct AlignedBuffer<const N: usize>(pub [u8; N]);

impl<const N: usize> AlignedBuffer<N> {
    pub fn new_zeroed() -> AlignedBuffer<N> {
        AlignedBuffer([0u8; N])
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }

    pub fn as_mut(&mut self) -> &mut [u8] {
        &mut self.0
    }

    pub fn len(&self) -> usize {
        self.as_slice().len()
    }

    pub fn as_usize(&self) -> &[usize] {
        let ptr = self.as_slice().as_ptr() as *const usize;
        let len = self.len() / size_of::<usize>();
        unsafe { core::slice::from_raw_parts(ptr, len) }
    }

    pub fn as_usize_mut(&mut self) -> &mut [usize] {
        let ptr = self.as_mut().as_mut_ptr() as *mut usize;
        let len = self.len() / size_of::<usize>();
        unsafe { core::slice::from_raw_parts_mut(ptr, len) }
    }
}
