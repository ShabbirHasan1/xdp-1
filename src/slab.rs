//! Contains simple slab data structures for use with the TX and RX rings

use crate::Packet;

/// A fixed size buffer of packets
pub trait Slab {
    /// The number of free slots available
    fn available(&self) -> usize;
    /// The number of occupied slots
    fn len(&self) -> usize;
    /// The total size of occupied slot
    fn size(&self) -> usize;
    /// True if the slab is empty
    fn is_empty(&self) -> bool;
    /// Pushes a packet to the slab, returning the packet if the slab is at capacity
    fn push_front(&mut self, packet: Packet) -> Option<Packet>;
    /// Pops the back packet if any
    fn pop_back(&mut self) -> Option<Packet>;
}

// A heap allocated slab, using [`std::collections::VecDequeue`]
///
/// This is allocated on the heap, but will _not_ grow, and is intended to be
/// allocated once before entering an I/O loop
pub struct HeapSlab {
    vd: std::collections::VecDeque<Packet>,
    packets_size: usize,
}

impl HeapSlab {
    /// Allocates a new [`Self`] with the maximum specified capacity
    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            vd: std::collections::VecDeque::with_capacity(capacity),
            packets_size: 0,
        }
    }
}

impl Slab for HeapSlab {
    /// The number of packets in the slab
    #[inline]
    fn len(&self) -> usize {
        self.vd.len()
    }

    /// The total size of packet in the slab
    #[inline]
    fn size(&self) -> usize {
        self.packets_size
    }

    /// True if the slab is empty
    #[inline]
    fn is_empty(&self) -> bool {
        self.vd.is_empty()
    }

    /// The number of packets that can be pushed to the slab
    #[inline]
    fn available(&self) -> usize {
        self.vd.capacity() - self.vd.len()
    }

    /// Pops the front packet if any
    #[inline]
    fn pop_back(&mut self) -> Option<Packet> {
        self.vd.pop_back().map(|packet| {
            self.packets_size -= packet.len();
            packet
        })
    }

    /// Pushes a packet to the front, returning `Some` if the slab is at capacity
    #[inline]
    fn push_front(&mut self, item: Packet) -> Option<Packet> {
        if self.available() > 0 {
            self.packets_size += item.len();
            self.vd.push_front(item);
            None
        } else {
            Some(item)
        }
    }
}

struct AssertPowerOf2<const N: usize>;

impl<const N: usize> AssertPowerOf2<N> {
    const OK: () = assert!(usize::is_power_of_two(N), "must be a power of 2");
}

#[doc(hidden)]
pub const fn assert_power_of_2<const N: usize>() {
    let () = AssertPowerOf2::<N>::OK;
}

#[cfg_attr(debug_assertions, macro_export, doc(hidden))]
macro_rules! slab {
    ($name:ident, $int:ty) => {
        /// A stack allocated, fixed size, ring buffer
        pub struct $name<const N: usize> {
            ring: [$crate::Packet; N],
            read: $int,
            write: $int,
            size: usize,
        }

        impl<const N: usize> $name<N> {
            /// Creates a new slab, `N` must be a power of 2
            #[allow(clippy::new_without_default)]
            pub fn new() -> Self {
                $crate::slab::assert_power_of_2::<N>();

                Self {
                    // SAFETY: Packet is just a POD
                    ring: unsafe { std::mem::zeroed() },
                    read: 0,
                    write: 0,
                    size: 0,
                }
            }
        }

        impl<const N: usize> $crate::slab::Slab for $name<N> {
            /// The current number of packets in the slab
            #[inline]
            fn len(&self) -> usize {
                if self.write >= self.read {
                    (self.write - self.read) as _
                } else {
                    <$int>::MAX as usize - self.read as usize + self.write as usize + 1
                }
            }

            /// The total size of packets in the slab
            #[inline]
            fn size(&self) -> usize {
                self.size
            }

            /// True if the slab is empty
            #[inline]
            fn is_empty(&self) -> bool {
                self.write == self.read
            }

            /// The number of packets that can be pushed to the slab
            #[inline]
            fn available(&self) -> usize {
                N - self.len()
            }

            /// Pops the back packet if any
            #[inline]
            fn pop_back(&mut self) -> Option<$crate::Packet> {
                if self.is_empty() {
                    return None;
                }

                let index = self.read as usize % N;
                self.read = self.read.wrapping_add(1);
                let packet = self.ring[index].__inner_copy();
                self.size -= packet.len();
                Some(packet)
            }

            /// Pushes a packet to the front, returning `Some` if the slab is at capacity
            #[inline]
            fn push_front(&mut self, item: $crate::Packet) -> Option<$crate::Packet> {
                if self.available() > 0 {
                    let index = self.write as usize % N;
                    self.write = self.write.wrapping_add(1);
                    self.size += item.len();
                    self.ring[index] = item;
                    None
                } else {
                    Some(item)
                }
            }
        }
    };
}

slab!(StackSlab, usize);

#[cfg(test)]
mod tests {
    use crate::{
        Packet,
        slab::{HeapSlab, Slab, StackSlab},
    };

    #[test]
    fn heap_slab_size_test() {
        let mut slab = HeapSlab::with_capacity(3);

        let packet = Packet {
            data: std::ptr::null_mut(),
            capacity: 0,
            head: 0,
            tail: 64,
            base: std::ptr::null(),
            options: 0,
        };
        slab.push_front(packet);

        let packet = Packet {
            data: std::ptr::null_mut(),
            capacity: 0,
            head: 0,
            tail: 128,
            base: std::ptr::null(),
            options: 0,
        };
        slab.push_front(packet);

        let packet = Packet {
            data: std::ptr::null_mut(),
            capacity: 0,
            head: 0,
            tail: 32,
            base: std::ptr::null(),
            options: 0,
        };
        slab.push_front(packet);

        assert_eq!(slab.available(), 0);
        assert_eq!(slab.len(), 3);
        assert_eq!(slab.size(), 224);
    }

    #[test]
    fn stack_slab_size_test() {
        let mut slab = StackSlab::<4>::new();

        let packet = Packet {
            data: std::ptr::null_mut(),
            capacity: 0,
            head: 0,
            tail: 64,
            base: std::ptr::null(),
            options: 0,
        };
        slab.push_front(packet);

        let packet = Packet {
            data: std::ptr::null_mut(),
            capacity: 0,
            head: 0,
            tail: 128,
            base: std::ptr::null(),
            options: 0,
        };
        slab.push_front(packet);

        let packet = Packet {
            data: std::ptr::null_mut(),
            capacity: 0,
            head: 0,
            tail: 32,
            base: std::ptr::null(),
            options: 0,
        };
        slab.push_front(packet);

        assert_eq!(slab.available(), 1);
        assert_eq!(slab.len(), 3);
        assert_eq!(slab.size(), 224);
    }
}
