use crate::memory::kalloc::{alloc_page, free_page};
use crate::memory::PAGE_SIZE;
use core::marker::PhantomData;
use core::ops::{Deref, DerefMut};
use core::ptr::{slice_from_raw_parts, write_bytes, NonNull};
use core::usize;

/// A basic `Result` type for compatibility with `panic!`.
///
/// Contains the successful type `Ok(T)` or a string literal
/// explaining the error `Err("Reason for panic")`.
///
/// The error message unwinds through the try operator `?`
/// unless a new message overrides it.
pub type KResult<T> = Result<T, &'static str>;

/// A smart pointer to an allocated object in kernel memory.
///
/// Handles may only be created by calling `new()` (or `new_zeroed()`)
/// and destroyed with `drop()`, either manually or automatically.
///
/// Ownership of the object is held by its handle. It holds exclusive
/// access: no reference or pointer may be used to access the underlying
/// object for `Handle`'s lifetime.
///
/// `Handle` is meant to mimic the functionality of `std::boxed::Box`
/// with the kernel's particular allocator architecture.
pub struct Handle<T> {
    ptr: NonNull<T>,
    _marker: PhantomData<T>,
}

impl<T> Handle<T> {
    const LAYOUT_OK: () = {
        assert!(
            size_of::<T>() <= PAGE_SIZE,
            "Handle<T>: T is larger than one page"
        );
        assert!(
            align_of::<T>() <= PAGE_SIZE,
            "Handle<T>: T needs more than page alignment"
        );
    };

    /// Allocates a new `T`, which is freed upon `drop`. `T` must
    /// fit within a 4096 byte page and be well aligned for such a page.
    pub fn new(val: T) -> KResult<Handle<T>> {
        const { Self::LAYOUT_OK };

        let page = alloc_page()? as *mut T;

        unsafe {
            // SAFETY: `T` is guaranteed to fit within a page and aligned for the new page.
            core::ptr::write(page, val);
        }
        Ok(Handle {
            ptr: NonNull::new(page).unwrap(), // won't panic: `alloc_page()` never returns null.
            _marker: Default::default(),
        })
    }

    /// Creates a new `Handle` where the page is fully zeroed.
    /// # Safety
    /// All-zero bytes must be a valid, fully initialized value of `T`.
    /// This only holds for types build from integers and raw pointers.
    pub unsafe fn new_zeroed() -> KResult<Handle<T>> {
        let page = alloc_page()? as *mut u8;
        write_bytes(page, 0, PAGE_SIZE);
        Ok(Handle {
            ptr: NonNull::new(page as *mut T).unwrap(), // won't panic: `alloc_page()` never returns null.
            _marker: Default::default(),
        })
    }
}

impl<T> Drop for Handle<T> {
    /// Deallocates the `Handle`.
    fn drop(&mut self) {
        unsafe {
            core::ptr::drop_in_place(self.ptr.as_ptr());
            let _ = free_page(self.ptr.as_ptr() as *mut [u8; PAGE_SIZE]);
        }
    }
}

impl<T> Deref for Handle<T> {
    type Target = T;
    fn deref(&self) -> &T {
        unsafe { &*self.ptr.as_ptr() }
    }
}

impl<T> DerefMut for Handle<T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *(self.ptr.as_mut()) }
    }
}

fn is_aligned<T>(bytes: &[u8]) -> KResult<()> {
    if bytes.as_ptr().align_offset(core::mem::align_of::<T>()) != 0 {
        return Err("buffer is not aligned well");
    }
    Ok(())
}

/// Types that can be expressed as a buffer of bytes.
/// Allows for operations on `Self` through a reference
/// to a byte buffer.
/// # Safety
/// - Every possible initialized sequence of bytes of the
/// right size must represent a valid `Self`.
/// For example, this trait cannot be implemented for `bool`
/// because a byte value might not match the discriminant
/// for either `true` or `false`.
pub unsafe trait FromBytes: Sized {
    /// Errors if the byte buffer is not aligned or if the buffer
    /// cannot fit the type.
    fn from_bytes(bytes: &[u8]) -> KResult<&Self> {
        is_aligned::<Self>(bytes)?;
        if size_of_val(bytes) < size_of::<Self>() {
            return Err("FromBytes: byte buffer too small for value");
        }
        unsafe { Ok(&*(bytes.as_ptr() as *const Self)) }
    }

    /// Errors if the byte buffer is not aligned or if the buffer
    /// cannot fit the type.
    fn from_bytes_mut(bytes: &mut [u8]) -> KResult<&mut Self> {
        is_aligned::<Self>(bytes)?;
        if size_of_val(bytes) < size_of::<Self>() {
            return Err("FromBytes: byte buffer too small for value");
        }
        unsafe { Ok(&mut *(bytes.as_ptr() as *mut Self)) }
    }

    fn into_slice(bytes: &[u8]) -> KResult<&[Self]> {
        is_aligned::<Self>(bytes)?;
        if size_of_val(bytes) % size_of::<Self>() != 0 {
            return Err("FromBytes: slice cannot fit entries properly");
        }

        let count = size_of_val(bytes) / size_of::<Self>();

        unsafe { Ok(&*slice_from_raw_parts(bytes.as_ptr() as *const Self, count)) }
    }
}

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
