use smoltcp::{
    phy::{Device, DeviceCapabilities, Medium, RxToken, TxToken},
    time::Instant,
};

pub const MTU: usize = 1514;
const BUDGET: usize = 24;

pub trait Hardware {
    fn send_frame(&mut self, bytes: &[u8]) -> bool;

    fn receive_frame(&mut self, dst: &mut [u8; MTU]) -> Option<usize>;
}

pub(super) struct Buffers {
    tx: [u8; MTU],
    rx: [u8; MTU],
    pending: usize,
}

impl Buffers {
    pub fn new() -> Self {
        Self {
            tx: [0; MTU],
            rx: [0; MTU],
            pending: 0,
        }
    }

    pub fn borrow<'a>(&'a mut self, nic: &'a mut dyn Hardware) -> Port<'a> {
        let mut port = Port {
            nic,
            buffers: self,
            remaining: BUDGET,
        };
        port.flush();
        port
    }
}

pub(super) struct Port<'a> {
    nic: &'a mut dyn Hardware,
    buffers: &'a mut Buffers,
    remaining: usize,
}
impl Port<'_> {
    fn flush(&mut self) {
        let n = self.buffers.pending;
        if n > 0 && self.nic.send_frame(&self.buffers.tx[..n]) {
            self.buffers.pending = 0;
        }
    }
}

pub(super) struct Rx<'a>(&'a [u8]);
pub(super) struct Tx<'a> {
    nic: &'a mut dyn Hardware,
    packet: &'a mut [u8; MTU],
    pending: &'a mut usize,
}
impl RxToken for Rx<'_> {
    fn consume<R, F>(self, f: F) -> R
    where
        F: FnOnce(&[u8]) -> R,
    {
        f(self.0)
    }
}
impl TxToken for Tx<'_> {
    fn consume<R, F>(self, len: usize, f: F) -> R
    where
        F: FnOnce(&mut [u8]) -> R,
    {
        let size = len.max(60);
        self.packet[..size].fill(0);
        let r = f(&mut self.packet[..len]);
        if !self.nic.send_frame(&self.packet[..size]) {
            *self.pending = size;
        }
        r
    }
}

impl Device for Port<'_> {
    type RxToken<'a>
        = Rx<'a>
    where
        Self: 'a;
    type TxToken<'a>
        = Tx<'a>
    where
        Self: 'a;

    fn capabilities(&self) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::default();
        caps.medium = Medium::Ethernet;
        caps.max_transmission_unit = MTU;
        caps.max_burst_size = Some(BUDGET);
        caps
    }

    fn receive(&mut self, _now: Instant) -> Option<(Rx<'_>, Tx<'_>)> {
        if self.buffers.pending != 0 {
            return None;
        }
        while self.remaining > 0 {
            self.remaining -= 1;
            let n = self.nic.receive_frame(&mut self.buffers.rx)?;
            if !(14..=MTU).contains(&n) {
                continue;
            }

            if !matches!(&self.buffers.rx[12..14], [0x08, 0x06] | [0x08, 0x00]) {
                continue;
            }
            return Some((
                Rx(&self.buffers.rx[..n]),
                Tx {
                    nic: self.nic,
                    packet: &mut self.buffers.tx,
                    pending: &mut self.buffers.pending,
                },
            ));
        }
        None
    }

    fn transmit(&mut self, _now: Instant) -> Option<Tx<'_>> {
        if self.buffers.pending != 0 || self.remaining == 0 {
            return None;
        }
        self.remaining -= 1;
        Some(Tx {
            nic: self.nic,
            packet: &mut self.buffers.tx,
            pending: &mut self.buffers.pending,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;
    struct TestNic {
        ready: bool,
        tx: Vec<u8>,
    }
    impl Hardware for TestNic {
        fn send_frame(&mut self, packet: &[u8]) -> bool {
            if !self.ready {
                return false;
            }
            self.tx.extend_from_slice(packet);
            true
        }

        fn receive_frame(&mut self, _dst: &mut [u8; MTU]) -> Option<usize> {
            None
        }
    }

    #[test]
    fn backpressure_preserves_one_zero_padded_frame() {
        let mut buffers = Buffers::new();
        let mut nic = TestNic {
            ready: false,
            tx: Vec::new(),
        };
        let mut port = buffers.borrow(&mut nic);
        let now = Instant::from_millis(0);
        port.transmit(now).unwrap().consume(20, |p| p.fill(42));
        assert!(port.transmit(now).is_none());
        assert_eq!(buffers.pending, 60);
        nic.ready = true;
        buffers.borrow(&mut nic);
        assert_eq!(buffers.pending, 0);
        assert_eq!(&nic.tx[..20], &[42; 20]);
        assert_eq!(&nic.tx[20..], &[0; 40]);
        buffers.borrow(&mut nic);
        assert_eq!(nic.tx.len(), 60);
    }
}
