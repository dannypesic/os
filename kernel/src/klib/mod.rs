use core::marker::PhantomData;
use core::ops::{Deref, DerefMut};
use core::ptr::{write_bytes, NonNull};
use crate::memory::kalloc::{alloc_page, free_page};
use crate::memory::PAGE_SIZE;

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
    _marker: PhantomData<T>
}

impl<T> Handle<T> {
    const LAYOUT_OK: () = {
        assert!(size_of::<T>() <= PAGE_SIZE,  "Handle<T>: T is larger than one page");
        assert!(align_of::<T>() <= PAGE_SIZE, "Handle<T>: T needs more than page alignment");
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
        unsafe {
            &*self.ptr.as_ptr()
        }
    }
}

impl<T> DerefMut for Handle<T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *(self.ptr.as_mut()) }
    }
}
