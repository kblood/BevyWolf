//! The data part of the cartridge: everything from bank `FIRST_BANK` on, in 8 KB banks.

pub const BANK: usize = 8192;
/// The banks before this one hold the start code, the loader and the program (see build.py).
pub const FIRST_BANK: usize = 8;

/// Where something lies: the bank and the address it has there, $8000 to $9FFF.
#[derive(Clone, Copy)]
pub struct At {
    pub bank: u8,
    pub address: u16,
}

pub struct Rom {
    pub data: Vec<u8>,
}

impl Rom {
    /// `reserved` bytes at the start are filled in later.
    pub fn new(reserved: usize) -> Self {
        Self { data: vec![0; reserved] }
    }

    fn here(&self) -> At {
        At { bank: (FIRST_BANK + self.data.len() / BANK) as u8, address: (0x8000 + self.data.len() % BANK) as u16 }
    }

    /// On to the start of a bank.
    pub fn align(&mut self) {
        self.data.resize(self.data.len().next_multiple_of(BANK), 0xff);
    }

    /// Bytes read as one stream: they may run on into the next bank.
    pub fn stream(&mut self, bytes: &[u8]) -> At {
        let at = self.here();
        self.data.extend_from_slice(bytes);
        at
    }

    /// Bytes read in place: all in one bank.
    pub fn whole(&mut self, bytes: &[u8]) -> At {
        assert!(bytes.len() <= BANK);
        if self.data.len() % BANK + bytes.len() > BANK {
            self.data.resize(self.data.len().next_multiple_of(BANK), 0xff);
        }
        self.stream(bytes)
    }
}
